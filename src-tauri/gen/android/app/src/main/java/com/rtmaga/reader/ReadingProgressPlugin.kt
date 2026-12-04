package com.rtmaga.reader

import android.Manifest
import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.webkit.WebView
import androidx.annotation.Keep
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.lang.ref.WeakReference
import java.util.UUID
import java.util.concurrent.Executors
import org.json.JSONObject

@Keep
@InvokeArg
class ShowReadingProgressArgs {
  var channelName: String = "Reading Progress"
  var channelDescription: String = "Silent reading progress with quick resume actions"
  var mangaId: Long = 0L
  var title: String = "Reading in progress"
  var progressLine: String = ""
  var compactPillText: String = ""
  var progressPercent: Int = 0
  var coverPath: String? = null
  var privacyActive: Boolean = false
  var publicTitle: String = "Reading in progress"
  var publicSubtitle: String = "Tap to resume"
  var primaryActionKind: String = "continue"
  var primaryActionLabel: String = "Continue Reading"
  var targetChapterUrl: String = ""
  var targetPageIndex: Int = 0
  var targetScrollRatio: Double = 0.0
  var openPopupLabel: String = "Open Pop-up"
  var timeoutMs: Long = 1_800_000L
  var isActiveReading: Boolean = false
}

/**
 * Tauri 2 Android plugin delivering silent low-priority reading progress notifications,
 * OEM live island / Android 16+ Live Update capsules, Privacy Mode masking,
 * configurable inactivity auto-dismiss, and OS-adaptive pop-up quick actions.
 */
