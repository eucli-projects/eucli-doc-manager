use serde::Serialize;

use crate::error::{EdmError, Result};

const USAGE_DOC: &str = include_str!("../docs/usage.md");
const ANCHORS_DOC: &str = include_str!("../docs/anchor-syntax.md");

#[derive(Debug, Clone, Serialize)]
pub struct GuideTopicMeta {
    pub name: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub when_to_read: &'static str,
}

const TOPICS: &[GuideTopicMeta] = &[
    GuideTopicMeta {
        name: "usage",
        title: "使用指南",
        summary: "工具定位、六大子命令、双扫描模式、退出码分级与 Git Hook 接入方式",
        when_to_read: "首次接触 edm，或准备运行体检、查看脉络图、接入 Git Hook 时",
    },
    GuideTopicMeta {
        name: "anchors",
        title: "依赖锚点语法",
        summary: "HTML 注释锚点格式、漂移与脏改动判定、边界文件选点原则",
        when_to_read: "准备给文档绑定源码依赖锚点，或排查锚点漂移告警时",
    },
];

fn strip_leading_breadcrumb(raw: &str) -> String {
    let mut lines = raw.lines().peekable();
    if let Some(first) = lines.peek() {
        if first.trim_start().starts_with("> 归属：") {
            lines.next();
            while let Some(next) = lines.peek() {
                if next.trim().is_empty() {
                    lines.next();
                } else {
                    break;
                }
            }
        }
    }
    let body: Vec<&str> = lines.collect();
    body.join("\n")
}

pub fn render_guide(topic: Option<&str>, json: bool) -> Result<String> {
    let normalized = topic
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    match normalized.as_deref() {
        None | Some("list") => {
            if json {
                let payload = serde_json::json!({
                    "tool": "edm",
                    "description": "零污染的仓库文档体检与 Git 依赖锚点追踪命令行工具",
                    "topics": TOPICS,
                });
                return Ok(serde_json::to_string_pretty(&payload)
                    .expect("guide catalog json serialization failed"));
            }

            let mut out = String::new();
            out.push_str("# edm 可用指南目录\n\n");
            out.push_str(
                "`edm`（`eucli-doc-manager`）是零污染的仓库文档体检与 Git 依赖锚点追踪 CLI。\n",
            );
            out.push_str(
                "正文直接内嵌自源码仓 `docs/`（单一事实源）；完整命令行参数见 `edm --help`。\n\n",
            );

            for t in TOPICS {
                out.push_str(&format!(
                    "- **`{}`**（{}）：{}\n",
                    t.name, t.title, t.summary
                ));
                out.push_str(&format!("  - 建议时机：{}\n", t.when_to_read));
                out.push_str(&format!("  - 获取全文：`edm guide {}`\n", t.name));
            }
            out.push_str(
                "- **`all`**（全部指南）：一次输出全部专题全文，方便人或 AI 一条命令读完\n",
            );
            out.push_str("  - 获取全文：`edm guide all`\n");
            Ok(out)
        }
        Some("usage") => {
            let content = strip_leading_breadcrumb(USAGE_DOC);
            if json {
                let payload = serde_json::json!({
                    "topic": "usage",
                    "title": "使用指南",
                    "content": content,
                });
                return Ok(serde_json::to_string_pretty(&payload)
                    .expect("guide json serialization failed"));
            }
            Ok(content)
        }
        Some("anchors") | Some("anchor") => {
            let content = strip_leading_breadcrumb(ANCHORS_DOC);
            if json {
                let payload = serde_json::json!({
                    "topic": "anchors",
                    "title": "依赖锚点语法",
                    "content": content,
                });
                return Ok(serde_json::to_string_pretty(&payload)
                    .expect("guide json serialization failed"));
            }
            Ok(content)
        }
        Some("all") => {
            let usage = strip_leading_breadcrumb(USAGE_DOC);
            let anchors = strip_leading_breadcrumb(ANCHORS_DOC);
            let combined = format!("{usage}\n\n---\n\n{anchors}");
            if json {
                let payload = serde_json::json!({
                    "topic": "all",
                    "title": "edm 完整指南",
                    "content": combined,
                });
                return Ok(serde_json::to_string_pretty(&payload)
                    .expect("guide json serialization failed"));
            }
            Ok(combined)
        }
        Some(unknown) => Err(EdmError::UnknownGuideTopic {
            topic: unknown.to_string(),
            available: "list, usage, anchors, all".to_string(),
        }),
    }
}
