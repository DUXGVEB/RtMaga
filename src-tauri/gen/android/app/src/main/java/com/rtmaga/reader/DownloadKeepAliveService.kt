package com.rtmaga.reader

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat

class DownloadKeepAliveService : Service() {
  private var wakeLock: PowerManager.WakeLock? = null

  override fun onCreate() {
    super.onCreate()
    isRunning = true
    createChannels(this)
    val pm = getSystemService(Context.POWER_SERVICE) as PowerManager
    wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "rtmaga:download").apply {
      setReferenceCounted(false)
      acquire(2 * 60 * 60 * 1000L)
    }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    if (intent?.action == ACTION_CANCEL_EXTRACTION) {
      val jobId = intent.getStringExtra(EXTRA_JOB_ID).orEmpty()
      val mainIntent = Intent(this, MainActivity::class.java).apply {
        action = ACTION_CANCEL_EXTRACTION
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        putExtra(EXTRA_JOB_ID, jobId)
      }
      runCatching { startActivity(mainIntent) }
      return START_NOT_STICKY
    }
    isRunning = true
    val title = intent?.getStringExtra(EXTRA_TITLE)?.takeIf { it.isNotBlank() } ?: currentTitle
    val chapterName = intent?.getStringExtra(EXTRA_CHAPTER_NAME)?.takeIf { it.isNotBlank() } ?: currentChapterName
    val jobId = intent?.getStringExtra(EXTRA_JOB_ID)?.takeIf { it.isNotBlank() } ?: currentJobId
    val saved = intent?.getIntExtra(EXTRA_PAGES_SAVED, currentPagesSaved) ?: currentPagesSaved
    val total = intent?.getIntExtra(EXTRA_PAGES_TOTAL, currentPagesTotal) ?: currentPagesTotal
    val hint = intent?.getStringExtra(EXTRA_STATUS_HINT) ?: currentStatusHint
    currentTitle = title
    currentChapterName = chapterName
    currentJobId = jobId
    currentPagesSaved = saved
    currentPagesTotal = total
    currentStatusHint = hint

