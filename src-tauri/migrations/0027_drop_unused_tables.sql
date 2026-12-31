-- Cleanup unused legacy, mirror, AI/OCR, and unreferenced cache tables.
DROP TABLE IF EXISTS mirror_suggestion;
DROP TABLE IF EXISTS source_fallback;
DROP TABLE IF EXISTS ai_chapter_memory;
DROP TABLE IF EXISTS ai_translation_cache;
DROP TABLE IF EXISTS ai_ocr_cache;
DROP TABLE IF EXISTS series_glossary;
DROP TABLE IF EXISTS series_ai_context;
DROP TABLE IF EXISTS manga_selected_version;
DROP TABLE IF EXISTS chapter_version;
DROP TABLE IF EXISTS source_rule_spec;
DROP TABLE IF EXISTS cbz_chapter_archive;
DROP TABLE IF EXISTS saved_source_learned_backup;
DROP TABLE IF EXISTS http_validator;
DROP TABLE IF EXISTS failure_report;
DROP TABLE IF EXISTS catalog_map;
