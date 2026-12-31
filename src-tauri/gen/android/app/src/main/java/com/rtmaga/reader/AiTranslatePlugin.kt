package com.rtmaga.reader

import android.app.Activity
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.graphics.Typeface
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.Build
import android.os.Process
import android.os.StatFs
import android.text.TextPaint
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.Text
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.TextRecognizer
import com.google.mlkit.vision.text.chinese.ChineseTextRecognizerOptions
import com.google.mlkit.vision.text.japanese.JapaneseTextRecognizerOptions
import com.google.mlkit.vision.text.korean.KoreanTextRecognizerOptions
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

@InvokeArg
class RunOcrArgs {
  var imagePath: String = ""
  var scriptHint: String = "auto"
}

@InvokeArg
class TranslateLocalNmtArgs {
  var packId: String = "mlkit_fast"
  var srcLang: String = "auto"
  var dstLang: String = "vi"
  var systemPrompt: String = ""
  var userPayload: String = ""
  var maxTokens: Int = 384
}

@InvokeArg
class ManageLocalNmtArgs {
  var action: String = "list"
  var packId: String = ""
  var wifiOnly: Boolean = true
}

@InvokeArg
class ManageLocalOcrArgs {
  var action: String = "list"
  var packId: String = "core"
  var wifiOnly: Boolean = true
}

@InvokeArg
class ManageLocalNerArgs {
  var action: String = "list"
  var wifiOnly: Boolean = true
}

@InvokeArg
class RunNerInferenceArgs {
  var inputIdsJson: String = "[]"
  var attentionMaskJson: String = "[]"
  var batchSize: Int = 0
  var seqLen: Int = 0
}

@InvokeArg
class BakeTranslatedImageArgs {
  var imagePath: String = ""
  var renderJson: String = "{}"
  var outPath: String = ""
}

private data class SampledColors(
  val bgHex: String,
  val fgHex: String,
  val uniform: Boolean,
  val bgR: Int,
  val bgG: Int,
  val bgB: Int,
)

