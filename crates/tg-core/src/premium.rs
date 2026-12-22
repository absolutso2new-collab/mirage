//! AyuGram-compatible Local Telegram Premium codec.
//! Allows using and displaying Telegram custom emojis without an official Premium subscription
//! by encoding custom emojis as markdown links `[emoji](tg://emoji?id=DOCUMENT_ID)` or bare `tg://emoji?id=DOCUMENT_ID`.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCustomEmojiSpan {
    pub document_id: i64,
    pub fallback_emoji: String,
    pub start: usize,
    pub end: usize,
}

/// Encodes a custom emoji into an AyuGram-compatible markdown link `[fallback](tg://emoji?id=DOCUMENT_ID)`.
pub fn encode_local_premium_emoji(fallback_emoji: &str, document_id: i64) -> String {
    let fallback = if fallback_emoji.is_empty() {
        "✨"
    } else {
        fallback_emoji
    };
    format!("[{fallback}](tg://emoji?id={document_id})")
}

/// Deterministically parses both markdown links `[🔥](tg://emoji?id=5312345)` and bare links `tg://emoji?id=5312345`.
/// Uses pure Rust byte-slice parsing with zero heavy regex dependencies.
pub fn extract_local_premium_emojis(text: &str) -> Vec<LocalCustomEmojiSpan> {
    let mut spans = Vec::new();
    let bytes = text.as_bytes();
    let pattern = b"tg://emoji?id=";
    let pat_len = pattern.len();

    let mut idx = 0;
    while idx + pat_len <= bytes.len() {
        if &bytes[idx..idx + pat_len] == pattern {
            // Check if preceded by "]("
            let has_markdown_prefix = idx >= 2 && &bytes[idx - 2..idx] == b"](";

            if has_markdown_prefix {
                // Look backwards for matching '[' on the same line
                let mut start_bracket = None;
                for b_idx in (0..idx - 2).rev() {
                    if bytes[b_idx] == b'[' {
                        start_bracket = Some(b_idx);
                        break;
                    } else if bytes[b_idx] == b'\n' || bytes[b_idx] == b']' {
                        break;
                    }
                }

                if let Some(open_idx) = start_bracket {
                    let fallback_bytes = &bytes[open_idx + 1..idx - 2];
                    let fallback = String::from_utf8_lossy(fallback_bytes).to_string();

                    // Parse document_id digits after pattern
                    let id_start = idx + pat_len;
                    let mut id_end = id_start;
                    while id_end < bytes.len() && bytes[id_end].is_ascii_digit() {
                        id_end += 1;
                    }

                    if id_end > id_start && id_end < bytes.len() && bytes[id_end] == b')' {
                        if let Ok(id_str) = std::str::from_utf8(&bytes[id_start..id_end]) {
                            if let Ok(doc_id) = id_str.parse::<i64>() {
                                spans.push(LocalCustomEmojiSpan {
                                    document_id: doc_id,
                                    fallback_emoji: fallback,
                                    start: open_idx,
                                    end: id_end + 1, // inclusive of ')'
                                });
                                idx = id_end + 1;
                                continue;
                            }
                        }
                    }
                }
            }

            // Bare tg://emoji?id=DOCUMENT_ID
            let id_start = idx + pat_len;
            let mut id_end = id_start;
            while id_end < bytes.len() && bytes[id_end].is_ascii_digit() {
                id_end += 1;
            }

            if id_end > id_start {
                if let Ok(id_str) = std::str::from_utf8(&bytes[id_start..id_end]) {
                    if let Ok(doc_id) = id_str.parse::<i64>() {
                        spans.push(LocalCustomEmojiSpan {
                            document_id: doc_id,
                            fallback_emoji: "✨".to_string(),
                            start: idx,
                            end: id_end,
                        });
                        idx = id_end;
                        continue;
                    }
                }
            }
        }
        idx += 1;
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_and_extract_emojis() {
        let encoded = encode_local_premium_emoji("🔥", 5312345);
        assert_eq!(encoded, "[🔥](tg://emoji?id=5312345)");

        let text = "Hello [🔥](tg://emoji?id=5312345) and bare tg://emoji?id=999888 test!";
        let spans = extract_local_premium_emojis(text);
        assert_eq!(spans.len(), 2);

        assert_eq!(spans[0].document_id, 5312345);
        assert_eq!(spans[0].fallback_emoji, "🔥");
        assert_eq!(&text[spans[0].start..spans[0].end], "[🔥](tg://emoji?id=5312345)");

        assert_eq!(spans[1].document_id, 999888);
        assert_eq!(spans[1].fallback_emoji, "✨");
        assert_eq!(&text[spans[1].start..spans[1].end], "tg://emoji?id=999888");
    }
}
