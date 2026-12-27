//! Local text transformations and optional bounded, stateless OpenAI cleanup.
mod editor;
mod preview;
mod store;
mod transform;

pub use editor::{EditOutcome, OpenAiConfig, OpenAiEditor};
pub use preview::hold_edit_preview;
pub use store::{Snippet, Store, VocabularyEntry};
pub use transform::{
    extract_corrections, AppContext, CleanupLevel, DraftBuffer, ProcessedText, TextEngine, Tone,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("local dictionary database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("local dictionary file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;
