package com.rtmaga.reader

import android.app.Activity
import android.app.ActivityManager
import android.app.ActivityOptions
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.annotation.Keep
import androidx.core.app.NotificationManagerCompat
import java.util.UUID
import org.json.JSONObject

/**
 * Handles reading-progress notification actions, inactivity timeout auto-dismissal,
 * and OS-adaptive floating / freeform / split-screen launch strategy selection.
 */
@Keep
class ReadingProgressActionReceiver : BroadcastReceiver() {
  enum class AndroidOem {
    HYPEROS,
    COLOROS,
    ORIGINOS,
    ONEUI,
    AOSP,
  }

  enum class PopupStrategy(val wireName: String) {
    HYPEROS_FREEFORM("hyperos_freeform"),
    COLOROS_FREEFORM("coloros_freeform"),
    ORIGINOS_FREEFORM("originos_freeform"),
    ONEUI_FREEFORM("oneui_freeform"),
    AOSP_SPLIT_SCREEN("aosp_split_screen"),
    UNSUPPORTED("unsupported"),
  }

  companion object {
    const val CHANNEL_ID = "rtmaga_reading_progress"
    const val NOTIFICATION_ID = 2042

    const val ACTION_RESUME_OR_NEXT = "com.rtmaga.reader.action.READING_RESUME"
    const val ACTION_OPEN_POPUP = "com.rtmaga.reader.action.READING_OPEN_POPUP"
    const val ACTION_TIMEOUT_DISMISS = "com.rtmaga.reader.action.READING_TIMEOUT_DISMISS"
    const val ACTION_DISMISS = "com.rtmaga.reader.action.READING_DISMISS"

    const val EXTRA_MANGA_ID = "com.rtmaga.reader.extra.MANGA_ID"
    const val EXTRA_CHAPTER_URL = "com.rtmaga.reader.extra.CHAPTER_URL"
    const val EXTRA_PAGE_INDEX = "com.rtmaga.reader.extra.PAGE_INDEX"
    const val EXTRA_SCROLL_RATIO = "com.rtmaga.reader.extra.SCROLL_RATIO"
    const val EXTRA_ACTION_KIND = "com.rtmaga.reader.extra.ACTION_KIND"
    const val EXTRA_OPEN_POPUP = "com.rtmaga.reader.extra.OPEN_POPUP"
    const val EXTRA_NONCE = "com.rtmaga.reader.extra.NONCE"

    private const val WINDOWING_MODE_FREEFORM = 5

    fun getSystemProperty(key: String): String? {
      return try {
        val cls = Class.forName("android.os.SystemProperties")
        val getMethod = cls.getMethod("get", String::class.java, String::class.java)
        (getMethod.invoke(null, key, "") as? String)?.takeIf { it.isNotBlank() }
      } catch (_: Throwable) {
        null
      }
    }

    fun isHyperOs(): Boolean {
      return !getSystemProperty("ro.mi.os.version.name").isNullOrBlank()
    }

    fun detectOem(): AndroidOem {
      val manu = (Build.MANUFACTURER ?: "").lowercase()
      val brand = (Build.BRAND ?: "").lowercase()

      if (isHyperOs() ||
        !getSystemProperty("ro.miui.ui.version.name").isNullOrBlank() ||
        manu.contains("xiaomi") ||
        brand.contains("redmi") ||
        brand.contains("poco")
      ) {
        return AndroidOem.HYPEROS
      }
      if (!getSystemProperty("ro.build.version.oplusrom").isNullOrBlank() ||
        manu.contains("oppo") ||
        brand.contains("oneplus") ||
        brand.contains("realme")
      ) {
        return AndroidOem.COLOROS
      }
      if (!getSystemProperty("ro.vivo.os.version").isNullOrBlank() ||
        manu.contains("vivo") ||
        brand.contains("iqoo")
      ) {
        return AndroidOem.ORIGINOS
      }
      if (manu.contains("samsung") || !getSystemProperty("ro.build.version.oneui").isNullOrBlank()) {
        return AndroidOem.ONEUI
      }
      return AndroidOem.AOSP
    }

    private fun querySupportsMultiWindowReflective(context: Context): Boolean? {
      return try {
        val atmClass = Class.forName("android.app.ActivityTaskManager")
        val method = atmClass.getMethod("supportsMultiWindow", Context::class.java)
        method.invoke(null, context) as? Boolean
      } catch (_: Throwable) {
        null
      }
    }

    /**
     * Resolves the best floating/pop-up or split-screen launch strategy supported by the host OS.
     * Returns [PopupStrategy.UNSUPPORTED] on restricted / low-RAM / TV / Watch / Auto environments
     * so the notification cleanly omits the `Open Pop-up` action.
     */
    fun resolvePopupStrategy(context: Context): PopupStrategy {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.N) {
        return PopupStrategy.UNSUPPORTED
      }

      val pm = context.packageManager
      if (pm.hasSystemFeature(PackageManager.FEATURE_LEANBACK) ||
        pm.hasSystemFeature(PackageManager.FEATURE_WATCH) ||
        pm.hasSystemFeature(PackageManager.FEATURE_AUTOMOTIVE)
      ) {
        return PopupStrategy.UNSUPPORTED
      }

      val am = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
      if (am?.isLowRamDevice == true) {
        return PopupStrategy.UNSUPPORTED
      }

      val supportsMultiWindow = querySupportsMultiWindowReflective(context)
      if (supportsMultiWindow == false) {
        return PopupStrategy.UNSUPPORTED
      }

      return when (detectOem()) {
        AndroidOem.HYPEROS -> PopupStrategy.HYPEROS_FREEFORM
        AndroidOem.COLOROS -> PopupStrategy.COLOROS_FREEFORM
        AndroidOem.ORIGINOS -> PopupStrategy.ORIGINOS_FREEFORM
        AndroidOem.ONEUI -> PopupStrategy.ONEUI_FREEFORM
        AndroidOem.AOSP -> {
          val hasFreeformFeature =
            pm.hasSystemFeature(PackageManager.FEATURE_FREEFORM_WINDOW_MANAGEMENT)
          val hasSecondaryDisplayFeature =
            Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
              pm.hasSystemFeature(PackageManager.FEATURE_ACTIVITIES_ON_SECONDARY_DISPLAYS)
          val inMultiWindow = (context as? Activity)?.isInMultiWindowMode == true
          val globalFreeform = runCatching {
            Settings.Global.getInt(context.contentResolver, "enable_freeform_support", 0) == 1
          }.getOrDefault(false)
          val forceResizable = runCatching {
            Settings.Global.getInt(context.contentResolver, "force_resizable_activities", 0) == 1
          }.getOrDefault(false)

          if (hasFreeformFeature ||
            hasSecondaryDisplayFeature ||
            inMultiWindow ||
            globalFreeform ||
            forceResizable ||
            supportsMultiWindow == true
          ) {
            PopupStrategy.AOSP_SPLIT_SCREEN
          } else {
            PopupStrategy.UNSUPPORTED
          }
        }
      }
    }

