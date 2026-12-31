const MEDIA_EXTENSIONS: [&str; 9] = [
    "jpg", "jpeg", "png", "webp", "gif", "avif", "bmp", "mp4", "webm",
];
const IMAGE_FORMATS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "gif"];

pub const BLOCKED_MESSAGE: &str = "This link is a single image or post, not a series or source.";

pub fn gate(input: &str) -> u8 {
    u8::from(as_link(input).is_none_or(|link| is_story_candidate(&link)))
}

fn as_link(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered.starts_with("http://") || lowered.starts_with("https://") {
        return Some(lowered);
    }
    let bare = lowered.strip_prefix("//").unwrap_or(&lowered);
    let host = bare.split(['/', '?', '#']).next().unwrap_or("");
    let is_domain = host
        .split_once('.')
        .is_some_and(|(name, suffix)| !name.is_empty() && !suffix.is_empty());
    is_domain.then(|| format!("https://{bare}"))
}

fn is_story_candidate(url: &str) -> bool {
    let lowered = url.trim().to_ascii_lowercase();
    let Some(rest) = lowered
        .strip_prefix("https://")
        .or_else(|| lowered.strip_prefix("http://"))
    else {
        return false;
    };
    let rest = rest.split('#').next().unwrap_or("");
    let (location, query) = rest.split_once('?').unwrap_or((rest, ""));
    let mut parts = location.split('/');
    if parts.next().unwrap_or("").is_empty() {
        return false;
    }
    let segments: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    !(is_media_file(&segments) || is_media_query(query) || is_post_path(&segments))
}

fn is_media_file(segments: &[&str]) -> bool {
    segments
        .last()
        .and_then(|name| name.rsplit_once('.'))
        .is_some_and(|(_, extension)| MEDIA_EXTENSIONS.contains(&extension))
}

fn is_media_query(query: &str) -> bool {
    let pairs: Vec<(&str, &str)> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .collect();
    let has_image_format = pairs
        .iter()
        .any(|(key, value)| matches!(*key, "format" | "fm") && IMAGE_FORMATS.contains(value));
    let is_booru_post = pairs.contains(&("page", "post"))
        && pairs.contains(&("s", "view"))
        && pairs
            .iter()
            .any(|(key, value)| *key == "id" && is_number(value, 1));
    has_image_format || is_booru_post
}

fn is_post_path(segments: &[&str]) -> bool {
    match segments {
        ["posts", id] | ["post", "view" | "show", id, ..] => is_number(id, 5),
        ["r", _, "comments", ..] => true,
        _ => segments.windows(2).any(|pair| match pair[0] {
            "status" => is_number(pair[1], 8),
            "pin" | "art" => is_number(trailing_id(pair[1]), 6),
            "artworks" => is_number(pair[1], 5),
            _ => false,
        }),
    }
}

fn trailing_id(segment: &str) -> &str {
    segment.rsplit('-').next().unwrap_or(segment)
}

fn is_number(text: &str, min_length: usize) -> bool {
    text.len() >= min_length && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::gate;

    #[test]
    fn blocks_single_media_and_posts() {
        for path in [
            "pin/100000000000000001/",
            "originals/aa/sample.jpg",
            "user/status/1000000000000000001",
            "user/status/1000000000000000001/photo/1",
            "index.php?page=post&s=view&id=1000001",
            "posts/100001",
            "post/show/100001",
            "post/view/100001",
            "en/artworks/100001",
            "artist/art/sample-title-100001",
            "r/sample/comments/abc123/post",
            "media/sample?format=jpg",
            "media/sample?fm=webp",
            "clip/sample.mp4",
        ] {
            assert_eq!(gate(&format!("https://example.com/{path}")), 0, "{path}");
            assert_eq!(gate(&format!("example.com/{path}")), 0, "{path}");
        }
    }

    #[test]
    fn passes_other_input() {
        for input in [
            "",
            "example.com",
            "https://example.com/",
            "https://example.com/#/manga/sample",
            "https://example.com/title/sample",
            "https://example.com/series/sample/chapter/10001",
            "sample",
            "sample manga name",
            "Re.Sample",
            "Sample/Stay",
            "vol.2",
            "sample status 1000000000000000001",
        ] {
            assert_eq!(gate(input), 1, "{input}");
        }
    }
}
