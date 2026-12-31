package com.rtmaga.reader

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Rect
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.nio.FloatBuffer
import java.security.MessageDigest
import java.util.Collections
import java.util.Locale
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

internal data class BlockVisualMeta(
  val bgHex: String,
  val fgHex: String,
  val uniform: Boolean,
  val bgLum: Float,
  val bubbleRect: Rect?,
)

internal data class PpOcrPageResult(
  val script: String,
  val blocks: JSONArray,
)

private data class ModelFileSpec(
  val fileName: String,
  val manifestKey: String,
)

private data class ManifestEntry(
  val url: String,
  val sha256: String,
)

private data class LoadedRecModel(
  val session: OrtSession,
  val charDict: List<String>,
)

private data class DetectedBox(
  val x0: Int,
  val y0: Int,
  val x1: Int,
  val y1: Int,
  val score: Float,
)

private data class RecLineResult(
  val box: DetectedBox,
  val text: String,
  val conf: Float,
)

internal object PpOcrEngine {
  private const val MODELS_SUBDIR = "ocr_models"
  private const val MANIFEST_URL =
    "https://raw.githubusercontent.com/RapidAI/RapidOCR/main/python/rapidocr/default_models.yaml"
  private const val MIN_VALID_MODEL_BYTES = 1_000_000L
  private const val MAX_CACHED_REC_SESSIONS = 1
  private const val DET_LIMIT_SIDE = 1280
  private const val DET_TILE_LIMIT_SIDE = 1024
  private const val DET_THRESH = 0.22f
  private const val DET_BOX_THRESH = 0.40f
  private const val DET_UNCLIP_RATIO = 1.60f
  private const val REC_HEIGHT = 48
  private const val REC_MAX_WIDTH = 1280
  private const val STRIP_BAND_H = 1600
  private const val STRIP_OVERLAP = 256

  private val PACK_SPECS: Map<String, List<ModelFileSpec>> = mapOf(
    "core" to listOf(
      ModelFileSpec("det_v6_small.onnx", "multi_PP-OCRv6_det_small"),
      ModelFileSpec("rec_v6_small.onnx", "multi_PP-OCRv6_rec_small"),
    ),
    "ko" to listOf(
      ModelFileSpec("rec_v5_ko.onnx", "korean_PP-OCRv5_rec_mobile"),
    ),
    "ru" to listOf(
      ModelFileSpec("rec_v5_ru.onnx", "eslav_PP-OCRv5_rec_mobile"),
    ),
    "th" to listOf(
      ModelFileSpec("rec_v5_th.onnx", "th_PP-OCRv5_rec_mobile"),
    ),
  )

