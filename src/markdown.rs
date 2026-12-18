use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownLink {
    pub line: usize,
    pub target: String,
    pub is_image: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedAnchor {
    Valid {
        line: usize,
        path: String,
        commit: String,
    },
    Invalid {
        line: usize,
        raw: String,
        reason: String,
    },
}

#[derive(Debug, Default)]
pub struct ParsedDoc {
    pub title: Option<String>,
    pub summary: Option<String>,
    pub headings: Vec<String>,
    pub links: Vec<MarkdownLink>,
    pub anchors: Vec<ParsedAnchor>,
}

pub fn parse_markdown(content: &str) -> ParsedDoc {
    let mut doc = ParsedDoc::default();
    let mut in_fence: Option<(char, usize)> = None;
    let mut ref_defs: HashMap<String, (usize, String)> = HashMap::new();
    let mut ref_uses: Vec<(usize, String, bool)> = Vec::new();

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed_start = raw_line.trim_start();

        if let Some((fence_ch, fence_len)) = in_fence {
            if is_closing_fence(trimmed_start, fence_ch, fence_len) {
                in_fence = None;
            }
            continue;
        } else if let Some(fence) = detect_opening_fence(trimmed_start) {
            in_fence = Some(fence);
            continue;
        }

        // Mask inline code spans so examples in backticks are never parsed as links or anchors.
        let masked = mask_inline_code(raw_line);

        // Extract edm-dep HTML comments on this line.
        extract_anchors_from_line(&masked, line_no, &mut doc.anchors);

        // Strip HTML comments before scanning markdown headings, summary, and links.
        let no_comments = mask_html_comments(&masked);

        // Extract H1 title, H2 headings, and first concise summary line from raw line (outside code blocks).
        extract_structure_from_line(raw_line, &mut doc);

        // Check if this line is a reference link definition: `[label]: url`
        if let Some((label, target)) = parse_reference_definition(&no_comments) {
            ref_defs.insert(label, (line_no, target));
            continue;
        }

        extract_inline_and_ref_links(&no_comments, line_no, &mut doc.links, &mut ref_uses);
    }

    // Resolve reference-style links.
    for (line, label, is_image) in ref_uses {
        if let Some((_, target)) = ref_defs.get(&label) {
            doc.links.push(MarkdownLink {
                line,
                target: target.clone(),
                is_image,
            });
        }
    }

    doc
}

fn extract_structure_from_line(raw_line: &str, doc: &mut ParsedDoc) {
    let trimmed = raw_line.trim();
    if trimmed.is_empty() {
        return;
    }

    // H1 title (`# Title`)
    if let Some(rest) = trimmed.strip_prefix("# ") {
        if doc.title.is_none() {
            let clean = rest.trim().trim_end_matches('#').trim();
            if !clean.is_empty() {
                doc.title = Some(clean.to_string());
            }
        }
        return;
    }

    // H2 heading (`## Section`)
    if let Some(rest) = trimmed.strip_prefix("## ") {
        let clean = rest.trim().trim_end_matches('#').trim();
        if !clean.is_empty() {
            doc.headings.push(clean.to_string());
        }
        return;
    }

    // Skip deeper headings, blockquotes (breadcrumbs), tables, rules, HTML comments, list markers for summary.
    if doc.summary.is_none()
        && !trimmed.starts_with('#')
        && !trimmed.starts_with('>')
        && !trimmed.starts_with('|')
        && !trimmed.starts_with("<!--")
        && !trimmed.starts_with("---")
        && !trimmed.starts_with("***")
        && !trimmed.starts_with("- ")
        && !trimmed.starts_with("* ")
        && !trimmed.starts_with("[")
    {
        let clean = truncate_chars(trimmed, 90);
        if !clean.is_empty() {
            doc.summary = Some(clean);
        }
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        format!("{truncated}…")
    }
}

fn detect_opening_fence(trimmed: &str) -> Option<(char, usize)> {
    let first = trimmed.chars().next()?;
    if first != '`' && first != '~' {
        return None;
    }
    let count = trimmed.chars().take_while(|&c| c == first).count();
    if count >= 3 {
        // CommonMark: backtick info string cannot contain backticks.
        if first == '`' && trimmed[count..].contains('`') {
            return None;
        }
        Some((first, count))
    } else {
        None
    }
}

fn is_closing_fence(trimmed: &str, fence_ch: char, min_len: usize) -> bool {
    let count = trimmed.chars().take_while(|&c| c == fence_ch).count();
    count >= min_len && trimmed[count..].trim().is_empty()
}

