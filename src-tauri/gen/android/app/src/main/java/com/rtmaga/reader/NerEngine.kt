package com.rtmaga.reader

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.File
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.nio.LongBuffer
import java.security.MessageDigest
import java.util.Locale
import kotlin.math.exp

private data class NerManifestEntry(
  val url: String,
  val sha256: String,
)

internal object NerEngine {
  private const val MODELS_SUBDIR = "ner_models"
  private const val MODEL_FILE_NAME = "modernbert_ja_30m_manga_int8.onnx"
  private const val TOKENIZER_FILE_NAME = "tokenizer.json"
  private const val MANIFEST_FILE_NAME = "manifest.json"
  private const val MIN_VALID_MODEL_BYTES = 10_000_000L
  private const val MIN_VALID_TOKENIZER_BYTES = 100_000L
  private const val INTRA_OP_THREADS = 4

  private val sessionLock = Any()
  private var nerSession: OrtSession? = null

  private fun modelsDir(context: Context): File = File(context.filesDir, MODELS_SUBDIR)

  fun modelFile(context: Context): File = File(modelsDir(context), MODEL_FILE_NAME)

  fun tokenizerFile(context: Context): File = File(modelsDir(context), TOKENIZER_FILE_NAME)

  fun isReady(context: Context): Boolean {
    val model = modelFile(context)
    val tok = tokenizerFile(context)
    return model.isFile &&
      model.length() >= MIN_VALID_MODEL_BYTES &&
      tok.isFile &&
      tok.length() >= MIN_VALID_TOKENIZER_BYTES
  }

  fun tokenizerPathIfReady(context: Context): String? {
    if (!isReady(context)) return null
    return tokenizerFile(context).absolutePath
  }

  fun releaseAll() {
    synchronized(sessionLock) {
      runCatching { nerSession?.close() }
      nerSession = null
    }
  }

  fun deleteModel(context: Context): Boolean {
    releaseAll()
    val dir = modelsDir(context)
    runCatching { File(dir, MODEL_FILE_NAME).delete() }
    runCatching { File(dir, "$MODEL_FILE_NAME.tmp").delete() }
    runCatching { File(dir, TOKENIZER_FILE_NAME).delete() }
    runCatching { File(dir, "$TOKENIZER_FILE_NAME.tmp").delete() }
    return isReady(context)
  }

  fun downloadModel(context: Context): Boolean {
    val dir = modelsDir(context)
    dir.mkdirs()
    if (isReady(context)) return true
    val manifestFile = File(dir, MANIFEST_FILE_NAME)
    if (!manifestFile.isFile) {
      throw IllegalStateException("NER_MANIFEST_MISSING: place manifest.json or model files in ${dir.name}")
    }
    val root = JSONObject(manifestFile.readText(Charsets.UTF_8))
    val modelEntry = parseManifestEntry(root, "model")
      ?: throw IllegalStateException("NER_MANIFEST_KEY_MISSING: model")
    val tokEntry = parseManifestEntry(root, "tokenizer")
      ?: throw IllegalStateException("NER_MANIFEST_KEY_MISSING: tokenizer")

    val targetModel = modelFile(context)
    if (!targetModel.isFile || targetModel.length() < MIN_VALID_MODEL_BYTES) {
      downloadAndVerify(modelEntry.url, modelEntry.sha256, targetModel, MIN_VALID_MODEL_BYTES)
    }
    val targetTok = tokenizerFile(context)
    if (!targetTok.isFile || targetTok.length() < MIN_VALID_TOKENIZER_BYTES) {
      downloadAndVerify(tokEntry.url, tokEntry.sha256, targetTok, MIN_VALID_TOKENIZER_BYTES)
    }
    return isReady(context)
  }

  private fun parseManifestEntry(root: JSONObject, key: String): NerManifestEntry? {
    val obj = root.optJSONObject(key) ?: return null
    val url = obj.optString("url", "").trim()
    val sha = obj.optString("sha256", "").trim().lowercase(Locale.US)
    if (url.isEmpty()) return null
    return NerManifestEntry(url, sha)
  }

