package com.rtmaga.reader

import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.annotation.Keep
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import dalvik.system.DexClassLoader
import org.json.JSONObject
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import java.util.zip.ZipFile

@Keep
@InvokeArg
class LoadExtensionArgs {
  var extensionId: String = ""
  var packagePath: String = ""
}

@Keep
@InvokeArg
class InvokeExtensionArgs {
  var extensionId: String = ""
  var action: String = ""
  var payloadJson: String = "{}"
}

@Keep
@InvokeArg
class UnloadExtensionArgs {
  var extensionId: String = ""
}

private class LoadedDexExtension(
  val extensionId: String,
  val workDir: File,
  var classLoader: DexClassLoader?,
  val entryClassName: String?,
  var instance: Any?,
) {
  fun release() {
    val target = instance
    instance = null
    classLoader = null
    if (target != null) {
      runCatching {
        when (target) {
          is AutoCloseable -> target.close()
          else -> {
            val cleanup = runCatching { target.javaClass.getMethod("close") }.getOrNull()
              ?: runCatching { target.javaClass.getMethod("unload") }.getOrNull()
            cleanup?.invoke(target)
          }
        }
      }
    }
  }
}

@Keep
@TauriPlugin
class ExtensionRuntimePlugin(activity: Activity) : Plugin(activity) {
  companion object {
    private const val DEX_CACHE_SUBDIR = "ext-dex"
    private const val MAX_PACKAGE_BYTES = 32L * 1024L * 1024L
    private val ZIP_MAGIC = byteArrayOf(0x50, 0x4B, 0x03, 0x04)
    private val DEX_PREFIX = byteArrayOf(0x64, 0x65, 0x78, 0x0A)
  }

