package com.rtmaga.reader

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.concurrent.Executors

@InvokeArg
class SaveFlexMediaArgs {
  var tempPath: String = ""
  var fileName: String = "rtmaga_flex_card.png"
  var mimeType: String = "image/png"
}

@InvokeArg
class CopyFlexMediaArgs {
  var tempPath: String = ""
  var fileName: String = "rtmaga_flex_card.png"
  var mimeType: String = "image/png"
}

@InvokeArg
class ShareFlexMediaArgs {
  var tempPath: String = ""
  var fileName: String = "rtmaga_flex_card.png"
  var mimeType: String = "image/png"
  var title: String = ""
}

@TauriPlugin
class FlexSharePlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    private const val FLEX_SHARE_CACHE_SUBDIR = "flex_share"
    private const val MAX_CLIPBOARD_CACHE_AGE_MS = 10L * 60L * 1000L
    private val PNG_MAGIC = byteArrayOf(
      0x89.toByte(),
      0x50,
      0x4E,
      0x47,
      0x0D,
      0x0A,
      0x1A,
      0x0A,
    )
    private val GIF89_MAGIC = byteArrayOf(0x47, 0x49, 0x46, 0x38, 0x39, 0x61)
    private val GIF87_MAGIC = byteArrayOf(0x47, 0x49, 0x46, 0x38, 0x37, 0x61)
    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-flex-share-io").apply { isDaemon = true }
    }
  }

  private fun isInsideCacheDir(file: File): Boolean {
    val cacheRoot = activity.cacheDir.canonicalFile
    val canonical = file.canonicalFile
    return canonical.path.startsWith(cacheRoot.path + File.separator)
  }

  private fun detectVerifiedMime(file: File, declaredMime: String): String {
    val header = ByteArray(8)
    val read = FileInputStream(file).use { input -> input.read(header) }
    val isPng = read >= 8 && header.indices.all { header[it] == PNG_MAGIC[it] }
    val isGif = read >= 6 && (
      (0 until 6).all { header[it] == GIF89_MAGIC[it] } ||
        (0 until 6).all { header[it] == GIF87_MAGIC[it] }
      )
    val detected = when {
      isPng -> "image/png"
      isGif -> "image/gif"
      else -> throw IllegalArgumentException("Flex Card media must be a valid PNG or GIF image")
    }
    val normDeclared = declaredMime.trim().lowercase()
    if (normDeclared.isNotEmpty() && normDeclared != detected) {
      throw IllegalArgumentException(
        "Declared MIME ($normDeclared) does not match verified image format ($detected)"
      )
    }
    return detected
  }

  private fun sanitizeFileName(raw: String, mime: String): String {
    val ext = if (mime == "image/gif") "gif" else "png"
    val base = File(raw).name
      .removeSuffix(".png")
      .removeSuffix(".PNG")
      .removeSuffix(".gif")
      .removeSuffix(".GIF")
      .replace(Regex("[^A-Za-z0-9._-]"), "_")
      .trim('_', '-', '.')
      .take(64)
      .ifBlank { "rtmaga_flex_card" }
    return "$base.$ext"
  }

  private fun sweepOldShareCacheFiles(shareDir: File, keepFile: File?) {
    val cutoff = System.currentTimeMillis() - MAX_CLIPBOARD_CACHE_AGE_MS
    val keepPath = keepFile?.canonicalPath
    shareDir.listFiles()?.forEach { child ->
      if (child.isFile && child.canonicalPath != keepPath && child.lastModified() < cutoff) {
        runCatching { child.delete() }
      }
    }
  }

  @Command
  fun saveMedia(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(SaveFlexMediaArgs::class.java)
      val srcFile = File(args.tempPath)
      if (!srcFile.isFile || !isInsideCacheDir(srcFile)) {
        invoke.reject("Flex Card source file is missing or outside app cache directory")
        return
      }

      ioExecutor.execute {
        try {
          val mime = detectVerifiedMime(srcFile, args.mimeType)
          val safeName = sanitizeFileName(args.fileName, mime)

          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
              put(MediaStore.Images.Media.DISPLAY_NAME, safeName)
              put(MediaStore.Images.Media.MIME_TYPE, mime)
              put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/RtMaga")
              put(MediaStore.Images.Media.IS_PENDING, 1)
            }
            val resolver = activity.contentResolver
            val itemUri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
              ?: throw IllegalStateException("Failed to create MediaStore entry for Flex Card")
            try {
              resolver.openOutputStream(itemUri)?.use { out ->
                FileInputStream(srcFile).use { input ->
                  input.copyTo(out, 64 * 1024)
                  out.flush()
                }
              } ?: throw IllegalStateException("Failed to open MediaStore output stream")

              val finishValues = ContentValues().apply {
                put(MediaStore.Images.Media.IS_PENDING, 0)
              }
              resolver.update(itemUri, finishValues, null, null)
            } catch (writeEx: Exception) {
              runCatching { resolver.delete(itemUri, null, null) }
              throw writeEx
            }

            val res = JSObject()
            res.put("savedPath", "Pictures/RtMaga/$safeName")
            res.put("uri", itemUri.toString())
            invoke.resolve(res)
          } else {
            val hasWritePerm = ContextCompat.checkSelfPermission(
              activity,
              Manifest.permission.WRITE_EXTERNAL_STORAGE
            ) == PackageManager.PERMISSION_GRANTED
            @Suppress("DEPRECATION")
            val picsDir = if (hasWritePerm) {
              File(
                Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_PICTURES),
                "RtMaga"
              )
            } else {
              val appExternal = activity.getExternalFilesDir(Environment.DIRECTORY_PICTURES)
                ?: File(activity.filesDir, "Pictures")
              File(appExternal, "RtMaga")
            }
            if (!picsDir.exists()) {
              picsDir.mkdirs()
            }
            val dest = File(picsDir, safeName)
            FileInputStream(srcFile).use { input ->
              FileOutputStream(dest).use { out ->
                input.copyTo(out, 64 * 1024)
                out.flush()
              }
            }
            if (hasWritePerm) {
              MediaScannerConnection.scanFile(
                activity,
                arrayOf(dest.absolutePath),
                arrayOf(mime),
                null
              )
            }
            val res = JSObject()
            res.put("savedPath", dest.absolutePath)
            res.put("uri", Uri.fromFile(dest).toString())
            invoke.resolve(res)
          }
        } catch (ex: Exception) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun copyImageToClipboard(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(CopyFlexMediaArgs::class.java)
      val srcFile = File(args.tempPath)
      if (!srcFile.isFile || !isInsideCacheDir(srcFile)) {
        invoke.reject("Flex Card clipboard source file is missing or outside app cache directory")
        return
      }

      ioExecutor.execute {
        try {
          val mime = detectVerifiedMime(srcFile, args.mimeType)
          val safeName = sanitizeFileName(args.fileName, mime)
          val shareDir = File(activity.cacheDir, FLEX_SHARE_CACHE_SUBDIR)
          if (!shareDir.exists()) {
            shareDir.mkdirs()
          }

          val clipFile = if (srcFile.parentFile?.canonicalFile == shareDir.canonicalFile) {
            srcFile
          } else {
            val dest = File(shareDir, safeName)
            FileInputStream(srcFile).use { input ->
              FileOutputStream(dest).use { out ->
                input.copyTo(out, 64 * 1024)
                out.flush()
              }
            }
            dest
          }
          sweepOldShareCacheFiles(shareDir, clipFile)

          val contentUri = FileProvider.getUriForFile(
            activity,
            "${activity.packageName}.fileprovider",
            clipFile
          )

          activity.runOnUiThread {
            try {
              val clipboard =
                activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                  ?: throw IllegalStateException("Android ClipboardManager is unavailable")
              val clip = ClipData.newUri(activity.contentResolver, safeName, contentUri)
              clipboard.setPrimaryClip(clip)

              val res = JSObject()
              res.put("copied", true)
              res.put("uri", contentUri.toString())
              res.put("mimeType", mime)
              invoke.resolve(res)
            } catch (uiEx: Exception) {
              invoke.reject(uiEx.message ?: uiEx.toString())
            }
          }
        } catch (ex: Exception) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun shareMedia(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(ShareFlexMediaArgs::class.java)
      val srcFile = File(args.tempPath)
      if (!srcFile.isFile || !isInsideCacheDir(srcFile)) {
        invoke.reject("Flex Card share source file is missing or outside app cache directory")
        return
      }

      ioExecutor.execute {
        try {
          val mime = detectVerifiedMime(srcFile, args.mimeType)
          val safeName = sanitizeFileName(args.fileName, mime)
          val shareDir = File(activity.cacheDir, FLEX_SHARE_CACHE_SUBDIR)
          if (!shareDir.exists()) {
            shareDir.mkdirs()
          }

          val shareFile = if (srcFile.parentFile?.canonicalFile == shareDir.canonicalFile) {
            srcFile
          } else {
            val dest = File(shareDir, safeName)
            FileInputStream(srcFile).use { input ->
              FileOutputStream(dest).use { out ->
                input.copyTo(out, 64 * 1024)
                out.flush()
              }
            }
            dest
          }
          sweepOldShareCacheFiles(shareDir, shareFile)

          val contentUri = FileProvider.getUriForFile(
            activity,
            "${activity.packageName}.fileprovider",
            shareFile
          )

          activity.runOnUiThread {
            try {
              val shareIntent = Intent(Intent.ACTION_SEND).apply {
                type = mime
                putExtra(Intent.EXTRA_STREAM, contentUri)
                if (args.title.isNotBlank()) {
                  putExtra(Intent.EXTRA_SUBJECT, args.title)
                }
                clipData = ClipData.newUri(activity.contentResolver, safeName, contentUri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
              }
              val chooser = Intent.createChooser(shareIntent, args.title.ifBlank { safeName }).apply {
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
              }
              activity.startActivity(chooser)

              val res = JSObject()
              res.put("shared", true)
              res.put("uri", contentUri.toString())
              res.put("mimeType", mime)
              invoke.resolve(res)
            } catch (uiEx: Exception) {
              invoke.reject(uiEx.message ?: uiEx.toString())
            }
          }
        } catch (ex: Exception) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }
}
