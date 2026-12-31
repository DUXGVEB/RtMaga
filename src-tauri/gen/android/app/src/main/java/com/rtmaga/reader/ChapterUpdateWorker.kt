package com.rtmaga.reader

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ProcessLifecycleOwner
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.Data
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.concurrent.TimeUnit

class ChapterUpdateWorker(
  appContext: Context,
  params: WorkerParameters,
) : CoroutineWorker(appContext, params) {

  override suspend fun doWork(): Result {
    val isForeground = withContext(Dispatchers.Main.immediate) {
      runCatching {
        ProcessLifecycleOwner.get().lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)
      }.getOrDefault(false)
    }
    if (isForeground) {
      return Result.success()
    }

    val dataDir = inputData.getString(KEY_DATA_DIR)?.trim().orEmpty()
      .ifEmpty { applicationContext.filesDir.absolutePath }

    return try {
      val rawJson = withContext(Dispatchers.IO) {
        ensureNativeLoaded()
        nativeRunBackgroundUpdateCheck(dataDir)
      }
      if (rawJson.isNotBlank() && rawJson != "{}") {
        dispatchSummaryNotificationIfNeeded(rawJson)
      }
      Result.success()
    } catch (ce: CancellationException) {
      runCatching { nativeCancelBackgroundUpdateCheck() }
      throw ce
    } catch (_: Throwable) {
      Result.retry()
    }
  }

  private fun dispatchSummaryNotificationIfNeeded(rawJson: String) {
    val obj = runCatching { JSONObject(rawJson) }.getOrNull() ?: return
    val foundCount = obj.optInt("foundCount", 0)
    val notifyEnabled = obj.optBoolean("notifyEnabled", false)
    if (foundCount <= 0 || !notifyEnabled) {
      return
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      ContextCompat.checkSelfPermission(
        applicationContext,
        Manifest.permission.POST_NOTIFICATIONS,
      ) != PackageManager.PERMISSION_GRANTED
    ) {
      return
    }

    ensureNotificationChannel()
    val lang = obj.optString("language", "en")
    val firstTitle = obj.optString("firstTitle", "")
    val firstLatest = obj.optString("firstLatest", "")
    val firstMangaId = obj.optLong("firstMangaId", 1L)

    val title = when (lang) {
      "vi" -> "RtMaga - Chương mới"
      "zh" -> "RtMaga - 新章节"
      "ja" -> "RtMaga - 新着チャプター"
      "ru" -> "RtMaga - Новые главы"
      "ko" -> "RtMaga - 새 챕터"
      "th" -> "RtMaga - ตอนใหม่"
      else -> "RtMaga - New Chapters"
    }
    val body = if (foundCount == 1 && firstTitle.isNotEmpty()) {
      "$firstTitle - $firstLatest"
    } else {
      when (lang) {
        "vi" -> "Có $foundCount truyện vừa ra chương mới"
        "zh" -> "有 $foundCount 部漫画更新了新章节"
        "ja" -> "${foundCount}作品に新しいチャプターがあります"
        "ru" -> "Новые главы вышли у $foundCount манг"
        "ko" -> "${foundCount}개의 만화에 새 챕터가 있습니다"
        "th" -> "มีตอนใหม่สำหรับมังงะ $foundCount เรื่อง"
        else -> "$foundCount manga have new chapters available"
      }
    }

    val launchIntent = Intent(applicationContext, MainActivity::class.java).apply {
      flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
    }
    val pendingFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
    val pending = PendingIntent.getActivity(applicationContext, 0, launchIntent, pendingFlags)
    val notifId = ((firstMangaId % 100_000L + 100_000L) % 100_000L + 1000L).toInt()
    val notification = NotificationCompat.Builder(applicationContext, CHANNEL_ID)
      .setSmallIcon(R.mipmap.ic_launcher)
      .setContentTitle(title)
      .setContentText(body)
      .setStyle(NotificationCompat.BigTextStyle().bigText(body))
      .setPriority(NotificationCompat.PRIORITY_DEFAULT)
      .setAutoCancel(true)
      .setContentIntent(pending)
      .build()

    NotificationManagerCompat.from(applicationContext).notify(notifId, notification)
  }

  private fun ensureNotificationChannel() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      val mgr = applicationContext.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
        ?: return
      if (mgr.getNotificationChannel(CHANNEL_ID) == null) {
        val channel = NotificationChannel(
          CHANNEL_ID,
          "Chapter Updates",
          NotificationManager.IMPORTANCE_DEFAULT,
        )
        mgr.createNotificationChannel(channel)
      }
    }
  }

  companion object {
    private const val UNIQUE_WORK_NAME = "rtmaga_chapter_updates"
    private const val KEY_DATA_DIR = "data_dir"
    private const val CHANNEL_ID = "rtmaga_updates"

    @Volatile
    private var nativeLoaded: Boolean = false

    private fun ensureNativeLoaded() {
      if (nativeLoaded) return
      synchronized(this) {
        if (!nativeLoaded) {
          System.loadLibrary("rtmaga_lib")
          nativeLoaded = true
        }
      }
    }

    @JvmStatic
    external fun nativeRunBackgroundUpdateCheck(dataDir: String): String

    @JvmStatic
    external fun nativeCancelBackgroundUpdateCheck()

    fun syncSchedule(
      context: Context,
      enabled: Boolean,
      intervalHours: Int,
      wifiOnly: Boolean,
      batterySaver: Boolean,
      dataDir: String,
    ) {
      val wm = WorkManager.getInstance(context.applicationContext)
      if (!enabled) {
        wm.cancelUniqueWork(UNIQUE_WORK_NAME)
        return
      }
      val effectiveHours = if (batterySaver) {
        intervalHours.coerceIn(6, 48)
      } else {
        intervalHours.coerceIn(1, 48)
      }
      val constraints = Constraints.Builder()
        .setRequiredNetworkType(if (wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED)
        .setRequiresBatteryNotLow(true)
        .build()
      val input = Data.Builder()
        .putString(KEY_DATA_DIR, dataDir)
        .build()
      val request = PeriodicWorkRequestBuilder<ChapterUpdateWorker>(
        effectiveHours.toLong(),
        TimeUnit.HOURS,
      )
        .setConstraints(constraints)
        .setInputData(input)
        .build()
      wm.enqueueUniquePeriodicWork(
        UNIQUE_WORK_NAME,
        ExistingPeriodicWorkPolicy.UPDATE,
        request,
      )
    }
  }
}