    val notification = buildProgressNotification(this, jobId, title, chapterName, saved, total, hint)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
      startForeground(NOTIF_ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
    } else {
      startForeground(NOTIF_ID, notification)
    }
    return START_NOT_STICKY
  }

  override fun onTaskRemoved(rootIntent: Intent?) {
    runCatching { NotificationManagerCompat.from(this).cancel(NOTIF_ID) }
    stopSelf()
    super.onTaskRemoved(rootIntent)
  }

  override fun onDestroy() {
    isRunning = false
    currentJobId = ""
    currentPagesSaved = 0
    currentPagesTotal = -1
    currentStatusHint = ""
    wakeLock?.let {
      if (it.isHeld) {
        it.release()
      }
    }
    wakeLock = null
    super.onDestroy()
  }

  override fun onBind(intent: Intent?): IBinder? = null

  companion object {
    @Volatile var isRunning: Boolean = false
    @Volatile private var lastProgressNotifyMs: Long = 0L
    @Volatile private var currentJobId: String = ""
    @Volatile private var currentTitle: String = "RtMaga"
    @Volatile private var currentChapterName: String = ""
    @Volatile private var currentPagesSaved: Int = 0
    @Volatile private var currentPagesTotal: Int = -1
    @Volatile private var currentStatusHint: String = ""

    private const val PROGRESS_CHANNEL_ID = "rtmaga_download_channel"
    private const val READY_CHANNEL_ID = "rtmaga_chapter_ready"
    private const val NOTIF_ID = 4102
    private const val PROGRESS_UPDATE_MIN_INTERVAL_MS = 1000L

    const val ACTION_CANCEL_EXTRACTION = "com.rtmaga.reader.action.CANCEL_EXTRACTION"
    const val EXTRA_EXTRACTION_NAV = "com.rtmaga.reader.extra.EXTRACTION_NAV"
    const val EXTRA_JOB_ID = "com.rtmaga.reader.extra.EXTRACTION_JOB_ID"
    private const val EXTRA_TITLE = "com.rtmaga.reader.extra.TITLE"
    private const val EXTRA_CHAPTER_NAME = "com.rtmaga.reader.extra.CHAPTER_NAME"
    private const val EXTRA_PAGES_SAVED = "com.rtmaga.reader.extra.PAGES_SAVED"
    private const val EXTRA_PAGES_TOTAL = "com.rtmaga.reader.extra.PAGES_TOTAL"
    private const val EXTRA_STATUS_HINT = "com.rtmaga.reader.extra.STATUS_HINT"

    fun createChannels(context: Context) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        if (manager.getNotificationChannel(PROGRESS_CHANNEL_ID) == null) {
          val progressChannel = NotificationChannel(
            PROGRESS_CHANNEL_ID,
            "Chapter Extraction Progress",
            NotificationManager.IMPORTANCE_LOW
          ).apply {
            description = "Ongoing progress while saving chapter pages"
            setShowBadge(false)
          }
          manager.createNotificationChannel(progressChannel)
        }
        if (manager.getNotificationChannel(READY_CHANNEL_ID) == null) {
          val readyChannel = NotificationChannel(
            READY_CHANNEL_ID,
            "Chapter Ready",
            NotificationManager.IMPORTANCE_DEFAULT
          ).apply {
            description = "Alerts when a chapter finishes saving in the background"
          }
          manager.createNotificationChannel(readyChannel)
        }
      }
    }

    private fun pendingFlags(): Int {
      return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.M) {
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
      } else {
        PendingIntent.FLAG_UPDATE_CURRENT
      }
    }

    private fun hasNotificationPermission(context: Context): Boolean {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        return ContextCompat.checkSelfPermission(
          context,
          Manifest.permission.POST_NOTIFICATIONS
        ) == PackageManager.PERMISSION_GRANTED
      }
      return NotificationManagerCompat.from(context).areNotificationsEnabled()
    }

    private fun buildProgressNotification(
      context: Context,
      jobId: String,
      title: String,
      chapterName: String,
      pagesSaved: Int,
      pagesTotal: Int,
      statusHint: String,
    ): Notification {
      val openIntent = Intent(context, MainActivity::class.java).apply {
        addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        putExtra(EXTRA_EXTRACTION_NAV, "progress")
        putExtra(EXTRA_JOB_ID, jobId)
      }
      val openPending = PendingIntent.getActivity(context, 4103, openIntent, pendingFlags())

      val cancelIntent = Intent(context, MainActivity::class.java).apply {
        action = ACTION_CANCEL_EXTRACTION
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        putExtra(EXTRA_JOB_ID, jobId)
      }
      val cancelPending = PendingIntent.getActivity(context, 4104, cancelIntent, pendingFlags())

      val displayTitle = if (chapterName.isNotBlank()) "$title - $chapterName" else title
      val statusText = when {
        statusHint.isNotBlank() -> statusHint
        pagesTotal > 0 -> "Saving canvas pages $pagesSaved/$pagesTotal"
        else -> "Scanning"
      }
      val builder = NotificationCompat.Builder(context, PROGRESS_CHANNEL_ID)
        .setSmallIcon(android.R.drawable.stat_sys_download)
        .setContentTitle(displayTitle)
        .setContentText(statusText)
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .setPriority(NotificationCompat.PRIORITY_LOW)
        .setContentIntent(openPending)
        .addAction(0, "Cancel", cancelPending)

      if (pagesTotal > 0) {
        builder.setProgress(pagesTotal, pagesSaved.coerceIn(0, pagesTotal), false)
      } else {
        builder.setProgress(0, 0, true)
      }
      return builder.build()
    }

    fun start(context: Context) {
      createChannels(context)
      val intent = Intent(context, DownloadKeepAliveService::class.java)
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        context.startForegroundService(intent)
      } else {
        context.startService(intent)
      }
    }

    fun updateProgress(
      context: Context,
      jobId: String,
      title: String,
      chapterName: String,
      pagesSaved: Int,
      pagesTotal: Int,
      statusHint: String,
    ) {
      val now = System.currentTimeMillis()
      if (now - lastProgressNotifyMs < PROGRESS_UPDATE_MIN_INTERVAL_MS && statusHint.isBlank()) {
        return
      }
      lastProgressNotifyMs = now
      currentJobId = jobId
      currentTitle = title.ifBlank { "RtMaga" }
      currentChapterName = chapterName
      currentPagesSaved = pagesSaved
      currentPagesTotal = pagesTotal
      currentStatusHint = statusHint
      createChannels(context)
      if (!hasNotificationPermission(context)) return
      runCatching {
        val notif = buildProgressNotification(
          context,
          jobId,
          currentTitle,
          chapterName,
          pagesSaved,
          pagesTotal,
          statusHint,
        )
        NotificationManagerCompat.from(context).notify(NOTIF_ID, notif)
      }
    }

    fun notifyChapterReady(
      context: Context,
      mangaTitle: String,
      chapterName: String,
      notificationId: Int,
    ): Boolean {
      createChannels(context)
      if (!hasNotificationPermission(context)) return false
      val openIntent = Intent(context, MainActivity::class.java).apply {
        addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
        putExtra(EXTRA_EXTRACTION_NAV, "notifications")
      }
      val openPending = PendingIntent.getActivity(context, 4105, openIntent, pendingFlags())
      val contentTitle = if (chapterName.isNotBlank()) "$mangaTitle - $chapterName" else mangaTitle
      val notif = NotificationCompat.Builder(context, READY_CHANNEL_ID)
        .setSmallIcon(R.mipmap.ic_launcher)
        .setContentTitle(contentTitle)
        .setContentText("Chapter ready, tap to read")
        .setPriority(NotificationCompat.PRIORITY_DEFAULT)
        .setAutoCancel(true)
        .setContentIntent(openPending)
        .build()
      return runCatching {
        NotificationManagerCompat.from(context).notify(notificationId, notif)
        true
      }.getOrDefault(false)
    }

    fun stop(context: Context) {
      runCatching { NotificationManagerCompat.from(context).cancel(NOTIF_ID) }
      context.stopService(Intent(context, DownloadKeepAliveService::class.java))
    }
  }
}
