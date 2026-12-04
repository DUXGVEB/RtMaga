package com.rtmaga.reader

import android.content.Context
import java.io.File

/**
 * Shared storage reclamation helper that removes transient chapter page image files while
 * preserving small manga cover thumbnails (`cache/img/covers`), WebView's HTTP cover cache,
 * and SQLite user/per-manga data.
 */
object StorageCleaner {
  fun purgeTransientPageCache(context: Context) {
    try {
      val pagesDir = File(context.filesDir, "cache/img/pages")
      if (pagesDir.exists()) {
        pagesDir.deleteRecursively()
        pagesDir.mkdirs()
      }
      // Also sweep any legacy flat shard directories left outside `covers/` and `pages/`.
      val imgRoot = File(context.filesDir, "cache/img")
      if (imgRoot.isDirectory) {
        imgRoot.listFiles()?.forEach { child ->
          if (child.name != "covers" && child.name != "pages") {
            child.deleteRecursively()
          }
        }
      }
    } catch (_: Exception) {
      // Best-effort cleanup; Rust startup sweep guarantees reconciliation on next launch.
    }
  }
}