fn mask_inline_code(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i;
            let mut ticks = 0;
            while i < bytes.len() && bytes[i] == b'`' {
                ticks += 1;
                i += 1;
            }
            // Search for a matching closing sequence of exact length `ticks`.
            let mut j = i;
            let mut closed_end = None;
            while j < bytes.len() {
                if bytes[j] == b'`' {
                    let close_start = j;
                    let mut close_ticks = 0;
                    while j < bytes.len() && bytes[j] == b'`' {
                        close_ticks += 1;
                        j += 1;
                    }
                    if close_ticks == ticks {
                        closed_end = Some(j);
                        break;
                    }
                    let _ = close_start;
                } else {
                    j += 1;
                }
            }

            if let Some(end) = closed_end {
                out.extend(std::iter::repeat_n(b' ', end - start));
                i = end;
            } else {
                out.extend_from_slice(&bytes[start..i]);
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }

    String::from_utf8(out).unwrap_or_else(|_| line.to_string())
}

fn mask_html_comments(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("<!--") {
        result.push_str(&rest[..start]);
        let after_start = &rest[start + 4..];
        if let Some(end) = after_start.find("-->") {
            rest = &after_start[end + 3..];
        } else {
            // Unclosed comment on this line: drop remainder for link extraction.
            return result;
        }
    }
    result.push_str(rest);
    result
}

pub fn parse_anchor_comment_body(body: &str, line: usize) -> Option<ParsedAnchor> {
    let trimmed = body.trim();
    let prefix = "edm-dep:";
    if trimmed.len() < prefix.len() || !trimmed[..prefix.len()].eq_ignore_ascii_case(prefix) {
        return None;
    }

    let raw = format!("<!-- {trimmed} -->");
    let spec = trimmed[prefix.len()..].trim();
    let Some((raw_path, raw_commit)) = spec.rsplit_once('@') else {
        return Some(ParsedAnchor::Invalid {
            line,
            raw,
            reason: "expected format: <!-- edm-dep: <repo-relative-path> @ <commit-hash> -->"
                .to_string(),
        });
    };

    let path = raw_path.trim();
    let commit = raw_commit.trim();

    if path.is_empty() {
        return Some(ParsedAnchor::Invalid {
            line,
            raw,
            reason: "anchor file path is empty".to_string(),
        });
    }
    if path.contains('\\') {
        return Some(ParsedAnchor::Invalid {
            line,
            raw,
            reason: "anchor path must use forward slashes '/'".to_string(),
        });
    }
    if path.starts_with('/') || has_windows_drive_prefix(path) {
        return Some(ParsedAnchor::Invalid {
            line,
            raw,
            reason: "anchor path must be relative to git repository root".to_string(),
        });
    }
    if path
        .split('/')
        .any(|seg| seg == ".." || seg == "." || seg.is_empty())
    {
        return Some(ParsedAnchor::Invalid {
            line,
            raw,
            reason: "anchor path must be a normalized repo-relative path without '.' or '..'"
                .to_string(),
        });
    }
    if !(7..=40).contains(&commit.len()) || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(ParsedAnchor::Invalid {
            line,
            raw,
            reason: format!(
                "invalid commit hash '{commit}' (expected 7-40 hexadecimal characters)"
            ),
        });
    }

    Some(ParsedAnchor::Valid {
        line,
        path: path.to_string(),
        commit: commit.to_ascii_lowercase(),
    })
}

fn extract_anchors_from_line(line: &str, line_no: usize, out: &mut Vec<ParsedAnchor>) {
    let mut rest = line;
    while let Some(start) = rest.find("<!--") {
        let after_start = &rest[start + 4..];
        let Some(end) = after_start.find("-->") else {
            break;
        };
        let body = &after_start[..end];
        if let Some(anchor) = parse_anchor_comment_body(body, line_no) {
            out.push(anchor);
        }
        rest = &after_start[end + 3..];
    }
}

fn parse_reference_definition(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if !trimmed.starts_with('[') {
        return None;
    }
    let close = trimmed.find("]:")?;
    let label = trimmed[1..close].trim().to_ascii_lowercase();
    if label.is_empty() {
        return None;
    }
    let after = trimmed[close + 2..].trim();
    let target = extract_target_token(after)?;
    Some((label, target))
}

