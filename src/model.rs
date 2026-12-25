use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanMode {
    Source,
    Management,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleId {
    MissingRootReadme,
    DeadLink,
    OrphanDoc,
    DepthExceeded,
    InvalidIndexName,
    InvalidDocName,
    InvalidPath,
    BoundaryViolation,
    AiPollution,
    InvalidAnchor,
    AnchorMissingFile,
    AnchorInvalidCommit,
    AnchorStale,
    AnchorDirty,
}

impl RuleId {
    pub fn as_str(&self) -> &'static str {
        match self {
            RuleId::MissingRootReadme => "missing-root-readme",
            RuleId::DeadLink => "dead-link",
            RuleId::OrphanDoc => "orphan-doc",
            RuleId::DepthExceeded => "depth-exceeded",
            RuleId::InvalidIndexName => "invalid-index-name",
            RuleId::InvalidDocName => "invalid-doc-name",
            RuleId::InvalidPath => "invalid-path",
            RuleId::BoundaryViolation => "boundary-violation",
            RuleId::AiPollution => "ai-pollution",
            RuleId::InvalidAnchor => "invalid-anchor",
            RuleId::AnchorMissingFile => "anchor-missing-file",
            RuleId::AnchorInvalidCommit => "anchor-invalid-commit",
            RuleId::AnchorStale => "anchor-stale",
            RuleId::AnchorDirty => "anchor-dirty",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub rule: RuleId,
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub scanned_docs: usize,
    pub checked_anchors: usize,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    pub root: String,
    pub mode: ScanMode,
    pub strict: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<usize>,
    pub passed: bool,
    pub summary: Summary,
    pub diagnostics: Vec<Diagnostic>,
}

impl CheckReport {
    pub fn new(
        root: String,
        mode: ScanMode,
        strict: bool,
        max_depth: Option<usize>,
        scanned_docs: usize,
        checked_anchors: usize,
        mut diagnostics: Vec<Diagnostic>,
    ) -> Self {
        diagnostics.sort_by(|a, b| {
            let sev_a = match a.severity {
                Severity::Error => 0,
                Severity::Warning => 1,
            };
            let sev_b = match b.severity {
                Severity::Error => 0,
                Severity::Warning => 1,
            };
            (sev_a, &a.file, a.line.unwrap_or(0), a.rule.as_str()).cmp(&(
                sev_b,
                &b.file,
                b.line.unwrap_or(0),
                b.rule.as_str(),
            ))
        });

        let errors = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count();
        let warnings = diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count();

        let passed = if strict {
            errors == 0 && warnings == 0
        } else {
            errors == 0
        };

        Self {
            root,
            mode,
            strict,
            max_depth,
            passed,
            summary: Summary {
                scanned_docs,
                checked_anchors,
                errors,
                warnings,
            },
            diagnostics,
        }
    }
}
