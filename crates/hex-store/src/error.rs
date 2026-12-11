#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file was written by a newer Hex Launcher (schema {found}, supported {supported})")]
    NewerSchema { found: u32, supported: u32 },
    #[error("unknown game id: {0}")]
    UnknownGame(String),
    #[error("{0}")]
    Other(String),
}