fn extract_target_token(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('<') {
        let end = rest.find('>')?;
        return Some(rest[..end].trim().to_string());
    }
    let token = trimmed.split_whitespace().next()?;
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

fn extract_inline_and_ref_links(
    line: &str,
    line_no: usize,
    links: &mut Vec<MarkdownLink>,
    ref_uses: &mut Vec<(usize, String, bool)>,
) {
    let bytes = line.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }

        let is_image = bytes[i] == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'[';
        let bracket_start = if is_image {
            i + 1
        } else if bytes[i] == b'[' {
            i
        } else {
            i += 1;
            continue;
        };

        let Some(bracket_end) = find_matching_bracket(bytes, bracket_start) else {
            i += 1;
            continue;
        };

        let next = bracket_end + 1;
        if next < bytes.len() && bytes[next] == b'(' {
            if let Some((target, paren_end)) = parse_paren_destination(line, next) {
                links.push(MarkdownLink {
                    line: line_no,
                    target,
                    is_image,
                });
                i = paren_end + 1;
                continue;
            }
        } else if next < bytes.len() && bytes[next] == b'[' {
            if let Some(ref_end) = find_matching_bracket(bytes, next) {
                let raw_label = &line[next + 1..ref_end];
                let label = if raw_label.trim().is_empty() {
                    line[bracket_start + 1..bracket_end]
                        .trim()
                        .to_ascii_lowercase()
                } else {
                    raw_label.trim().to_ascii_lowercase()
                };
                if !label.is_empty() {
                    ref_uses.push((line_no, label, is_image));
                }
                i = ref_end + 1;
                continue;
            }
        }

        i = bracket_end + 1;
    }
}

fn find_matching_bracket(bytes: &[u8], open_idx: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = open_idx;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn parse_paren_destination(line: &str, open_idx: usize) -> Option<(String, usize)> {
    let bytes = line.as_bytes();
    let mut i = open_idx + 1;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() {
        return None;
    }

    if bytes[i] == b'<' {
        let start = i + 1;
        let mut j = start;
        while j < bytes.len() && bytes[j] != b'>' {
            j += 1;
        }
        if j >= bytes.len() {
            return None;
        }
        let target = line[start..j].trim().to_string();
        let mut k = j + 1;
        while k < bytes.len() && bytes[k] != b')' {
            k += 1;
        }
        if k >= bytes.len() {
            return None;
        }
        return Some((target, k));
    }

    let start = i;
    let mut paren_depth = 0usize;
    let mut target_end = None;
    let mut in_quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\\' && i + 1 < bytes.len() {
            i += 2;
            continue;
        }
        if let Some(q) = in_quote {
            if b == q {
                in_quote = None;
            }
            i += 1;
            continue;
        }
        if target_end.is_none() {
            if b == b'(' {
                paren_depth += 1;
            } else if b == b')' {
                if paren_depth == 0 {
                    let target = line[start..i].trim().to_string();
                    return Some((target, i));
                }
                paren_depth -= 1;
            } else if b.is_ascii_whitespace() && paren_depth == 0 {
                target_end = Some(i);
            }
        } else if b == b'"' || b == b'\'' {
            in_quote = Some(b);
        } else if b == b')' {
            let end = target_end.unwrap_or(i);
            let target = line[start..end].trim().to_string();
            return Some((target, i));
        }
        i += 1;
    }

    None
}

pub fn has_windows_drive_prefix(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

pub fn is_external_or_anchor_link(target: &str) -> bool {
    let t = target.trim();
    if t.is_empty() || t.starts_with('#') {
        return true;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("mailto:") || lower.starts_with("tel:") || lower.starts_with("data:") {
        return true;
    }
    // Any URL with `scheme://` (http://, https://, file://, etc.)
    if let Some(pos) = t.find("://") {
        let scheme = &t[..pos];
        if !scheme.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_code_blocks_and_inline_code() {
        let md = r#"
See [real](docs/usage.md).
Ignore `[fake](nope.md)` and `<!-- edm-dep: fake.rs @ 1234567 -->`.

```markdown
[inside-fence](nope2.md)
<!-- edm-dep: fence.rs @ 1234567 -->
```

<!-- edm-dep: src/cli.rs @ a1b2c3d -->
"#;
        let parsed = parse_markdown(md);
        assert_eq!(parsed.links.len(), 1);
        assert_eq!(parsed.links[0].target, "docs/usage.md");
        assert_eq!(parsed.anchors.len(), 1);
        assert_eq!(
            parsed.anchors[0],
            ParsedAnchor::Valid {
                line: 10,
                path: "src/cli.rs".to_string(),
                commit: "a1b2c3d".to_string(),
            }
        );
    }

    #[test]
    fn flags_malformed_anchor() {
        let md =
            "<!-- edm-dep: src\\cli.rs @ a1b2c3d -->\n<!-- edm-dep: src/cli.rs @ nothash -->\n";
        let parsed = parse_markdown(md);
        assert_eq!(parsed.anchors.len(), 2);
        assert!(matches!(parsed.anchors[0], ParsedAnchor::Invalid { .. }));
        assert!(matches!(parsed.anchors[1], ParsedAnchor::Invalid { .. }));
    }
}
