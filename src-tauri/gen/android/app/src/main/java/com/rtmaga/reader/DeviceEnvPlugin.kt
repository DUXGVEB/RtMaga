package com.rtmaga.reader

import android.Manifest
import android.app.Activity
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.ExifInterface
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.media.MediaScannerConnection
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.PowerManager
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import androidx.activity.result.ActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.core.app.ActivityCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.UUID
import java.util.concurrent.Executors

@InvokeArg
class OrientationLockArgs {
  var mode: String = "auto"
}

@InvokeArg
class ImmersiveArgs {
  var enabled: Boolean = true
}

@InvokeArg
class KeepScreenOnArgs {
  var enabled: Boolean = false
}

@InvokeArg
class LocalNotificationArgs {
  var title: String = "RtMaga"
  var body: String = ""
  var notificationId: Int = 1001
}

@InvokeArg
class UpdateScheduleArgs {
  var enabled: Boolean = true
  var intervalHours: Int = 6
  var wifiOnly: Boolean = false
  var batterySaver: Boolean = false
  var dataDir: String = ""
}

@InvokeArg
class FrameRateCapArgs {
  var targetFps: Int = 0
}

@InvokeArg
class ExportBackupSafArgs {
  var tempPath: String = ""
  var fileName: String = "rtmaga_backup.rtmaga"
  var mimeType: String = "application/vnd.rtmaga.backup"
}

@InvokeArg
class SaveImageToGalleryArgs {
  var tempPath: String = ""
  var fileName: String = "rtmaga_page.jpg"
  var mimeType: String = "image/jpeg"
}

@InvokeArg
class OpenExternalUrlArgs {
  var url: String = ""
}

@InvokeArg
class ShareTextArgs {
  var title: String = ""
  var text: String = ""
}

