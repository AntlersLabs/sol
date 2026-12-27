//! Small pure-Rust PDF exporter for pages: A4 layout, headings, lists, quotes, code, rules and
//! image placeholders using built-in PDF Type 1 fonts.

use crate::markdown::{self, Block};

fn escape_text(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if (c as u32) >= 32 && (c as u32) < 127 => out.push(c),
            c if (c as u32) < 32 => out.push(' '),
            _ => out.push('?'),
        }
    }
    out
}

fn wrap_line(text: &str, max_chars: usize) -> Vec<String> {
    let max_chars = max_chars.max(12);
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        for word in raw.split_whitespace() {
            if line.is_empty() {
                if word.chars().count() > max_chars {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        chunk.push(ch);
                        if chunk.chars().count() >= max_chars {
                            lines.push(std::mem::take(&mut chunk));
                        }
                    }
                    line = chunk;
                } else {
                    line.push_str(word);
                }
            } else if line.chars().count() + 1 + word.chars().count() <= max_chars {
                line.push(' ');
                line.push_str(word);
            } else {
                lines.push(std::mem::take(&mut line));
                line.push_str(word);
            }
        }
        if !line.is_empty() || raw.trim().is_empty() {
            lines.push(line);
        }
    }
    lines
}

struct Line {
    x: f32,
    y: f32,
    text: String,
    font: &'static str,
    size: f32,
}

pub fn render_pdf(title: &str, body: &str) -> Vec<u8> {
    let page_w = 595.0f32;
    let page_h = 842.0f32;
    let margin = 54.0f32;
    let bottom = 58.0f32;
    let content_w = page_w - margin * 2.0;
    let mut pages: Vec<Vec<Line>> = Vec::new();
    let mut current: Vec<Line> = Vec::new();
    let mut y = page_h - margin;

    let push_line = |text: &str,
                     x: f32,
                     font: &'static str,
                     size: f32,
                     gap_before: f32,
                     after: f32,
                     y: &mut f32,
                     current: &mut Vec<Line>,
                     pages: &mut Vec<Vec<Line>>| {
        let width = if font == "F3" { size * 0.6 } else { size * 0.5 };
        let max_chars = (((content_w - (x - margin)) / width).max(12.0)) as usize;
        let mut first = true;
        for line in wrap_line(text, max_chars) {
            if *y - size < bottom {
                pages.push(std::mem::take(current));
                *y = page_h - margin;
            }
            *y -= if first { gap_before } else { 0.0 } + size;
            current.push(Line {
                x,
                y: *y,
                text: line,
                font,
                size,
            });
            first = false;
        }
        *y -= after;
    };

    push_line(
        title,
        margin,
        "F2",
        24.0,
        0.0,
        12.0,
        &mut y,
        &mut current,
        &mut pages,
    );
    for block in markdown::parse(body) {
        match block {
            Block::Heading { level, text } => {
                let size = match level {
                    1 => 19.0,
                    2 => 16.0,
                    _ => 13.5,
                };
                push_line(
                    &text.text,
                    margin,
                    "F2",
                    size,
                    10.0,
                    5.0,
                    &mut y,
                    &mut current,
                    &mut pages,
                );
            }
            Block::Paragraph(inline) => {
                push_line(
                    &inline.text,
                    margin,
                    "F1",
                    11.0,
                    3.0,
                    3.0,
                    &mut y,
                    &mut current,
                    &mut pages,
                );
            }
            Block::Bullet(items) => {
                for item in items {
                    push_line(
                        &format!("{}- {}", "  ".repeat(item.depth as usize), item.text.text),
                        margin + 12.0 + item.depth as f32 * 14.0,
                        "F1",
                        11.0,
                        1.5,
                        1.5,
                        &mut y,
                        &mut current,
                        &mut pages,
                    );
                }
                y -= 2.0;
            }
            Block::Numbered(items) => {
                for item in items {
                    push_line(
                        &format!(
                            "{}{}. {}",
                            "  ".repeat(item.depth as usize),
                            item.number,
                            item.text.text
                        ),
                        margin + 12.0 + item.depth as f32 * 14.0,
                        "F1",
                        11.0,
                        1.5,
                        1.5,
                        &mut y,
                        &mut current,
                        &mut pages,
                    );
                }
                y -= 2.0;
            }
            Block::Checklist(items) => {
                for item in items {
                    push_line(
                        &format!(
                            "{}{} {}",
                            "  ".repeat(item.depth as usize),
                            if item.done { "[x]" } else { "[ ]" },
                            item.text.text
                        ),
                        margin + 12.0 + item.depth as f32 * 14.0,
                        "F1",
                        11.0,
                        1.5,
                        1.5,
                        &mut y,
                        &mut current,
                        &mut pages,
                    );
                }
                y -= 2.0;
            }
            Block::Quote(inline) => {
                push_line(
                    &format!("“{}”", inline.text),
                    margin + 16.0,
                    "F4",
                    11.5,
                    4.0,
                    4.0,
                    &mut y,
                    &mut current,
                    &mut pages,
                );
            }
            Block::Code { code, .. } => {
                for line in code.lines() {
                    push_line(
                        line,
                        margin + 10.0,
                        "F3",
                        9.0,
                        0.0,
                        1.0,
                        &mut y,
                        &mut current,
                        &mut pages,
                    );
                }
                y -= 5.0;
            }
            Block::Table { headers, rows, .. } => {
                let header = headers
                    .iter()
                    .map(|cell| cell.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" | ");
                push_line(
                    &header,
                    margin,
                    "F2",
                    10.5,
                    4.0,
                    2.0,
                    &mut y,
                    &mut current,
                    &mut pages,
                );
                for row in rows {
                    let line = row
                        .iter()
                        .map(|cell| cell.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ");
                    push_line(
                        &line,
                        margin,
                        "F1",
                        10.5,
                        0.0,
                        1.5,
                        &mut y,
                        &mut current,
                        &mut pages,
                    );
                }
                y -= 4.0;
            }
            Block::Rule => {
                if y - 12.0 < bottom {
                    pages.push(std::mem::take(&mut current));
                    y = page_h - margin;
                }
                y -= 8.0;
                current.push(Line {
                    x: margin,
                    y,
                    text: "________________________________________".into(),
                    font: "F1",
                    size: 8.0,
                });
                y -= 4.0;
            }
            Block::Image { alt, .. } => {
                let label = if alt.trim().is_empty() {
                    "[Image]".to_string()
                } else {
                    format!("[Image: {}]", alt.trim())
                };
                push_line(
                    &label,
                    margin,
                    "F4",
                    10.0,
                    5.0,
                    5.0,
                    &mut y,
                    &mut current,
                    &mut pages,
                );
            }
        }
    }
    if !current.is_empty() || pages.is_empty() {
        pages.push(current);
    }
    let total = pages.len();
    for (index, lines) in pages.iter_mut().enumerate() {
        lines.push(Line {
            x: page_w / 2.0 - 26.0,
            y: 28.0,
            text: format!("Page {} of {}", index + 1, total),
            font: "F1",
            size: 8.5,
        });
    }

    let mut objects: Vec<Vec<u8>> = vec![Vec::new(); 6];
    let mut page_ids = Vec::new();
    for lines in &pages {
        let mut stream = String::from("BT\n");
        for line in lines {
            let font_obj = match line.font {
                "F2" => "/F2",
                "F3" => "/F3",
                "F4" => "/F4",
                _ => "/F1",
            };
            stream.push_str(&format!(
                "{} {:.2} Tf 1 0 0 1 {:.2} {:.2} Tm ({}) Tj\n",
                font_obj,
                line.size,
                line.x,
                line.y,
                escape_text(&line.text)
            ));
        }
        stream.push_str("ET\n");
        let content_id = objects.len() + 1;
        objects.push(
            format!(
                "<< /Length {} >>\nstream\n{}endstream",
                stream.len(),
                stream
            )
            .into_bytes(),
        );
        let page_id = objects.len() + 1;
        page_ids.push(page_id);
        objects.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w} {page_h}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R /F4 6 0 R >> >> /Contents {content_id} 0 R >>"
            )
            .into_bytes(),
        );
    }
    let kids = page_ids
        .iter()
        .map(|id| format!("{id} 0 R"))
        .collect::<Vec<_>>()
        .join(" ");
    objects[0] = b"<< /Type /Catalog /Pages 2 0 R >>".to_vec();
    objects[1] = format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids,
        page_ids.len()
    )
    .into_bytes();
    objects[2] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec();
    objects[3] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold >>".to_vec();
    objects[4] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".to_vec();
    objects[5] = b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Oblique >>".to_vec();

    let mut out = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets = Vec::with_capacity(objects.len());
    for (index, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            xref_at
        )
        .as_bytes(),
    );
    out
}