    fun computeFreeformBounds(context: Context): Rect {
      val dm = context.resources.displayMetrics
      val screenW = dm.widthPixels.coerceAtLeast(360)
      val screenH = dm.heightPixels.coerceAtLeast(640)
      val density = dm.density.coerceAtLeast(1f)

      val minW = (300f * density).toInt().coerceAtMost(screenW)
      val minH = (420f * density).toInt().coerceAtMost(screenH)
      val targetW = (minOf(screenW, screenH) * 0.80f).toInt().coerceIn(minW, screenW)
      val targetH = (maxOf(screenW, screenH) * 0.62f).toInt().coerceIn(minH, screenH)

      val left = ((screenW - targetW) / 2).coerceAtLeast(0)
      val top = ((screenH - targetH) / 4).coerceAtLeast(0)
      return Rect(left, top, left + targetW, top + targetH)
    }

    fun buildMainActivityDeepLinkIntent(
      context: Context,
      mangaId: Long,
      chapterUrl: String,
      pageIndex: Int,
      scrollRatio: Double,
      actionKind: String,
      openPopup: Boolean,
      nonce: String = UUID.randomUUID().toString(),
    ): Intent {
      return Intent(context, MainActivity::class.java).apply {
        setAction(if (openPopup) ACTION_OPEN_POPUP else ACTION_RESUME_OR_NEXT)
        addFlags(
          Intent.FLAG_ACTIVITY_NEW_TASK or
            Intent.FLAG_ACTIVITY_SINGLE_TOP or
            Intent.FLAG_ACTIVITY_CLEAR_TOP
        )
        putExtra(EXTRA_MANGA_ID, mangaId)
        putExtra(EXTRA_CHAPTER_URL, chapterUrl)
        putExtra(EXTRA_PAGE_INDEX, pageIndex)
        putExtra(EXTRA_SCROLL_RATIO, scrollRatio)
        putExtra(EXTRA_ACTION_KIND, actionKind)
        putExtra(EXTRA_OPEN_POPUP, openPopup)
        putExtra(EXTRA_NONCE, nonce)
      }
    }

