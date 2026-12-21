use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::RwLock;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

const GENERIC_PATH_TOKENS: &[&str] = &[
    "manga", "comic", "comics", "series", "title", "titles", "chapter", "chapters", "chap", "ch",
    "episode", "ep", "read", "reader", "view", "viewer", "page", "pages", "book", "volume", "vol",
    "issue", "g", "gallery", "webtoon",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CanvasMethodHint {
    C1,
    C1b,
    C2,
}

impl CanvasMethodHint {
    #[must_use]
    pub const fn as_storage_str(self) -> &'static str {
        match self {
            Self::C1 => "C1",
            Self::C1b => "C1b",
            Self::C2 => "C2",
        }
    }

    #[must_use]
    pub fn from_storage_str(raw: &str) -> Option<Self> {
        match raw.trim() {
            "C1" | "c1" => Some(Self::C1),
            "C1b" | "c1b" => Some(Self::C1b),
            "C2" | "c2" => Some(Self::C2),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StructuralRuleKey(String);

impl StructuralRuleKey {
    #[must_use]
    pub fn from_url_and_structure(
        url: &Url,
        dom_skeleton: &str,
        layout_hint: &str,
    ) -> Option<Self> {
        if !url.scheme().eq_ignore_ascii_case("https") {
            return None;
        }
        let path_shape = build_url_path_shape(url);
        let query_shape = build_query_shape(url);
        let skeleton_norm = dom_skeleton.trim();
        let layout_norm = layout_hint.trim().to_ascii_lowercase();
        let mut hasher = Sha256::new();
        hasher.update(b"rtmaga-structural-rule-v1\n");
        hasher.update(path_shape.as_bytes());
        hasher.update(b"\n");
        hasher.update(query_shape.as_bytes());
        hasher.update(b"\n");
        hasher.update(skeleton_norm.as_bytes());
        hasher.update(b"\n");
        hasher.update(layout_norm.as_bytes());
        let digest = hasher.finalize();
        let mut key = String::with_capacity(39);
        key.push_str("struct_");
        for byte in &digest[..16] {
            let _ = write!(key, "{byte:02x}");
        }
        Some(Self(key))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn build_url_path_shape(url: &Url) -> String {
    let mut parts = Vec::new();
    if let Some(segments) = url.path_segments() {
        for seg in segments {
            let trimmed = seg.trim();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.to_ascii_lowercase();
            if GENERIC_PATH_TOKENS.contains(&lower.as_str()) {
                parts.push(lower);
            } else if trimmed.chars().all(|c| c.is_ascii_digit() || c == '.') {
                parts.push("{num}".to_owned());
            } else if trimmed.len() >= 16
                && trimmed.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
            {
                parts.push("{hex}".to_owned());
            } else if lower.contains("chapter") || lower.contains("chap") || lower.contains("ep") {
                parts.push("{chap_slug}".to_owned());
            } else if trimmed.chars().any(|c| c.is_ascii_digit()) {
                parts.push("{alnum}".to_owned());
            } else {
                parts.push("{slug}".to_owned());
            }
            if parts.len() >= 8 {
                break;
            }
        }
    }
    if parts.is_empty() {
        "/".to_owned()
    } else {
        format!("/{}", parts.join("/"))
    }
}

fn build_query_shape(url: &Url) -> String {
    let mut keys: Vec<String> = url
        .query_pairs()
        .map(|(k, _)| k.trim().to_ascii_lowercase())
        .filter(|k| !k.is_empty() && !k.starts_with("utm_") && k != "fbclid" && k != "gclid")
        .collect();
    keys.sort();
    keys.dedup();
    keys.truncate(8);
    keys.join("&")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuralRuleEntry {
    pub structural_key: String,
    pub winning_layer: u8,
    pub canvas_method_hint: Option<CanvasMethodHint>,
    pub hit_count: u64,
    pub updated_at: i64,
}

#[async_trait]
pub trait StructuralRuleStore: Send + Sync + std::fmt::Debug {
    async fn get(&self, key: &StructuralRuleKey) -> Option<StructuralRuleEntry>;
    async fn upsert(&self, entry: StructuralRuleEntry);
    async fn invalidate(&self, key: &StructuralRuleKey);
}

#[derive(Debug, Default)]
pub struct InMemoryStructuralRuleStore {
    entries: RwLock<HashMap<String, StructuralRuleEntry>>,
}

impl InMemoryStructuralRuleStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

#[async_trait]
impl StructuralRuleStore for InMemoryStructuralRuleStore {
    async fn get(&self, key: &StructuralRuleKey) -> Option<StructuralRuleEntry> {
        let guard = self.entries.read().ok()?;
        guard.get(key.as_str()).cloned()
    }

    async fn upsert(&self, entry: StructuralRuleEntry) {
        if let Ok(mut guard) = self.entries.write() {
            guard.insert(entry.structural_key.clone(), entry);
        }
    }

    async fn invalidate(&self, key: &StructuralRuleKey) {
        if let Ok(mut guard) = self.entries.write() {
            guard.remove(key.as_str());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_structure_across_different_https_hosts_shares_key() {
        let a =
            Url::parse("https://alpha.example/series/hero-story/chapter-12?page=1").expect("url");
        let b =
            Url::parse("https://beta.example/series/other-title/chapter-99?page=3").expect("url");
        let key_a = StructuralRuleKey::from_url_and_structure(&a, "div.reader>img", "img_list")
            .expect("key");
        let key_b = StructuralRuleKey::from_url_and_structure(&b, "div.reader>img", "img_list")
            .expect("key");
        assert_eq!(key_a, key_b, "structural keys must ignore hostname");
        assert!(
            !key_a.as_str().contains("alpha"),
            "key must never contain host"
        );
        assert!(
            !key_a.as_str().contains("beta"),
            "key must never contain host"
        );
    }

    #[test]
    fn non_https_url_is_not_eligible_for_rule_cache() {
        let http_url = Url::parse("http://plain.example/series/demo/chapter-1").expect("url");
        assert!(
            StructuralRuleKey::from_url_and_structure(&http_url, "div.reader", "img").is_none(),
            "only https URLs may use structural rule cache"
        );
    }

    #[tokio::test]
    async fn in_memory_store_roundtrips_and_invalidates_hint() {
        let store = InMemoryStructuralRuleStore::new();
        let u = Url::parse("https://reader.example/read/5501").expect("url");
        let key =
            StructuralRuleKey::from_url_and_structure(&u, "main>canvas", "canvas").expect("key");
        let entry = StructuralRuleEntry {
            structural_key: key.as_str().to_owned(),
            winning_layer: 4,
            canvas_method_hint: Some(CanvasMethodHint::C1b),
            hit_count: 1,
            updated_at: 1_700_000_000,
        };
        store.upsert(entry.clone()).await;
        assert_eq!(store.get(&key).await, Some(entry), "entry should load");
        store.invalidate(&key).await;
        assert!(store.get(&key).await.is_none(), "entry should invalidate");
    }
}