pub fn pdf_filename(title: &str) -> String {
    let mut out = String::new();
    for ch in title.trim().chars() {
        if ch.is_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if (ch.is_whitespace() || matches!(ch, '-' | '_')) && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "page.pdf".into()
    } else {
        format!("{}.pdf", &trimmed[..trimmed.len().min(60)])
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_has_valid_header_pages_and_escaped_text() {
        let bytes = render_pdf(
            "Hello (world)",
            "# Heading\n\nBody **bold** text.\n\n- item\n\n> quote",
        );
        assert!(bytes.starts_with(b"%PDF-1.4\n"));
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("/Type /Catalog"));
        assert!(text.contains("/Type /Pages"));
        assert!(text.contains("/Type /Page"));
        assert!(text.contains("Hello \\(world\\)"), "parentheses escaped");
        assert!(text.contains("Heading"));
        assert!(text.contains("Body bold text."));
        assert!(text.contains("- item"));
        assert!(text.contains("Page 1 of 1"));
        assert!(text.ends_with("%%EOF\n"));
        assert!(text.contains("startxref"));
    }

    #[test]
    fn pdf_paginates_long_documents_and_handles_images() {
        let mut body = String::from("Intro\n\n![Sunset](sol-attachment://abc)\n\n");
        for i in 0..120 {
            body.push_str(&format!(
                "Line {i} with enough words to wrap across the page width nicely.\n\n"
            ));
        }
        let bytes = render_pdf("Long doc", &body);
        let text = String::from_utf8_lossy(&bytes);
        let pages = text.matches("/Type /Page ").count();
        assert!(pages > 1, "expected multiple pages, got {pages}");
        assert!(text.contains(&format!("Page 1 of {pages}")));
        assert!(text.contains("[Image: Sunset]"));
        assert_eq!(pdf_filename("My Page!"), "my-page.pdf");
        assert_eq!(pdf_filename("   "), "page.pdf");
    }
}
