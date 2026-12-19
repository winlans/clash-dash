use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid controller URL: {0}")]
    InvalidControllerUrl(#[from] url::ParseError),
    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("Mihomo returned HTTP {status}: {body}")]
    Controller { status: u16, body: String },
    #[error("Mihomo process I/O failed: {0}")]
    ProcessIo(#[from] std::io::Error),
    #[error("Mihomo process is not running")]
    NotRunning,
    #[error("Mihomo process is already running")]
    AlreadyRunning,
    #[error("invalid process state: {0}")]
    InvalidState(String),
}
