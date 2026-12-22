use thiserror::Error;

#[derive(Debug, Error)]
pub enum AudioError {
    #[error("Invalid WAV header: {0}")]
    InvalidWav(String),
    #[error("Unsupported audio format: {0}")]
    UnsupportedFormat(String),
    #[error("Empty audio data")]
    EmptyData,
    #[error("IO error: {0}")]
    Io(String),
}
