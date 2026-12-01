//! Inert, no-script reading fallback for the mobile HTML-copy artifact only.
//! The complete existing Marked/MathJax output and frozen source stay intact.
//! Raw author HTML is literal text; only embedded, signature-checked bitmaps
//! become static images. Complex HTML/SVG and formula layout are not promised.
use base64::Engine as _;
use pulldown_cmark::{html, Event, Options, Parser, Tag, TagEnd};

const OPEN: &str = "<noscript data-readmd-mobile-fallback=\"1\">";
const SOURCE_OPEN: &str = "<script type=\"application/json\" id=\"md-source\">";
const NOTE: &str = "静态阅读：公式为源码，未排版；原始 HTML 按文字显示，SVG 等图片需启用脚本查看。 Static view: equations are untypeset source; raw HTML is literal; SVG requires scripting.";
const STYLE: &str = ".readmd-static-copy{max-width:820px;margin:0 auto;overflow-wrap:anywhere}.readmd-static-copy img{max-width:100%;height:auto}.readmd-static-copy pre,.readmd-static-copy code{white-space:pre-wrap;overflow-wrap:anywhere}.readmd-static-note{font-size:.85em;border-bottom:1px solid #999;padding-bottom:.5em}.readmd-static-omitted{font-size:.85em}";

fn bitmap(url: &str, limit: usize) -> bool {
    if url.len() > limit {
        return false;
    }
    let Some((header, encoded)) = url.split_once(',') else {
        return false;
    };
    let kind = match header.to_ascii_lowercase().as_str() {
        "data:image/png;base64" => 0,
        "data:image/jpeg;base64" | "data:image/jpg;base64" => 1,
        "data:image/gif;base64" => 2,
        "data:image/webp;base64" => 3,
        _ => return false,
    };
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
        return false;
    };
    match kind {
        0 => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        1 => bytes.starts_with(&[0xff, 0xd8, 0xff]),
        2 => bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"),
        _ => bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP",
    }
}

fn static_body(markdown: &str, limit: usize) -> Result<String, &'static str> {
    if markdown.len() > limit {
        return Err("export_snapshot_budget");
    }
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    let mut events = Vec::new();
    let mut images = Vec::new();
    let mut links = Vec::new();
    for event in Parser::new_ext(markdown, options) {
        match event {
            // Never make author HTML active, including script/style, SVG,
            // iframe/srcdoc, event attributes and malformed closing tags.
            Event::Html(value) | Event::InlineHtml(value) => events.push(Event::Text(value)),
            Event::InlineMath(value) => {
                events.push(Event::Code(format!("${value}$").into()));
            }
            Event::DisplayMath(value) => {
                events.push(Event::Code(format!("$$\n{value}\n$$").into()));
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                // Keep the URL readable, but create no link/navigation or
                // network authority in a no-script viewer.
                links.push(dest_url);
                events.push(Event::Start(Tag::Emphasis));
            }
            Event::End(TagEnd::Link) => {
                events.push(Event::End(TagEnd::Emphasis));
                if let Some(url) = links.pop().filter(|url| !url.is_empty()) {
                    events.push(Event::Text(format!(" ({url})").into()));
                }
            }
            Event::Start(tag @ Tag::Image { .. }) => {
                let Tag::Image { dest_url, .. } = &tag else {
                    unreachable!()
                };
                let allowed = bitmap(dest_url, limit);
                images.push(allowed);
                events.push(if allowed {
                    Event::Start(tag)
                } else {
                    Event::Start(Tag::Emphasis)
                });
            }
            Event::End(TagEnd::Image) => {
                if images.pop().unwrap_or(false) {
                    events.push(Event::End(TagEnd::Image));
                } else {
                    events.push(Event::End(TagEnd::Emphasis));
                    events.push(Event::Text(
                        " [图片需启用脚本查看 / Image requires scripting]".into(),
                    ));
                }
            }
            Event::SoftBreak => events.push(Event::HardBreak),
            other => events.push(other),
        }
    }
    let mut rendered = String::new();
    html::push_html(&mut rendered, events.into_iter());
    if rendered.len() > limit {
        return Err("export_snapshot_budget");
    }
    Ok(rendered)
}

