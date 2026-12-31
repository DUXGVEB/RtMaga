CREATE TABLE domain_extraction_rules_new (
    domain TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('manga', 'source', 'chapter')),
    rule_json TEXT NOT NULL,
    checksum TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (domain, kind)
);

INSERT INTO domain_extraction_rules_new (domain, kind, rule_json, checksum, updated_at)
SELECT domain, kind, rule_json, checksum, updated_at FROM domain_extraction_rules;

DROP TABLE domain_extraction_rules;

ALTER TABLE domain_extraction_rules_new RENAME TO domain_extraction_rules;

CREATE TABLE IF NOT EXISTS chapter_tune_undo_snapshots (
    manga_id INTEGER PRIMARY KEY REFERENCES manga(id) ON DELETE CASCADE,
    chapters_json TEXT NOT NULL,
    history_json TEXT,
    updated_at INTEGER NOT NULL
);
