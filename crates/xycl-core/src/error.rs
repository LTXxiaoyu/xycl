use std::path::PathBuf;

#[derive(Debug)]
pub enum Error {
    Io { path: Option<PathBuf>, source: std::io::Error },
    Http(String),
    Json(String),
    InvalidInput(String),
    Download(String),
    Auth(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io { path: Some(p), source } => write!(f, "io error at {}: {}", p.display(), source),
            Error::Io { path: None, source } => write!(f, "io error: {}", source),
            Error::Http(m) => write!(f, "http error: {}", m),
            Error::Json(m) => write!(f, "json error: {}", m),
            Error::InvalidInput(m) => write!(f, "invalid input: {}", m),
            Error::Download(m) => write!(f, "download error: {}", m),
            Error::Auth(m) => write!(f, "auth error: {}", m),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(source: std::io::Error) -> Self {
        Error::Io { path: None, source }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
