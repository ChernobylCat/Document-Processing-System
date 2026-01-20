//! DocuStream Worker - High-performance PDF extraction for RAG pipelines
//!
//! This library provides:
//! - Binary-level PDF parsing with layout semantics detection
//! - Table recovery and Markdown conversion
//! - Semantic chunking that preserves document structure
//! - Security scanning for malicious PDFs

pub mod models;
pub mod extraction;
pub mod chunking;
pub mod security;
pub mod output;
pub mod storage;
pub mod queue;

pub use models::*;
pub use extraction::LayoutAnalyzer;
pub use chunking::SemanticChunker;
pub use security::SecurityScanner;
pub use output::MarkdownRenderer;
