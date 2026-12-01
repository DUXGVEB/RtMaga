package com.rtmaga.reader

import android.app.Activity
import android.content.pm.PackageManager
import android.os.Build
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
import java.util.concurrent.Executors
import java.util.zip.ZipFile

@InvokeArg
class LoadExtensionArgs {
  var extensionId: String = ""
  var packagePath: String = ""
}

@InvokeArg
class InvokeExtensionArgs {
  var extensionId: String = ""
  var action: String = ""
  var payloadJson: String = "{}"
}

@InvokeArg
class UnloadExtensionArgs {
  var extensionId: String = ""
}

private data class LoadedDexExtension(
  val extensionId: String,
  val workDir: File,
  val classLoader: DexClassLoader,
  val entryClassName: String?,
  val instance: Any?,
)

@TauriPlugin
class ExtensionRuntimePlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    private const val DEX_CACHE_SUBDIR = "ext-dex"
    private const val MAX_PACKAGE_BYTES = 32L * 1024L * 1024L
    private val ZIP_MAGIC = byteArrayOf(0x50, 0x4B, 0x03, 0x04)
    private val DEX_PREFIX = byteArrayOf(0x64, 0x65, 0x78, 0x0A)
  }

  private val ioExecutor = Executors.newSingleThreadExecutor()
  private val loadedExtensions = ConcurrentHashMap<String, LoadedDexExtension>()

  private fun sanitizeExtensionId(raw: String): String {
    val clean = raw.replace(Regex("[^A-Za-z0-9_-]"), "").take(48)
    require(clean.isNotEmpty()) { "Invalid extension identifier" }
    return clean
  }

  private fun isInsideAppPrivateStorage(file: File): Boolean {
    val canonical = file.canonicalFile
    val allowedRoots = listOfNotNull(
      runCatching { activity.filesDir.canonicalFile }.getOrNull(),
      runCatching { activity.cacheDir.canonicalFile }.getOrNull(),
      runCatching { activity.codeCacheDir.canonicalFile }.getOrNull(),
      runCatching { activity.dataDir.canonicalFile }.getOrNull(),
    )
    return allowedRoots.any { root ->
      canonical.path == root.path || canonical.path.startsWith(root.path + File.separator)
    }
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
      val pm = activity.packageManager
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

  private fun deleteRecursivelySafe(target: File) {
    if (!target.exists()) return
    runCatching {
      target.walkBottomUp().forEach { entry ->
        if (!entry.canWrite()) {
          runCatching { entry.setWritable(true) }
        }
        runCatching { entry.delete() }
      }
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
        try {
          val format = verifyPackageMagic(srcFile)
          val dexRoot = File(activity.codeCacheDir, DEX_CACHE_SUBDIR)
          val extWorkDir = File(dexRoot, extId)
          val optDir = File(extWorkDir, "oat")

          // Evict any prior loaded instance & stale cache for this extension ID first.
          loadedExtensions.remove(extId)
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
            activity.classLoader,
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
      val loaded = loadedExtensions[extId]
      if (loaded == null) {
        val err = JSObject()
        err.put("ok", false)
        err.put("error", "Extension runtime is not loaded")
        invoke.resolve(err)
        return
      }

      ioExecutor.execute {
        try {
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
      ioExecutor.execute {
        val removed = loadedExtensions.remove(extId)
        val extWorkDir = removed?.workDir
          ?: File(File(activity.codeCacheDir, DEX_CACHE_SUBDIR), extId)
        deleteRecursivelySafe(extWorkDir)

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
    ioExecutor.execute {
      loadedExtensions.clear()
      val dexRoot = File(activity.codeCacheDir, DEX_CACHE_SUBDIR)
      deleteRecursivelySafe(dexRoot)

      val res = JSObject()
      res.put("unloaded", true)
      invoke.resolve(res)
    }
  }
}