@TauriPlugin
class AiTranslatePlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    private const val MAX_DIM_STANDARD = 1600
    private const val MAX_WIDTH_STRIP = 1440
    private const val STRIP_BAND_HEIGHT = 1800
    private const val STRIP_BAND_OVERLAP = 224
    private const val MAX_RESCUE_BLOCKS_PER_BAND = 2
    private const val MAX_UPSCALED_PIXELS = 4_000_000L
    private const val MIN_NMT_FREE_BYTES = 80L * 1024L * 1024L

    private val ocrExecutor = Executors.newFixedThreadPool(3) { runnable ->
      Thread(
        {
          runCatching { Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND) }
          runnable.run()
        },
        "rtmaga-ai-ocr",
      ).apply { isDaemon = true }
    }
    private val nmtExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(
        {
          runCatching { Process.setThreadPriority(Process.THREAD_PRIORITY_BACKGROUND) }
          runnable.run()
        },
        "rtmaga-ai-nmt",
      ).apply { isDaemon = true }
    }
    private val ppOcrLock = Any()
    private val modelExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-ai-model").apply { isDaemon = true }
    }
    private val nerExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-ai-ner").apply { isDaemon = true }
    }
    private val nerDispatchExecutor = Executors.newSingleThreadExecutor { runnable ->
      Thread(runnable, "rtmaga-ai-ner-dispatch").apply { isDaemon = true }
    }
    private const val NER_TIMEOUT_MS = 2_000L

    private val recognizerLock = Any()
    private val recognizers = mutableMapOf<String, TextRecognizer>()

    fun releaseOcrAndNerSessions() {
      synchronized(recognizerLock) {
        recognizers.values.forEach { rec -> runCatching { rec.close() } }
        recognizers.clear()
      }
      runCatching { PpOcrEngine.releaseAll() }
      runCatching { NerEngine.releaseAll() }
    }

    fun onTrimMemory() {
      releaseOcrAndNerSessions()
      runCatching { MlKitFastTranslator.releaseAll() }
      runCatching { LocalQwenNmtEngine.releaseCachedEngineAsync() }
    }
  }

  private fun getRecognizer(script: String): TextRecognizer {
    synchronized(recognizerLock) {
      recognizers[script]?.let { return it }
      if (recognizers.size >= 2) {
        val oldestKey = recognizers.keys.firstOrNull { it != script }
        if (oldestKey != null) {
          runCatching { recognizers.remove(oldestKey)?.close() }
        }
      }
      val created = when (script) {
        "japanese" -> TextRecognition.getClient(JapaneseTextRecognizerOptions.Builder().build())
        "chinese" -> TextRecognition.getClient(ChineseTextRecognizerOptions.Builder().build())
        "korean" -> TextRecognition.getClient(KoreanTextRecognizerOptions.Builder().build())
        else -> TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
      }
      recognizers[script] = created
      return created
    }
  }

  private fun normalizeScriptHint(hint: String): String {
    return when (hint.trim().lowercase(Locale.US)) {
      "ja", "japanese" -> "japanese"
      "zh", "zh-tw", "zh-cn", "chinese" -> "chinese"
      "ko", "korean" -> "korean"
      "en", "vi", "th", "ru", "fr", "es", "de", "id", "latin" -> "latin"
      else -> "auto"
    }
  }

  private fun isGmsAvailable(): Boolean {
    return runCatching {
      GoogleApiAvailability.getInstance()
        .isGooglePlayServicesAvailable(activity.applicationContext) == ConnectionResult.SUCCESS
    }.getOrDefault(false)
  }

  private fun buildNmtStatusJson(snap: LocalNmtStatusSnapshot): JSObject {
    val arr = JSArray()
    snap.downloadedPacks.forEach { arr.put(it) }
    val ret = JSObject()
    ret.put("downloadedPacks", arr)
    if (snap.downloadingPackId != null) {
      ret.put("downloadingPackId", snap.downloadingPackId)
    }
    ret.put("phase", snap.phase)
    ret.put("progressPercent", snap.progressPercent)
    ret.put("downloadedBytes", snap.downloadedBytes)
    ret.put("totalBytes", snap.totalBytes)
    if (snap.error != null) {
      ret.put("error", snap.error)
    }
    ret.put("deviceTotalRamMb", snap.deviceTotalRamMb)
    ret.put("availableStorageMb", snap.availableStorageMb)
    return ret
  }

  @Command
  fun releaseAiResources(invoke: Invoke) {
    modelExecutor.execute {
      runCatching { releaseOcrAndNerSessions() }
      runCatching { LocalQwenNmtEngine.releaseAll() }
      invoke.resolve(JSObject().apply { put("ok", true) })
    }
  }

  @Command
  fun cancelLocalNmt(invoke: Invoke) {
    runCatching { LocalQwenNmtEngine.cancelActiveTranslation() }
    invoke.resolve(JSObject().apply { put("ok", true) })
  }

  @Command
  fun checkAiCapabilities(invoke: Invoke) {
    modelExecutor.execute {
      runCatching {
        val ctx = activity.applicationContext
        val gms = isGmsAvailable()
        val nmtSnap = LocalQwenNmtEngine.statusSnapshot(ctx)
        val ocrPacks = runCatching { PpOcrEngine.listDownloadedPacks(ctx) }
          .getOrDefault(emptyList())
        val nerReady = runCatching { NerEngine.isReady(ctx) }
          .getOrDefault(false)
        val nerTokenizerPath = runCatching { NerEngine.tokenizerPathIfReady(ctx) }
          .getOrNull()
        val nmtArr = JSArray()
        nmtSnap.downloadedPacks.forEach { nmtArr.put(it) }
        val ocrArr = JSArray()
        ocrPacks.forEach { ocrArr.put(it) }
        val ret = JSObject()
        ret.put("gmsAvailable", gms)
        ret.put("downloadedNmtPacks", nmtArr)
        if (nmtSnap.downloadingPackId != null) {
          ret.put("downloadingNmtPackId", nmtSnap.downloadingPackId)
        }
        ret.put("nmtDownloadPhase", nmtSnap.phase)
        ret.put("nmtDownloadProgress", nmtSnap.progressPercent)
        ret.put("nmtDownloadedBytes", nmtSnap.downloadedBytes)
        ret.put("nmtTotalBytes", nmtSnap.totalBytes)
        if (nmtSnap.error != null) {
          ret.put("nmtDownloadError", nmtSnap.error)
        }
        ret.put("deviceTotalRamMb", nmtSnap.deviceTotalRamMb)
        ret.put("availableStorageMb", nmtSnap.availableStorageMb)
        ret.put("downloadedOcrPacks", ocrArr)
        ret.put("activeOcrEngine", if (ocrPacks.contains("core")) "ppocr_v6" else "mlkit")
        ret.put("nerModelReady", nerReady)
        if (nerTokenizerPath != null) {
          ret.put("nerTokenizerPath", nerTokenizerPath)
        }
        invoke.resolve(ret)
      }.onFailure { err ->
        invoke.reject(err.message ?: "failed to check AI capabilities")
      }
    }
  }

  @Command
  fun manageLocalOcrModel(invoke: Invoke) {
    val args = invoke.parseArgs(ManageLocalOcrArgs::class.java)
    modelExecutor.execute {
      try {
        val ctx = activity.applicationContext
        val packs = when (args.action.trim().lowercase(Locale.US)) {
          "download" -> {
            val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            val caps = cm?.activeNetwork?.let { cm.getNetworkCapabilities(it) }
            val hasInternet = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            if (!hasInternet) {
              invoke.reject("MODEL_DOWNLOAD_OFFLINE: no active internet connection")
              return@execute
            }
            val isUnmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            if (args.wifiOnly && !isUnmetered) {
              invoke.reject("MODEL_DOWNLOAD_WIFI_REQUIRED: current network is metered; allow any network or connect to Wi-Fi")
              return@execute
            }
            val freeBytes = runCatching { StatFs(activity.filesDir.absolutePath).availableBytes }
              .getOrDefault(MIN_NMT_FREE_BYTES)
            if (freeBytes < MIN_NMT_FREE_BYTES) {
              invoke.reject("INSUFFICIENT_STORAGE: need at least 80 MB free to download offline model")
              return@execute
            }
            PpOcrEngine.downloadPack(ctx, args.packId)
          }
          "delete" -> PpOcrEngine.deletePack(ctx, args.packId)
          else -> PpOcrEngine.listDownloadedPacks(ctx)
        }
        val arr = JSArray()
        packs.forEach { arr.put(it) }
        val ret = JSObject()
        ret.put("downloadedPacks", arr)
        ret.put("activeOcrEngine", if (packs.contains("core")) "ppocr_v6" else "mlkit")
        invoke.resolve(ret)
      } catch (err: Exception) {
        invoke.reject(err.message ?: "failed to manage local OCR pack")
      }
    }
  }

  @Command
  fun manageLocalNerModel(invoke: Invoke) {
    val args = invoke.parseArgs(ManageLocalNerArgs::class.java)
    modelExecutor.execute {
      try {
        val ctx = activity.applicationContext
        val ready = when (args.action.trim().lowercase(Locale.US)) {
          "download" -> {
            val cm = activity.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
            val caps = cm?.activeNetwork?.let { cm.getNetworkCapabilities(it) }
            val hasInternet = caps != null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
            if (!hasInternet) {
              invoke.reject("MODEL_DOWNLOAD_OFFLINE: no active internet connection")
              return@execute
            }
            val isUnmetered = caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            if (args.wifiOnly && !isUnmetered) {
              invoke.reject("MODEL_DOWNLOAD_WIFI_REQUIRED: current network is metered; allow any network or connect to Wi-Fi")
              return@execute
            }
            val freeBytes = runCatching { StatFs(activity.filesDir.absolutePath).availableBytes }
              .getOrDefault(MIN_NMT_FREE_BYTES)
            if (freeBytes < MIN_NMT_FREE_BYTES) {
              invoke.reject("INSUFFICIENT_STORAGE: need at least 80 MB free to download offline model")
              return@execute
            }
            NerEngine.downloadModel(ctx)
          }
          "delete" -> NerEngine.deleteModel(ctx)
          else -> NerEngine.isReady(ctx)
        }
        val ret = JSObject()
        ret.put("ready", ready)
        NerEngine.tokenizerPathIfReady(ctx)?.let { ret.put("tokenizerPath", it) }
        invoke.resolve(ret)
      } catch (err: Exception) {
        invoke.reject(err.message ?: "failed to manage local NER model")
      }
    }
  }

  @Command
  fun runNerInference(invoke: Invoke) {
    val args = invoke.parseArgs(RunNerInferenceArgs::class.java)
    nerDispatchExecutor.execute {
      try {
        val idsArr = JSONArray(args.inputIdsJson)
        val maskArr = JSONArray(args.attentionMaskJson)
        val ids = LongArray(idsArr.length()) { idx -> idsArr.getLong(idx) }
        val mask = LongArray(maskArr.length()) { idx -> maskArr.getLong(idx) }
        val ctx = activity.applicationContext
        val future = nerExecutor.submit<JSONObject> {
          NerEngine.runTokenInference(ctx, ids, mask, args.batchSize, args.seqLen)
        }
        val out = try {
          future.get(NER_TIMEOUT_MS, TimeUnit.MILLISECONDS)
        } catch (_: java.util.concurrent.TimeoutException) {
          future.cancel(true)
          invoke.reject("NER_TIMEOUT: exceeded 2000ms")
          return@execute
        }
        val ret = JSObject()
        ret.put("predictionsJson", out.toString())
        invoke.resolve(ret)
      } catch (err: Exception) {
        invoke.reject(err.message ?: "NER_INFERENCE_FAILED")
      }
    }
  }

  @Command
  fun runOcr(invoke: Invoke) {
    val args = invoke.parseArgs(RunOcrArgs::class.java)
    ocrExecutor.execute {
      var decoded: Bitmap? = null
      try {
        val file = File(args.imagePath)
        if (!file.isFile) {
          invoke.reject("IMAGE_NOT_FOUND")
          return@execute
        }
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        val origW = bounds.outWidth
        val origH = bounds.outHeight
        if (origW <= 0 || origH <= 0) {
          invoke.reject("IMAGE_DECODE_FAILED")
          return@execute
        }
        val isStrip = origH > origW * 2.5f
        val sampleSize = computeInSampleSize(origW, origH, isStrip)
        val decodeOpts = BitmapFactory.Options().apply {
          inSampleSize = sampleSize
          inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        decoded = BitmapFactory.decodeFile(file.absolutePath, decodeOpts)
        if (decoded == null) {
          invoke.reject("IMAGE_DECODE_FAILED")
          return@execute
        }

        val currentBmp = decoded!!
        val upscaleFactor = if (!isStrip && currentBmp.width < 960 && currentBmp.height < 1360) {
          val maxOrig = max(currentBmp.width, currentBmp.height).toFloat()
          min(1.5f, 1440f / maxOrig)
        } else if (isStrip && currentBmp.width < 800) {
          min(1.5f, MAX_WIDTH_STRIP.toFloat() / currentBmp.width.toFloat())
        } else {
          1.0f
        }
        if (upscaleFactor >= 1.20f) {
          val scaledW = (currentBmp.width * upscaleFactor).roundToInt().coerceAtLeast(1)
          val scaledH = (currentBmp.height * upscaleFactor).roundToInt().coerceAtLeast(1)
          if (scaledW.toLong() * scaledH.toLong() <= MAX_UPSCALED_PIXELS) {
            val upscaled = Bitmap.createScaledBitmap(currentBmp, scaledW, scaledH, true)
            if (upscaled !== currentBmp) {
              runCatching { decoded?.recycle() }
              decoded = upscaled
            }
          }
        }

        val activeBmp = decoded!!
        val scaleX = origW.toFloat() / activeBmp.width.toFloat()
        val scaleY = origH.toFloat() / activeBmp.height.toFloat()
        val rawHint = args.scriptHint.trim().lowercase(Locale.US)
        val hint = normalizeScriptHint(args.scriptHint)
        val ctx = activity.applicationContext
        val coreReady = PpOcrEngine.isCoreReady(ctx)
        val gmsReady = isGmsAvailable()
        val useKoreanMlKitInstead =
          (rawHint == "ko" || rawHint == "korean") && !PpOcrEngine.isPackReady(ctx, "ko") && gmsReady

        val (finalScript, blocksJson) = if (coreReady && !useKoreanMlKitInstead) {
          val mlKitLatinCrop: ((Bitmap) -> Pair<String, Float>?)? = if (gmsReady) {
            { cropBmp -> recognizeLatinCropWithMlKit(cropBmp) }
          } else {
            null
          }
          val res = synchronized(ppOcrLock) {
            PpOcrEngine.recognizePage(
              context = ctx,
              bitmap = activeBmp,
              rawHint = rawHint.ifEmpty { "auto" },
              scaleX = scaleX,
              scaleY = scaleY,
              isStrip = isStrip,
              sampleMeta = { bmp, rect ->
                val s = sampleBorderColors(bmp, rect)
                val lum = 0.2126f * s.bgR + 0.7152f * s.bgG + 0.0722f * s.bgB
                val bubble = detectBubbleInteriorRect(bmp, rect, s)
                BlockVisualMeta(s.bgHex, s.fgHex, s.uniform, lum, bubble)
              },
              mlKitLatinCrop = mlKitLatinCrop,
            )
          }
          res.script to res.blocks
        } else {
          val effectiveScript = if (hint == "auto") "japanese" else hint
          runOcrOnBitmap(
            bitmap = activeBmp,
            initialScript = effectiveScript,
            autoDetect = hint == "auto",
            scaleX = scaleX,
            scaleY = scaleY,
            isStrip = isStrip,
          )
        }

        val root = JSONObject().apply {
          put("v", 1)
          put("w", origW)
          put("h", origH)
          put("script", finalScript)
          put("blocks", blocksJson)
        }
        val ret = JSObject()
        ret.put("ocrJson", root.toString())
        invoke.resolve(ret)
      } catch (err: Exception) {
        val msg = err.message ?: err.javaClass.simpleName
        val low = msg.lowercase(Locale.US)
        val gmsNeeded = !PpOcrEngine.isCoreReady(activity.applicationContext) && !isGmsAvailable()
        if (low.contains("waiting for") || low.contains("module") || low.contains("gms") || gmsNeeded) {
          invoke.reject("OCR_GMS_UNAVAILABLE: $msg")
        } else {
          invoke.reject("OCR_FAILED: $msg")
        }
      } finally {
        runCatching { decoded?.recycle() }
      }
    }
  }

  private fun computeInSampleSize(origW: Int, origH: Int, isStrip: Boolean): Int {
    var sample = 1
    if (isStrip) {
      while (origW / (sample * 2) >= MAX_WIDTH_STRIP) {
        sample *= 2
      }
    } else {
      while (max(origW, origH) / (sample * 2) >= MAX_DIM_STANDARD) {
        sample *= 2
      }
    }
    return sample
  }

  private fun awaitOcrWithModuleRetry(recognizer: TextRecognizer, input: InputImage): Text {
    var lastErr: Exception? = null
    for (attempt in 0..2) {
      try {
        return Tasks.await(recognizer.process(input), 15L, TimeUnit.SECONDS)
      } catch (err: Exception) {
        lastErr = err
        val msg = (err.cause?.message ?: err.message ?: "").lowercase(Locale.US)
        val isModuleDownloading = msg.contains("waiting for") && msg.contains("module")
        if (!isModuleDownloading || attempt == 2) {
          throw err
        }
        runCatching { Thread.sleep(2500L) }
      }
    }
    throw lastErr ?: IllegalStateException("OCR_FAILED")
  }

  private fun enhanceBitmapForOcr(src: Bitmap, invertDark: Boolean): Bitmap {
    val out = Bitmap.createBitmap(src.width, src.height, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val cm = ColorMatrix()
    cm.setSaturation(if (invertDark) 0f else 0.35f)
    val c = if (invertDark) -1.25f else 1.18f
    val t = if (invertDark) 275f else -20f
    val contrast = ColorMatrix(
      floatArrayOf(
        c, 0f, 0f, 0f, t,
        0f, c, 0f, 0f, t,
        0f, 0f, c, 0f, t,
        0f, 0f, 0f, 1f, 0f,
      ),
    )
    cm.postConcat(contrast)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG).apply {
      colorFilter = ColorMatrixColorFilter(cm)
    }
    canvas.drawBitmap(src, 0f, 0f, paint)
    return out
  }

  private fun countValidChars(text: String): Int {
    var count = 0
    for (ch in text) {
      if (ch.isLetterOrDigit()) count++
    }
    return count
  }

  private fun scoreLinesArray(linesArr: JSONArray): Float {
    var chars = 0
    var confSum = 0.0
    for (i in 0 until linesArr.length()) {
      val item = linesArr.optJSONObject(i) ?: continue
      val txt = item.optString("text", "")
      val n = countValidChars(txt)
      if (n <= 0) continue
      val conf = item.optDouble("conf", 0.7).coerceIn(0.1, 1.0)
      chars += n
      confSum += conf * n
    }
    if (chars == 0) return 0f
    return confSum.toFloat()
  }

  private fun rescueLowConfidenceBlock(
    bandBitmap: Bitmap,
    rect: Rect,
    sampled: SampledColors,
    recognizer: TextRecognizer,
    topOffset: Int,
    scaleX: Float,
    scaleY: Float,
    originalLines: JSONArray,
  ): Pair<JSONArray, String>? {
    val bgLum = 0.2126f * sampled.bgR + 0.7152f * sampled.bgG + 0.0722f * sampled.bgB
    var confSum = 0.0
    var confCount = 0
    for (i in 0 until originalLines.length()) {
      val item = originalLines.optJSONObject(i) ?: continue
      confSum += item.optDouble("conf", 0.85)
      confCount++
    }
    val meanConf = if (confCount > 0) confSum / confCount else 0.0
    val isDark = bgLum < 85f
    if (!isDark && meanConf >= 0.68) return null

    val pad = 14
    val left = (rect.left - pad).coerceIn(0, bandBitmap.width - 1)
    val top = (rect.top - pad).coerceIn(0, bandBitmap.height - 1)
    val right = (rect.right + pad).coerceIn(left + 1, bandBitmap.width)
    val bottom = (rect.bottom + pad).coerceIn(top + 1, bandBitmap.height)
    val cropW = right - left
    val cropH = bottom - top
    if (cropW < 16 || cropH < 16 || cropW * cropH > 1_200_000) return null

    var crop: Bitmap? = null
    var scaled: Bitmap? = null
    var processed: Bitmap? = null
    return try {
      crop = Bitmap.createBitmap(bandBitmap, left, top, cropW, cropH)
      val scaleFactor = if (cropW < 420 && cropH < 420) 1.5f else 1.0f
      val workBmp = if (scaleFactor > 1.01f) {
        scaled = Bitmap.createScaledBitmap(
          crop,
          (cropW * scaleFactor).roundToInt().coerceAtLeast(1),
          (cropH * scaleFactor).roundToInt().coerceAtLeast(1),
          true,
        )
        scaled!!
      } else {
        crop
      }
      processed = enhanceBitmapForOcr(workBmp, invertDark = isDark)
      val input = InputImage.fromBitmap(processed, 0)
      val result = awaitOcrWithModuleRetry(recognizer, input)
      val rescuedLines = JSONArray()
      val rescuedText = StringBuilder()
      val invScale = 1.0f / scaleFactor
      for (blk in result.textBlocks) {
        for (line in blk.lines) {
          val lr = line.boundingBox ?: continue
          val txt = line.text.trim()
          if (txt.isEmpty()) continue
          rescuedText.append(txt)
          val lineObj = JSONObject().apply {
            put("text", txt)
            put(
              "bbox",
              JSONArray().apply {
                put(((left + lr.left * invScale) * scaleX).toDouble())
                put(((top + lr.top * invScale + topOffset) * scaleY).toDouble())
                put(((left + lr.right * invScale) * scaleX).toDouble())
                put(((top + lr.bottom * invScale + topOffset) * scaleY).toDouble())
              },
            )
            put("conf", (line.confidence ?: 0.85f).toDouble())
          }
          rescuedLines.put(lineObj)
        }
      }
      if (rescuedLines.length() == 0) return null
      val origScore = scoreLinesArray(originalLines)
      val newScore = scoreLinesArray(rescuedLines)
      if (newScore > origScore * 1.05f) {
        rescuedLines to rescuedText.toString()
      } else {
        null
      }
    } catch (_: Exception) {
      null
    } finally {
      runCatching { processed?.recycle() }
      runCatching { scaled?.recycle() }
      runCatching { crop?.recycle() }
    }
  }

  private fun recognizeLatinCropWithMlKit(crop: Bitmap): Pair<String, Float>? {
    return runCatching {
      val rec = getRecognizer("latin")
      val res = awaitOcrWithModuleRetry(rec, InputImage.fromBitmap(crop, 0))
      val sb = StringBuilder()
      var confSum = 0.0
      var count = 0
      for (blk in res.textBlocks) {
        for (ln in blk.lines) {
          val t = ln.text.trim()
          if (t.isEmpty()) continue
          if (sb.isNotEmpty()) sb.append(' ')
          sb.append(t)
          confSum += (ln.confidence ?: 0.85f).toDouble()
          count++
        }
      }
      val txt = sb.toString().trim()
      if (txt.isEmpty()) null else txt to (if (count > 0) (confSum / count).toFloat() else 0.85f)
    }.getOrNull()
  }

  private fun rectIoU(a: Rect, b: Rect): Float {
    val ix0 = max(a.left, b.left)
    val iy0 = max(a.top, b.top)
    val ix1 = min(a.right, b.right)
    val iy1 = min(a.bottom, b.bottom)
    val iw = max(0, ix1 - ix0)
    val ih = max(0, iy1 - iy0)
    val inter = iw * ih
    if (inter <= 0) return 0f
    val aa = max(1, a.width() * a.height())
    val ab = max(1, b.width() * b.height())
    return inter.toFloat() / (aa + ab - inter).toFloat()
  }

  private fun rectContain(a: Rect, b: Rect): Float {
    val ix0 = max(a.left, b.left)
    val iy0 = max(a.top, b.top)
    val ix1 = min(a.right, b.right)
    val iy1 = min(a.bottom, b.bottom)
    val iw = max(0, ix1 - ix0)
    val ih = max(0, iy1 - iy0)
    val inter = iw * ih
    if (inter <= 0) return 0f
    val minA = max(1, min(a.width() * a.height(), b.width() * b.height()))
    return inter.toFloat() / minA.toFloat()
  }

  private fun recognizeSlices(
    bitmap: Bitmap,
    script: String,
    scaleX: Float,
    scaleY: Float,
    isStrip: Boolean,
  ): Pair<JSONArray, String> {
    val recognizer = getRecognizer(script)
    val blocksOut = JSONArray()
    val allText = StringBuilder()
    val acceptedRects = mutableListOf<Rect>()
    val bands = buildBandRanges(bitmap, isStrip)
    for ((top, height) in bands) {
      val bandBitmap = if (top == 0 && height == bitmap.height) {
        bitmap
      } else {
        Bitmap.createBitmap(bitmap, 0, top, bitmap.width, height)
      }
      var scaledBand: Bitmap? = null
      try {
        val bandScale = if (isStrip && bandBitmap.width < 1100) 1.5f else 1.0f
        val feedBitmap = if (bandScale > 1.01f) {
          scaledBand = Bitmap.createScaledBitmap(
            bandBitmap,
            (bandBitmap.width * bandScale).roundToInt().coerceAtLeast(1),
            (bandBitmap.height * bandScale).roundToInt().coerceAtLeast(1),
            true,
          )
          scaledBand!!
        } else {
          bandBitmap
        }
        val invBandScale = 1.0f / bandScale
        val input = InputImage.fromBitmap(feedBitmap, 0)
        val result: Text = awaitOcrWithModuleRetry(recognizer, input)
        var rescueUsed = 0
        for (block in result.textBlocks) {
          val rawRect = block.boundingBox ?: continue
          val rect = Rect(
            (rawRect.left * invBandScale).roundToInt().coerceIn(0, bandBitmap.width - 1),
            (rawRect.top * invBandScale).roundToInt().coerceIn(0, bandBitmap.height - 1),
            (rawRect.right * invBandScale).roundToInt().coerceIn(1, bandBitmap.width),
            (rawRect.bottom * invBandScale).roundToInt().coerceIn(1, bandBitmap.height),
          )
          val sampled = sampleBorderColors(bandBitmap, rect)
          var linesArr = JSONArray()
          val blockText = StringBuilder()
          var angleSum = 0f
          var angleCount = 0
          for (line in block.lines) {
            val lRaw = line.boundingBox ?: continue
            val txt = line.text.trim()
            if (txt.isEmpty()) continue
            blockText.append(txt)
            angleSum += line.angle
            angleCount += 1
            val lineObj = JSONObject().apply {
              put("text", txt)
              put(
                "bbox",
                JSONArray().apply {
                  put((lRaw.left * invBandScale * scaleX).toDouble())
                  put(((lRaw.top * invBandScale + top) * scaleY).toDouble())
                  put((lRaw.right * invBandScale * scaleX).toDouble())
                  put(((lRaw.bottom * invBandScale + top) * scaleY).toDouble())
                },
              )
              put("conf", (line.confidence ?: 0.85f).toDouble())
            }
            linesArr.put(lineObj)
          }
          if (linesArr.length() == 0) continue
          var finalBlockText = blockText.toString()
          if (rescueUsed < MAX_RESCUE_BLOCKS_PER_BAND) {
            val rescued = rescueLowConfidenceBlock(
              bandBitmap = bandBitmap,
              rect = rect,
              sampled = sampled,
              recognizer = recognizer,
              topOffset = top,
              scaleX = scaleX,
              scaleY = scaleY,
              originalLines = linesArr,
            )
            if (rescued != null) {
              linesArr = rescued.first
              finalBlockText = rescued.second
              rescueUsed++
            }
          }
          allText.append(finalBlockText)
          val globalRect = Rect(rect.left, rect.top + top, rect.right, rect.bottom + top)
          acceptedRects.add(globalRect)
          val avgAngle = if (angleCount > 0) angleSum / angleCount.toFloat() else 0f
          val bubbleRect = detectBubbleInteriorRect(bandBitmap, rect, sampled)
          val blockObj = JSONObject().apply {
            put(
              "bbox",
              JSONArray().apply {
                put((rect.left * scaleX).toDouble())
                put(((rect.top + top) * scaleY).toDouble())
                put((rect.right * scaleX).toDouble())
                put(((rect.bottom + top) * scaleY).toDouble())
              },
            )
            if (bubbleRect != null) {
              put(
                "bubbleBbox",
                JSONArray().apply {
                  put((bubbleRect.left * scaleX).toDouble())
                  put(((bubbleRect.top + top) * scaleY).toDouble())
                  put((bubbleRect.right * scaleX).toDouble())
                  put(((bubbleRect.bottom + top) * scaleY).toDouble())
                },
              )
            }
            put("angle", avgAngle.toDouble())
            put("lang", block.recognizedLanguage.ifBlank { "und" })
            put("bgHex", sampled.bgHex)
            put("fgHex", sampled.fgHex)
            put("uniform", sampled.uniform)
            put("lines", linesArr)
          }
          blocksOut.put(blockObj)
        }
      } finally {
        runCatching { scaledBand?.recycle() }
        if (bandBitmap !== bitmap) {
          runCatching { bandBitmap.recycle() }
        }
      }
    }

    val isCjkScript = script == "japanese" || script == "chinese"
    if (!isStrip && isCjkScript && blocksOut.length() <= 4 && max(bitmap.width, bitmap.height) >= 900) {
      appendSmallTextTileBlocks(
        bitmap = bitmap,
        recognizer = recognizer,
        scaleX = scaleX,
        scaleY = scaleY,
        acceptedRects = acceptedRects,
        blocksOut = blocksOut,
        allText = allText,
      )
    }
    return blocksOut to allText.toString()
  }

  private fun appendSmallTextTileBlocks(
    bitmap: Bitmap,
    recognizer: TextRecognizer,
    scaleX: Float,
    scaleY: Float,
    acceptedRects: MutableList<Rect>,
    blocksOut: JSONArray,
    allText: StringBuilder,
  ) {
    val w = bitmap.width
    val h = bitmap.height
    val ovX = (w * 0.14f).roundToInt()
    val ovY = (h * 0.14f).roundToInt()
    val mx = w / 2
    val my = h / 2
    data class TileWin(val x0: Int, val y0: Int, val x1: Int, val y1: Int, val cl: Boolean, val cr: Boolean, val ct: Boolean, val cb: Boolean)
    val tiles = listOf(
      TileWin(0, 0, min(w, mx + ovX), min(h, my + ovY), false, true, false, true),
      TileWin(max(0, mx - ovX), 0, w, min(h, my + ovY), true, false, false, true),
      TileWin(0, max(0, my - ovY), min(w, mx + ovX), h, false, true, true, false),
      TileWin(max(0, mx - ovX), max(0, my - ovY), w, h, true, false, true, false),
    )
    val tileScale = 1.75f
    val invScale = 1.0f / tileScale
    val edgeMargin = 8
    for (tl in tiles) {
      val tw = tl.x1 - tl.x0
      val th = tl.y1 - tl.y0
      if (tw < 64 || th < 64) continue
      val crop = Bitmap.createBitmap(bitmap, tl.x0, tl.y0, tw, th)
      var upscaled: Bitmap? = null
      try {
        upscaled = Bitmap.createScaledBitmap(
          crop,
          (tw * tileScale).roundToInt().coerceAtLeast(1),
          (th * tileScale).roundToInt().coerceAtLeast(1),
          true,
        )
        val res = awaitOcrWithModuleRetry(recognizer, InputImage.fromBitmap(upscaled!!, 0))
        for (block in res.textBlocks) {
          val rawRect = block.boundingBox ?: continue
          val lx0 = (rawRect.left * invScale).roundToInt().coerceIn(0, tw - 1)
          val ly0 = (rawRect.top * invScale).roundToInt().coerceIn(0, th - 1)
          val lx1 = (rawRect.right * invScale).roundToInt().coerceIn(lx0 + 1, tw)
          val ly1 = (rawRect.bottom * invScale).roundToInt().coerceIn(ly0 + 1, th)
          if ((tl.cl && lx0 <= edgeMargin) ||
            (tl.cr && lx1 >= tw - edgeMargin) ||
            (tl.ct && ly0 <= edgeMargin) ||
            (tl.cb && ly1 >= th - edgeMargin)
          ) {
            continue
          }
          val globalRect = Rect(lx0 + tl.x0, ly0 + tl.y0, lx1 + tl.x0, ly1 + tl.y0)
          if (acceptedRects.any { rectIoU(it, globalRect) >= 0.25f || rectContain(it, globalRect) >= 0.50f }) {
            continue
          }
          val linesArr = JSONArray()
          val blockText = StringBuilder()
          var angleSum = 0f
          var angleCount = 0
          for (line in block.lines) {
            val lRaw = line.boundingBox ?: continue
            val txt = line.text.trim()
            if (txt.isEmpty()) continue
            blockText.append(txt)
            angleSum += line.angle
            angleCount += 1
            linesArr.put(
              JSONObject().apply {
                put("text", txt)
                put(
                  "bbox",
                  JSONArray().apply {
                    put(((lRaw.left * invScale + tl.x0) * scaleX).toDouble())
                    put(((lRaw.top * invScale + tl.y0) * scaleY).toDouble())
                    put(((lRaw.right * invScale + tl.x0) * scaleX).toDouble())
                    put(((lRaw.bottom * invScale + tl.y0) * scaleY).toDouble())
                  },
                )
                put("conf", (line.confidence ?: 0.85f).toDouble())
              },
            )
          }
          if (linesArr.length() == 0) continue
          acceptedRects.add(globalRect)
          allText.append(blockText)
          val sampled = sampleBorderColors(bitmap, globalRect)
          val bubbleRect = detectBubbleInteriorRect(bitmap, globalRect, sampled)
          val avgAngle = if (angleCount > 0) angleSum / angleCount.toFloat() else 0f
          blocksOut.put(
            JSONObject().apply {
              put(
                "bbox",
                JSONArray().apply {
                  put((globalRect.left * scaleX).toDouble())
                  put((globalRect.top * scaleY).toDouble())
                  put((globalRect.right * scaleX).toDouble())
                  put((globalRect.bottom * scaleY).toDouble())
                },
              )
              if (bubbleRect != null) {
                put(
                  "bubbleBbox",
                  JSONArray().apply {
                    put((bubbleRect.left * scaleX).toDouble())
                    put((bubbleRect.top * scaleY).toDouble())
                    put((bubbleRect.right * scaleX).toDouble())
                    put((bubbleRect.bottom * scaleY).toDouble())
                  },
                )
              }
              put("angle", avgAngle.toDouble())
              put("lang", block.recognizedLanguage.ifBlank { "und" })
              put("bgHex", sampled.bgHex)
              put("fgHex", sampled.fgHex)
              put("uniform", sampled.uniform)
              put("lines", linesArr)
            },
          )
        }
      } finally {
        runCatching { upscaled?.recycle() }
        runCatching { crop.recycle() }
      }
    }
  }

  private fun scoreOcrBlocks(blocks: JSONArray): Pair<Float, Float> {
    var totalScore = 0f
    var confSum = 0.0
    var lineCount = 0
    for (i in 0 until blocks.length()) {
      val blk = blocks.optJSONObject(i) ?: continue
      val lines = blk.optJSONArray("lines") ?: continue
      totalScore += scoreLinesArray(lines)
      for (j in 0 until lines.length()) {
        val ln = lines.optJSONObject(j) ?: continue
        confSum += ln.optDouble("conf", 0.75)
        lineCount++
      }
    }
    val meanConf = if (lineCount > 0) (confSum / lineCount).toFloat() else 0f
    return totalScore to meanConf
  }

  private fun runOcrOnBitmap(
    bitmap: Bitmap,
    initialScript: String,
    autoDetect: Boolean,
    scaleX: Float,
    scaleY: Float,
    isStrip: Boolean,
  ): Pair<String, JSONArray> {
    val (firstBlocks, sampleText) = recognizeSlices(bitmap, initialScript, scaleX, scaleY, isStrip)
    if (!autoDetect) {
      return initialScript to firstBlocks
    }
    var kana = 0
    var cjk = 0
    var hangul = 0
    var latin = 0
    var vietDiacritics = 0
    for (ch in sampleText) {
      val code = ch.code
      when (code) {
        in 0x3040..0x30FF -> kana++
        in 0x3400..0x4DBF, in 0x4E00..0x9FFF -> cjk++
        in 0xAC00..0xD7AF, in 0x1100..0x11FF -> hangul++
        in 0x0041..0x005A, in 0x0061..0x007A, in 0x00C0..0x024F, in 0x1E00..0x1EFF -> {
          latin++
          if (code in 0x1E00..0x1EFF ||
            code == 0x0110 || code == 0x0111 ||
            code == 0x0102 || code == 0x0103 ||
            code == 0x01A0 || code == 0x01A1 ||
            code == 0x01AF || code == 0x01B0
          ) {
            vietDiacritics++
          }
        }
      }
    }
    val (firstScore, firstConf) = scoreOcrBlocks(firstBlocks)
    if (kana >= 3 && firstConf >= 0.75f && hangul < kana) {
      return "japanese" to firstBlocks
    }
    if (hangul >= 2 && hangul >= kana) {
      val (koBlocks, _) = recognizeSlices(bitmap, "korean", scaleX, scaleY, isStrip)
      val (koScore, _) = scoreOcrBlocks(koBlocks)
      if (koScore >= firstScore * 0.90f && koBlocks.length() > 0) {
        return "korean" to koBlocks
      }
    }
    if (cjk >= 4 && kana == 0 && vietDiacritics == 0 && (latin < 6 || cjk >= latin)) {
      val (zhBlocks, _) = recognizeSlices(bitmap, "chinese", scaleX, scaleY, isStrip)
      val (zhScore, _) = scoreOcrBlocks(zhBlocks)
      if (zhScore >= firstScore * 0.92f && zhBlocks.length() > 0) {
        return "chinese" to zhBlocks
      }
    }
    val nonLatinCjk = kana + cjk
    val preferLatin = (nonLatinCjk == 0 && hangul == 0) ||
      (vietDiacritics >= 1 && latin >= nonLatinCjk * 2) ||
      (latin >= 6 && latin > nonLatinCjk * 3) ||
      (firstConf < 0.72f && kana == 0 && cjk < 4)
    if (preferLatin) {
      val (latinBlocks, _) = recognizeSlices(bitmap, "latin", scaleX, scaleY, isStrip)
      val (latinScore, _) = scoreOcrBlocks(latinBlocks)
      if (latinBlocks.length() > 0 && (latinScore > firstScore || nonLatinCjk == 0)) {
        return "latin" to latinBlocks
      }
      if (firstBlocks.length() == 0 && latinBlocks.length() == 0) {
        val (koBlocks, _) = recognizeSlices(bitmap, "korean", scaleX, scaleY, isStrip)
        if (koBlocks.length() > 0) {
          return "korean" to koBlocks
        }
      }
    }
    return "japanese" to firstBlocks
  }

  private fun findBestGutterY(bitmap: Bitmap, nominalY: Int, minY: Int, maxY: Int): Int {
    val lo = max(minY, nominalY - 96).coerceIn(0, bitmap.height - 1)
    val hi = min(maxY, nominalY + 96).coerceIn(lo, bitmap.height - 1)
    val sampleCols = 24
    val w = bitmap.width
    if (w < 8 || lo >= hi) return nominalY.coerceIn(0, bitmap.height - 1)
    var bestY = nominalY.coerceIn(lo, hi)
    var bestScore = Long.MAX_VALUE
    var y = lo
    while (y <= hi) {
      var prevLum = -1
      var diffSum = 0L
      var darkSum = 0L
      for (i in 0 until sampleCols) {
        val x = ((i + 0.5f) * w / sampleCols).toInt().coerceIn(0, w - 1)
        val px = bitmap.getPixel(x, y)
        val lum = (Color.red(px) * 3 + Color.green(px) * 6 + Color.blue(px)) / 10
        if (prevLum >= 0) {
          diffSum += abs(lum - prevLum)
        }
        if (lum < 210 && lum > 45) {
          darkSum += 8L
        }
        prevLum = lum
      }
      val rowScore = diffSum + darkSum
      if (rowScore < bestScore) {
        bestScore = rowScore
        bestY = y
      }
      y += 4
    }
    return bestY
  }

  private fun buildBandRanges(bitmap: Bitmap, isStrip: Boolean): List<Pair<Int, Int>> {
    val totalHeight = bitmap.height
    if (!isStrip || totalHeight <= STRIP_BAND_HEIGHT) {
      return listOf(0 to totalHeight)
    }
    val out = mutableListOf<Pair<Int, Int>>()
    var top = 0
    while (top < totalHeight) {
      if (top + STRIP_BAND_HEIGHT >= totalHeight) {
        out.add(top to (totalHeight - top))
        break
      }
      val nominalCut = top + STRIP_BAND_HEIGHT - STRIP_BAND_OVERLAP / 2
      val cutY = findBestGutterY(
        bitmap = bitmap,
        nominalY = nominalCut,
        minY = top + STRIP_BAND_HEIGHT / 2,
        maxY = min(totalHeight - 1, top + STRIP_BAND_HEIGHT),
      )
      val bandEnd = min(totalHeight, cutY + STRIP_BAND_OVERLAP / 2)
      val h = (bandEnd - top).coerceAtLeast(1)
      out.add(top to h)
      val nextTop = max(top + STRIP_BAND_HEIGHT / 2, cutY - STRIP_BAND_OVERLAP / 2)
      if (nextTop >= totalHeight) break
      top = nextTop
    }
    return out
  }

  private fun sampleBorderColors(bitmap: Bitmap, rect: Rect): SampledColors {
    val w = bitmap.width
    val h = bitmap.height
    if (w <= 2 || h <= 2) {
      return SampledColors("#FFFFFF", "#111111", true, 255, 255, 255)
    }
    val pad = max(3, (min(w, h) * 0.004f).roundToInt())
    val x0 = (rect.left - pad).coerceIn(0, w - 1)
    val x1 = (rect.right + pad).coerceIn(0, w - 1)
    val y0 = (rect.top - pad).coerceIn(0, h - 1)
    val y1 = (rect.bottom + pad).coerceIn(0, h - 1)
    val rs = IntArray(20)
    val gs = IntArray(20)
    val bs = IntArray(20)
    var count = 0
    for (i in 0 until 5) {
      val frac = (i + 0.5f) / 5f
      val sx = (x0 + ((x1 - x0) * frac)).roundToInt().coerceIn(0, w - 1)
      val sy = (y0 + ((y1 - y0) * frac)).roundToInt().coerceIn(0, h - 1)
      val pts = arrayOf(
        sx to y0,
        sx to y1,
        x0 to sy,
        x1 to sy,
      )
      for ((px, py) in pts) {
        if (count < 20) {
          val c = bitmap.getPixel(px, py)
          rs[count] = Color.red(c)
          gs[count] = Color.green(c)
          bs[count] = Color.blue(c)
          count++
        }
      }
    }
    if (count == 0) {
      return SampledColors("#FFFFFF", "#111111", true, 255, 255, 255)
    }
    val sRs = rs.copyOf(count).also { it.sort() }
    val sGs = gs.copyOf(count).also { it.sort() }
    val sBs = bs.copyOf(count).also { it.sort() }
    val medR = sRs[count / 2]
    val medG = sGs[count / 2]
    val medB = sBs[count / 2]
    val devs = FloatArray(count)
    for (i in 0 until count) {
      devs[i] = (abs(rs[i] - medR) + abs(gs[i] - medG) + abs(bs[i] - medB)) / 3f
    }
    devs.sort()
    val p70Dev = devs[((count - 1) * 7) / 10]
    val bgHex = String.format(Locale.US, "#%02X%02X%02X", medR, medG, medB)
    val lum = 0.2126f * medR + 0.7152f * medG + 0.0722f * medB
    val fgHex = if (lum >= 115f) "#111111" else "#F8F8F8"
    return SampledColors(bgHex, fgHex, p70Dev < 24f, medR, medG, medB)
  }

  private fun detectBubbleInteriorRect(
    bitmap: Bitmap,
    rect: Rect,
    sampled: SampledColors,
  ): Rect? {
    if (!sampled.uniform) return null
    val bgLum = 0.2126f * sampled.bgR + 0.7152f * sampled.bgG + 0.0722f * sampled.bgB
    if (bgLum in 56f..169f) return null
    val bw = bitmap.width
    val bh = bitmap.height
    if (bw < 64 || bh < 64) return null

    val maxHoriz = (bw * 0.22f).roundToInt().coerceIn(36, 360)
    val maxVert = (bh * 0.14f).roundToInt().coerceIn(32, 260)
    val roiL = (rect.left - maxHoriz).coerceIn(0, bw - 1)
    val roiR = (rect.right + maxHoriz).coerceIn(0, bw - 1)
    val roiT = (rect.top - maxVert).coerceIn(0, bh - 1)
    val roiB = (rect.bottom + maxVert).coerceIn(0, bh - 1)
    val roiW = roiR - roiL + 1
    val roiH = roiB - roiT + 1
    if (roiW <= 4 || roiH <= 4 || roiW * roiH > 2_500_000) return null

    val pixels = IntArray(roiW * roiH)
    bitmap.getPixels(pixels, 0, roiW, roiL, roiT, roiW, roiH)

    fun isBg(x: Int, y: Int): Boolean {
      val c = pixels[(y - roiT) * roiW + (x - roiL)]
      return abs(Color.red(c) - sampled.bgR) <= 44 &&
        abs(Color.green(c) - sampled.bgG) <= 44 &&
        abs(Color.blue(c) - sampled.bgB) <= 44
    }

    val inset = max(4, (min(bw, bh) * 0.005f).roundToInt())
    val fracs = floatArrayOf(0.18f, 0.34f, 0.50f, 0.66f, 0.82f)

    fun scanHoriz(startX: Int, dir: Int, maxDist: Int): Int {
      val hits = IntArray(fracs.size)
      var hitCount = 0
      for (f in fracs) {
        val sy = (rect.top + (rect.height() * f)).roundToInt().coerceIn(roiT, roiB)
        var nonBgStreak = 0
        var hitDist = -1
        for (d in 1..maxDist) {
          val px = startX + dir * d
          if (px < roiL || px > roiR) break
          if (!isBg(px, sy)) {
            nonBgStreak++
            if (nonBgStreak >= 2) {
              hitDist = d - 1
              break
            }
          } else {
            nonBgStreak = 0
          }
        }
        if (hitDist >= 0) {
          hits[hitCount++] = hitDist
        }
      }
      if (hitCount < 4) return 0
      hits.sort(0, hitCount)
      val safeDist = if (hits[0] < 14 && hits[1] >= 22) hits[1] else hits[0]
      return (safeDist - inset).coerceAtLeast(0)
    }

    fun scanVert(startY: Int, dir: Int, maxDist: Int): Int {
      val hits = IntArray(fracs.size)
      var hitCount = 0
      for (f in fracs) {
        val sx = (rect.left + (rect.width() * f)).roundToInt().coerceIn(roiL, roiR)
        var nonBgStreak = 0
        var hitDist = -1
        for (d in 1..maxDist) {
          val py = startY + dir * d
          if (py < roiT || py > roiB) break
          if (!isBg(sx, py)) {
            nonBgStreak++
            if (nonBgStreak >= 2) {
              hitDist = d - 1
              break
            }
          } else {
            nonBgStreak = 0
          }
        }
        if (hitDist >= 0) {
          hits[hitCount++] = hitDist
        }
      }
      if (hitCount < 4) return 0
      hits.sort(0, hitCount)
      val safeDist = if (hits[0] < 14 && hits[1] >= 22) hits[1] else hits[0]
      return (safeDist - inset).coerceAtLeast(0)
    }

    val expandL = scanHoriz(rect.left, -1, maxHoriz)
    val expandR = scanHoriz(rect.right, 1, maxHoriz)
    val expandT = scanVert(rect.top, -1, maxVert)
    val expandB = scanVert(rect.bottom, 1, maxVert)
    if (expandL < 6 && expandR < 6 && expandT < 6 && expandB < 6) {
      return null
    }
    return Rect(
      (rect.left - expandL).coerceAtLeast(0),
      (rect.top - expandT).coerceAtLeast(0),
      (rect.right + expandR).coerceAtMost(bw),
      (rect.bottom + expandB).coerceAtMost(bh),
    )
  }

  @Command
  fun translateLocalNmt(invoke: Invoke) {
    val args = invoke.parseArgs(TranslateLocalNmtArgs::class.java)
    val expectedEpoch = LocalQwenNmtEngine.currentEpoch()
    nmtExecutor.execute {
      try {
        if (LocalQwenNmtEngine.isStale(expectedEpoch)) {
          invoke.reject("CANCELLED")
          return@execute
        }
        val ctx = activity.applicationContext
        val normalizedPack = LocalQwenNmtEngine.normalizePackId(args.packId)
        if (normalizedPack == LocalQwenNmtEngine.PACK_HYMT3_18B &&
          LocalQwenNmtEngine.deviceTotalRamMb(ctx) in 1L..6143L
        ) {
          releaseOcrAndNerSessions()
        }
        val rawOutput = LocalQwenNmtEngine.translateBatch(
          context = ctx,
          rawPackId = args.packId,
          srcLang = args.srcLang,
          dstLang = args.dstLang,
          systemPrompt = args.systemPrompt,
          userPayload = args.userPayload,
          maxOutputTokens = args.maxTokens,
          expectedEpoch = expectedEpoch,
        )
        val ret = JSObject()
        ret.put("rawOutput", rawOutput)
        invoke.resolve(ret)
      } catch (err: Exception) {
        invoke.reject(err.message ?: "local NMT failed")
      }
    }
  }

  @Command
  fun manageLocalNmtModel(invoke: Invoke) {
    val args = invoke.parseArgs(ManageLocalNmtArgs::class.java)
    modelExecutor.execute {
      try {
        val ctx = activity.applicationContext
        val snap = when (args.action.trim().lowercase(Locale.US)) {
          "download" -> LocalQwenNmtEngine.startDownload(ctx, args.packId, args.wifiOnly)
          "cancel" -> LocalQwenNmtEngine.cancelDownload(ctx, args.packId)
          "delete" -> LocalQwenNmtEngine.deletePack(ctx, args.packId)
          else -> LocalQwenNmtEngine.statusSnapshot(ctx)
        }
        invoke.resolve(buildNmtStatusJson(snap))
      } catch (err: Exception) {
        invoke.reject(err.message ?: "failed to manage local NMT model")
      }
    }
  }

  @Command
  fun bakeTranslatedImage(invoke: Invoke) {
    val args = invoke.parseArgs(BakeTranslatedImageArgs::class.java)
    ocrExecutor.execute {
      var bmp: Bitmap? = null
      try {
        val srcFile = File(args.imagePath)
        if (!srcFile.isFile) {
          invoke.reject("IMAGE_NOT_FOUND")
          return@execute
        }
        val opts = BitmapFactory.Options().apply {
          inMutable = true
          inPreferredConfig = Bitmap.Config.ARGB_8888
        }
        bmp = BitmapFactory.decodeFile(srcFile.absolutePath, opts)
        if (bmp == null) {
          invoke.reject("IMAGE_DECODE_FAILED")
          return@execute
        }
        val canvas = Canvas(bmp)
        val w = bmp.width.toFloat()
        val h = bmp.height.toFloat()
        val scale = w / 1000f
        val root = JSONObject(args.renderJson)
        val layers = root.optJSONArray("layers") ?: JSONArray()

        val maskPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
        val strokePaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
          style = Paint.Style.STROKE
          strokeJoin = Paint.Join.ROUND
          textAlign = Paint.Align.CENTER
          typeface = Typeface.DEFAULT_BOLD
        }
        val fillPaint = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
          style = Paint.Style.FILL
          textAlign = Paint.Align.CENTER
          typeface = Typeface.DEFAULT_BOLD
        }

        for (i in 0 until layers.length()) {
          val layer = layers.getJSONObject(i)
          val mask = layer.getJSONObject("mask")
          val rx = (mask.optDouble("rx", 0.01).toFloat() * w)
          val maskRect = RectF(
            mask.getDouble("x").toFloat() * w,
            mask.getDouble("y").toFloat() * h,
            (mask.getDouble("x").toFloat() + mask.getDouble("w").toFloat()) * w,
            (mask.getDouble("y").toFloat() + mask.getDouble("h").toFloat()) * h,
          )
          maskPaint.color = runCatching { Color.parseColor(mask.optString("fill", "#FFFFFF")) }
            .getOrDefault(Color.WHITE)
          canvas.drawRoundRect(maskRect, rx, rx, maskPaint)

          val tBox = layer.getJSONObject("textBox")
          val lines = layer.optJSONArray("lines") ?: continue
          if (lines.length() == 0) continue
          val boxX = tBox.getDouble("x").toFloat() * w
          val boxY = tBox.getDouble("y").toFloat() * h
          val boxW = (tBox.getDouble("w").toFloat() * w).coerceAtLeast(16f)
          val boxH = (tBox.getDouble("h").toFloat() * h).coerceAtLeast(16f)
          val lineHeightRatio = layer.optDouble("lineHeight", 1.22).toFloat().coerceAtLeast(1.08f)
          var fontPx = (layer.optDouble("fontPx", 18.0).toFloat() * scale).coerceAtLeast(9f)
          fillPaint.textSize = fontPx
          var maxLineW = 0f
          for (li in 0 until lines.length()) {
            maxLineW = max(maxLineW, fillPaint.measureText(lines.optString(li, "")))
          }
          if (maxLineW > boxW * 0.96f && maxLineW > 0f) {
            fontPx = (fontPx * (boxW * 0.96f / maxLineW)).coerceAtLeast(8f)
          }
          val maxFontForH = (boxH * 0.96f) / (lines.length().toFloat() * lineHeightRatio)
          if (fontPx > maxFontForH) {
            fontPx = maxFontForH.coerceAtLeast(8f)
          }
          val lineHeight = fontPx * lineHeightRatio
          strokePaint.textSize = fontPx
          strokePaint.strokeWidth = (layer.optDouble("strokePx", 2.0).toFloat() * scale).coerceAtLeast(1.5f)
          strokePaint.color = runCatching { Color.parseColor(layer.optString("stroke", "#FFFFFF")) }
            .getOrDefault(Color.WHITE)
          fillPaint.textSize = fontPx
          fillPaint.color = runCatching { Color.parseColor(layer.optString("color", "#111111")) }
            .getOrDefault(Color.BLACK)

          val cx = boxX + boxW * 0.5f
          val cy = boxY + boxH * 0.5f
          val totalH = lines.length() * lineHeight
          var baseline = cy - totalH * 0.5f + fontPx * 0.85f
          canvas.save()
          canvas.clipRect(boxX, boxY, boxX + boxW, boxY + boxH)
          for (li in 0 until lines.length()) {
            val text = lines.optString(li, "")
            if (text.isNotEmpty()) {
              canvas.drawText(text, cx, baseline, strokePaint)
              canvas.drawText(text, cx, baseline, fillPaint)
            }
            baseline += lineHeight
          }
          canvas.restore()
        }

        val outFile = File(args.outPath)
        outFile.parentFile?.mkdirs()
        FileOutputStream(outFile).use { fos ->
          val fmt = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Bitmap.CompressFormat.WEBP_LOSSY
          } else {
            @Suppress("DEPRECATION")
            Bitmap.CompressFormat.WEBP
          }
          bmp.compress(fmt, 92, fos)
        }
        val ret = JSObject()
        ret.put("bytes", outFile.length())
        ret.put("path", outFile.absolutePath)
        invoke.resolve(ret)
      } catch (err: Exception) {
        invoke.reject(err.message ?: "failed to bake translated image")
      } finally {
        runCatching { bmp?.recycle() }
      }
    }
  }
}