  private val sessionLock = Any()
  private var detSession: OrtSession? = null
  private val recSessions = object : LinkedHashMap<String, LoadedRecModel>(2, 0.75f, true) {
    override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, LoadedRecModel>?): Boolean {
      if (size > MAX_CACHED_REC_SESSIONS) {
        runCatching { eldest?.value?.session?.close() }
        return true
      }
      return false
    }
  }

  private fun modelsDir(context: Context): File = File(context.filesDir, MODELS_SUBDIR)

  fun listDownloadedPacks(context: Context): List<String> {
    val dir = modelsDir(context)
    if (!dir.isDirectory) return emptyList()
    val installed = mutableListOf<String>()
    for ((packId, specs) in PACK_SPECS) {
      val ready = specs.all { spec ->
        val f = File(dir, spec.fileName)
        f.isFile && f.length() >= MIN_VALID_MODEL_BYTES
      }
      if (ready) {
        installed.add(packId)
      }
    }
    return installed.sorted()
  }

  fun isCoreReady(context: Context): Boolean = listDownloadedPacks(context).contains("core")

  fun isPackReady(context: Context, packId: String): Boolean =
    listDownloadedPacks(context).contains(packId)

  fun releaseAll() {
    synchronized(sessionLock) {
      runCatching { detSession?.close() }
      detSession = null
      recSessions.values.forEach { entry -> runCatching { entry.session.close() } }
      recSessions.clear()
    }
  }

  fun deletePack(context: Context, rawPackId: String): List<String> {
    val packId = normalizePackId(rawPackId)
    val specs = PACK_SPECS[packId]
      ?: throw IllegalArgumentException("UNSUPPORTED_OCR_PACK: $rawPackId")
    releaseAll()
    val dir = modelsDir(context)
    for (spec in specs) {
      runCatching { File(dir, spec.fileName).delete() }
      runCatching { File(dir, "${spec.fileName}.tmp").delete() }
    }
    return listDownloadedPacks(context)
  }

  fun downloadPack(context: Context, rawPackId: String): List<String> {
    val packId = normalizePackId(rawPackId)
    val specs = PACK_SPECS[packId]
      ?: throw IllegalArgumentException("UNSUPPORTED_OCR_PACK: $rawPackId")
    if (packId != "core" && !isCoreReady(context)) {
      downloadPack(context, "core")
    }
    val dir = modelsDir(context)
    dir.mkdirs()
    val manifest = loadManifestEntries(dir)
    for (spec in specs) {
      val target = File(dir, spec.fileName)
      if (target.isFile && target.length() >= MIN_VALID_MODEL_BYTES) {
        continue
      }
      val entry = manifest[spec.manifestKey]
        ?: throw IllegalStateException("OCR_MANIFEST_KEY_MISSING: ${spec.manifestKey}")
      downloadAndVerifyFile(entry.url, entry.sha256, target)
    }
    return listDownloadedPacks(context)
  }

  private fun normalizePackId(raw: String): String = when (raw.trim().lowercase(Locale.US)) {
    "core", "v6", "ppocr", "ppocr_v6", "default", "ja", "zh", "zh-tw", "en" -> "core"
    "ko", "korean" -> "ko"
    "ru", "cyrillic", "eslav" -> "ru"
    "th", "thai" -> "th"
    else -> raw.trim().lowercase(Locale.US)
  }

  private fun loadManifestEntries(dir: File): Map<String, ManifestEntry> {
    val localOverride = File(dir, "manifest.json")
    if (localOverride.isFile) {
      val root = JSONObject(localOverride.readText(Charsets.UTF_8))
      val out = mutableMapOf<String, ManifestEntry>()
      val keys = root.keys()
      while (keys.hasNext()) {
        val k = keys.next()
        val obj = root.optJSONObject(k) ?: continue
        val u = obj.optString("url", "").trim()
        val sha = obj.optString("sha256", "").trim().lowercase(Locale.US)
        if (u.isNotEmpty()) {
          out[k] = ManifestEntry(u, sha)
        }
      }
      if (out.isNotEmpty()) return out
    }
    val yamlText = fetchTextUrl(MANIFEST_URL)
    return parseOnnxManifestYaml(yamlText)
  }

  private fun fetchTextUrl(urlStr: String): String {
    val conn = openHttpGet(urlStr, 15_000, 30_000)
    try {
      val code = conn.responseCode
      if (code !in 200..299) {
        throw IllegalStateException("OCR_MANIFEST_HTTP_$code")
      }
      return conn.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
    } finally {
      conn.disconnect()
    }
  }

  private fun parseOnnxManifestYaml(yamlText: String): Map<String, ManifestEntry> {
    val result = mutableMapOf<String, ManifestEntry>()
    var topSection = ""
    var currentKey = ""
    var curUrl = ""
    var curSha = ""

    fun flushCurrent() {
      if ((topSection == "onnxruntime" || topSection == "onnx") && currentKey.isNotEmpty() && curUrl.isNotEmpty()) {
        result[currentKey] = ManifestEntry(curUrl, curSha.lowercase(Locale.US))
      }
      curUrl = ""
      curSha = ""
    }

    for (rawLine in yamlText.lineSequence()) {
      val trimmed = rawLine.trim()
      if (trimmed.isEmpty() || trimmed.startsWith("#")) continue
      var indent = 0
      while (indent < rawLine.length && rawLine[indent] == ' ') indent++
      if (indent == 0 && trimmed.endsWith(":")) {
        flushCurrent()
        topSection = trimmed.removeSuffix(":")
        currentKey = ""
        continue
      }
      if (topSection != "onnxruntime" && topSection != "onnx") continue
      if (indent == 6 && trimmed.endsWith(":")) {
        flushCurrent()
        currentKey = trimmed.removeSuffix(":")
      } else if (indent >= 8 && currentKey.isNotEmpty()) {
        when {
          trimmed.startsWith("model_dir:") ->
            curUrl = trimmed.substringAfter("model_dir:").trim().trim('"', '\'')
          trimmed.startsWith("SHA256:") ->
            curSha = trimmed.substringAfter("SHA256:").trim().trim('"', '\'')
          trimmed.startsWith("sha256:") ->
            curSha = trimmed.substringAfter("sha256:").trim().trim('"', '\'')
        }
      }
    }
    flushCurrent()
    return result
  }

  private fun openHttpGet(urlStr: String, connectMs: Int, readMs: Int): HttpURLConnection {
    var current = urlStr
    for (hop in 0..5) {
      val parsed = URL(current)
      if (!parsed.protocol.equals("https", ignoreCase = true) && !parsed.protocol.equals("http", ignoreCase = true)) {
        throw IllegalArgumentException("OCR_UNSUPPORTED_SCHEME")
      }
      val conn = (parsed.openConnection() as HttpURLConnection).apply {
        instanceFollowRedirects = false
        connectTimeout = connectMs
        readTimeout = readMs
        requestMethod = "GET"
        setRequestProperty("User-Agent", "RtMaga/${BuildConfig.VERSION_NAME}")
      }
      val code = conn.responseCode
      if (code in 301..308 && hop < 5) {
        val loc = conn.getHeaderField("Location")
        conn.disconnect()
        if (loc.isNullOrBlank()) {
          throw IllegalStateException("OCR_REDIRECT_MISSING_LOCATION")
        }
        current = URL(parsed, loc).toString()
        continue
      }
      return conn
    }
    throw IllegalStateException("OCR_TOO_MANY_REDIRECTS")
  }

  private fun downloadAndVerifyFile(urlStr: String, expectedSha256: String, target: File) {
    val tmp = File(target.parentFile, "${target.name}.tmp")
    runCatching { tmp.delete() }
    val conn = openHttpGet(urlStr, 20_000, 90_000)
    try {
      val code = conn.responseCode
      if (code !in 200..299) {
        throw IllegalStateException("OCR_DOWNLOAD_HTTP_$code")
      }
      val digest = MessageDigest.getInstance("SHA-256")
      var total = 0L
      BufferedInputStream(conn.inputStream, 65_536).use { input ->
        FileOutputStream(tmp).use { output ->
          val buf = ByteArray(65_536)
          while (true) {
            val n = input.read(buf)
            if (n <= 0) break
            digest.update(buf, 0, n)
            output.write(buf, 0, n)
            total += n
          }
          output.flush()
        }
      }
      if (total < MIN_VALID_MODEL_BYTES) {
        runCatching { tmp.delete() }
        throw IllegalStateException("OCR_PACK_VERIFY_FAILED: model file too small ($total bytes)")
      }
      if (expectedSha256.length == 64) {
        val actual = digest.digest().joinToString("") { b -> String.format(Locale.US, "%02x", b) }
        if (!actual.equals(expectedSha256, ignoreCase = true)) {
          runCatching { tmp.delete() }
          throw IllegalStateException("OCR_PACK_VERIFY_FAILED: checksum mismatch for ${target.name}")
        }
      }
      if (target.exists()) {
        target.delete()
      }
      if (!tmp.renameTo(target)) {
        tmp.copyTo(target, overwrite = true)
        runCatching { tmp.delete() }
      }
    } catch (err: Exception) {
      runCatching { tmp.delete() }
      throw err
    } finally {
      conn.disconnect()
    }
  }

  private fun createSessionOptions(): OrtSession.SessionOptions {
    val threads = min(4, max(2, Runtime.getRuntime().availableProcessors() / 2))
    return OrtSession.SessionOptions().apply {
      setIntraOpNumThreads(threads)
      setOptimizationLevel(OrtSession.SessionOptions.OptLevel.ALL_OPT)
    }
  }

  private fun getDetSession(context: Context): OrtSession {
    synchronized(sessionLock) {
      detSession?.let { return it }
      val file = File(modelsDir(context), "det_v6_small.onnx")
      if (!file.isFile) {
        throw IllegalStateException("OCR_MODEL_NOT_DOWNLOADED: core")
      }
      val env = OrtEnvironment.getEnvironment()
      val created = env.createSession(file.absolutePath, createSessionOptions())
      detSession = created
      return created
    }
  }

  private fun getRecModel(context: Context, packId: String): LoadedRecModel {
    val fileName = when (packId) {
      "ko" -> "rec_v5_ko.onnx"
      "ru" -> "rec_v5_ru.onnx"
      "th" -> "rec_v5_th.onnx"
      else -> "rec_v6_small.onnx"
    }
    synchronized(sessionLock) {
      recSessions[packId]?.let { return it }
      val file = File(modelsDir(context), fileName)
      if (!file.isFile) {
        throw IllegalStateException("OCR_MODEL_NOT_DOWNLOADED: $packId")
      }
      val env = OrtEnvironment.getEnvironment()
      val session = env.createSession(file.absolutePath, createSessionOptions())
      val rawDict = session.metadata.customMetadata["character"].orEmpty()
      val lines = if (rawDict.isNotEmpty()) {
        rawDict.split('\n').map { it.trimEnd('\r') }.filter { it.isNotEmpty() }
      } else {
        emptyList()
      }
      val dict = ArrayList<String>(lines.size + 2).apply {
        add("blank")
        addAll(lines)
        add(" ")
      }
      val loaded = LoadedRecModel(session, dict)
      recSessions[packId] = loaded
      return loaded
    }
  }

  fun recognizePage(
    context: Context,
    bitmap: Bitmap,
    rawHint: String,
    scaleX: Float,
    scaleY: Float,
    isStrip: Boolean,
    sampleMeta: (Bitmap, Rect) -> BlockVisualMeta,
    mlKitLatinCrop: ((Bitmap) -> Pair<String, Float>?)?,
  ): PpOcrPageResult {
    val det = getDetSession(context)
    val boxes = detectBoxes(det, bitmap, isStrip)
    if (boxes.isEmpty()) {
      return PpOcrPageResult(script = normalizeOutputScript(rawHint), blocks = JSONArray())
    }
    val hint = rawHint.trim().lowercase(Locale.US)
    val downloaded = listDownloadedPacks(context)

    val coreModel = getRecModel(context, "core")
    val coreHasFullVi = hasFullVietnameseVocab(coreModel)

    if (hint == "vi" && mlKitLatinCrop != null && !coreHasFullVi) {
      val lines = recognizeBoxesWithVietnameseHybrid(bitmap, boxes, coreModel, sampleMeta, mlKitLatinCrop)
      return PpOcrPageResult(
        script = "latin",
        blocks = buildBlocksJson(bitmap, lines, scaleX, scaleY, "vi", sampleMeta),
      )
    }

    val explicitPack = when (hint) {
      "ko", "korean" -> if (downloaded.contains("ko")) "ko" else "core"
      "ru", "cyrillic" -> if (downloaded.contains("ru")) "ru" else "core"
      "th", "thai" -> if (downloaded.contains("th")) "th" else "core"
      else -> "core"
    }

    var activePack = explicitPack
    val activeModel = if (activePack == "core") coreModel else getRecModel(context, activePack)
    var lines = recognizeBoxesWithOnnx(bitmap, boxes, activeModel, sampleMeta)

    if (hint == "auto" || hint.isEmpty()) {
      val optionalPacks = listOf("ko", "ru", "th").filter { downloaded.contains(it) }
      if (optionalPacks.isNotEmpty() && shouldProbeOptionalScript(lines)) {
        val probeBoxes = boxes.sortedByDescending { (it.x1 - it.x0) * (it.y1 - it.y0) }.take(4)
        val garbled = looksLikeGarbledLatin(lines)
        var bestPack = activePack
        val coreScore = computeCoreScriptConfidence(lines)
        var bestOptScore = 0f
        for (optPack in optionalPacks) {
          val probeModel = getRecModel(context, optPack)
          val probeLines = recognizeBoxesWithOnnx(bitmap, probeBoxes, probeModel, sampleMeta)
          val score = computeOptionalPackScore(probeLines, optPack)
          val wins = (score >= 0.65f && garbled) ||
            (score >= 0.72f && score >= coreScore - 0.05f) ||
            (score > coreScore + 0.12f)
          if (wins && score > bestOptScore) {
            bestOptScore = score
            bestPack = optPack
          }
        }
        if (bestPack != activePack) {
          activePack = bestPack
          lines = recognizeBoxesWithOnnx(bitmap, boxes, getRecModel(context, activePack), sampleMeta)
        }
      }

      if (activePack == "core" && !coreHasFullVi && mlKitLatinCrop != null && looksLikeBrokenVietnamese(lines)) {
        val viLines = recognizeBoxesWithVietnameseHybrid(bitmap, boxes, coreModel, sampleMeta, mlKitLatinCrop)
        if (countVietnameseDiacritics(viLines) > countVietnameseDiacritics(lines) + 2) {
          return PpOcrPageResult(
            script = "latin",
            blocks = buildBlocksJson(bitmap, viLines, scaleX, scaleY, "vi", sampleMeta),
          )
        }
      }
    }

    val langTag = inferLangTag(activePack, hint, lines)
    val scriptTag = inferScriptTag(activePack, langTag)
    return PpOcrPageResult(
      script = scriptTag,
      blocks = buildBlocksJson(bitmap, lines, scaleX, scaleY, langTag, sampleMeta),
    )
  }

  private fun normalizeOutputScript(rawHint: String): String = when (rawHint.trim().lowercase(Locale.US)) {
    "ja", "japanese" -> "japanese"
    "zh", "zh-tw", "zh-cn", "chinese" -> "chinese"
    "ko", "korean" -> "korean"
    "ru", "cyrillic" -> "cyrillic"
    "th", "thai" -> "thai"
    else -> "latin"
  }

  private fun hasFullVietnameseVocab(model: LoadedRecModel): Boolean {
    val dict = model.charDict
    return dict.contains("ể") &&
      dict.contains("ờ") &&
      dict.contains("ử") &&
      dict.contains("ệ") &&
      dict.contains("ẵ") &&
      dict.contains("Ồ")
  }

  private fun looksLikeGarbledLatin(lines: List<RecLineResult>): Boolean {
    var garbled = 0
    var total = 0
    for (ln in lines) {
      for (tok in ln.text.split(Regex("\\s+"))) {
        if (tok.length < 3) continue
        var letters = 0
        var hasLower = false
        var hasInnerUpper = false
        var hasDigit = false
        for (i in tok.indices) {
          val ch = tok[i]
          when {
            ch.isLetter() -> {
              letters++
              if (ch.isLowerCase()) hasLower = true
              if (i > 0 && ch.isUpperCase()) hasInnerUpper = true
            }
            ch.isDigit() -> hasDigit = true
          }
        }
        if (letters < 3) continue
        total++
        if ((hasInnerUpper && hasLower) || (hasDigit && letters >= 2)) {
          garbled++
        }
      }
    }
    return garbled >= 2 || (total > 0 && garbled.toFloat() / total.toFloat() >= 0.25f)
  }

  private fun shouldProbeOptionalScript(lines: List<RecLineResult>): Boolean {
    if (lines.isEmpty()) return true
    var kana = 0
    var cjk = 0
    var latinWords = 0
    var confSum = 0f
    for (ln in lines) {
      confSum += ln.conf
      var latinRun = 0
      for (ch in ln.text) {
        val code = ch.code
        when (code) {
          in 0x3040..0x30FF -> {
            kana++
            latinRun = 0
          }
          in 0x3400..0x4DBF, in 0x4E00..0x9FFF -> {
            cjk++
            latinRun = 0
          }
          in 0x0041..0x005A, in 0x0061..0x007A, in 0x00C0..0x024F, in 0x1E00..0x1EFF -> {
            latinRun++
            if (latinRun == 3) latinWords++
          }
          else -> latinRun = 0
        }
      }
    }
    val meanConf = confSum / lines.size.toFloat()
    if (kana >= 3 && meanConf >= 0.72f) return false
    if (cjk >= 6 && meanConf >= 0.78f) return false
    if (looksLikeGarbledLatin(lines)) return true
    if (latinWords >= 4 && meanConf >= 0.93f) return false
    return meanConf < 0.90f || (kana == 0 && cjk < 4 && latinWords < 3)
  }

  private fun computeCoreScriptConfidence(lines: List<RecLineResult>): Float {
    if (lines.isEmpty()) return 0f
    var sum = 0f
    for (ln in lines) sum += ln.conf
    return sum / lines.size.toFloat()
  }

  private fun computeOptionalPackScore(lines: List<RecLineResult>, packId: String): Float {
    if (lines.isEmpty()) return 0f
    var targetChars = 0
    var totalChars = 0
    var confSum = 0f
    for (ln in lines) {
      confSum += ln.conf
      for (ch in ln.text) {
        if (ch.isWhitespace()) continue
        totalChars++
        val code = ch.code
        val matched = when (packId) {
          "ko" -> code in 0xAC00..0xD7AF || code in 0x1100..0x11FF
          "ru" -> code in 0x0400..0x04FF
          "th" -> code in 0x0E00..0x0E7F
          else -> false
        }
        if (matched) targetChars++
      }
    }
    if (targetChars < 2 || totalChars == 0) return 0f
    val ratio = targetChars.toFloat() / totalChars.toFloat()
    val meanConf = confSum / lines.size.toFloat()
    return if (ratio >= 0.45f) meanConf * (0.7f + 0.3f * ratio) else 0f
  }

  private fun countVietnameseDiacritics(lines: List<RecLineResult>): Int {
    var count = 0
    for (ln in lines) {
      for (ch in ln.text) {
        val code = ch.code
        if (code in 0x1E00..0x1EFF ||
          code == 0x0110 || code == 0x0111 ||
          code == 0x0102 || code == 0x0103 ||
          code == 0x01A0 || code == 0x01A1 ||
          code == 0x01AF || code == 0x01B0
        ) {
          count++
        }
      }
    }
    return count
  }

  private fun looksLikeBrokenVietnamese(lines: List<RecLineResult>): Boolean {
    var cjkOrKana = 0
    var latin = 0
    var vietHints = 0
    for (ln in lines) {
      for (ch in ln.text) {
        val code = ch.code
        when {
          code in 0x3040..0x30FF || code in 0x4E00..0x9FFF -> cjkOrKana++
          code in 0x0041..0x005A || code in 0x0061..0x007A || code in 0x00C0..0x024F || code in 0x1E00..0x1EFF -> {
            latin++
            if (code == 0x0110 || code == 0x0111 ||
              code == 0x01A0 || code == 0x01A1 ||
              code == 0x01AF || code == 0x01B0 ||
              code == 0x0102 || code == 0x0103 ||
              code in 0x1E00..0x1EFF
            ) {
              vietHints++
            }
          }
        }
      }
    }
    if (cjkOrKana > latin / 3) return false
    return vietHints >= 2
  }

  private fun inferLangTag(packId: String, hint: String, lines: List<RecLineResult>): String {
    if (packId == "ko") return "ko"
    if (packId == "ru") return "ru"
    if (packId == "th") return "th"
    if (hint in setOf("ja", "zh", "zh-tw", "en", "vi", "fr", "es", "de", "id")) {
      return hint
    }
    var kana = 0
    var cjk = 0
    var latin = 0
    for (ln in lines) {
      for (ch in ln.text) {
        val code = ch.code
        when {
          code in 0x3040..0x30FF -> kana++
          code in 0x3400..0x4DBF || code in 0x4E00..0x9FFF -> cjk++
          code in 0x0041..0x005A || code in 0x0061..0x007A -> latin++
        }
      }
    }
    return when {
      kana >= 2 -> "ja"
      cjk >= 3 && cjk >= latin -> "zh"
      else -> "und"
    }
  }

  private fun inferScriptTag(packId: String, langTag: String): String = when {
    packId == "ko" || langTag == "ko" -> "korean"
    packId == "ru" || langTag == "ru" -> "cyrillic"
    packId == "th" || langTag == "th" -> "thai"
    langTag == "ja" -> "japanese"
    langTag == "zh" || langTag == "zh-tw" -> "chinese"
    else -> "latin"
  }

  private fun detectBoxes(det: OrtSession, bitmap: Bitmap, isStrip: Boolean): List<DetectedBox> {
    val w = bitmap.width
    val h = bitmap.height
    if (isStrip && h > STRIP_BAND_H) {
      val raw = mutableListOf<DetectedBox>()
      var top = 0
      while (top < h) {
        val bh = min(STRIP_BAND_H, h - top)
        val band = Bitmap.createBitmap(bitmap, 0, top, w, bh)
        try {
          for (b in dbDetectSingle(det, band, DET_LIMIT_SIDE, DET_THRESH, DET_BOX_THRESH)) {
            raw.add(DetectedBox(b.x0, b.y0 + top, b.x1, b.y1 + top, b.score))
          }
        } finally {
          runCatching { band.recycle() }
        }
        if (top + bh >= h) break
        top += STRIP_BAND_H - STRIP_OVERLAP
      }
      return dedupBoxesByArea(raw, 0.40f, 0.65f)
    }

    val kept = dbDetectSingle(det, bitmap, DET_LIMIT_SIDE, DET_THRESH, DET_BOX_THRESH).toMutableList()
    if (max(w, h) >= 2200 || kept.size < 2) {
      val ovX = (w * 0.14f).roundToInt()
      val ovY = (h * 0.14f).roundToInt()
      val mx = w / 2
      val my = h / 2
      data class TileSpec(val x0: Int, val y0: Int, val x1: Int, val y1: Int, val cl: Boolean, val cr: Boolean, val ct: Boolean, val cb: Boolean)
      val tiles = listOf(
        TileSpec(0, 0, min(w, mx + ovX), min(h, my + ovY), false, true, false, true),
        TileSpec(max(0, mx - ovX), 0, w, min(h, my + ovY), true, false, false, true),
        TileSpec(0, max(0, my - ovY), min(w, mx + ovX), h, false, true, true, false),
        TileSpec(max(0, mx - ovX), max(0, my - ovY), w, h, true, false, true, false),
      )
      val additions = mutableListOf<DetectedBox>()
      val edgeMargin = 6
      for (tl in tiles) {
        val tw = tl.x1 - tl.x0
        val th = tl.y1 - tl.y0
        if (tw < 64 || th < 64) continue
        val crop = Bitmap.createBitmap(bitmap, tl.x0, tl.y0, tw, th)
        try {
          val found = dbDetectSingle(det, crop, DET_TILE_LIMIT_SIDE, 0.20f, 0.38f)
          for (b in found) {
            if ((tl.cl && b.x0 <= edgeMargin) ||
              (tl.cr && b.x1 >= tw - edgeMargin) ||
              (tl.ct && b.y0 <= edgeMargin) ||
              (tl.cb && b.y1 >= th - edgeMargin)
            ) {
              continue
            }
            val globalBox = DetectedBox(b.x0 + tl.x0, b.y0 + tl.y0, b.x1 + tl.x0, b.y1 + tl.y0, b.score)
            if (kept.none { boxIoU(it, globalBox) >= 0.25f || boxContain(it, globalBox) >= 0.50f }) {
              additions.add(globalBox)
            }
          }
        } finally {
          runCatching { crop.recycle() }
        }
      }
      additions.sortByDescending { (it.x1 - it.x0) * (it.y1 - it.y0) }
      for (cand in additions) {
        if (kept.none { boxIoU(it, cand) >= 0.35f || boxContain(it, cand) >= 0.60f }) {
          kept.add(cand)
        }
      }
    }
    return kept
  }

  private fun dbDetectSingle(
    det: OrtSession,
    src: Bitmap,
    limitSide: Int,
    thresh: Float,
    boxThresh: Float,
  ): List<DetectedBox> {
    val origW = src.width
    val origH = src.height
    val maxSide = max(origW, origH)
    val ratio = if (maxSide > limitSide) limitSide.toFloat() / maxSide.toFloat() else 1.0f
    val rw = max(32, ((origW * ratio) / 32f).roundToInt() * 32)
    val rh = max(32, ((origH * ratio) / 32f).roundToInt() * 32)
    val resized = if (rw == origW && rh == origH) src else Bitmap.createScaledBitmap(src, rw, rh, true)
    try {
      val pixels = IntArray(rw * rh)
      resized.getPixels(pixels, 0, rw, 0, 0, rw, rh)
      val planeSize = rw * rh
      val input = FloatArray(3 * planeSize)
      val inv255 = 1f / 255f
      val meanB = 0.485f
      val meanG = 0.456f
      val meanR = 0.406f
      val invStdB = 1f / 0.229f
      val invStdG = 1f / 0.224f
      val invStdR = 1f / 0.225f
      for (i in 0 until planeSize) {
        val px = pixels[i]
        val r = ((px ushr 16) and 0xFF) * inv255
        val g = ((px ushr 8) and 0xFF) * inv255
        val b = (px and 0xFF) * inv255
        input[i] = (b - meanB) * invStdB
        input[planeSize + i] = (g - meanG) * invStdG
        input[2 * planeSize + i] = (r - meanR) * invStdR
      }

      val env = OrtEnvironment.getEnvironment()
      val inputName = det.inputNames.first()
      var probData: FloatArray
      var outH: Int
      var outW: Int
      OnnxTensor.createTensor(env, FloatBuffer.wrap(input), longArrayOf(1L, 3L, rh.toLong(), rw.toLong())).use { tensor ->
        det.run(Collections.singletonMap(inputName, tensor)).use { results ->
          val outTensor = results[0] as OnnxTensor
          val shape = outTensor.info.shape
          outH = shape[shape.size - 2].toInt()
          outW = shape[shape.size - 1].toInt()
          val fb = outTensor.floatBuffer
          probData = FloatArray(fb.remaining())
          fb.get(probData)
        }
      }
      return extractConnectedBoxes(probData, outW, outH, origW, origH, thresh, boxThresh)
    } finally {
      if (resized !== src) {
        runCatching { resized.recycle() }
      }
    }
  }

  private fun extractConnectedBoxes(
    prob: FloatArray,
    w: Int,
    h: Int,
    origW: Int,
    origH: Int,
    thresh: Float,
    boxThresh: Float,
  ): List<DetectedBox> {
    val total = w * h
    val visited = BooleanArray(total)
    val queue = IntArray(total)
    val boxes = mutableListOf<DetectedBox>()
    val scaleX = origW.toFloat() / w.toFloat()
    val scaleY = origH.toFloat() / h.toFloat()

    for (start in 0 until total) {
      if (visited[start] || prob[start] <= thresh) continue
      var qHead = 0
      var qTail = 0
      queue[qTail++] = start
      visited[start] = true
      var minX = start % w
      var maxX = minX
      var minY = start / w
      var maxY = minY
      var scoreSum = 0.0
      var cnt = 0
      while (qHead < qTail) {
        val idx = queue[qHead++]
        val cx = idx % w
        val cy = idx / w
        scoreSum += prob[idx]
        cnt++
        if (cx < minX) minX = cx
        if (cx > maxX) maxX = cx
        if (cy < minY) minY = cy
        if (cy > maxY) maxY = cy
        if (cy > 0) {
          val up = idx - w
          if (!visited[up] && prob[up] > thresh) {
            visited[up] = true
            queue[qTail++] = up
          }
        }
        if (cy + 1 < h) {
          val dn = idx + w
          if (!visited[dn] && prob[dn] > thresh) {
            visited[dn] = true
            queue[qTail++] = dn
          }
        }
        if (cx > 0) {
          val lt = idx - 1
          if (!visited[lt] && prob[lt] > thresh) {
            visited[lt] = true
            queue[qTail++] = lt
          }
        }
        if (cx + 1 < w) {
          val rt = idx + 1
          if (!visited[rt] && prob[rt] > thresh) {
            visited[rt] = true
            queue[qTail++] = rt
          }
        }
      }
      val bw = maxX - minX + 1
      val bh = maxY - minY + 1
      if (min(bw, bh) < 2 || cnt < 6) continue
      val meanScore = (scoreSum / cnt.toDouble()).toFloat()
      if (meanScore < boxThresh) continue
      val area = bw.toFloat() * bh.toFloat()
      val perim = 2f * (bw + bh).toFloat()
      val dist = area * DET_UNCLIP_RATIO / max(perim, 1f)
      val pad = max(2f, dist * 0.72f)
      val x0 = ((minX - pad) * scaleX).roundToInt().coerceIn(0, origW - 1)
      val y0 = ((minY - pad) * scaleY).roundToInt().coerceIn(0, origH - 1)
      val x1 = ((maxX + 1 + pad) * scaleX).roundToInt().coerceIn(x0 + 1, origW)
      val y1 = ((maxY + 1 + pad) * scaleY).roundToInt().coerceIn(y0 + 1, origH)
      if (x1 - x0 >= 6 && y1 - y0 >= 6) {
        boxes.add(DetectedBox(x0, y0, x1, y1, meanScore))
      }
    }
    return boxes
  }

  private fun recognizeBoxesWithOnnx(
    bitmap: Bitmap,
    boxes: List<DetectedBox>,
    model: LoadedRecModel,
    sampleMeta: (Bitmap, Rect) -> BlockVisualMeta,
  ): List<RecLineResult> {
    val out = ArrayList<RecLineResult>(boxes.size)
    for (box in boxes) {
      val cw = box.x1 - box.x0
      val ch = box.y1 - box.y0
      if (cw < 4 || ch < 4) continue
      var crop = Bitmap.createBitmap(bitmap, box.x0, box.y0, cw, ch)
      var rotated: Bitmap? = null
      var inverted: Bitmap? = null
      try {
        val work = if (ch > cw * 1.5f) {
          val matrix = Matrix().apply { postRotate(-90f) }
          rotated = Bitmap.createBitmap(crop, 0, 0, cw, ch, matrix, true)
          rotated!!
        } else {
          crop
        }
        var best = runSingleRec(model, work)
        if (best.second < 0.85f) {
          val meta = sampleMeta(bitmap, Rect(box.x0, box.y0, box.x1, box.y1))
          if (meta.bgLum < 85f) {
            inverted = invertBitmap(work)
            val alt = runSingleRec(model, inverted!!)
            if (alt.first.isNotEmpty() && alt.second > best.second + 0.03f) {
              best = alt
            }
          }
        }
        if (best.first.isNotEmpty()) {
          out.add(RecLineResult(box, best.first, best.second))
        }
      } finally {
        runCatching { inverted?.recycle() }
        runCatching { rotated?.recycle() }
        runCatching { crop.recycle() }
      }
    }
    return out
  }

  private fun recognizeBoxesWithVietnameseHybrid(
    bitmap: Bitmap,
    boxes: List<DetectedBox>,
    fallbackModel: LoadedRecModel,
    sampleMeta: (Bitmap, Rect) -> BlockVisualMeta,
    mlKitLatinCrop: (Bitmap) -> Pair<String, Float>?,
  ): List<RecLineResult> {
    val out = ArrayList<RecLineResult>(boxes.size)
    for (box in boxes) {
      val cw = box.x1 - box.x0
      val ch = box.y1 - box.y0
      if (cw < 4 || ch < 4) continue
      val crop = Bitmap.createBitmap(bitmap, box.x0, box.y0, cw, ch)
      var padded: Bitmap? = null
      try {
        val meta = sampleMeta(bitmap, Rect(box.x0, box.y0, box.x1, box.y1))
        val targetScale = if (ch < 56) (64f / ch.toFloat()).coerceIn(1.2f, 3.0f) else 1.25f
        val sw = (cw * targetScale).roundToInt().coerceIn(16, 1800)
        val sh = (ch * targetScale).roundToInt().coerceIn(16, 600)
        val border = 14
        val canvasBmp = Bitmap.createBitmap(sw + border * 2, sh + border * 2, Bitmap.Config.ARGB_8888)
        padded = canvasBmp
        val canvas = Canvas(canvasBmp)
        val bgColor = runCatching { Color.parseColor(meta.bgHex) }.getOrDefault(Color.WHITE)
        canvas.drawColor(bgColor)
        val scaled = Bitmap.createScaledBitmap(crop, sw, sh, true)
        canvas.drawBitmap(scaled, border.toFloat(), border.toFloat(), Paint(Paint.FILTER_BITMAP_FLAG))
        runCatching { scaled.recycle() }
        val mlRes = mlKitLatinCrop(canvasBmp)
        if (mlRes != null && mlRes.first.isNotEmpty()) {
          out.add(RecLineResult(box, mlRes.first, mlRes.second))
        } else {
          val fb = runSingleRec(fallbackModel, crop)
          if (fb.first.isNotEmpty()) {
            out.add(RecLineResult(box, fb.first, fb.second))
          }
        }
      } finally {
        runCatching { padded?.recycle() }
        runCatching { crop.recycle() }
      }
    }
    return out
  }

  private fun invertBitmap(src: Bitmap): Bitmap {
    val out = Bitmap.createBitmap(src.width, src.height, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(out)
    val cm = ColorMatrix(
      floatArrayOf(
        -1f, 0f, 0f, 0f, 255f,
        0f, -1f, 0f, 0f, 255f,
        0f, 0f, -1f, 0f, 255f,
        0f, 0f, 0f, 1f, 0f,
      ),
    )
    canvas.drawBitmap(src, 0f, 0f, Paint(Paint.FILTER_BITMAP_FLAG).apply { colorFilter = ColorMatrixColorFilter(cm) })
    return out
  }

  private fun runSingleRec(model: LoadedRecModel, crop: Bitmap): Pair<String, Float> {
    val ratio = crop.width.toFloat() / max(1, crop.height).toFloat()
    val rw = ceil(REC_HEIGHT * ratio).toInt().coerceIn(8, REC_MAX_WIDTH)
    val resized = Bitmap.createScaledBitmap(crop, rw, REC_HEIGHT, true)
    try {
      val planeSize = rw * REC_HEIGHT
      val pixels = IntArray(planeSize)
      resized.getPixels(pixels, 0, rw, 0, 0, rw, REC_HEIGHT)
      val input = FloatArray(3 * planeSize)
      val scale = 1f / 127.5f
      for (i in 0 until planeSize) {
        val px = pixels[i]
        val r = ((px ushr 16) and 0xFF) * scale - 1f
        val g = ((px ushr 8) and 0xFF) * scale - 1f
        val b = (px and 0xFF) * scale - 1f
        input[i] = b
        input[planeSize + i] = g
        input[2 * planeSize + i] = r
      }
      val env = OrtEnvironment.getEnvironment()
      val inputName = model.session.inputNames.first()
      var logits: FloatArray
      var seqLen: Int
      var numClasses: Int
      OnnxTensor.createTensor(env, FloatBuffer.wrap(input), longArrayOf(1L, 3L, REC_HEIGHT.toLong(), rw.toLong())).use { tensor ->
        model.session.run(Collections.singletonMap(inputName, tensor)).use { results ->
          val outTensor = results[0] as OnnxTensor
          val shape = outTensor.info.shape
          seqLen = shape[1].toInt()
          numClasses = shape[2].toInt()
          val fb = outTensor.floatBuffer
          logits = FloatArray(fb.remaining())
          fb.get(logits)
        }
      }
      val sb = StringBuilder()
      var probSum = 0f
      var charCnt = 0
      var prevIdx = -1
      val dictSize = model.charDict.size
      for (t in 0 until seqLen) {
        val rowBase = t * numClasses
        var bestIdx = 0
        var bestVal = logits[rowBase]
        for (c in 1 until numClasses) {
          val v = logits[rowBase + c]
          if (v > bestVal) {
            bestVal = v
            bestIdx = c
          }
        }
        if (bestIdx != 0 && bestIdx != prevIdx && bestIdx < dictSize) {
          sb.append(model.charDict[bestIdx])
          probSum += bestVal.coerceIn(0f, 1f)
          charCnt++
        }
        prevIdx = bestIdx
      }
      val text = sb.toString().trim()
      val conf = if (charCnt > 0) probSum / charCnt.toFloat() else 0f
      return text to conf
    } finally {
      runCatching { resized.recycle() }
    }
  }

  private fun buildBlocksJson(
    bitmap: Bitmap,
    lines: List<RecLineResult>,
    scaleX: Float,
    scaleY: Float,
    langTag: String,
    sampleMeta: (Bitmap, Rect) -> BlockVisualMeta,
  ): JSONArray {
    val blocksOut = JSONArray()
    for (ln in lines) {
      val rect = Rect(ln.box.x0, ln.box.y0, ln.box.x1, ln.box.y1)
      val meta = sampleMeta(bitmap, rect)
      val bboxArr = JSONArray().apply {
        put((rect.left * scaleX).toDouble())
        put((rect.top * scaleY).toDouble())
        put((rect.right * scaleX).toDouble())
        put((rect.bottom * scaleY).toDouble())
      }
      val lineObj = JSONObject().apply {
        put("text", ln.text)
        put("bbox", bboxArr)
        put("conf", ln.conf.toDouble())
      }
      val linesArr = JSONArray().apply { put(lineObj) }
      val blockObj = JSONObject().apply {
        put("bbox", bboxArr)
        val br = meta.bubbleRect
        if (br != null) {
          put(
            "bubbleBbox",
            JSONArray().apply {
              put((br.left * scaleX).toDouble())
              put((br.top * scaleY).toDouble())
              put((br.right * scaleX).toDouble())
              put((br.bottom * scaleY).toDouble())
            },
          )
        }
        put("angle", 0.0)
        put("lang", langTag)
        put("bgHex", meta.bgHex)
        put("fgHex", meta.fgHex)
        put("uniform", meta.uniform)
        put("lines", linesArr)
      }
      blocksOut.put(blockObj)
    }
    return blocksOut
  }

  private fun dedupBoxesByArea(raw: List<DetectedBox>, iouThresh: Float, containThresh: Float): List<DetectedBox> {
    val sorted = raw.sortedByDescending { (it.x1 - it.x0) * (it.y1 - it.y0) }
    val kept = mutableListOf<DetectedBox>()
    for (cand in sorted) {
      if (kept.none { boxIoU(it, cand) >= iouThresh || boxContain(it, cand) >= containThresh }) {
        kept.add(cand)
      }
    }
    return kept
  }

  private fun boxIoU(a: DetectedBox, b: DetectedBox): Float {
    val ix0 = max(a.x0, b.x0)
    val iy0 = max(a.y0, b.y0)
    val ix1 = min(a.x1, b.x1)
    val iy1 = min(a.y1, b.y1)
    val iw = max(0, ix1 - ix0)
    val ih = max(0, iy1 - iy0)
    val inter = iw * ih
    if (inter <= 0) return 0f
    val aa = max(1, (a.x1 - a.x0) * (a.y1 - a.y0))
    val ab = max(1, (b.x1 - b.x0) * (b.y1 - b.y0))
    return inter.toFloat() / (aa + ab - inter).toFloat()
  }

  private fun boxContain(a: DetectedBox, b: DetectedBox): Float {
    val ix0 = max(a.x0, b.x0)
    val iy0 = max(a.y0, b.y0)
    val ix1 = min(a.x1, b.x1)
    val iy1 = min(a.y1, b.y1)
    val iw = max(0, ix1 - ix0)
    val ih = max(0, iy1 - iy0)
    val inter = iw * ih
    if (inter <= 0) return 0f
    val minA = max(1, min((a.x1 - a.x0) * (a.y1 - a.y0), (b.x1 - b.x0) * (b.y1 - b.y0)))
    return inter.toFloat() / minA.toFloat()
  }
}
