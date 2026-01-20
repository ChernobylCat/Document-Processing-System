//! PDF extraction and layout analysis
//!
//! Detects headers, paragraphs, tables, and other structural elements.

mod layout;
mod table;
mod parser;

pub use layout::LayoutAnalyzer;
pub use table::TableDetector;
pub use parser::PdfParser;
