//! Standalone Telegram Desktop / AyuGram compatible Chat History Exporter (HTML + JSON).
//!
//! Exports chronological chat history (including locally preserved deleted messages in Ghost Vault!)
//! plus optional media files (photos, videos, voice notes, round videos, stickers, GIFs, documents)
//! into `Downloads/MirageExport/ChatExport_<Title>_<Date>/` (or fallback `<data_dir>/exports/`).

use anyhow::Result;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use tg_core::ipc::{ChatExportRequest, ChatExportResponse};
use tg_core::models::{MediaKind, MessageRecord};

pub fn sanitize_export_folder_name(title: &str, chat_id: i64) -> String {
    let cleaned: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('_');
    let base = if trimmed.is_empty() {
        format!("Chat_{}", chat_id.unsigned_abs())
    } else {
        trimmed.chars().take(42).collect()
    };
    base.replace("  ", " ")
}

pub fn resolve_base_exports_dir(fallback_data_dir: &Path) -> PathBuf {
    if let Ok(user_profile) = std::env::var("USERPROFILE") {
        let dl = PathBuf::from(user_profile).join("Downloads");
        if dl.exists() && dl.is_dir() {
            return dl.join("Mirage Desktop");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let dl = PathBuf::from(home).join("Downloads");
        if dl.exists() && dl.is_dir() {
            return dl.join("Mirage Desktop");
        }
    }
    fallback_data_dir.join("exports")
}

pub fn should_include_media_kind(req: &ChatExportRequest, kind: Option<MediaKind>) -> bool {
    match kind {
        Some(MediaKind::Photo) => req.include_photos,
        Some(MediaKind::Video) => req.include_videos,
        Some(MediaKind::Voice) | Some(MediaKind::Audio) => req.include_voice,
        Some(MediaKind::RoundVideo) => req.include_round_videos,
        Some(MediaKind::Sticker) => req.include_stickers,
        Some(MediaKind::Gif) => req.include_gifs,
        Some(MediaKind::Document) | Some(MediaKind::Other) => req.include_files,
        None => false,
    }
}

pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn format_utc_offset_timestamp(ts: i64) -> (String, String) {
    // Simple local-friendly ISO/human formatting without external heavy chrono crate
    let secs = ts.max(0) as u64;
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hh = rem / 3600;
    let mm = (rem % 3600) / 60;
    let ss = rem % 60;

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    let day_str = format!("{year:04}-{m:02}-{d:02}");
    let time_str = format!("{hh:02}:{mm:02}:{ss:02}");
    (day_str, time_str)
}

pub fn render_standalone_export_html(
    chat_title: &str,
    chat_id: i64,
    messages: &[MessageRecord],
    rel_media_paths: &HashMap<i64, String>,
) -> String {
    let safe_title = escape_html(chat_title);
    let mut html = String::with_capacity(messages.len() * 320 + 4096);
    html.push_str(&format!(
        r#"<!DOCTYPE html>
<html lang="ru">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<title>Экспорт чата — {safe_title}</title>
<style>
  :root {{
    color-scheme: dark;
    --bg: #0e1217;
    --panel: #171d25;
    --in-bg: #1c242f;
    --out-bg: #254566;
    --text: #eef2f6;
    --muted: #8b98a9;
    --accent: #58a6ff;
    --danger: #ff6b6b;
  }}
  * {{ box-sizing: border-box; }}
  body {{
    margin: 0;
    background: var(--bg);
    color: var(--text);
    font-family: "Segoe UI", -apple-system, BlinkMacSystemFont, Roboto, sans-serif;
    line-height: 1.45;
  }}
  .header {{
    position: sticky;
    top: 0;
    z-index: 10;
    background: rgba(23, 29, 37, 0.96);
    border-bottom: 1px solid rgba(255,255,255,0.08);
    padding: 14px 24px;
    display: flex;
    align-items: center;
    justify-content: space-between;
  }}
  .header-title {{ font-size: 17px; font-weight: 600; }}
  .header-sub {{ font-size: 12.5px; color: var(--muted); }}
  .stream {{
    max-width: 780px;
    margin: 0 auto;
    padding: 20px 16px 60px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }}
  .date-divider {{
    align-self: center;
    margin: 12px 0 6px;
    padding: 4px 12px;
    border-radius: 999px;
    background: rgba(255,255,255,0.07);
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
  }}
  .msg {{
    max-width: 78%;
    padding: 9px 13px;
    border-radius: 14px;
    background: var(--in-bg);
    align-self: flex-start;
    word-break: break-word;
  }}
  .msg.outgoing {{
    background: var(--out-bg);
    align-self: flex-end;
  }}
  .msg.deleted {{
    border: 1px dashed rgba(255, 107, 107, 0.45);
  }}
  .sender {{
    font-size: 12.5px;
    font-weight: 600;
    color: var(--accent);
    margin-bottom: 3px;
  }}
  .reply {{
    border-left: 2.5px solid var(--accent);
    padding-left: 8px;
    margin-bottom: 5px;
    font-size: 12px;
    color: var(--muted);
  }}
  .text {{
    white-space: pre-wrap;
    font-size: 14px;
  }}
  .media-box {{ margin: 6px 0; }}
  .media-box img, .media-box video {{
    max-width: 100%;
    max-height: 420px;
    border-radius: 10px;
    display: block;
  }}
  .media-link {{
    display: inline-block;
    padding: 6px 10px;
    border-radius: 8px;
    background: rgba(255,255,255,0.08);
    color: var(--accent);
    text-decoration: none;
    font-size: 13px;
  }}
  .meta {{
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
    font-size: 11px;
    color: rgba(255,255,255,0.58);
  }}
  .badge-del {{ color: var(--danger); font-weight: 600; }}
  .reactions {{ display: flex; flex-wrap: wrap; gap: 4px; margin-top: 5px; }}
  .rx {{
    padding: 2px 7px;
    border-radius: 999px;
    background: rgba(255,255,255,0.1);
    font-size: 12px;
  }}
</style>
</head>
<body>
  <div class="header">
    <div>
      <div class="header-title">{safe_title}</div>
      <div class="header-sub">ID чата: {chat_id} · Сообщений: {}</div>
    </div>
    <div class="header-sub">Mirage Desktop Export</div>
  </div>
  <div class="stream">
"#,
        messages.len()
    ));

    let mut current_day = String::new();
    for m in messages {
        let (day_str, time_str) = format_utc_offset_timestamp(m.sent_at);
        if day_str != current_day {
            current_day = day_str.clone();
            html.push_str(&format!(r#"    <div class="date-divider">{day_str}</div>"#));
            html.push('\n');
        }

        let mut classes = String::from("msg");
        if m.is_outgoing {
            classes.push_str(" outgoing");
        }
        if m.is_deleted {
            classes.push_str(" deleted");
        }
        html.push_str(&format!(
            r#"    <div class="{classes}" id="msg{}">"#,
            m.message_id
        ));
        html.push('\n');

        let sender = m
            .sender_name
            .as_deref()
            .unwrap_or(if m.is_outgoing { "Вы" } else { chat_title });
        html.push_str(&format!(
            r#"      <div class="sender">{}</div>"#,
            escape_html(sender)
        ));
        html.push('\n');

        if let Some(reply_id) = m.reply_to_msg_id {
            html.push_str(&format!(
                r##"      <div class="reply"><a href="#msg{reply_id}" style="color:inherit;text-decoration:none;">В ответ на сообщение #{reply_id}</a></div>"##
            ));
            html.push('\n');
        }

        if let Some(rel_path) = rel_media_paths.get(&m.message_id) {
            let safe_rel = escape_html(rel_path);
            let low = rel_path.to_ascii_lowercase();
            html.push_str(r#"      <div class="media-box">"#);
            if low.ends_with(".jpg")
                || low.ends_with(".jpeg")
                || low.ends_with(".png")
                || low.ends_with(".webp")
                || low.ends_with(".gif")
            {
                html.push_str(&format!(r#"<a href="{safe_rel}" target="_blank"><img src="{safe_rel}" loading="lazy" alt="Медиа" /></a>"#));
            } else if low.ends_with(".mp4") || low.ends_with(".webm") {
                html.push_str(&format!(r#"<video src="{safe_rel}" controls preload="metadata"></video>"#));
            } else if low.ends_with(".ogg")
                || low.ends_with(".opus")
                || low.ends_with(".wav")
                || low.ends_with(".mp3")
                || low.ends_with(".m4a")
            {
                html.push_str(&format!(r#"<audio src="{safe_rel}" controls preload="metadata"></audio>"#));
            } else {
                let label = escape_html(m.media_file_name.as_deref().unwrap_or(rel_path));
                html.push_str(&format!(r#"<a class="media-link" href="{safe_rel}" download>📎 {label}</a>"#));
            }
            html.push_str("</div>\n");
        } else if m.has_media {
            let kind_lbl = m.media_kind.as_ref().map(|k| k.as_str()).unwrap_or("media");
            let fname = m.media_file_name.as_deref().unwrap_or("");
            html.push_str(&format!(
                r#"      <div class="reply">[Вложение: {} {}]</div>"#,
                escape_html(kind_lbl),
                escape_html(fname)
            ));
            html.push('\n');
        }

        if !m.text.trim().is_empty() {
            html.push_str(&format!(
                r#"      <div class="text">{}</div>"#,
                escape_html(&m.text)
            ));
            html.push('\n');
        }

        if !m.reactions.is_empty() {
            html.push_str(r#"      <div class="reactions">"#);
            for r in &m.reactions {
                html.push_str(&format!(
                    r#"<span class="rx">{} {}</span>"#,
                    escape_html(&r.emoji),
                    r.count
                ));
            }
            html.push_str("</div>\n");
        }

        html.push_str(r#"      <div class="meta">"#);
        if m.is_deleted {
            html.push_str(r#"<span class="badge-del">Удалено</span>"#);
        }
        if m.edited_at.is_some() {
            html.push_str("<span>изменено</span>");
        }
        html.push_str(&format!("<span>#{id} · {time_str}</span>", id = m.message_id));
        html.push_str("</div>\n    </div>\n");
    }

    html.push_str("  </div>\n</body>\n</html>\n");
    html
}

pub fn write_export_bundle(
    export_dir: &Path,
    chat_id: i64,
    chat_title: &str,
    req: &ChatExportRequest,
    messages: &[MessageRecord],
    local_media_sources: &HashMap<i64, PathBuf>,
) -> Result<ChatExportResponse> {
    std::fs::create_dir_all(export_dir)?;
    let max_bytes = (req.max_size_mb.max(1) as u64) * 1024 * 1024;
    let mut rel_media_paths: HashMap<i64, String> = HashMap::new();
    let mut media_exported = 0usize;
    let mut total_bytes = 0u64;

    let any_media_enabled = req.include_photos
        || req.include_videos
        || req.include_voice
        || req.include_round_videos
        || req.include_stickers
        || req.include_gifs
        || req.include_files;

    if any_media_enabled {
        let media_dir = export_dir.join("media");
        std::fs::create_dir_all(&media_dir)?;
        for m in messages {
            if !m.has_media || !should_include_media_kind(req, m.media_kind) {
                continue;
            }
            let Some(src) = local_media_sources.get(&m.message_id) else {
                continue;
            };
            let Ok(meta) = std::fs::metadata(src) else {
                continue;
            };
            if meta.len() == 0 || meta.len() > max_bytes {
                continue;
            }
            let raw_ext = src
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("bin");
            let clean_ext: String = raw_ext
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(10)
                .collect::<String>()
                .to_ascii_lowercase();
            let safe_ext = match clean_ext.as_str() {
                "jpg" | "jpeg" | "png" | "webp" | "gif" | "mp4" | "webm" | "ogg" | "opus"
                | "wav" | "mp3" | "m4a" | "flac" | "aac" | "tgs" | "txt" | "pdf" => clean_ext,
                "" => "bin".to_string(),
                _ => format!("{clean_ext}.txt"),
            };
            let file_name = format!("msg_{}.{safe_ext}", m.message_id);
            let dest = media_dir.join(&file_name);
            if let Ok(copied) = std::fs::copy(src, &dest) {
                rel_media_paths.insert(m.message_id, format!("media/{file_name}"));
                media_exported += 1;
                total_bytes = total_bytes.saturating_add(copied);
            }
        }
    }

    let fmt = req.format.trim().to_ascii_lowercase();
    let write_html = fmt != "json";
    let write_json = fmt == "json" || fmt == "both" || fmt == "html_json";

    let mut html_path = None;
    if write_html {
        let html = render_standalone_export_html(chat_title, chat_id, messages, &rel_media_paths);
        let p = export_dir.join("messages.html");
        let bytes = html.as_bytes();
        std::fs::write(&p, bytes)?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        html_path = Some(p.to_string_lossy().to_string());
    }

    let mut json_path = None;
    if write_json {
        let json_messages: Vec<serde_json::Value> = messages
            .iter()
            .map(|m| {
                let mut val = serde_json::to_value(m).unwrap_or(serde_json::Value::Null);
                if let Some(rel) = rel_media_paths.get(&m.message_id) {
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("file".to_string(), serde_json::Value::String(rel.clone()));
                    }
                }
                val
            })
            .collect();
        let payload = serde_json::json!({
            "name": chat_title,
            "id": chat_id,
            "exported_by": "Mirage Desktop",
            "messages_count": messages.len(),
            "messages": json_messages,
        });
        let p = export_dir.join("result.json");
        let bytes = serde_json::to_vec_pretty(&payload)?;
        std::fs::write(&p, &bytes)?;
        total_bytes = total_bytes.saturating_add(bytes.len() as u64);
        json_path = Some(p.to_string_lossy().to_string());
    }

    Ok(ChatExportResponse {
        chat_id,
        chat_title: chat_title.to_string(),
        export_dir: export_dir.to_string_lossy().to_string(),
        html_path,
        json_path,
        messages_exported: messages.len(),
        media_exported,
        media_files_exported: media_exported,
        total_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_step25_export_html_and_json_bundle_escapes_xss_and_copies_media() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let src_photo = tmp.path().join("sample.jpg");
        std::fs::write(&src_photo, b"FAKE_JPEG_BYTES").expect("write photo");

        let msgs = vec![
            MessageRecord {
                chat_id: 777,
                message_id: 1,
                sender_name: Some("Alice <script>".to_string()),
                text: "Привет & добро пожаловать!".to_string(),
                sent_at: 1_735_100_000,
                is_deleted: true,
                ..Default::default()
            },
            MessageRecord {
                chat_id: 777,
                message_id: 2,
                sender_name: Some("Вы".to_string()),
                text: "Фото с котами".to_string(),
                sent_at: 1_735_100_060,
                is_outgoing: true,
                has_media: true,
                media_kind: Some(MediaKind::Photo),
                ..Default::default()
            },
        ];

        let mut sources = HashMap::new();
        sources.insert(2, src_photo);

        let export_dir = tmp.path().join("ChatExport_Test");
        let req = ChatExportRequest {
            include_photos: true,
            format: "both".to_string(),
            max_size_mb: 8,
            ..Default::default()
        };
        let res = write_export_bundle(&export_dir, 777, "Alice", &req, &msgs, &sources)
            .expect("export bundle");

        assert_eq!(res.messages_exported, 2);
        assert_eq!(res.media_exported, 1);
        let html = std::fs::read_to_string(res.html_path.expect("html path")).expect("read html");
        assert!(html.contains("Alice &lt;script&gt;"));
        assert!(html.contains("Удалено"));
        assert!(html.contains("media/msg_2.jpg"));
        assert!(PathBuf::from(res.json_path.expect("json path")).exists());
    }
}
