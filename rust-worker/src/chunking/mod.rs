//! Semantic chunking for vector database ingestion
//!
//! Splits documents by semantic boundaries, not character count.

mod chunker;

pub use chunker::SemanticChunker;