@TauriPlugin
class DeviceEnvPlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    const val CHANNEL_ID = "rtmaga_new_chapters"
    const val REQ_POST_NOTIFICATIONS = 4201
    private const val PERM_PREFS_NAME = "rtmaga_perm_prefs"
    private const val KEY_POST_NOTIF_REQUESTED = "post_notif_requested_once"
    const val MIN_BACKUP_HEADER_BYTES = 24
    const val MAX_BACKUP_BYTES = 32L * 1024L * 1024L + MIN_BACKUP_HEADER_BYTES.toLong()
    const val MAX_BACKGROUND_BYTES = 200L * 1024L * 1024L
    val RTMAGA_MAGIC = byteArrayOf(0x52, 0x54, 0x4D, 0x47)
    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-device-env-io").apply { isDaemon = true }
    }
  }

  @Volatile
  private var pendingExportTempPath: String? = null
  @Volatile
  private var channelInitialized: Boolean = false

  private fun mainActivity(): MainActivity? = activity as? MainActivity

  private fun ensureChannelInternal() {
    if (channelInitialized) return
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      val mgr = activity.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        ?: return
      val existing = mgr.getNotificationChannel(CHANNEL_ID)
      if (existing == null) {
        val channel = NotificationChannel(
          CHANNEL_ID,
          "New Chapters",
          NotificationManager.IMPORTANCE_DEFAULT
        ).apply {
          description = "Notifications when tracked manga release new chapters"
        }
        mgr.createNotificationChannel(channel)
      }
    }
    channelInitialized = true
  }

  @Command
  fun getDeviceEnv(invoke: Invoke) {
    try {
      if (!channelInitialized) {
        ioExecutor.execute { runCatching { ensureChannelInternal() } }
      }
      val json = mainActivity()?.buildDeviceEnvJson()
      if (json != null) {
        invoke.resolve(JSObject(json.toString()))
      } else {
        val fallback = JSObject()
        fallback.put("platform", "android")
        fallback.put("sdkInt", Build.VERSION.SDK_INT)
        fallback.put("realDeviceName", Build.MODEL ?: "Android Device")
        invoke.resolve(fallback)
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun setOrientationLock(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(OrientationLockArgs::class.java)
      val ok = mainActivity()?.setOrientationLockMode(args.mode) ?: false
      val res = JSObject()
      res.put("ok", ok)
      res.put("mode", mainActivity()?.getOrientationLockMode() ?: "auto")
      invoke.resolve(res)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun setImmersive(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(ImmersiveArgs::class.java)
      mainActivity()?.setImmersiveEnabled(args.enabled)
      val res = JSObject()
      res.put("enabled", args.enabled)
      invoke.resolve(res)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun setKeepScreenOn(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(KeepScreenOnArgs::class.java)
      mainActivity()?.setKeepScreenOnEnabled(args.enabled)
      val res = JSObject()
      res.put("enabled", args.enabled)
      invoke.resolve(res)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  private fun areAppNotificationsEnabled(): Boolean {
    val runtimeGranted = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      ContextCompat.checkSelfPermission(
        activity,
        Manifest.permission.POST_NOTIFICATIONS,
      ) == PackageManager.PERMISSION_GRANTED
    } else {
      true
    }
    val channelEnabled = runCatching {
      NotificationManagerCompat.from(activity).areNotificationsEnabled()
    }.getOrDefault(runtimeGranted)
    return runtimeGranted && channelEnabled
  }

  private fun openAppNotificationSettings(): Boolean {
    val notifIntent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
        putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
      }
    } else {
      Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
        data = Uri.parse("package:${activity.packageName}")
      }
    }
    val openedDirect = runCatching {
      activity.startActivity(notifIntent)
      true
    }.getOrDefault(false)
    if (openedDirect) return true
    return runCatching {
      activity.startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
          data = Uri.parse("package:${activity.packageName}")
        }
      )
      true
    }.getOrDefault(false)
  }

  @Command
  fun checkNotificationPermission(invoke: Invoke) {
    ioExecutor.execute {
      try {
        ensureChannelInternal()
        val granted = areAppNotificationsEnabled()
        val res = JSObject()
        res.put("granted", granted)
        res.put("canRequest", Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU)
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun checkBackgroundPermissions(invoke: Invoke) {
    ioExecutor.execute {
      try {
        ensureChannelInternal()
        val notifGranted = areAppNotificationsEnabled()
        val pm = activity.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val ignoringBattery = if (pm != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
          runCatching { pm.isIgnoringBatteryOptimizations(activity.packageName) }.getOrDefault(false)
        } else {
          true
        }
        val powerSave = runCatching { pm?.isPowerSaveMode == true }.getOrDefault(false)
        val res = JSObject()
        res.put("notificationsGranted", notifGranted)
        res.put("notificationsCanRequest", Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU)
        res.put("ignoringBatteryOptimizations", ignoringBattery)
        res.put("powerSaveMode", powerSave)
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun requestIgnoreBatteryOptimizations(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        val opened = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
          val directIntent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
            data = Uri.parse("package:${activity.packageName}")
          }
          val startedDirect = runCatching {
            activity.startActivity(directIntent)
            true
          }.getOrDefault(false)
          if (startedDirect) {
            true
          } else {
            runCatching {
              activity.startActivity(Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
              true
            }.getOrDefault(false)
          }
        } else {
          false
        }
        val res = JSObject()
        res.put("opened", opened)
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun syncBackgroundUpdateSchedule(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(UpdateScheduleArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: "Invalid syncBackgroundUpdateSchedule arguments")
      return
    }
    ioExecutor.execute {
      try {
        ChapterUpdateWorker.syncSchedule(
          context = activity.applicationContext,
          enabled = args.enabled,
          intervalHours = args.intervalHours,
          wifiOnly = args.wifiOnly,
          batterySaver = args.batterySaver,
          dataDir = args.dataDir,
        )
        val res = JSObject()
        res.put("ok", true)
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun setAppFrameRateCap(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(FrameRateCapArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: "Invalid setAppFrameRateCap arguments")
      return
    }
    try {
      (activity as? MainActivity)?.applyFrameRateCap(args.targetFps)
      val res = JSObject()
      res.put("ok", true)
      invoke.resolve(res)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun getAndroidPowerSaveMode(invoke: Invoke) {
    ioExecutor.execute {
      try {
        val pm = activity.getSystemService(Context.POWER_SERVICE) as? PowerManager
        val active = runCatching { pm?.isPowerSaveMode == true }.getOrDefault(false)
        val res = JSObject()
        res.put("powerSaveMode", active)
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun requestNotificationPermission(invoke: Invoke) {
    ioExecutor.execute {
      try {
        ensureChannelInternal()
        val granted = areAppNotificationsEnabled()
        if (granted) {
          val res = JSObject()
          res.put("granted", true)
          res.put("requested", false)
          invoke.resolve(res)
          return@execute
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
          val hasRuntime = ContextCompat.checkSelfPermission(
            activity,
            Manifest.permission.POST_NOTIFICATIONS,
          ) == PackageManager.PERMISSION_GRANTED
          val prefs = activity.getSharedPreferences(PERM_PREFS_NAME, Context.MODE_PRIVATE)
          val requestedOnce = prefs.getBoolean(KEY_POST_NOTIF_REQUESTED, false)
          activity.runOnUiThread {
            val shouldPromptRuntime = !hasRuntime && (
              !requestedOnce ||
                ActivityCompat.shouldShowRequestPermissionRationale(
                  activity,
                  Manifest.permission.POST_NOTIFICATIONS,
                )
              )
            if (shouldPromptRuntime) {
              prefs.edit().putBoolean(KEY_POST_NOTIF_REQUESTED, true).apply()
              mainActivity()?.markNotificationPermissionRequested()
              ActivityCompat.requestPermissions(
                activity,
                arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                REQ_POST_NOTIFICATIONS,
              )
            } else {
              openAppNotificationSettings()
            }
          }
          val res = JSObject()
          res.put("granted", false)
          res.put("requested", true)
          invoke.resolve(res)
        } else {
          activity.runOnUiThread {
            openAppNotificationSettings()
          }
          val res = JSObject()
          res.put("granted", false)
          res.put("requested", true)
          invoke.resolve(res)
        }
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun sendLocalNotification(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(LocalNotificationArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: "Invalid sendLocalNotification arguments")
      return
    }
    ioExecutor.execute {
      try {
        ensureChannelInternal()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(
              activity,
              Manifest.permission.POST_NOTIFICATIONS
            ) != PackageManager.PERMISSION_GRANTED
        ) {
          val res = JSObject()
          res.put("sent", false)
          invoke.resolve(res)
          return@execute
        }

        val launchIntent = Intent(activity, MainActivity::class.java).apply {
          flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val pendingFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
          PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        } else {
          PendingIntent.FLAG_UPDATE_CURRENT
        }
        val pending = PendingIntent.getActivity(activity, 0, launchIntent, pendingFlags)

        val builder = NotificationCompat.Builder(activity, CHANNEL_ID)
          .setSmallIcon(R.mipmap.ic_launcher)
          .setContentTitle(args.title)
          .setContentText(args.body)
          .setStyle(NotificationCompat.BigTextStyle().bigText(args.body))
          .setPriority(NotificationCompat.PRIORITY_DEFAULT)
          .setAutoCancel(true)
          .setContentIntent(pending)

        NotificationManagerCompat.from(activity).notify(args.notificationId, builder.build())
        val res = JSObject()
        res.put("sent", true)
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun readClipboardText(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        val clipboard = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val clip = clipboard?.primaryClip
        val raw = if (clip != null && clip.itemCount > 0) {
          clip.getItemAt(0)?.coerceToText(activity)?.toString()?.trim()
        } else {
          null
        }
        val res = JSObject()
        res.put("text", raw ?: "")
        invoke.resolve(res)
      } catch (ex: Exception) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @Command
  fun shareText(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(ShareTextArgs::class.java)
      val text = args.text.trim()
      if (text.isEmpty()) {
        invoke.reject("share text is empty")
        return
      }
      val title = args.title.trim()
      activity.runOnUiThread {
        try {
          val sendIntent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, text)
            if (title.isNotEmpty()) {
              putExtra(Intent.EXTRA_SUBJECT, title)
            }
          }
          val chooser = Intent.createChooser(sendIntent, title.ifEmpty { null })
          chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
          activity.startActivity(chooser)
          val res = JSObject()
          res.put("shared", true)
          invoke.resolve(res)
        } catch (ex: Exception) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  private fun isInsideCacheDir(file: File): Boolean {
    val cacheRoot = activity.cacheDir.canonicalFile
    val canonical = file.canonicalFile
    return canonical.path.startsWith(cacheRoot.path + File.separator)
  }

  private fun queryDisplayName(uri: Uri): String? {
    return try {
      activity.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
        ?.use { cursor ->
          if (cursor.moveToFirst()) {
            val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (idx >= 0 && !cursor.isNull(idx)) cursor.getString(idx) else null
          } else {
            null
          }
        }
    } catch (_: Exception) {
      null
    }
  }

  private fun queryFileSize(uri: Uri): Long? {
    return try {
      activity.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)
        ?.use { cursor ->
          if (cursor.moveToFirst()) {
            val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
            if (idx >= 0 && !cursor.isNull(idx)) cursor.getLong(idx).takeIf { it >= 0L } else null
          } else {
            null
          }
        }
    } catch (_: Exception) {
      null
    }
  }

  private fun hasRtmagaMagic(bytes: ByteArray): Boolean =
    bytes.size >= 4 &&
      bytes[0] == RTMAGA_MAGIC[0] &&
      bytes[1] == RTMAGA_MAGIC[1] &&
      bytes[2] == RTMAGA_MAGIC[2] &&
      bytes[3] == RTMAGA_MAGIC[3]

  @Command
  fun exportBackupSaf(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(ExportBackupSafArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: "Invalid exportBackupSaf arguments")
      return
    }
    ioExecutor.execute {
      try {
        val srcFile = File(args.tempPath)
        if (!srcFile.exists() || !isInsideCacheDir(srcFile)) {
          invoke.reject("Backup temp file is missing or outside app cache directory")
          return@execute
        }
        pendingExportTempPath = srcFile.canonicalPath
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
          addCategory(Intent.CATEGORY_OPENABLE)
          type = "application/octet-stream"
          putExtra(Intent.EXTRA_TITLE, args.fileName.ifBlank { "rtmaga_backup.rtmaga" })
          putExtra(Intent.EXTRA_LOCAL_ONLY, true)
        }
        activity.runOnUiThread {
          try {
            if (activity.isFinishing || activity.isDestroyed) {
              pendingExportTempPath = null
              invoke.reject("Activity unavailable")
              return@runOnUiThread
            }
            val main = mainActivity()
            if (main != null) {
              main.launchSafCreateDocument(intent) { result ->
                onExportBackupResult(invoke, result)
              }
            } else {
              startActivityForResult(invoke, intent, "onExportBackupResult")
            }
          } catch (uiEx: Exception) {
            pendingExportTempPath = null
            invoke.reject(uiEx.message ?: uiEx.toString())
          }
        }
      } catch (ex: Exception) {
        pendingExportTempPath = null
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }

  @ActivityCallback
  fun onExportBackupResult(invoke: Invoke, result: ActivityResult) {
    try {
      val srcPath = pendingExportTempPath
      pendingExportTempPath = null
      val dataIntent = result.data
      val uri = dataIntent?.data
        ?: dataIntent?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
    if (result.resultCode != Activity.RESULT_OK || uri == null || srcPath.isNullOrBlank()) {
      ioExecutor.execute {
        if (!srcPath.isNullOrBlank()) {
          runCatching {
            val temp = File(srcPath)
            if (temp.exists() && isInsideCacheDir(temp)) {
              temp.delete()
            }
          }
        }
        val res = JSObject()
        res.put("cancelled", true)
        res.put("bytes", 0L)
        invoke.resolve(res)
      }
      return
    }

    ioExecutor.execute {
      val srcFile = File(srcPath)
      var buffer: ByteArray? = null
      try {
        if (!srcFile.isFile || !isInsideCacheDir(srcFile)) {
          throw IllegalStateException("Backup temp file is missing or outside app cache directory")
        }
        val expectedBytes = srcFile.length()
        if (expectedBytes < MIN_BACKUP_HEADER_BYTES.toLong()) {
          throw IllegalStateException(
            "Backup temp file is truncated ($expectedBytes bytes, expected >= $MIN_BACKUP_HEADER_BYTES bytes)"
          )
        }

        var copied = 0L
        val copyBuf = ByteArray(64 * 1024)
        buffer = copyBuf
        val outStream = runCatching {
          activity.contentResolver.openOutputStream(uri, "wt")
        }.getOrNull() ?: activity.contentResolver.openOutputStream(uri)
          ?: throw IllegalStateException("Android SAF returned null output stream")

        outStream.use { out ->
          FileInputStream(srcFile).use { input ->
            while (true) {
              val read = input.read(copyBuf)
              if (read < 0) break
              if (read == 0) continue
              out.write(copyBuf, 0, read)
              copied += read
            }
            out.flush()
          }
        }

        if (copied != expectedBytes) {
          throw IllegalStateException(
            "Short write during Android SAF .rtmaga export (wrote $copied of $expectedBytes bytes)"
          )
        }

        val res = JSObject()
        res.put("cancelled", false)
        res.put("uri", uri.toString())
        res.put("bytes", copied)
        invoke.resolve(res)
      } catch (ex: Exception) {
        runCatching { DocumentsContract.deleteDocument(activity.contentResolver, uri) }
        runCatching {
          if (srcFile.exists() && isInsideCacheDir(srcFile)) {
            srcFile.delete()
          }
        }
        invoke.reject(ex.message ?: ex.toString())
      } finally {
        buffer = null
      }
    }
    } catch (ex: Throwable) {
      runCatching { invoke.reject(ex.message ?: ex.toString()) }
    }
  }

  @Command
  fun pickBackupSaf(invoke: Invoke) {
    try {
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "*/*"
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        putExtra(Intent.EXTRA_ALLOW_MULTIPLE, false)
        putExtra(Intent.EXTRA_LOCAL_ONLY, true)
      }
      activity.runOnUiThread {
        try {
          if (activity.isFinishing || activity.isDestroyed) {
            invoke.reject("Activity unavailable")
            return@runOnUiThread
          }
          val main = mainActivity()
          if (main != null) {
            main.launchSafOpenDocument(intent) { result ->
              onPickBackupResult(invoke, result)
            }
          } else {
            startActivityForResult(invoke, intent, "onPickBackupResult")
          }
        } catch (uiEx: Exception) {
          invoke.reject(uiEx.message ?: uiEx.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @ActivityCallback
  fun onPickBackupResult(invoke: Invoke, result: ActivityResult) {
    try {
      val dataIntent = result.data
      val uri = dataIntent?.data
        ?: dataIntent?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
      if (result.resultCode != Activity.RESULT_OK || uri == null) {
        val res = JSObject()
        res.put("cancelled", true)
        invoke.resolve(res)
        return
      }

    ioExecutor.execute {
      var outFile: File? = null
      var buffer: ByteArray? = null
      try {
        val reportedSize = queryFileSize(uri)
        if (reportedSize != null && reportedSize > MAX_BACKUP_BYTES) {
          throw IllegalArgumentException(
            "Selected file exceeds maximum .rtmaga backup size (32 MB)"
          )
        }
        if (reportedSize != null && reportedSize < MIN_BACKUP_HEADER_BYTES.toLong()) {
          throw IllegalArgumentException(
            "Invalid .rtmaga backup: file is smaller than the 24-byte header ($reportedSize bytes)"
          )
        }

        val displayName = queryDisplayName(uri) ?: "backup.rtmaga"
        var destPath = ""

        activity.contentResolver.openInputStream(uri)?.use { inStream ->
          val header = ByteArray(MIN_BACKUP_HEADER_BYTES)
          var headerRead = 0
          var magicChecked = false
          while (headerRead < MIN_BACKUP_HEADER_BYTES) {
            val read = inStream.read(header, headerRead, MIN_BACKUP_HEADER_BYTES - headerRead)
            if (read < 0) break
            if (read == 0) continue
            headerRead += read
            if (!magicChecked && headerRead >= 4) {
              if (!hasRtmagaMagic(header)) {
                throw IllegalArgumentException(
                  "Invalid .rtmaga backup file: missing RTMG magic header"
                )
              }
              magicChecked = true
            }
          }

          if (headerRead < MIN_BACKUP_HEADER_BYTES) {
            if (!magicChecked && headerRead >= 4 && !hasRtmagaMagic(header)) {
              throw IllegalArgumentException(
                "Invalid .rtmaga backup file: missing RTMG magic header"
              )
            }
            throw IllegalArgumentException(
              "Truncated .rtmaga backup file (expected at least $MIN_BACKUP_HEADER_BYTES-byte header, got $headerRead bytes)"
            )
          }

          val formatVersion =
            ((header[4].toInt() and 0xFF) shl 8) or (header[5].toInt() and 0xFF)
          val declaredPayloadBytes =
            ((header[16].toLong() and 0xFFL) shl 24) or
              ((header[17].toLong() and 0xFFL) shl 16) or
              ((header[18].toLong() and 0xFFL) shl 8) or
              (header[19].toLong() and 0xFFL)
          if (formatVersion == 1 &&
              declaredPayloadBytes > (MAX_BACKUP_BYTES - MIN_BACKUP_HEADER_BYTES.toLong())
          ) {
            throw IllegalArgumentException(
              "Selected .rtmaga backup declares payload exceeding 32 MB limit ($declaredPayloadBytes bytes)"
            )
          }

          val dest = File(activity.cacheDir, "rtmaga_import_${UUID.randomUUID()}.rtmaga")
          outFile = dest
          var total = MIN_BACKUP_HEADER_BYTES.toLong()
          val copyBuf = ByteArray(64 * 1024)
          buffer = copyBuf

          FileOutputStream(dest).use { outStream ->
            outStream.write(header, 0, MIN_BACKUP_HEADER_BYTES)
            while (true) {
              val read = inStream.read(copyBuf)
              if (read < 0) break
              if (read == 0) continue
              total += read
              if (total > MAX_BACKUP_BYTES) {
                throw IllegalArgumentException(
                  "Selected file exceeds maximum .rtmaga backup size (32 MB)"
                )
              }
              outStream.write(copyBuf, 0, read)
            }
            outStream.flush()
          }

          if (formatVersion == 1) {
            val expectedTotal = MIN_BACKUP_HEADER_BYTES.toLong() + declaredPayloadBytes
            if (total != expectedTotal) {
              throw IllegalArgumentException(
                "Truncated or mismatched .rtmaga backup stream (read $total bytes, header declares $expectedTotal bytes)"
              )
            }
          }

          destPath = dest.absolutePath
        } ?: throw IllegalStateException("Android SAF returned null input stream")

        val res = JSObject()
        res.put("cancelled", false)
        res.put("path", destPath)
        res.put("displayName", displayName)
        invoke.resolve(res)
      } catch (ex: Exception) {
        runCatching { outFile?.delete() }
        outFile = null
        invoke.reject(ex.message ?: ex.toString())
      } finally {
        buffer = null
      }
    }
    } catch (ex: Throwable) {
      runCatching { invoke.reject(ex.message ?: ex.toString()) }
    }
  }

  @Command
  fun saveImageToGallery(invoke: Invoke) {
    val args = try {
      invoke.parseArgs(SaveImageToGalleryArgs::class.java)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: "Invalid saveImageToGallery arguments")
      return
    }
    val safeName = args.fileName.replace(Regex("[^A-Za-z0-9._-]"), "_").ifBlank { "rtmaga_page.jpg" }
    val mime = args.mimeType.ifBlank { "image/jpeg" }

    ioExecutor.execute {
      try {
        val srcFile = File(args.tempPath)
        if (!srcFile.exists() || !isInsideCacheDir(srcFile)) {
          invoke.reject("Source image temp file is missing or outside app cache directory")
          return@execute
        }
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
              put(MediaStore.Images.Media.DISPLAY_NAME, safeName)
              put(MediaStore.Images.Media.MIME_TYPE, mime)
              put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/RtMaga")
              put(MediaStore.Images.Media.IS_PENDING, 1)
            }
            val resolver = activity.contentResolver
            val itemUri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
              ?: throw IllegalStateException("Failed to create MediaStore gallery entry")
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
              resolver.delete(itemUri, null, null)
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
              MediaScannerConnection.scanFile(activity, arrayOf(dest.absolutePath), arrayOf(mime), null)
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
  }

  @Command
  fun openExternalUrl(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(OpenExternalUrlArgs::class.java)
      val raw = args.url.trim()
      if (!raw.startsWith("http://", ignoreCase = true) && !raw.startsWith("https://", ignoreCase = true)) {
        invoke.reject("Only http:// and https:// URLs may be opened externally")
        return
      }
      val intent = Intent(Intent.ACTION_VIEW, Uri.parse(raw)).apply {
        addCategory(Intent.CATEGORY_BROWSABLE)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      }
      activity.runOnUiThread {
        try {
          activity.startActivity(intent)
          val res = JSObject()
          res.put("opened", true)
          invoke.resolve(res)
        } catch (ex: Exception) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  private data class DetectedBackgroundMedia(
    val mediaKind: String,
    val mimeType: String,
    val ext: String,
    val needsHeicTranscode: Boolean = false,
  )

  private fun detectBackgroundMediaMagic(
    header: ByteArray,
    len: Int,
    reportedMime: String,
    displayName: String,
  ): DetectedBackgroundMedia? {
    val lowerMime = reportedMime.trim().lowercase()
    val lowerName = displayName.trim().lowercase()
    if (lowerMime == "image/gif" || lowerName.endsWith(".gif")) {
      return null
    }
    if (len < 12) return null

    if (header[0] == 0x47.toByte() &&
      header[1] == 0x49.toByte() &&
      header[2] == 0x46.toByte() &&
      header[3] == 0x38.toByte() &&
      (header[4] == 0x37.toByte() || header[4] == 0x39.toByte()) &&
      header[5] == 0x61.toByte()
    ) {
      return null
    }

    if (header[0] == 0xFF.toByte() && header[1] == 0xD8.toByte() && header[2] == 0xFF.toByte()) {
      return DetectedBackgroundMedia("image", "image/jpeg", "jpg")
    }

    if (header[0] == 0x89.toByte() &&
      header[1] == 0x50.toByte() &&
      header[2] == 0x4E.toByte() &&
      header[3] == 0x47.toByte() &&
      header[4] == 0x0D.toByte() &&
      header[5] == 0x0A.toByte() &&
      header[6] == 0x1A.toByte() &&
      header[7] == 0x0A.toByte()
    ) {
      return DetectedBackgroundMedia("image", "image/png", "png")
    }

    if (header[0] == 0x52.toByte() &&
      header[1] == 0x49.toByte() &&
      header[2] == 0x46.toByte() &&
      header[3] == 0x46.toByte() &&
      header[8] == 0x57.toByte() &&
      header[9] == 0x45.toByte() &&
      header[10] == 0x42.toByte() &&
      header[11] == 0x50.toByte()
    ) {
      return DetectedBackgroundMedia("image", "image/webp", "webp")
    }

    if (header[0] == 0x1A.toByte() &&
      header[1] == 0x45.toByte() &&
      header[2] == 0xDF.toByte() &&
      header[3] == 0xA3.toByte()
    ) {
      val ascii = String(header, 0, len, Charsets.ISO_8859_1).lowercase()
      return if (ascii.contains("webm") || lowerMime == "video/webm" || lowerName.endsWith(".webm")) {
        DetectedBackgroundMedia("video", "video/webm", "webm")
      } else {
        DetectedBackgroundMedia("video", "video/x-matroska", "mkv")
      }
    }

    if (header[4] == 0x66.toByte() &&
      header[5] == 0x74.toByte() &&
      header[6] == 0x79.toByte() &&
      header[7] == 0x70.toByte()
    ) {
      val major = String(header, 8, 4, Charsets.ISO_8859_1).lowercase()
      val brandWindow = String(header, 8, (len - 8).coerceAtMost(56), Charsets.ISO_8859_1).lowercase()

      val isAvif = major == "avif" || major == "avis" || brandWindow.contains("avif")
      if (isAvif) {
        return DetectedBackgroundMedia("image", "image/avif", "avif")
      }

      val isMajorVideoBrand = major in setOf(
        "isom", "iso2", "iso5", "iso6", "mp41", "mp42", "avc1", "m4v ", "qt  ", "dash", "msnv", "mp71", "3gp4", "3gp5", "3g2a", "f4v "
      )
      val isExplicitVideo = lowerMime.startsWith("video/") ||
        lowerName.endsWith(".mp4") ||
        lowerName.endsWith(".mov") ||
        lowerName.endsWith(".m4v") ||
        lowerName.endsWith(".3gp")

      val isHeic = !isExplicitVideo &&
        !isMajorVideoBrand &&
        (major in setOf("heic", "heix", "hevc", "hevx", "mif1", "msf1") ||
          brandWindow.contains("heic") ||
          brandWindow.contains("heix"))
      if (isHeic) {
        return DetectedBackgroundMedia("image", "image/jpeg", "jpg", needsHeicTranscode = true)
      }

      if (isMajorVideoBrand || isExplicitVideo) {
        return DetectedBackgroundMedia("video", "video/mp4", "mp4")
      }
    }

    return null
  }

  private fun probeImageDimensions(file: File): Pair<Int, Int> {
    val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.absolutePath, opts)
    var width = opts.outWidth.coerceAtLeast(0)
    var height = opts.outHeight.coerceAtLeast(0)
    runCatching {
      val exif = ExifInterface(file.absolutePath)
      val orientation = exif.getAttributeInt(
        ExifInterface.TAG_ORIENTATION,
        ExifInterface.ORIENTATION_NORMAL
      )
      if (orientation == ExifInterface.ORIENTATION_ROTATE_90 ||
        orientation == ExifInterface.ORIENTATION_ROTATE_270 ||
        orientation == ExifInterface.ORIENTATION_TRANSPOSE ||
        orientation == ExifInterface.ORIENTATION_TRANSVERSE
      ) {
        val tmp = width
        width = height
        height = tmp
      }
    }
    return Pair(width, height)
  }

  private fun transcodeHeicToJpeg(srcFile: File, destFile: File): Pair<Int, Int> {
    val bitmap: Bitmap = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      val source = ImageDecoder.createSource(srcFile)
      ImageDecoder.decodeBitmap(source) { decoder, _, _ ->
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
      }
    } else {
      BitmapFactory.decodeFile(srcFile.absolutePath)
        ?: throw IllegalArgumentException("UNSUPPORTED_FORMAT: Cannot decode HEIC image on this device")
    }
    try {
      val width = bitmap.width
      val height = bitmap.height
      FileOutputStream(destFile).use { out ->
        if (!bitmap.compress(Bitmap.CompressFormat.JPEG, 92, out)) {
          throw IllegalStateException("Failed to convert HEIC image to JPEG")
        }
        out.flush()
      }
      return Pair(width, height)
    } finally {
      bitmap.recycle()
    }
  }

  private fun probeVideoMetadata(file: File): Triple<Int, Int, Double?> {
    var width = 0
    var height = 0
    var fps: Double? = null

    val retriever = MediaMetadataRetriever()
    try {
      retriever.setDataSource(file.absolutePath)
      val hasVideo = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO)
      if (!"yes".equals(hasVideo, ignoreCase = true)) {
        throw IllegalArgumentException("UNSUPPORTED_FORMAT: File contains no video track")
      }
      width = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH)?.toIntOrNull() ?: 0
      height = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_HEIGHT)?.toIntOrNull() ?: 0
      val rotation = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toIntOrNull() ?: 0
      if (rotation == 90 || rotation == 270) {
        val tmp = width
        width = height
        height = tmp
      }
      val captureFps = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_CAPTURE_FRAMERATE)
        ?.toDoubleOrNull()
      if (captureFps != null && captureFps > 0.0) {
        fps = captureFps
      }
      if (fps == null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        val frameCount = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_FRAME_COUNT)
          ?.toDoubleOrNull()
        val durationMs = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
          ?.toDoubleOrNull()
        if (frameCount != null && durationMs != null && frameCount > 0.0 && durationMs > 0.0) {
          fps = frameCount / (durationMs / 1000.0)
        }
      }
    } finally {
      runCatching { retriever.release() }
    }

    val extractor = MediaExtractor()
    try {
      extractor.setDataSource(file.absolutePath)
      for (i in 0 until extractor.trackCount) {
        val fmt = extractor.getTrackFormat(i)
        val trackMime = fmt.getString(MediaFormat.KEY_MIME) ?: continue
        if (!trackMime.startsWith("video/")) continue
        if (fmt.containsKey(MediaFormat.KEY_FRAME_RATE)) {
          val extractedFps = runCatching { fmt.getFloat(MediaFormat.KEY_FRAME_RATE).toDouble() }.getOrNull()
            ?: runCatching { fmt.getInteger(MediaFormat.KEY_FRAME_RATE).toDouble() }.getOrNull()
          if (extractedFps != null && extractedFps > 0.0) {
            fps = extractedFps
          }
        }
        if (width <= 0 && fmt.containsKey(MediaFormat.KEY_WIDTH)) {
          width = runCatching { fmt.getInteger(MediaFormat.KEY_WIDTH) }.getOrDefault(0)
        }
        if (height <= 0 && fmt.containsKey(MediaFormat.KEY_HEIGHT)) {
          height = runCatching { fmt.getInteger(MediaFormat.KEY_HEIGHT) }.getOrDefault(0)
        }
        break
      }
    } catch (_: Exception) {
    } finally {
      runCatching { extractor.release() }
    }

    if (width <= 0 || height <= 0) {
      throw IllegalArgumentException("UNSUPPORTED_FORMAT: Unreadable video dimensions")
    }
    return Triple(width, height, fps)
  }

  @Command
  fun pickBackgroundMediaSaf(invoke: Invoke) {
    try {
      val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
        addCategory(Intent.CATEGORY_OPENABLE)
        type = "*/*"
        putExtra(
          Intent.EXTRA_MIME_TYPES,
          arrayOf(
            "image/jpeg",
            "image/png",
            "image/webp",
            "image/avif",
            "image/heic",
            "image/heif",
            "video/mp4",
            "video/webm",
            "video/quicktime",
            "video/x-matroska",
            "video/x-m4v",
            "video/3gpp",
          )
        )
        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        putExtra(Intent.EXTRA_ALLOW_MULTIPLE, false)
        putExtra(Intent.EXTRA_LOCAL_ONLY, true)
      }
      activity.runOnUiThread {
        try {
          if (activity.isFinishing || activity.isDestroyed) {
            invoke.reject("Activity unavailable")
            return@runOnUiThread
          }
          val main = mainActivity()
          if (main != null && ActivityResultContracts.PickVisualMedia.isPhotoPickerAvailable(activity)) {
            val request = PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)
            main.launchVisualMediaPicker(request) { pickedUri ->
              val wrapped = if (pickedUri == null) {
                ActivityResult(Activity.RESULT_CANCELED, null)
              } else {
                ActivityResult(Activity.RESULT_OK, Intent().setData(pickedUri))
              }
              onPickBackgroundMediaResult(invoke, wrapped)
            }
          } else if (main != null) {
            main.launchSafOpenDocument(intent) { result ->
              onPickBackgroundMediaResult(invoke, result)
            }
          } else {
            startActivityForResult(invoke, intent, "onPickBackgroundMediaResult")
          }
        } catch (uiEx: Exception) {
          invoke.reject(uiEx.message ?: uiEx.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @ActivityCallback
  fun onPickBackgroundMediaResult(invoke: Invoke, result: ActivityResult) {
    try {
      val dataIntent = result.data
      val uri = dataIntent?.data
        ?: dataIntent?.clipData?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.uri
      if (result.resultCode != Activity.RESULT_OK || uri == null) {
        val res = JSObject()
        res.put("cancelled", true)
        invoke.resolve(res)
        return
      }

      ioExecutor.execute {
        var rawFile: File? = null
        var finalFile: File? = null
        try {
          val reportedSize = queryFileSize(uri)
          if (reportedSize != null && reportedSize > MAX_BACKGROUND_BYTES) {
            throw IllegalArgumentException("SIZE_EXCEEDED: File exceeds the 200 MB limit")
          }
          val displayName = queryDisplayName(uri) ?: ""
          val reportedMime = activity.contentResolver.getType(uri) ?: ""

          val stageDir = File(activity.cacheDir, "bg_pick_stage")
          if (!stageDir.exists()) stageDir.mkdirs()

          var detected: DetectedBackgroundMedia? = null
          var copiedBytes = 0L

          activity.contentResolver.openInputStream(uri)?.use { inStream ->
            val header = ByteArray(64)
            var headerRead = 0
            while (headerRead < header.size) {
              val n = inStream.read(header, headerRead, header.size - headerRead)
              if (n < 0) break
              if (n == 0) continue
              headerRead += n
            }
            val parsed = detectBackgroundMediaMagic(header, headerRead, reportedMime, displayName)
              ?: throw IllegalArgumentException(
                "UNSUPPORTED_FORMAT: Only common image (JPG, PNG, WebP, AVIF, HEIC) and video (MP4, WebM, MOV, MKV) formats are supported"
              )
            detected = parsed

            val rawExt = if (parsed.needsHeicTranscode) "heic" else parsed.ext
            val target = File(stageDir, "pick_${UUID.randomUUID()}.$rawExt")
            rawFile = target

            val buf = ByteArray(64 * 1024)
            FileOutputStream(target).use { outStream ->
              outStream.write(header, 0, headerRead)
              copiedBytes = headerRead.toLong()
              while (true) {
                val n = inStream.read(buf)
                if (n < 0) break
                if (n == 0) continue
                copiedBytes += n
                if (copiedBytes > MAX_BACKGROUND_BYTES) {
                  throw IllegalArgumentException("SIZE_EXCEEDED: File exceeds the 200 MB limit")
                }
                outStream.write(buf, 0, n)
              }
              outStream.flush()
            }
          } ?: throw IllegalStateException("Android SAF returned null input stream")

          val media = detected ?: throw IllegalStateException("Missing detected media info")
          val stagedRaw = rawFile ?: throw IllegalStateException("Missing staged file")

          var width = 0
          var height = 0
          var fps: Double? = null
          var outputFile = stagedRaw
          var outputBytes = copiedBytes

          if (media.mediaKind == "image") {
            if (media.needsHeicTranscode) {
              val converted = File(stageDir, "pick_${UUID.randomUUID()}.jpg")
              finalFile = converted
              val dims = transcodeHeicToJpeg(stagedRaw, converted)
              width = dims.first
              height = dims.second
              stagedRaw.delete()
              rawFile = null
              outputFile = converted
              outputBytes = converted.length()
            } else {
              val dims = probeImageDimensions(stagedRaw)
              width = dims.first
              height = dims.second
              if (width <= 0 || height <= 0) {
                throw IllegalArgumentException("UNSUPPORTED_FORMAT: Unreadable image dimensions")
              }
            }
          } else {
            val videoMeta = probeVideoMetadata(stagedRaw)
            width = videoMeta.first
            height = videoMeta.second
            fps = videoMeta.third
          }

          val res = JSObject()
          res.put("cancelled", false)
          res.put("tempPath", outputFile.absolutePath)
          res.put("mediaKind", media.mediaKind)
          res.put("mimeType", media.mimeType)
          res.put("ext", media.ext)
          res.put("width", width)
          res.put("height", height)
          if (fps != null) {
            res.put("fps", fps)
          }
          res.put("sizeBytes", outputBytes)
          invoke.resolve(res)
        } catch (ex: Exception) {
          runCatching { rawFile?.takeIf { it.exists() }?.delete() }
          runCatching { finalFile?.takeIf { it.exists() }?.delete() }
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Throwable) {
      runCatching { invoke.reject(ex.message ?: ex.toString()) }
    }
  }

  @Command
  fun setDownloadKeepAlive(invoke: Invoke) {
    try {
      val active = invoke.getArgs().optBoolean("active", false)
      if (active) {
        DownloadKeepAliveService.start(activity)
      } else {
        DownloadKeepAliveService.stop(activity)
      }
      val res = JSObject()
      res.put("ok", true)
      invoke.resolve(res)
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun updateExtractionProgressNotification(invoke: Invoke) {
    try {
      val raw = invoke.getArgs()
      val jobId = raw.optString("jobId", "")
      val title = raw.optString("title", "RtMaga")
      val chapterName = raw.optString("chapterName", "")
      val pagesSaved = raw.optInt("pagesSaved", 0)
      val pagesTotal = raw.optInt("pagesTotal", -1)
      val statusHint = raw.optString("statusHint", "")
      DownloadKeepAliveService.updateProgress(
        activity,
        jobId,
        title,
        chapterName,
        pagesSaved,
        pagesTotal,
        statusHint,
      )
      invoke.resolve(JSObject().apply { put("ok", true) })
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun sendChapterReadyNotification(invoke: Invoke) {
    try {
      val raw = invoke.getArgs()
      val mangaTitle = raw.optString("mangaTitle", "RtMaga")
      val chapterName = raw.optString("chapterName", "")
      val notificationId = raw.optInt("notificationId", 4205)
      val sent = DownloadKeepAliveService.notifyChapterReady(
        activity,
        mangaTitle,
        chapterName,
        notificationId,
      )
      invoke.resolve(JSObject().apply { put("sent", sent) })
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun isNetworkAvailable(invoke: Invoke) {
    try {
      val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      val caps = cm?.activeNetwork?.let { cm.getNetworkCapabilities(it) }
      val available = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
      invoke.resolve(JSObject().apply { put("available", available) })
    } catch (_: Throwable) {
      invoke.resolve(JSObject().apply { put("available", true) })
    }
  }

  @Command
  fun getNetworkTransportState(invoke: Invoke) {
    try {
      val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      val activeNet = cm?.activeNetwork
      val caps = activeNet?.let { cm.getNetworkCapabilities(it) }
      val lp = activeNet?.let { cm.getLinkProperties(it) }
      val hasInternet = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
      val isVpnActive = caps != null && caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
      val isMetered = caps != null && !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
      val httpProxy = lp?.httpProxy ?: cm?.defaultProxy
      var proxyHost = httpProxy?.host?.trim()?.takeIf { it.isNotEmpty() }
      var proxyPort = httpProxy?.port ?: -1
      if (proxyHost == null || proxyPort !in 1..65535) {
        val propHost = runCatching { System.getProperty("http.proxyHost")?.trim() }.getOrNull()
          ?.takeIf { it.isNotEmpty() }
        val propPort = runCatching { System.getProperty("http.proxyPort")?.trim()?.toIntOrNull() }
          .getOrNull() ?: -1
        if (propHost != null && propPort in 1..65535) {
          proxyHost = propHost
          proxyPort = propPort
        }
      }
      val res = JSObject()
      res.put("hasInternet", hasInternet)
      res.put("isVpnActive", isVpnActive)
      res.put("isMetered", isMetered)
      if (proxyHost != null && proxyPort in 1..65535) {
        res.put("systemProxyHost", proxyHost)
        res.put("systemProxyPort", proxyPort)
      }
      invoke.resolve(res)
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun getAvailableStorageBytes(invoke: Invoke) {
    try {
      val stat = android.os.StatFs(activity.filesDir.absolutePath)
      val res = JSObject()
      res.put("availableBytes", stat.availableBytes)
      invoke.resolve(res)
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun getMemoryStatus(invoke: Invoke) {
    try {
      val am = activity.getSystemService(Context.ACTIVITY_SERVICE) as? android.app.ActivityManager
      val info = android.app.ActivityManager.MemoryInfo()
      if (am != null) {
        am.getMemoryInfo(info)
      }
      val availMb = (info.availMem / (1024L * 1024L)).coerceAtLeast(0L)
      val res = JSObject()
      res.put("availMb", availMb)
      res.put("lowMemory", info.lowMemory)
      invoke.resolve(res)
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun getPrivateDnsInfo(invoke: Invoke) {
    try {
      var mode = runCatching {
        Settings.Global.getString(activity.contentResolver, "private_dns_mode")
      }.getOrNull()?.trim()?.takeIf { it.isNotEmpty() }
      var specifier = runCatching {
        Settings.Global.getString(activity.contentResolver, "private_dns_specifier")
      }.getOrNull()?.trim()?.takeIf { it.isNotEmpty() }
      var hasActiveNetwork: Boolean? = null
      val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
      if (cm != null) {
        val activeNet = cm.activeNetwork
        val caps = activeNet?.let { cm.getNetworkCapabilities(it) }
        hasActiveNetwork = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P && activeNet != null) {
          val lp = cm.getLinkProperties(activeNet)
          if (lp != null && lp.isPrivateDnsActive) {
            val serverName = lp.privateDnsServerName?.trim()?.takeIf { it.isNotEmpty() }
            if (specifier == null && serverName != null) {
              specifier = serverName
            }
            if (mode == null) {
              mode = if (serverName != null) "hostname" else "opportunistic"
            }
          }
        }
      }
      val res = JSObject()
      if (mode != null) res.put("mode", mode)
      if (specifier != null) res.put("specifier", specifier)
      if (hasActiveNetwork != null) res.put("hasActiveNetwork", hasActiveNetwork)
      invoke.resolve(res)
    } catch (ex: Throwable) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun openNetworkSettings(invoke: Invoke) {
    activity.runOnUiThread {
      try {
        val wireless = Intent(Settings.ACTION_WIRELESS_SETTINGS).apply {
          addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        val launched = runCatching {
          activity.startActivity(wireless)
          true
        }.getOrDefault(false)
        if (!launched) {
          val fallback = Intent(Settings.ACTION_SETTINGS).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
          }
          activity.startActivity(fallback)
        }
        val res = JSObject()
        res.put("ok", true)
        invoke.resolve(res)
      } catch (ex: Throwable) {
        invoke.reject(ex.message ?: ex.toString())
      }
    }
  }
}
