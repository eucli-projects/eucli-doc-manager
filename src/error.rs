use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EdmError {
    #[error("path does not exist: {0}")]
    PathNotFound(PathBuf),

    #[error("expected a directory, got file: {0}")]
    NotADirectory(PathBuf),

    #[error("expected a markdown file, got: {0}")]
    NotAFile(PathBuf),

    #[error("invalid ignore glob '{pattern}': {source}")]
    InvalidGlob {
        pattern: String,
        #[source]
        source: globset::Error,
    },

    #[error("git command failed ({args}): {message}")]
    GitCommand { args: String, message: String },

    #[error("not inside a git repository: {0}")]
    NotAGitRepo(PathBuf),

    #[error("anchor target '{path}' has no git commit history yet")]
    FileUncommitted { path: String },

    #[error("anchor target '{path}' is outside git repository root")]
    PathOutsideRepo { path: String },

    #[error("unknown guide topic '{topic}' (available: {available})")]
    UnknownGuideTopic { topic: String, available: String },

    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T> = std::result::Result<T, EdmError>;
