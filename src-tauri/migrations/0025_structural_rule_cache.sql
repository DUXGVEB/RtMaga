CREATE TABLE IF NOT EXISTS structural_rule_cache (
    structural_key TEXT PRIMARY KEY,
    winning_layer INTEGER NOT NULL,
    canvas_method_hint TEXT,
    hit_count INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_structural_rule_cache_updated
    ON structural_rule_cache(updated_at DESC);