/// Add a body-only <noscript> section. Scripting-enabled viewers do not parse
/// this fallback as active body markup; every original renderer byte survives.
pub(crate) fn augment(document: &str, limit: usize) -> Result<String, &'static str> {
    if !document.starts_with("<!DOCTYPE html>") || document.contains(OPEN) {
        return Err("export_snapshot_render_failed");
    }
    let insertion = document
        .rfind("</body>")
        .ok_or("export_snapshot_render_failed")?;
    // Use the exact final HTML projection, after relative images, typed
    // publication content and other owned resources have been embedded. The
    // earlier snapshot content can still contain relative resource references.
    if document.matches(SOURCE_OPEN).count() != 1
        || document.matches("id=\"md-source\"").count() != 1
    {
        return Err("export_snapshot_render_failed");
    }
    let from = document
        .find(SOURCE_OPEN)
        .ok_or("export_snapshot_render_failed")?
        + SOURCE_OPEN.len();
    let to = from
        + document[from..]
            .find("</script>")
            .ok_or("export_snapshot_render_failed")?;
    let markdown: String =
        serde_json::from_str(&document[from..to]).map_err(|_| "export_snapshot_render_failed")?;
    let body = static_body(&markdown, limit)?;
    let block = format!("{OPEN}<style>{STYLE}</style><section class=\"readmd-static-copy\"><p class=\"readmd-static-note\">{NOTE}</p>{body}</section></noscript>\n");
    let length = document
        .len()
        .checked_add(block.len())
        .filter(|length| *length <= limit)
        .ok_or("export_snapshot_budget")?;
    let mut output = String::with_capacity(length);
    output.push_str(&document[..insertion]);
    output.push_str(&block);
    output.push_str(&document[insertion..]);
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    const LIMIT: usize = 1024 * 1024;
    const ORIGINAL: &str = "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"></head><body><article id=\"content\"></article><script type=\"application/json\" id=\"md-source\">\"# original snapshot\"</script><script>marked.parse(md);MathJax.typesetPromise();</script></body></html>";
    fn document(markdown: &str) -> String {
        ORIGINAL.replacen(
            "\"# original snapshot\"",
            &serde_json::to_string(markdown)
                .unwrap()
                .replace('<', "\\u003c"),
            1,
        )
    }
    fn fallback(markdown: &str, limit: usize) -> Result<String, &'static str> {
        augment(&document(markdown), limit)
    }
    fn png() -> String {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(b"\x89PNG\r\n\x1a\nfixture")
        )
    }
    #[test]
    fn chinese_english_structure_and_raster_image_are_readable_without_scripts() {
        let image = png();
        let rendered=fallback(&format!("# 中文标题 English\n\n正文 **bold**\n下一行\n\n![测试图]({image} \"Picture\")\n\n| A | B |\n|---|---|\n| 中 | English |\n"),LIMIT).unwrap();
        assert!(rendered.contains("<h1>中文标题 English</h1>"));
        assert!(rendered.contains("<strong>bold</strong>"));
        assert!(rendered.contains("<br />"));
        assert!(rendered.contains("<table>"));
        assert!(rendered.contains(&format!("src=\"{image}\"")));
        assert!(rendered.contains("alt=\"测试图\""));
    }
    #[test]
    fn original_renderer_and_source_are_byte_for_byte_unchanged() {
        let rendered = fallback("# body", LIMIT).unwrap();
        let start = rendered.find(OPEN).unwrap();
        let end = start + rendered[start..].find("</noscript>\n").unwrap() + "</noscript>\n".len();
        let mut restored = rendered;
        restored.replace_range(start..end, "");
        assert_eq!(restored, document("# body"));
        assert!(!restored.contains("Content-Security-Policy"));
    }
    #[test]
    fn raw_html_script_events_iframes_and_noscript_breakouts_stay_literal() {
        let rendered=static_body("<script>alert('source')</script>\n\n<img src=x onerror=evil()>\n\n<iframe srcdoc=\"<script>evil()</script>\"></iframe>\n\n</noscript><script>breakout()</script>",LIMIT).unwrap();
        assert!(!rendered.contains("<script"));
        assert!(!rendered.contains("<iframe"));
        assert!(!rendered.contains("<img"));
        assert!(!rendered.contains("</noscript>"));
        assert!(rendered.contains("&lt;script&gt;"));
        assert!(rendered.contains("onerror=evil()"));
        assert!(rendered.contains("breakout()"));
    }
    #[test]
    fn external_and_javascript_links_are_text_and_cannot_fetch_or_execute() {
        let rendered=static_body("[label](javascript:alert%281%29)\n\n![remote](https://example.invalid/image.png)\n\n[external](https://example.invalid/path)",LIMIT).unwrap();
        assert!(!rendered.contains("href="));
        assert!(!rendered.contains("<img"));
        assert!(rendered.contains("javascript:alert%281%29"));
        assert!(rendered.contains("https://example.invalid/path"));
        assert!(rendered.contains("Image requires scripting"));
    }
    #[test]
    fn svg_and_mime_spoofed_executable_images_are_not_activated() {
        let svg =
            base64::engine::general_purpose::STANDARD.encode(b"<svg onload=\"evil()\"></svg>");
        for url in [
            format!("data:image/svg+xml;base64,{svg}"),
            format!("data:image/png;base64,{svg}"),
            "data:image/png;base64,not-valid!".into(),
        ] {
            let rendered = static_body(&format!("![retained alt]({url})"), LIMIT).unwrap();
            assert!(!rendered.contains("<img"));
            assert!(rendered.contains("retained alt"));
            assert!(rendered.contains("Image requires scripting"));
        }
    }
    #[test]
    fn supported_bitmap_signatures_are_required_and_no_url_attributes_are_authored() {
        for (mime, bytes) in [
            ("image/png", b"\x89PNG\r\n\x1a\n".as_slice()),
            ("image/jpeg", &[0xff, 0xd8, 0xff]),
            ("image/gif", b"GIF89a"),
            ("image/webp", b"RIFF0000WEBP"),
        ] {
            let url = format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            );
            assert!(bitmap(&url, LIMIT));
        }
        let rendered = static_body(&format!("![\" onerror=evil()]({})", png()), LIMIT).unwrap();
        assert!(rendered.contains("&quot; onerror=evil()"));
        assert!(!rendered.contains("alt=\"\" onerror"));
    }
    #[test]
    fn formulas_are_preserved_as_explicitly_untypeset_source() {
        let rendered = fallback(
            "Inline $x^2$\n\n$$\n\\frac{a}{b}\n$$\n\n```readmd-math v1\nfrac(a,b)\n```",
            LIMIT,
        )
        .unwrap();
        assert!(rendered.contains("<code>$x^2$</code>"));
        assert!(rendered.contains("\\frac{a}{b}"));
        assert!(rendered.contains("frac(a,b)"));
        assert!(rendered.contains("untypeset source"));
    }
    #[test]
    fn malformed_templates_duplicate_insertion_and_output_over_budget_fail_closed() {
        assert_eq!(
            augment("<html></html>", LIMIT).unwrap_err(),
            "export_snapshot_render_failed"
        );
        assert_eq!(
            augment(ORIGINAL, ORIGINAL.len()).unwrap_err(),
            "export_snapshot_budget"
        );
        let rendered = fallback("body", LIMIT).unwrap();
        assert_eq!(
            augment(&rendered, LIMIT).unwrap_err(),
            "export_snapshot_render_failed"
        );
    }
    #[test]
    fn projection_marker_must_be_unique_and_contain_one_strict_json_string() {
        for body in ["{}", "[\"text\"]", "null", "\"text\" trailing"] {
            let input = ORIGINAL.replace("\"# original snapshot\"", body);
            assert_eq!(
                augment(&input, LIMIT).unwrap_err(),
                "export_snapshot_render_failed"
            );
        }
        let duplicate = ORIGINAL.replacen(
            "</body>",
            &format!("{SOURCE_OPEN}\"spoofed\"</script></body>"),
            1,
        );
        assert_eq!(
            augment(&duplicate, LIMIT).unwrap_err(),
            "export_snapshot_render_failed"
        );
        let other_order = ORIGINAL.replacen(
            "</body>",
            "<script id=\"md-source\" type=\"application/json\">\"spoofed\"</script></body>",
            1,
        );
        assert_eq!(
            augment(&other_order, LIMIT).unwrap_err(),
            "export_snapshot_render_failed"
        );
    }
}
