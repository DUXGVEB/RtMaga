CREATE TABLE IF NOT EXISTS domain_extraction_rules (
    domain TEXT NOT NULL,
    kind TEXT NOT NULL CHECK (kind IN ('manga', 'source')),
    rule_json TEXT NOT NULL,
    checksum TEXT NOT NULL,
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (domain, kind)
);

CREATE TABLE IF NOT EXISTS engine_tune_journal (
    task_id INTEGER PRIMARY KEY,
    domain TEXT NOT NULL,
    kind TEXT NOT NULL,
    action TEXT NOT NULL,
    state TEXT NOT NULL,
    temp_dir TEXT,
    updated_at INTEGER NOT NULL
);
