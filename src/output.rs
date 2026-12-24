use crate::anchor::{AnchorDiffEntry, PinChange, SyncChange};
use crate::model::{CheckReport, ScanMode, Severity};
use crate::tree::{AnchorState, DocMeta, TreeAnchorInfo, TreeNode, TreeReport, TreeView};

pub fn print_check_report(report: &CheckReport, json: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(report).expect("CheckReport serialization failed")
        );
        return;
    }

    let mode_str = match report.mode {
        ScanMode::Source => "source",
        ScanMode::Management => "management",
    };

    for diag in &report.diagnostics {
        let sev = match diag.severity {
            Severity::Error => "ERROR",
            Severity::Warning => "WARN ",
        };
        let loc = match diag.line {
            Some(line) => format!("{}:{line}", diag.file),
            None => diag.file.clone(),
        };
        println!("[{sev}] [{}] {loc} - {}", diag.rule.as_str(), diag.message);
    }

    let status = if report.passed { "PASS" } else { "FAIL" };
    let depth_part = match report.max_depth {
        Some(limit) => format!(" max_depth={limit}"),
        None => String::new(),
    };
    println!(
        "\n[edm] {status} | mode={mode_str}{depth_part} docs={} anchors={} errors={} warnings={}{}",
        report.summary.scanned_docs,
        report.summary.checked_anchors,
        report.summary.errors,
        report.summary.warnings,
        if report.strict { " (strict)" } else { "" }
    );
}

pub fn print_diff_entries(entries: &[AnchorDiffEntry], json: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(entries).expect("AnchorDiffEntry serialization failed")
        );
        return;
    }

    if entries.is_empty() {
        println!("[edm] all dependency anchors are up to date.");
        return;
    }

    for (idx, entry) in entries.iter().enumerate() {
        if idx > 0 {
            println!();
        }
        let latest = entry.latest_commit.as_deref().unwrap_or("<uncommitted>");
        let dirty_tag = if entry.dirty { " [dirty]" } else { "" };
        println!(
            "=== {}:{} -> {} ({} -> {}){} ===",
            entry.doc, entry.line, entry.target_file, entry.anchored_commit, latest, dirty_tag
        );
        if entry.diff.trim().is_empty() {
            println!("(no text diff)");
        } else {
            print!("{}", entry.diff);
            if !entry.diff.ends_with('\n') {
                println!();
            }
        }
    }
}

pub fn print_sync_changes(changes: &[SyncChange], dry_run: bool, json: bool) {
    if json {
        let payload = serde_json::json!({
            "dry_run": dry_run,
            "updated": changes.len(),
            "changes": changes,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).expect("SyncChange serialization failed")
        );
        return;
    }

    if changes.is_empty() {
        println!("[edm] no stale dependency anchors found.");
        return;
    }

    let prefix = if dry_run { "[dry-run] " } else { "" };
    for c in changes {
        println!(
            "{prefix}{}:{} {} ({} -> {})",
            c.doc, c.line, c.target_file, c.old_commit, c.new_commit
        );
    }
    println!(
        "\n[edm] {}updated {} anchor(s).",
        if dry_run { "would have " } else { "" },
        changes.len()
    );
}

pub fn print_pin_changes(changes: &[PinChange], dry_run: bool, json: bool) {
    if json {
        let payload = serde_json::json!({
            "dry_run": dry_run,
            "changes": changes,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).expect("PinChange serialization failed")
        );
        return;
    }

    let prefix = if dry_run { "[dry-run] " } else { "" };
    for c in changes {
        println!(
            "{prefix}[{}] {} <- {} @ {}",
            c.action, c.doc, c.target_file, c.commit
        );
    }
}

pub fn print_tree_report(report: &TreeReport, json: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(report).expect("TreeReport serialization failed")
        );
        return;
    }

    match report.view {
        TreeView::Dir => {
            println!("{}/", report.root_name);
            render_children(&report.tree, "", report.level);
        }
        TreeView::Links => {
            if report.tree.is_empty() {
                println!("(no root README.md entry found)");
            } else {
                for node in &report.tree {
                    if let TreeNode::Doc {
                        name,
                        meta,
                        children,
                    } = node
                    {
                        println!("{}", format_doc_headline(name, meta, report.level));
                        let detail_prefix = if children.is_empty() { "   " } else { "│  " };
                        print_doc_details(meta, detail_prefix, report.level);
                        render_children(children, "", report.level);
                    }
                }
            }

            if !report.orphans.is_empty() {
                println!("\n[未挂树 / 野文档 ({})]", report.orphans.len());
                for orphan in &report.orphans {
                    println!(
                        "- {}",
                        format_doc_headline(&orphan.path, orphan, report.level)
                    );
                    print_doc_details(orphan, "    ", report.level);
                }
            }
        }
    }

    let mode_str = match report.mode {
        ScanMode::Source => "source",
        ScanMode::Management => "management",
    };
    let view_str = match report.view {
        TreeView::Dir => "dir",
        TreeView::Links => "links",
    };

    let mut summary_line = format!(
        "\n[edm] mode={mode_str} view={view_str} level={} docs={} linked={} orphans={}",
        report.level, report.summary.docs, report.summary.linked, report.summary.orphans
    );
    if report.summary.anchors > 0 {
        summary_line.push_str(&format!(" anchors={}", report.summary.anchors));
        if report.summary.stale > 0 {
            summary_line.push_str(&format!(" stale={}", report.summary.stale));
        }
        if report.summary.dirty > 0 {
            summary_line.push_str(&format!(" dirty={}", report.summary.dirty));
        }
        if report.summary.anchor_errors > 0 {
            summary_line.push_str(&format!(" anchor_errors={}", report.summary.anchor_errors));
        }
    }
    println!("{summary_line}");
}

