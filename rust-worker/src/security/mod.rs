//! Security scanning and input sanitization
//!
//! Protects against malicious PDFs: zip bombs, JavaScript injection, etc.

mod scanner;

pub use scanner::SecurityScanner;