    fun buildReceiverBroadcastIntent(
      context: Context,
      action: String,
      mangaId: Long,
      chapterUrl: String,
      pageIndex: Int,
      scrollRatio: Double,
      actionKind: String,
      openPopup: Boolean,
      nonce: String = UUID.randomUUID().toString(),
    ): Intent {
      return Intent(context, ReadingProgressActionReceiver::class.java).apply {
        setAction(action)
        putExtra(EXTRA_MANGA_ID, mangaId)
        putExtra(EXTRA_CHAPTER_URL, chapterUrl)
        putExtra(EXTRA_PAGE_INDEX, pageIndex)
        putExtra(EXTRA_SCROLL_RATIO, scrollRatio)
        putExtra(EXTRA_ACTION_KIND, actionKind)
        putExtra(EXTRA_OPEN_POPUP, openPopup)
        putExtra(EXTRA_NONCE, nonce)
      }
    }

    private fun createFreeformActivityOptions(bounds: Rect): ActivityOptions {
      val opts = ActivityOptions.makeBasic()
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
        opts.setLaunchBounds(bounds)
      }
      runCatching {
        val setMode = ActivityOptions::class.java.getMethod(
          "setLaunchWindowingMode",
          Int::class.javaPrimitiveType
        )
        setMode.invoke(opts, WINDOWING_MODE_FREEFORM)
      }
      return opts
    }

    /**
     * Attaches OEM-specific freeform windowing extras and `ActivityOptions` bounds, or falls back
     * to standard Android split-screen (`FLAG_ACTIVITY_LAUNCH_ADJACENT`).
     */
    fun buildAdaptivePopupLaunch(
      context: Context,
      strategy: PopupStrategy,
      baseIntent: Intent,
    ): Pair<Intent, Bundle?> {
      val intent = Intent(baseIntent)
      val bounds = computeFreeformBounds(context)

      return when (strategy) {
        PopupStrategy.HYPEROS_FREEFORM -> {
          intent.putExtra("miui.intent.extra.WINDOW_MODE", 1)
          intent.putExtra("miui.intent.extra.FREEFORM_MODE", true)
          intent.putExtra("android.intent.extra.WINDOWING_MODE", WINDOWING_MODE_FREEFORM)
          intent to createFreeformActivityOptions(bounds).toBundle()
        }
        PopupStrategy.COLOROS_FREEFORM -> {
          intent.putExtra("oplus_freeform_launch", true)
          intent.putExtra("com.oplus.zoomwindow.EXTRA_LAUNCH_MODE", 1)
          intent.putExtra("extra_launch_from", "notification")
          intent.putExtra("android.intent.extra.WINDOWING_MODE", WINDOWING_MODE_FREEFORM)
          intent to createFreeformActivityOptions(bounds).toBundle()
        }
        PopupStrategy.ORIGINOS_FREEFORM -> {
          intent.putExtra("vivo_freeform_launch", true)
          intent.putExtra("is_vivo_freeform_launch", true)
          intent.putExtra("android.intent.extra.FREEFORM", true)
          intent.putExtra("android.intent.extra.WINDOWING_MODE", WINDOWING_MODE_FREEFORM)
          intent to createFreeformActivityOptions(bounds).toBundle()
        }
        PopupStrategy.ONEUI_FREEFORM -> {
          intent.putExtra("com.samsung.android.multiwindow.LAUNCH_WINDOWING_MODE", WINDOWING_MODE_FREEFORM)
          intent.putExtra("com.samsung.android.multiwindow.FREEFORM_BOUNDS", bounds)
          intent.putExtra("android.intent.extra.WINDOWING_MODE", WINDOWING_MODE_FREEFORM)
          intent to createFreeformActivityOptions(bounds).toBundle()
        }
        PopupStrategy.AOSP_SPLIT_SCREEN -> {
          intent.addFlags(Intent.FLAG_ACTIVITY_LAUNCH_ADJACENT or Intent.FLAG_ACTIVITY_NEW_TASK)
          intent to null
        }
        PopupStrategy.UNSUPPORTED -> intent to null
      }
    }

    /**
     * Parses reading deep-link extras from an incoming notification/activity [Intent].
     */
    fun extractDeepLinkJson(intent: Intent?): JSONObject? {
      if (intent == null) return null
      val mangaId = intent.getLongExtra(EXTRA_MANGA_ID, 0L)
      val chapterUrl = intent.getStringExtra(EXTRA_CHAPTER_URL)?.trim().orEmpty()
      if (mangaId <= 0L || chapterUrl.isEmpty()) return null

      val pageIndex = intent.getIntExtra(EXTRA_PAGE_INDEX, 0).coerceAtLeast(0)
      val scrollRatio = intent.getDoubleExtra(EXTRA_SCROLL_RATIO, 0.0).coerceIn(0.0, 1.0)
      val actionKind = when (intent.getStringExtra(EXTRA_ACTION_KIND)) {
        "next_chapter" -> "next_chapter"
        else -> "continue"
      }
      val openPopup = intent.getBooleanExtra(EXTRA_OPEN_POPUP, false)
      val nonce = intent.getStringExtra(EXTRA_NONCE)?.takeIf { it.isNotBlank() }
        ?: UUID.randomUUID().toString()

      return JSONObject().apply {
        put("nonce", nonce)
        put("mangaId", mangaId)
        put("chapterUrl", chapterUrl)
        put("pageIndex", pageIndex)
        put("scrollRatio", scrollRatio)
        put("actionKind", actionKind)
        put("openedInPopup", openPopup)
      }
    }

    fun clearDeepLinkExtras(intent: Intent?) {
      if (intent == null) return
      intent.removeExtra(EXTRA_MANGA_ID)
      intent.removeExtra(EXTRA_CHAPTER_URL)
      intent.removeExtra(EXTRA_PAGE_INDEX)
      intent.removeExtra(EXTRA_SCROLL_RATIO)
      intent.removeExtra(EXTRA_ACTION_KIND)
      intent.removeExtra(EXTRA_OPEN_POPUP)
      intent.removeExtra(EXTRA_NONCE)
    }

    /**
     * Tiered runtime launch fallback for broadcast-driven pop-up activation:
     * 1) OEM freeform windowing mode + launch bounds
     * 2) Android split-screen (`FLAG_ACTIVITY_LAUNCH_ADJACENT | FLAG_ACTIVITY_NEW_TASK`)
     * 3) Standard MainActivity resume so the user is never dropped.
     */
    fun launchAdaptivePopupWithFallback(context: Context, baseIntent: Intent) {
      val strategy = resolvePopupStrategy(context)
      if (strategy != PopupStrategy.UNSUPPORTED && strategy != PopupStrategy.AOSP_SPLIT_SCREEN) {
        val (freeformIntent, optionsBundle) = buildAdaptivePopupLaunch(context, strategy, baseIntent)
        val launched = runCatching {
          context.startActivity(freeformIntent, optionsBundle)
          true
        }.getOrDefault(false)
        if (launched) return
      }

      if (strategy != PopupStrategy.UNSUPPORTED) {
        val (splitIntent, _) = buildAdaptivePopupLaunch(
          context,
          PopupStrategy.AOSP_SPLIT_SCREEN,
          baseIntent
        )
        val splitLaunched = runCatching {
          context.startActivity(splitIntent)
          true
        }.getOrDefault(false)
        if (splitLaunched) return
      }

      runCatching {
        context.startActivity(baseIntent)
      }
    }
  }

  override fun onReceive(context: Context, intent: Intent?) {
    val action = intent?.action ?: return
    when (action) {
      ACTION_TIMEOUT_DISMISS, ACTION_DISMISS -> {
        ReadingProgressPlugin.cancelScheduledDismiss(context)
        runCatching {
          NotificationManagerCompat.from(context).cancel(NOTIFICATION_ID)
        }
      }
      ACTION_RESUME_OR_NEXT, ACTION_OPEN_POPUP -> {
        ReadingProgressPlugin.cancelScheduledDismiss(context)
        runCatching {
          NotificationManagerCompat.from(context).cancel(NOTIFICATION_ID)
        }

        val deepLink = extractDeepLinkJson(intent) ?: return
        ReadingProgressPlugin.storePendingDeepLink(deepLink)

        val mainIntent = buildMainActivityDeepLinkIntent(
          context = context,
          mangaId = deepLink.optLong("mangaId", 0L),
          chapterUrl = deepLink.optString("chapterUrl", ""),
          pageIndex = deepLink.optInt("pageIndex", 0),
          scrollRatio = deepLink.optDouble("scrollRatio", 0.0),
          actionKind = deepLink.optString("actionKind", "continue"),
          openPopup = action == ACTION_OPEN_POPUP,
          nonce = deepLink.optString("nonce", UUID.randomUUID().toString()),
        )

        if (action == ACTION_OPEN_POPUP) {
          launchAdaptivePopupWithFallback(context, mainIntent)
        } else {
          runCatching {
            context.startActivity(mainIntent)
          }
        }
      }
    }
  }
}
