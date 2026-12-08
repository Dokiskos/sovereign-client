use std::io;

#[derive(Debug, thiserror::Error)]
pub enum McError {
    #[error("Network error: {0}")]
    Network(String),
    #[error("Not found: {0}")]
    NotFound(String),
    #[error("File verification failed (hash mismatch): {file}")]
    Hash { file: String },
    #[error("File error: {0}")]
    Io(#[from] io::Error),
    #[error("Invalid data: {0}")]
    Invalid(String),
}

impl From<reqwest::Error> for McError {
    fn from(e: reqwest::Error) -> Self {
        McError::Network(e.to_string())
    }
}
