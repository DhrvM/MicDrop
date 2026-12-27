//! Local text transformations and personal vocabulary.
mod preview;
mod store;
mod transform;

pub use preview::hold_edit_preview;
pub use store::{Snippet, Store, VocabularyEntry};
pub use transform::{
    confirms_clock_review, extract_corrections, needs_clock_review, AppContext, CleanupLevel,
    DraftBuffer, ProcessedText, TextEngine, Tone,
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