  // Retain only process-scoped Application Context so background DEX tasks and loaded
  // ClassLoaders can never leak an Activity reference across lifecycle/config changes.
  private val appContext: Context = activity.applicationContext
  private val executorStarted = AtomicBoolean(false)
  private val ioExecutor: ExecutorService by lazy {
    executorStarted.set(true)
    Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-ext-dex").apply { isDaemon = true }
    }
  }
  private val loadedExtensions = ConcurrentHashMap<String, LoadedDexExtension>()

  private fun dexCacheRoot(): File = File(appContext.codeCacheDir, DEX_CACHE_SUBDIR)

  private fun sanitizeExtensionId(raw: String): String {
    val clean = raw.replace(Regex("[^A-Za-z0-9_-]"), "").take(48)
    require(clean.isNotEmpty()) { "Invalid extension identifier" }
    return clean
  }

  private fun isInsideAppPrivateStorage(file: File): Boolean {
    val canonical = file.canonicalFile
    val allowedRoots = listOfNotNull(
      runCatching { appContext.filesDir.canonicalFile }.getOrNull(),
      runCatching { appContext.cacheDir.canonicalFile }.getOrNull(),
      runCatching { appContext.codeCacheDir.canonicalFile }.getOrNull(),
      runCatching { appContext.dataDir.canonicalFile }.getOrNull(),
    )
    return allowedRoots.any { root ->
      canonical.path == root.path || canonical.path.startsWith(root.path + File.separator)
    }
  }

  private fun isInsideDexCacheRoot(target: File): Boolean {
    val rootCanon = runCatching { dexCacheRoot().canonicalFile }.getOrNull() ?: return false
    val targetCanon = runCatching { target.canonicalFile }.getOrNull() ?: return false
    return targetCanon.path == rootCanon.path ||
      targetCanon.path.startsWith(rootCanon.path + File.separator)
  }

  private fun isSymbolicLink(file: File): Boolean {
    val parent = file.parentFile ?: return false
    val resolved = runCatching { File(parent.canonicalFile, file.name) }.getOrNull() ?: return false
    val canonical = runCatching { resolved.canonicalFile }.getOrNull() ?: return false
    return canonical.path != resolved.absolutePath
  }

  private fun verifyPackageMagic(file: File): String {
    if (!file.isFile || file.length() <= 8L || file.length() > MAX_PACKAGE_BYTES) {
      throw IllegalArgumentException("Extension package is missing, empty, or exceeds size limit")
    }
    val header = ByteArray(8)
    val read = FileInputStream(file).use { it.read(header) }
    if (read < 8) {
      throw IllegalArgumentException("Extension package header is truncated")
    }
    val isZip = (0 until 4).all { header[it] == ZIP_MAGIC[it] }
    if (isZip) {
      return "apk"
    }
    val isDex = (0 until 4).all { header[it] == DEX_PREFIX[it] } && header[7] == 0.toByte()
    if (isDex) {
      return "dex"
    }
    throw IllegalArgumentException("Package signature is not a supported mobile bytecode format")
  }

  private fun inspectEntryClass(stagedFile: File, format: String): String? {
    if (format != "apk") {
      return null
    }
    // 1. Inspect archive manifest.json (e.g. pluginClassName / entryClass).
    runCatching {
      ZipFile(stagedFile).use { zip ->
        val manifestEntry = zip.getEntry("manifest.json") ?: zip.getEntry("extension.json")
        if (manifestEntry != null && manifestEntry.size in 2L..524_288L) {
          val text = zip.getInputStream(manifestEntry).bufferedReader(Charsets.UTF_8).use {
            it.readText()
          }
          val obj = JSONObject(text)
          val candidate = obj.optString("pluginClassName").ifBlank {
            obj.optString("entryClass").ifBlank { obj.optString("className") }
          }
          if (candidate.isNotBlank()) {
            return candidate
          }
        }
      }
    }

    // 2. Inspect APK PackageInfo meta-data when available.
    return runCatching {
      val pm = appContext.packageManager
      val pkgInfo = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        pm.getPackageArchiveInfo(
          stagedFile.absolutePath,
          PackageManager.PackageInfoFlags.of(PackageManager.GET_META_DATA.toLong()),
        )
      } else {
        @Suppress("DEPRECATION")
        pm.getPackageArchiveInfo(stagedFile.absolutePath, PackageManager.GET_META_DATA)
      }
      val appMeta = pkgInfo?.applicationInfo?.metaData
      val pkgName = pkgInfo?.packageName.orEmpty()
      val rawClass = appMeta?.keySet()
        ?.firstOrNull { key -> key.endsWith(".class") || key.endsWith(".entry") }
        ?.let { key -> appMeta.getString(key) }
        ?.trim()
        .orEmpty()
      when {
        rawClass.startsWith(".") && pkgName.isNotEmpty() -> "$pkgName$rawClass"
        rawClass.isNotEmpty() -> rawClass
        else -> null
      }
    }.getOrNull()
  }

  private fun instantiateEntryClass(loader: DexClassLoader, className: String?): Any? {
    if (className.isNullOrBlank()) {
      return null
    }
    return runCatching {
      val clazz = loader.loadClass(className)
      val ctor = clazz.getDeclaredConstructor()
      ctor.isAccessible = true
      ctor.newInstance()
    }.getOrNull()
  }

  private fun deleteTreeNoSymlinkFollow(entry: File) {
    if (!entry.exists() && !isSymbolicLink(entry)) return
    if (entry.isDirectory && !isSymbolicLink(entry)) {
      if (!entry.canWrite()) {
        runCatching { entry.setWritable(true) }
      }
      entry.listFiles()?.forEach { child ->
        deleteTreeNoSymlinkFollow(child)
      }
    }
    if (!entry.canWrite()) {
      runCatching { entry.setWritable(true) }
    }
    runCatching { entry.delete() }
  }

  private fun deleteRecursivelySafe(target: File) {
    if (!target.exists() && !isSymbolicLink(target)) return
    if (!isInsideDexCacheRoot(target)) return
    runCatching { deleteTreeNoSymlinkFollow(target) }
  }

  private fun pruneEmptyDexCacheRoot() {
    val root = dexCacheRoot()
    if (root.isDirectory && root.list()?.isEmpty() == true) {
      runCatching { root.delete() }
    }
  }

  @Command
  fun loadExtension(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(LoadExtensionArgs::class.java)
      val extId = sanitizeExtensionId(args.extensionId)
      val srcFile = File(args.packagePath)
      if (!srcFile.isFile || !isInsideAppPrivateStorage(srcFile)) {
        invoke.reject("Extension package file is missing or outside app storage")
        return
      }

      ioExecutor.execute {
        val dexRoot = dexCacheRoot()
        val extWorkDir = File(dexRoot, extId)
        try {
          val format = verifyPackageMagic(srcFile)
          val optDir = File(extWorkDir, "oat")

          // Evict any prior loaded instance & stale cache for this extension ID first.
          loadedExtensions.remove(extId)?.release()
          deleteRecursivelySafe(extWorkDir)
          optDir.mkdirs()

          val stagedFile = File(extWorkDir, "module.$format")
          FileInputStream(srcFile).use { input ->
            FileOutputStream(stagedFile).use { output ->
              input.copyTo(output, 64 * 1024)
              output.flush()
            }
          }
          // Android 14+ (API 34+) enforces read-only permissions on dynamically loaded DEX/APK files.
          stagedFile.setWritable(false, false)
          stagedFile.setReadable(true, true)

          val loader = DexClassLoader(
            stagedFile.absolutePath,
            optDir.absolutePath,
            null,
            appContext.classLoader,
          )
          val entryClassName = inspectEntryClass(stagedFile, format)
          val instance = instantiateEntryClass(loader, entryClassName)

          loadedExtensions[extId] = LoadedDexExtension(
            extensionId = extId,
            workDir = extWorkDir,
            classLoader = loader,
            entryClassName = entryClassName,
            instance = instance,
          )

          val res = JSObject()
          res.put("loaded", true)
          if (entryClassName != null) {
            res.put("entryClass", entryClassName)
          }
          invoke.resolve(res)
        } catch (ex: Exception) {
          loadedExtensions.remove(extId)?.release()
          deleteRecursivelySafe(extWorkDir)
          pruneEmptyDexCacheRoot()
          val errRes = JSObject()
          errRes.put("loaded", false)
          errRes.put("error", ex.message ?: "Failed to load extension bytecode package")
          invoke.resolve(errRes)
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun invokeMethod(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(InvokeExtensionArgs::class.java)
      val extId = sanitizeExtensionId(args.extensionId)
      if (!loadedExtensions.containsKey(extId)) {
        val err = JSObject()
        err.put("ok", false)
        err.put("error", "Extension runtime is not loaded")
        invoke.resolve(err)
        return
      }

      ioExecutor.execute {
        try {
          val loaded = loadedExtensions[extId]
          if (loaded == null) {
            val err = JSObject()
            err.put("ok", false)
            err.put("error", "Extension runtime is not loaded")
            invoke.resolve(err)
            return@execute
          }

          val target = loaded.instance
          if (target == null) {
            val err = JSObject()
            err.put("ok", false)
            err.put("error", "Extension package does not expose an invocable entry class")
            invoke.resolve(err)
            return@execute
          }

          val clazz = target.javaClass
          val methodNames = when (args.action) {
            "catalog" -> listOf("catalogJson", "catalog", "getCatalog")
            "search" -> listOf("searchJson", "search", "searchManga")
            "manga_details" -> listOf("mangaDetailsJson", "mangaDetails", "getMangaDetails")
            "chapters" -> listOf("chaptersJson", "chapters", "getChapters")
            "pages" -> listOf("pagesJson", "pages", "getPages")
            else -> emptyList()
          }

          var invokedResult: Any? = null
          var foundMethod = false

          // Prefer unified invoke(action, payloadJson) bridge method when available.
          val unified = runCatching {
            clazz.getMethod("invoke", String::class.java, String::class.java)
          }.getOrNull()
          if (unified != null) {
            invokedResult = unified.invoke(target, args.action, args.payloadJson)
            foundMethod = true
          } else {
            for (name in methodNames) {
              val singleArg = runCatching {
                clazz.getMethod(name, String::class.java)
              }.getOrNull()
              if (singleArg != null) {
                invokedResult = singleArg.invoke(target, args.payloadJson)
                foundMethod = true
                break
              }
              val noArg = runCatching { clazz.getMethod(name) }.getOrNull()
              if (noArg != null) {
                invokedResult = noArg.invoke(target)
                foundMethod = true
                break
              }
            }
          }

          if (!foundMethod) {
            val err = JSObject()
            err.put("ok", false)
            err.put("error", "Extension does not expose a compatible handler for '${args.action}'")
            invoke.resolve(err)
            return@execute
          }

          val res = JSObject()
          res.put("ok", true)
          res.put("resultJson", invokedResult?.toString() ?: "{}")
          invoke.resolve(res)
        } catch (ex: Exception) {
          val err = JSObject()
          err.put("ok", false)
          err.put("error", ex.cause?.message ?: ex.message ?: "Extension invocation failed")
          invoke.resolve(err)
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun unloadExtension(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(UnloadExtensionArgs::class.java)
      val extId = sanitizeExtensionId(args.extensionId)
      val defaultWorkDir = File(dexCacheRoot(), extId)
      if (!executorStarted.get() && loadedExtensions.isEmpty() && !defaultWorkDir.exists()) {
        val res = JSObject()
        res.put("unloaded", true)
        invoke.resolve(res)
        return
      }

      ioExecutor.execute {
        val removed = loadedExtensions.remove(extId)
        val extWorkDir = removed?.workDir ?: defaultWorkDir
        removed?.release()
        deleteRecursivelySafe(extWorkDir)
        pruneEmptyDexCacheRoot()

        val res = JSObject()
        res.put("unloaded", true)
        invoke.resolve(res)
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun unloadAll(invoke: Invoke) {
    val dexRoot = dexCacheRoot()
    if (!executorStarted.get() && loadedExtensions.isEmpty() && !dexRoot.exists()) {
      val res = JSObject()
      res.put("unloaded", true)
      invoke.resolve(res)
      return
    }

    ioExecutor.execute {
      val snapshot = loadedExtensions.keys.toList()
      for (extId in snapshot) {
        loadedExtensions.remove(extId)?.release()
      }
      loadedExtensions.clear()
      deleteRecursivelySafe(dexRoot)

      val res = JSObject()
      res.put("unloaded", true)
      invoke.resolve(res)
    }
  }
}