  private fun downloadAndVerify(urlStr: String, expectedSha: String, dest: File, minBytes: Long) {
    val tmp = File(dest.parentFile, "${dest.name}.tmp")
    runCatching { tmp.delete() }
    val conn = (URL(urlStr).openConnection() as HttpURLConnection).apply {
      requestMethod = "GET"
      connectTimeout = 15_000
      readTimeout = 60_000
      instanceFollowRedirects = true
    }
    try {
      val code = conn.responseCode
      if (code !in 200..299) {
        throw IllegalStateException("NER_DOWNLOAD_HTTP_$code")
      }
      val digest = MessageDigest.getInstance("SHA-256")
      val buf = ByteArray(16_384)
      var total = 0L
      BufferedInputStream(conn.inputStream).use { input ->
        FileOutputStream(tmp).use { output ->
          while (true) {
            val read = input.read(buf)
            if (read <= 0) break
            output.write(buf, 0, read)
            digest.update(buf, 0, read)
            total += read
          }
          output.flush()
        }
      }
      if (total < minBytes) {
        runCatching { tmp.delete() }
        throw IllegalStateException("NER_DOWNLOAD_TRUNCATED: $total bytes")
      }
      if (expectedSha.length == 64) {
        val actualSha = digest.digest().joinToString("") { "%02x".format(it) }
        if (!actualSha.equals(expectedSha, ignoreCase = true)) {
          runCatching { tmp.delete() }
          throw IllegalStateException("NER_SHA256_MISMATCH")
        }
      }
      if (dest.exists()) {
        runCatching { dest.delete() }
      }
      if (!tmp.renameTo(dest)) {
        runCatching { tmp.delete() }
        throw IllegalStateException("NER_ATOMIC_RENAME_FAILED")
      }
    } finally {
      conn.disconnect()
    }
  }

  private fun getOrCreateSession(context: Context): OrtSession {
    synchronized(sessionLock) {
      nerSession?.let { return it }
      val file = modelFile(context)
      if (!file.isFile || file.length() < MIN_VALID_MODEL_BYTES) {
        throw IllegalStateException("NER_MODEL_NOT_DOWNLOADED")
      }
      val env = OrtEnvironment.getEnvironment()
      val opts = OrtSession.SessionOptions().apply {
        setIntraOpNumThreads(INTRA_OP_THREADS)
        setInterOpNumThreads(1)
        setOptimizationLevel(OrtSession.SessionOptions.OptLevel.ALL_OPT)
      }
      val session = opts.use { env.createSession(file.absolutePath, it) }
      nerSession = session
      return session
    }
  }

  fun runTokenInference(
    context: Context,
    inputIdsFlat: LongArray,
    attentionMaskFlat: LongArray,
    batchSize: Int,
    seqLen: Int,
  ): JSONObject {
    if (batchSize <= 0 || seqLen <= 0) {
      return JSONObject().put("predictions", JSONArray())
    }
    val expectedLen = batchSize * seqLen
    if (inputIdsFlat.size != expectedLen || attentionMaskFlat.size != expectedLen) {
      throw IllegalArgumentException("NER_TENSOR_SHAPE_MISMATCH")
    }
    val env = OrtEnvironment.getEnvironment()
    val session = getOrCreateSession(context)
    val shape = longArrayOf(batchSize.toLong(), seqLen.toLong())

    OnnxTensor.createTensor(env, LongBuffer.wrap(inputIdsFlat), shape).use { idsTensor ->
      OnnxTensor.createTensor(env, LongBuffer.wrap(attentionMaskFlat), shape).use { maskTensor ->
        val inputs = mapOf(
          "input_ids" to idsTensor,
          "attention_mask" to maskTensor,
        )
        session.run(inputs).use { result ->
          @Suppress("UNCHECKED_CAST")
          val logits = result[0].value as Array<Array<FloatArray>>
          val batchJson = JSONArray()
          for (b in 0 until batchSize) {
            val seqJson = JSONArray()
            val row = logits[b]
            for (t in 0 until seqLen) {
              val scores = row[t]
              var bestIdx = 0
              var bestVal = Float.NEGATIVE_INFINITY
              for (c in scores.indices) {
                if (scores[c] > bestVal) {
                  bestVal = scores[c]
                  bestIdx = c
                }
              }
              var expSum = 0.0
              for (c in scores.indices) {
                expSum += exp((scores[c] - bestVal).toDouble())
              }
              val prob = if (expSum > 0.0) (1.0 / expSum).toFloat() else 0.0f
              val pair = JSONArray()
              pair.put(bestIdx)
              pair.put(prob.toDouble())
              seqJson.put(pair)
            }
            batchJson.put(seqJson)
          }
          return JSONObject().put("predictions", batchJson)
        }
      }
    }
  }
}