@Keep
@TauriPlugin
class ReadingProgressPlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    private const val REQ_CONTENT = 5101
    private const val REQ_PRIMARY_ACTION = 5102
    private const val REQ_POPUP_ACTION = 5103
    private const val REQ_TIMEOUT_DISMISS = 5104
    private const val REQ_SWIPE_DISMISS = 5105

    private const val MAX_COVER_DIM_PX = 256
    private const val EXTRA_REQUEST_PROMOTED_ONGOING_KEY = "android.requestPromotedOngoing"
    private const val EXTRA_SHORT_CRITICAL_TEXT_KEY = "android.shortCriticalText"

    private val mainHandler = Handler(Looper.getMainLooper())
    private val stateLock = Any()

    @Volatile
    private var pendingDeepLink: JSONObject? = null

    @Volatile
    private var webViewRef: WeakReference<WebView>? = null

    @Volatile
    private var timeoutRunnable: Runnable? = null

    /**
     * Captures a cold-start reading notification intent during `MainActivity.onCreate`.
     */
    fun captureIntent(intent: Intent?) {
      val parsed = ReadingProgressActionReceiver.extractDeepLinkJson(intent) ?: return
      synchronized(stateLock) {
        pendingDeepLink = parsed
      }
      ReadingProgressActionReceiver.clearDeepLinkExtras(intent)
    }

    /**
     * Attaches the live WebView reference from `MainActivity.onWebViewCreate` and flushes any
     * buffered deep-link event.
     */
    fun attachWebView(webView: WebView) {
      webViewRef = WeakReference(webView)
      val buffered = synchronized(stateLock) { pendingDeepLink }
      if (buffered != null) {
        mainHandler.postDelayed({
          dispatchDeepLinkToWebView(webView, buffered)
        }, 220)
      }
    }

    /**
     * Handles warm `singleTask` intents forwarded from `MainActivity.onNewIntent`.
     */
    fun handleIncomingIntent(activity: Activity, intent: Intent?, webView: WebView?) {
      val parsed = ReadingProgressActionReceiver.extractDeepLinkJson(intent) ?: return
      cancelScheduledDismiss(activity)
      runCatching {
        NotificationManagerCompat.from(activity)
          .cancel(ReadingProgressActionReceiver.NOTIFICATION_ID)
      }
      synchronized(stateLock) {
        pendingDeepLink = parsed
      }
      ReadingProgressActionReceiver.clearDeepLinkExtras(intent)

      val targetWv = webView ?: webViewRef?.get()
      if (targetWv != null) {
        dispatchDeepLinkToWebView(targetWv, parsed)
      }
    }

    fun storePendingDeepLink(json: JSONObject) {
      synchronized(stateLock) {
        pendingDeepLink = json
      }
      val wv = webViewRef?.get()
      if (wv != null) {
        dispatchDeepLinkToWebView(wv, json)
      }
    }

    private fun dispatchDeepLinkToWebView(webView: WebView, payload: JSONObject) {
      val jsonText = payload.toString()
      val js = """
        (function(){
          try {
            var detail = $jsonText;
            window.__rtmagaPendingReadingAction = detail;
            window.dispatchEvent(new CustomEvent('rtmaga:reading-notification-action', { detail: detail }));
          } catch (e) {}
        })();
      """.trimIndent()
      mainHandler.post {
        runCatching {
          webView.evaluateJavascript(js, null)
        }
      }
    }

    fun cancelScheduledDismiss(context: Context) {
      synchronized(stateLock) {
        timeoutRunnable?.let { mainHandler.removeCallbacks(it) }
        timeoutRunnable = null
      }
      runCatching {
        val alarmMgr = context.getSystemService(Context.ALARM_SERVICE) as? AlarmManager ?: return
        val dismissIntent = Intent(context, ReadingProgressActionReceiver::class.java).apply {
          setAction(ReadingProgressActionReceiver.ACTION_TIMEOUT_DISMISS)
        }
        val pi = PendingIntent.getBroadcast(
          context,
          REQ_TIMEOUT_DISMISS,
          dismissIntent,
          PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        alarmMgr.cancel(pi)
      }
    }

    fun scheduleFallbackDismiss(context: Context, timeoutMs: Long) {
      cancelScheduledDismiss(context)
      if (timeoutMs <= 0L) return

      val appCtx = context.applicationContext
      val runnable = Runnable {
        runCatching {
          NotificationManagerCompat.from(appCtx)
            .cancel(ReadingProgressActionReceiver.NOTIFICATION_ID)
        }
      }
      synchronized(stateLock) {
        timeoutRunnable = runnable
      }
      mainHandler.postDelayed(runnable, timeoutMs)

      runCatching {
        val alarmMgr = appCtx.getSystemService(Context.ALARM_SERVICE) as? AlarmManager ?: return
        val dismissIntent = Intent(appCtx, ReadingProgressActionReceiver::class.java).apply {
          setAction(ReadingProgressActionReceiver.ACTION_TIMEOUT_DISMISS)
        }
        val pi = PendingIntent.getBroadcast(
          appCtx,
          REQ_TIMEOUT_DISMISS,
          dismissIntent,
          PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        // Inexact AlarmManager.set requires zero special exact-alarm permissions on Android 12-17.
        alarmMgr.set(AlarmManager.RTC, System.currentTimeMillis() + timeoutMs, pi)
      }
    }

    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-reading-progress-io").apply { isDaemon = true }
    }
  }

  private fun ensureSilentChannel(channelName: String, channelDescription: String) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val mgr = activity.getSystemService(Context.NOTIFICATION_SERVICE) as? NotificationManager
      ?: return
    val safeName = channelName.ifBlank { "Reading Progress" }
    val safeDesc = channelDescription.ifBlank { "Silent reading progress with quick resume actions" }
    val channel = NotificationChannel(
      ReadingProgressActionReceiver.CHANNEL_ID,
      safeName,
      NotificationManager.IMPORTANCE_LOW
    ).apply {
      description = safeDesc
      setSound(null, null)
      enableVibration(false)
      vibrationPattern = longArrayOf(0L)
      enableLights(false)
      setShowBadge(false)
      lockscreenVisibility = Notification.VISIBILITY_PRIVATE
    }
    mgr.createNotificationChannel(channel)
  }

  private fun hasNotificationPermission(): Boolean {
    return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      ContextCompat.checkSelfPermission(
        activity,
        Manifest.permission.POST_NOTIFICATIONS
      ) == PackageManager.PERMISSION_GRANTED
    } else {
      NotificationManagerCompat.from(activity).areNotificationsEnabled()
    }
  }

  private fun isSafeLocalCoverFile(file: File): Boolean {
    return try {
      val canonical = file.canonicalPath
      val filesRoot = activity.filesDir.canonicalPath + File.separator
      val cacheRoot = activity.cacheDir.canonicalPath + File.separator
      file.isFile && (canonical.startsWith(filesRoot) || canonical.startsWith(cacheRoot))
    } catch (_: Exception) {
      false
    }
  }

  private fun decodeDownscaledCover(coverPath: String?): Bitmap? {
    val raw = coverPath?.trim().orEmpty()
    if (raw.isEmpty()) return null
    val file = File(raw)
    if (!isSafeLocalCoverFile(file)) return null

    return try {
      val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
      BitmapFactory.decodeFile(file.absolutePath, bounds)
      if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null

      var sampleSize = 1
      while ((bounds.outWidth / sampleSize) > MAX_COVER_DIM_PX * 2 ||
        (bounds.outHeight / sampleSize) > MAX_COVER_DIM_PX * 2
      ) {
        sampleSize *= 2
      }
      val decodeOpts = BitmapFactory.Options().apply {
        inSampleSize = sampleSize
        inPreferredConfig = Bitmap.Config.RGB_565
      }
      BitmapFactory.decodeFile(file.absolutePath, decodeOpts)
    } catch (_: Throwable) {
      null
    }
  }

  /**
   * Builds OEM live capsule / island extras (HyperOS HyperIsland, ColorOS Fluid Cloud,
   * OriginOS Atomic Island) plus Android 16+ Live Update promotion flags.
   */
  private fun buildOemLiveExtras(args: ShowReadingProgressArgs, pct: Int): Bundle {
    val extras = Bundle()
    val oem = ReadingProgressActionReceiver.detectOem()
    val pill = args.compactPillText.ifBlank { "RtMaga · $pct%" }

    when (oem) {
      ReadingProgressActionReceiver.AndroidOem.HYPEROS -> {
        if (ReadingProgressActionReceiver.isHyperOs()) {
          val focusJson = JSONObject().apply {
            put("protocol", 1)
            put("ticker", pill)
            put("enableFloat", false)
            put("updatable", true)
            if (args.timeoutMs > 0L) {
              put("timeout", args.timeoutMs)
            }
            put(
              "baseInfo",
              JSONObject().apply {
                put("type", 1)
                put("title", args.title)
                put("content", args.progressLine)
                put("subTitle", pill)
              }
            )
            put(
              "island",
              JSONObject().apply {
                put("status", 1)
                put("title", pill)
                put("content", "$pct%")
                put("highlightColor", "#E11D48")
              }
            )
            put(
              "progressInfo",
              JSONObject().apply {
                put("progress", pct)
                put("colorProgress", "#E11D48")
                put("isCCW", false)
              }
            )
          }
          extras.putString("miui.focus.param", focusJson.toString())
          extras.putString("miui.focus.ticker", pill)
          extras.putBoolean("miui.enableFloat", false)
        }
      }
      ReadingProgressActionReceiver.AndroidOem.COLOROS -> {
        val capsuleJson = JSONObject().apply {
          put("capsuleTitle", pill)
          put("capsuleContent", args.progressLine)
          put("progress", pct)
          put("status", "reading")
        }
        extras.putBoolean("oplus.live_alerts.enabled", true)
        extras.putString("oplus.live_alerts.capsule_title", pill)
        extras.putString("oplus.live_alerts.capsule_text", pill)
        extras.putInt("oplus.live_alerts.progress", pct)
        extras.putString("oplus.notification.capsule.data", capsuleJson.toString())
      }
      ReadingProgressActionReceiver.AndroidOem.ORIGINOS -> {
        val islandJson = JSONObject().apply {
          put("capsuleText", pill)
          put("title", args.title)
          put("subText", args.progressLine)
          put("progress", pct)
        }
        extras.putBoolean("vivo.island.enable", true)
        extras.putString("vivo.island.capsule_text", pill)
        extras.putString("vivo.island.title", args.title)
        extras.putString("vivo.island.sub_text", args.progressLine)
        extras.putInt("vivo.island.progress", pct)
        extras.putString("vivo.island.param", islandJson.toString())
      }
      else -> Unit
    }

    if (Build.VERSION.SDK_INT >= 36) {
      extras.putBoolean(EXTRA_REQUEST_PROMOTED_ONGOING_KEY, true)
      extras.putString(EXTRA_SHORT_CRITICAL_TEXT_KEY, pill)
    }
    return extras
  }

  private fun buildPublicLockscreenNotification(
    args: ShowReadingProgressArgs,
    contentPendingIntent: PendingIntent,
  ): Notification {
    val publicTitle = args.publicTitle.ifBlank { "Reading in progress" }
    val publicSubtitle = args.publicSubtitle.ifBlank { "Tap to resume" }
    return NotificationCompat.Builder(activity, ReadingProgressActionReceiver.CHANNEL_ID)
      .setSmallIcon(R.mipmap.ic_launcher)
      .setContentTitle(publicTitle)
      .setContentText(publicSubtitle)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setCategory(NotificationCompat.CATEGORY_PROGRESS)
      .setSilent(true)
      .setOnlyAlertOnce(true)
      .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
      .setContentIntent(contentPendingIntent)
      .build()
  }

  /**
   * On Android 16+ (API 36+), builds a native Live Update notification attaching
   * `Notification.ProgressStyle`, `EXTRA_REQUEST_PROMOTED_ONGOING`, and `shortCriticalText`
   * via safe reflection so it compiles on compileSdk 37 and degrades gracefully if unavailable.
   */
  @SuppressLint("NewApi")
  private fun tryBuildAndroid16LiveUpdateNotification(
    args: ShowReadingProgressArgs,
    pct: Int,
    coverBitmap: Bitmap?,
    oemExtras: Bundle,
    contentPendingIntent: PendingIntent,
    primaryActionPendingIntent: PendingIntent,
    popupActionPendingIntent: PendingIntent?,
    deletePendingIntent: PendingIntent,
    publicVersion: Notification?,
  ): Notification? {
    if (Build.VERSION.SDK_INT < 36) return null
    return try {
      val builder = Notification.Builder(activity, ReadingProgressActionReceiver.CHANNEL_ID)
        .setSmallIcon(R.mipmap.ic_launcher)
        .setContentTitle(args.title)
        .setContentText(args.progressLine)
        .setSubText(args.compactPillText)
        .setCategory(Notification.CATEGORY_PROGRESS)
        .setOnlyAlertOnce(true)
        .setOngoing(args.isActiveReading)
        .setAutoCancel(!args.isActiveReading)
        .setVisibility(
          if (args.privacyActive) Notification.VISIBILITY_PRIVATE else Notification.VISIBILITY_PUBLIC
        )
        .setContentIntent(contentPendingIntent)
        .setDeleteIntent(deletePendingIntent)
        .setExtras(oemExtras)

      if (coverBitmap != null && !args.privacyActive) {
        builder.setLargeIcon(coverBitmap)
      }
      if (publicVersion != null) {
        builder.setPublicVersion(publicVersion)
      }
      if (args.timeoutMs > 0L) {
        builder.setTimeoutAfter(args.timeoutMs)
      }

      val primaryAction = Notification.Action.Builder(
        null as Icon?,
        args.primaryActionLabel.ifBlank { "Continue Reading" },
        primaryActionPendingIntent
      ).build()
      builder.addAction(primaryAction)

      if (popupActionPendingIntent != null) {
        val popupAction = Notification.Action.Builder(
          null as Icon?,
          args.openPopupLabel.ifBlank { "Open Pop-up" },
          popupActionPendingIntent
        ).build()
        builder.addAction(popupAction)
      }

      // Attach Android 16+ shortCriticalText capsule label reflectively.
      runCatching {
        val setShort = Notification.Builder::class.java.getMethod(
          "setShortCriticalText",
          CharSequence::class.java
        )
        setShort.invoke(builder, args.compactPillText.ifBlank { "RtMaga · $pct%" })
      }

      // Attach Android 16+ Notification.ProgressStyle reflectively when present on platform SDK.
      val styleClass = Class.forName("android.app.Notification\$ProgressStyle")
      val progressStyle = styleClass.getDeclaredConstructor().newInstance()
      runCatching {
        styleClass.getMethod("setProgress", Int::class.javaPrimitiveType)
          .invoke(progressStyle, pct)
      }
      runCatching {
        styleClass.getMethod("setStyledByProgress", Boolean::class.javaPrimitiveType)
          .invoke(progressStyle, true)
      }
      if (progressStyle is Notification.Style) {
        builder.setStyle(progressStyle)
      } else {
        builder.setProgress(100, pct, false)
      }

      builder.build()
    } catch (_: Throwable) {
      null
    }
  }

  @SuppressLint("MissingPermission")
  @Command
  fun showReadingProgress(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(ShowReadingProgressArgs::class.java)
      ensureSilentChannel(args.channelName, args.channelDescription)

      if (!hasNotificationPermission()) {
        val res = JSObject()
        res.put("shown", false)
        res.put("popupActionIncluded", false)
        res.put("strategy", "permission_denied")
        invoke.resolve(res)
        return
      }

      if (args.mangaId <= 0L || args.targetChapterUrl.isBlank()) {
        val res = JSObject()
        res.put("shown", false)
        res.put("popupActionIncluded", false)
        res.put("strategy", "invalid_target")
        invoke.resolve(res)
        return
      }

      val strategy = ReadingProgressActionReceiver.resolvePopupStrategy(activity)
      val pct = args.progressPercent.coerceIn(0, 100)

      ioExecutor.execute {
        try {
          // Privacy Mode strictly omits unblurred cover thumbnails.
          val coverBitmap = if (args.privacyActive) null else decodeDownscaledCover(args.coverPath)
          val pendingFlags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
          val contentNonce = UUID.randomUUID().toString()
          val actionNonce = UUID.randomUUID().toString()
          val popupNonce = UUID.randomUUID().toString()

          val contentIntent = ReadingProgressActionReceiver.buildMainActivityDeepLinkIntent(
            context = activity,
            mangaId = args.mangaId,
            chapterUrl = args.targetChapterUrl,
            pageIndex = args.targetPageIndex,
            scrollRatio = args.targetScrollRatio,
            actionKind = args.primaryActionKind,
            openPopup = false,
            nonce = contentNonce,
          )
          val contentPending = PendingIntent.getActivity(
            activity,
            REQ_CONTENT,
            contentIntent,
            pendingFlags
          )

          // Android 12+ (API 31+) blocks activity starts from BroadcastReceiver trampolines:
          // launch MainActivity directly with ActivityOptions on API 31+, and route through
          // ReadingProgressActionReceiver on API 24-30 for runtime tiered fallback.
          val primaryPending = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            val primaryIntent = ReadingProgressActionReceiver.buildMainActivityDeepLinkIntent(
              context = activity,
              mangaId = args.mangaId,
              chapterUrl = args.targetChapterUrl,
              pageIndex = args.targetPageIndex,
              scrollRatio = args.targetScrollRatio,
              actionKind = args.primaryActionKind,
              openPopup = false,
              nonce = actionNonce,
            )
            PendingIntent.getActivity(activity, REQ_PRIMARY_ACTION, primaryIntent, pendingFlags)
          } else {
            val primaryBroadcast = ReadingProgressActionReceiver.buildReceiverBroadcastIntent(
              context = activity,
              action = ReadingProgressActionReceiver.ACTION_RESUME_OR_NEXT,
              mangaId = args.mangaId,
              chapterUrl = args.targetChapterUrl,
              pageIndex = args.targetPageIndex,
              scrollRatio = args.targetScrollRatio,
              actionKind = args.primaryActionKind,
              openPopup = false,
              nonce = actionNonce,
            )
            PendingIntent.getBroadcast(activity, REQ_PRIMARY_ACTION, primaryBroadcast, pendingFlags)
          }

          val popupPending: PendingIntent? =
            if (strategy == ReadingProgressActionReceiver.PopupStrategy.UNSUPPORTED) {
              null
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
              val popupBase = ReadingProgressActionReceiver.buildMainActivityDeepLinkIntent(
                context = activity,
                mangaId = args.mangaId,
                chapterUrl = args.targetChapterUrl,
                pageIndex = args.targetPageIndex,
                scrollRatio = args.targetScrollRatio,
                actionKind = args.primaryActionKind,
                openPopup = true,
                nonce = popupNonce,
              )
              val (popupIntent, popupBundle) =
                ReadingProgressActionReceiver.buildAdaptivePopupLaunch(activity, strategy, popupBase)
              PendingIntent.getActivity(
                activity,
                REQ_POPUP_ACTION,
                popupIntent,
                pendingFlags,
                popupBundle
              )
            } else {
              val popupBroadcast = ReadingProgressActionReceiver.buildReceiverBroadcastIntent(
                context = activity,
                action = ReadingProgressActionReceiver.ACTION_OPEN_POPUP,
                mangaId = args.mangaId,
                chapterUrl = args.targetChapterUrl,
                pageIndex = args.targetPageIndex,
                scrollRatio = args.targetScrollRatio,
                actionKind = args.primaryActionKind,
                openPopup = true,
                nonce = popupNonce,
              )
              PendingIntent.getBroadcast(activity, REQ_POPUP_ACTION, popupBroadcast, pendingFlags)
            }

          val deleteBroadcast = Intent(activity, ReadingProgressActionReceiver::class.java).apply {
            setAction(ReadingProgressActionReceiver.ACTION_DISMISS)
          }
          val deletePending = PendingIntent.getBroadcast(
            activity,
            REQ_SWIPE_DISMISS,
            deleteBroadcast,
            pendingFlags
          )

          val oemExtras = buildOemLiveExtras(args, pct)
          val publicVersion = if (args.privacyActive) {
            buildPublicLockscreenNotification(args, contentPending)
          } else {
            null
          }

          val notification = tryBuildAndroid16LiveUpdateNotification(
            args = args,
            pct = pct,
            coverBitmap = coverBitmap,
            oemExtras = oemExtras,
            contentPendingIntent = contentPending,
            primaryActionPendingIntent = primaryPending,
            popupActionPendingIntent = popupPending,
            deletePendingIntent = deletePending,
            publicVersion = publicVersion,
          ) ?: run {
            val builder = NotificationCompat.Builder(
              activity,
              ReadingProgressActionReceiver.CHANNEL_ID
            )
              .setSmallIcon(R.mipmap.ic_launcher)
              .setContentTitle(args.title)
              .setContentText(args.progressLine)
              .setSubText(args.compactPillText)
              .setPriority(NotificationCompat.PRIORITY_LOW)
              .setCategory(NotificationCompat.CATEGORY_PROGRESS)
              .setSilent(true)
              .setOnlyAlertOnce(true)
              .setOngoing(args.isActiveReading)
              .setAutoCancel(!args.isActiveReading)
              .setProgress(100, pct, false)
              .setVisibility(
                if (args.privacyActive) {
                  NotificationCompat.VISIBILITY_PRIVATE
                } else {
                  NotificationCompat.VISIBILITY_PUBLIC
                }
              )
              .setContentIntent(contentPending)
              .setDeleteIntent(deletePending)
              .addExtras(oemExtras)

            if (coverBitmap != null && !args.privacyActive) {
              builder.setLargeIcon(coverBitmap)
            }
            if (publicVersion != null) {
              builder.setPublicVersion(publicVersion)
            }
            if (args.timeoutMs > 0L) {
              builder.setTimeoutAfter(args.timeoutMs)
            }

            builder.addAction(
              0,
              args.primaryActionLabel.ifBlank { "Continue Reading" },
              primaryPending
            )
            if (popupPending != null) {
              builder.addAction(
                0,
                args.openPopupLabel.ifBlank { "Open Pop-up" },
                popupPending
              )
            }
            builder.build()
          }

          NotificationManagerCompat.from(activity)
            .notify(ReadingProgressActionReceiver.NOTIFICATION_ID, notification)

          // Belt-and-suspenders Handler + inexact AlarmManager fallback auto-dismissal
          // (guarantees inactivity timeout on API 24-25 and OEMs ignoring setTimeoutAfter).
          scheduleFallbackDismiss(activity, args.timeoutMs)

          val res = JSObject()
          res.put("shown", true)
          res.put("popupActionIncluded", popupPending != null)
          res.put("strategy", strategy.wireName)
          invoke.resolve(res)
        } catch (ex: Exception) {
          invoke.reject(ex.message ?: ex.toString())
        }
      }
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun dismissReadingProgress(invoke: Invoke) {
    try {
      cancelScheduledDismiss(activity)
      NotificationManagerCompat.from(activity)
        .cancel(ReadingProgressActionReceiver.NOTIFICATION_ID)
      val res = JSObject()
      res.put("dismissed", true)
      invoke.resolve(res)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }

  @Command
  fun takePendingDeepLink(invoke: Invoke) {
    try {
      val taken = synchronized(stateLock) {
        val current = pendingDeepLink
        if (current != null) {
          pendingDeepLink = null
          current
        } else {
          val fromLaunch = ReadingProgressActionReceiver.extractDeepLinkJson(activity.intent)
          if (fromLaunch != null) {
            ReadingProgressActionReceiver.clearDeepLinkExtras(activity.intent)
          }
          fromLaunch
        }
      }

      val res = JSObject()
      if (taken != null) {
        res.put("action", JSObject(taken.toString()))
      } else {
        res.put("action", JSONObject.NULL)
      }
      invoke.resolve(res)
    } catch (ex: Exception) {
      invoke.reject(ex.message ?: ex.toString())
    }
  }
}