fn render_children(nodes: &[TreeNode], prefix: &str, level: u8) {
    let total = nodes.len();
    for (idx, node) in nodes.iter().enumerate() {
        let is_last = idx + 1 == total;
        let branch = if is_last { "└── " } else { "├── " };
        let child_prefix = if is_last {
            format!("{prefix}    ")
        } else {
            format!("{prefix}│   ")
        };

        match node {
            TreeNode::Dir { name, children, .. } => {
                println!("{prefix}{branch}{name}/");
                render_children(children, &child_prefix, level);
            }
            TreeNode::Doc {
                name,
                meta,
                children,
            } => {
                println!("{prefix}{branch}{}", format_doc_headline(name, meta, level));
                let detail_prefix = if children.is_empty() {
                    format!("{child_prefix}  ")
                } else {
                    format!("{child_prefix}│  ")
                };
                print_doc_details(meta, &detail_prefix, level);
                if !children.is_empty() {
                    render_children(children, &child_prefix, level);
                }
            }
        }
    }
}

fn format_doc_headline(display_name: &str, meta: &DocMeta, level: u8) -> String {
    let mut out = display_name.to_string();

    if level >= 2 {
        if let Some(ref title) = meta.title {
            out.push_str(&format!(" — {title}"));
        }
    }

    if meta.orphan {
        out.push_str(" [ORPHAN]");
    }

    if level == 2 && !meta.anchors.is_empty() {
        let badge = format_anchor_badge(&meta.anchors);
        out.push_str(&format!(" [{badge}]"));
    }

    out
}

fn format_anchor_badge(anchors: &[TreeAnchorInfo]) -> String {
    let total = anchors.len();
    let stale = anchors
        .iter()
        .filter(|a| matches!(a.state, AnchorState::Stale | AnchorState::StaleAndDirty))
        .count();
    let dirty = anchors
        .iter()
        .filter(|a| matches!(a.state, AnchorState::Dirty | AnchorState::StaleAndDirty))
        .count();
    let errs = anchors
        .iter()
        .filter(|a| matches!(a.state, AnchorState::Error))
        .count();

    let mut parts = vec![if total == 1 {
        "1 dep".to_string()
    } else {
        format!("{total} deps")
    }];
    if stale > 0 {
        parts.push(format!("{stale} stale"));
    }
    if dirty > 0 {
        parts.push(format!("{dirty} dirty"));
    }
    if errs > 0 {
        parts.push(format!("{errs} error"));
    }
    parts.join(", ")
}

fn print_doc_details(meta: &DocMeta, prefix: &str, level: u8) {
    if level < 2 {
        return;
    }
    if let Some(ref summary) = meta.summary {
        println!("{prefix}{summary}");
    }
    if level >= 3 {
        if !meta.headings.is_empty() {
            println!("{prefix}§§ {}", meta.headings.join(" · "));
        }
        for anchor in &meta.anchors {
            println!("{prefix}{}", format_anchor_detail(anchor));
        }
    }
}

fn format_anchor_detail(a: &TreeAnchorInfo) -> String {
    match a.state {
        AnchorState::Ok => format!("@ {} @ {} [OK]", a.target_file, a.anchored_commit),
        AnchorState::Stale => format!(
            "@ {} @ {} -> {} [STALE]",
            a.target_file,
            a.anchored_commit,
            a.latest_commit.as_deref().unwrap_or("?")
        ),
        AnchorState::Dirty => format!("@ {} @ {} [DIRTY]", a.target_file, a.anchored_commit),
        AnchorState::StaleAndDirty => format!(
            "@ {} @ {} -> {} [STALE, DIRTY]",
            a.target_file,
            a.anchored_commit,
            a.latest_commit.as_deref().unwrap_or("?")
        ),
        AnchorState::Error => format!(
            "@ {} [ERROR: {}]",
            a.target_file,
            a.detail.as_deref().unwrap_or("invalid")
        ),
    }
}
