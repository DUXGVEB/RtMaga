//! Adaptive comic content extraction strategies (Native HTML and Structured Data / APIs).

pub mod html;
pub mod structured;

pub use html::{
    HtmlExtractionOutput, HtmlMinimumPolicy, extract_chapter_html_adaptive,
    extract_chapter_with_cached_selector,
};
pub use structured::{
    JsonImageDiscovery, StructuredChapterExtraction, discover_images_in_json,
    extract_chapters_from_json_value, extract_structured_chapter, extract_structured_manga,
    is_unsupported_api_payload,
};
