//! PDF security scanner implementation
//!
//! Detects and blocks malicious PDF content before processing.

use thiserror::Error;

/// Security threat types
#[derive(Debug, Error, Clone, PartialEq)]
pub enum SecurityThreat {
    #[error("File exceeds maximum size of {max_size} bytes")]
    FileTooLarge { actual_size: usize, max_size: usize },

    #[error("Document exceeds maximum page count of {max_pages}")]
    TooManyPages { actual_pages: u32, max_pages: u32 },

    #[error("Potential zip bomb detected: compression ratio {ratio:.1}x exceeds threshold")]
    ZipBombDetected { ratio: f64 },

    #[error("Malicious JavaScript detected in PDF")]
    MaliciousJavaScript,

    #[error("Suspicious action detected: {action}")]
    SuspiciousAction { action: String },

    #[error("Invalid PDF structure")]
    InvalidStructure,

    #[error("Encrypted PDF not supported")]
    EncryptedPdf,

    #[error("Too many PDF objects: {count} exceeds limit of {max}")]
    TooManyObjects { count: usize, max: usize },
}

/// Security scanner configuration
#[derive(Debug, Clone)]
pub struct SecurityConfig {
    pub max_file_size: usize,
    pub max_pages: u32,
    pub max_objects: usize,
    pub max_compression_ratio: f64,
    pub block_javascript: bool,
    pub block_external_links: bool,
    pub block_embedded_files: bool,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            max_file_size: 1 << 30,      // 1 GB
            max_pages: 10000,
            max_objects: 100000,
            max_compression_ratio: 100.0,
            block_javascript: true,
            block_external_links: true,
            block_embedded_files: true,
        }
    }
}

/// PDF security scanner
pub struct SecurityScanner {
    config: SecurityConfig,
}

impl SecurityScanner {
    /// Create scanner with limits
    pub fn new(max_file_size: usize, max_pages: u32, max_objects: usize) -> Self {
        Self {
            config: SecurityConfig {
                max_file_size,
                max_pages,
                max_objects,
                ..Default::default()
            },
        }
    }

    /// Create scanner with full config
    pub fn with_config(config: SecurityConfig) -> Self {
        Self { config }
    }

    /// Perform full security scan on PDF bytes
    pub fn scan(&self, pdf_bytes: &[u8]) -> Result<ScanResult, SecurityThreat> {
        // 1. Size check
        if pdf_bytes.len() > self.config.max_file_size {
            return Err(SecurityThreat::FileTooLarge {
                actual_size: pdf_bytes.len(),
                max_size: self.config.max_file_size,
            });
        }

        // 2. Validate PDF header
        if !self.validate_pdf_header(pdf_bytes) {
            return Err(SecurityThreat::InvalidStructure);
        }

        // 3. Check for encryption
        if self.is_encrypted(pdf_bytes) {
            return Err(SecurityThreat::EncryptedPdf);
        }

        // 4. Check compression ratio (zip bomb detection)
        let compression_ratio = self.check_compression_ratio(pdf_bytes)?;

        // 5. Scan for JavaScript
        if self.config.block_javascript && self.contains_javascript(pdf_bytes) {
            return Err(SecurityThreat::MaliciousJavaScript);
        }

        // 6. Scan for suspicious actions
        if let Some(action) = self.find_suspicious_action(pdf_bytes) {
            return Err(SecurityThreat::SuspiciousAction { action });
        }

        // 7. Count pages and objects (requires partial parse)
        let (page_count, object_count) = self.count_elements(pdf_bytes)?;

        if page_count > self.config.max_pages {
            return Err(SecurityThreat::TooManyPages {
                actual_pages: page_count,
                max_pages: self.config.max_pages,
            });
        }

        if object_count > self.config.max_objects {
            return Err(SecurityThreat::TooManyObjects {
                count: object_count,
                max: self.config.max_objects,
            });
        }

        Ok(ScanResult {
            file_size: pdf_bytes.len(),
            page_count,
            object_count,
            compression_ratio,
            threats_found: Vec::new(),
        })
    }

    /// Validate PDF magic header
    fn validate_pdf_header(&self, bytes: &[u8]) -> bool {
        bytes.len() >= 5 && &bytes[0..5] == b"%PDF-"
    }

    /// Check if PDF is encrypted
    fn is_encrypted(&self, bytes: &[u8]) -> bool {
        // Look for /Encrypt dictionary
        self.find_pattern(bytes, b"/Encrypt").is_some()
    }

    /// Check compression ratio for potential zip bombs
    fn check_compression_ratio(&self, bytes: &[u8]) -> Result<f64, SecurityThreat> {
        // Find all stream objects and compute compressed vs uncompressed ratio
        let mut total_compressed = 0usize;
        let mut total_uncompressed = 0usize;

        // Simplified: count stream markers
        let stream_starts = self.count_pattern(bytes, b"stream");
        let stream_ends = self.count_pattern(bytes, b"endstream");

        if stream_starts != stream_ends && stream_starts > 0 {
            // Estimate based on file size
            total_compressed = bytes.len();
            // Parse /Length entries for actual compressed sizes
            total_uncompressed = self.estimate_uncompressed_size(bytes);
        }

        let ratio = if total_compressed > 0 {
            total_uncompressed as f64 / total_compressed as f64
        } else {
            1.0
        };

        if ratio > self.config.max_compression_ratio {
            return Err(SecurityThreat::ZipBombDetected { ratio });
        }

        Ok(ratio)
    }

    /// Detect JavaScript in PDF
    fn contains_javascript(&self, bytes: &[u8]) -> bool {
        // Check for JavaScript-related PDF entries
        let js_patterns: &[&[u8]] = &[
            b"/JS",
            b"/JavaScript",
            b"/JS(",
            b"/S/JavaScript",
        ];

        js_patterns.iter().any(|p| self.find_pattern(bytes, p).is_some())
    }

    /// Find suspicious actions
    fn find_suspicious_action(&self, bytes: &[u8]) -> Option<String> {
        let suspicious_patterns: &[(&[u8], &str)] = &[
            (b"/OpenAction", "OpenAction (auto-execute)"),
            (b"/AA", "Additional Actions"),
            (b"/Launch", "Launch application"),
            (b"/URI", "External URI"),
            (b"/GoToR", "Remote GoTo"),
            (b"/SubmitForm", "Form submission"),
            (b"/ImportData", "Data import"),
        ];

        for (pattern, description) in suspicious_patterns {
            if self.find_pattern(bytes, pattern).is_some() {
                // Some are only suspicious in certain contexts
                match *pattern {
                    b"/OpenAction" if self.config.block_javascript => {
                        // Check if OpenAction contains JavaScript
                        if self.contains_javascript(bytes) {
                            return Some(description.to_string());
                        }
                    }
                    b"/Launch" | b"/SubmitForm" | b"/ImportData" => {
                        return Some(description.to_string());
                    }
                    b"/URI" if self.config.block_external_links => {
                        return Some(description.to_string());
                    }
                    _ => {}
                }
            }
        }

        None
    }

    /// Count pages and objects in PDF
    fn count_elements(&self, bytes: &[u8]) -> Result<(u32, usize), SecurityThreat> {
        // Quick parsing for counts
        let page_pattern = b"/Type/Page";
        let page_pattern_alt = b"/Type /Page";
        
        let page_count = self.count_pattern(bytes, page_pattern)
            + self.count_pattern(bytes, page_pattern_alt);

        // Count object references (nn 0 obj)
        let obj_count = self.count_pattern(bytes, b" 0 obj");

        Ok((page_count as u32, obj_count))
    }

    /// Find pattern in bytes
    fn find_pattern(&self, haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    /// Count occurrences of pattern
    fn count_pattern(&self, haystack: &[u8], needle: &[u8]) -> usize {
        if needle.is_empty() || needle.len() > haystack.len() {
            return 0;
        }

        haystack
            .windows(needle.len())
            .filter(|window| *window == needle)
            .count()
    }

    /// Estimate uncompressed size from /Length entries
    fn estimate_uncompressed_size(&self, bytes: &[u8]) -> usize {
        // Simplified: assume 10x average compression
        // Real implementation would parse /Length and /DL (decoded length) entries
        bytes.len() * 10
    }
}

/// Result of a successful security scan
#[derive(Debug, Clone)]
pub struct ScanResult {
    pub file_size: usize,
    pub page_count: u32,
    pub object_count: usize,
    pub compression_ratio: f64,
    pub threats_found: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_pdf_header() {
        let scanner = SecurityScanner::new(1000, 10, 100);
        
        let valid_pdf = b"%PDF-1.4\n...";
        assert!(scanner.validate_pdf_header(valid_pdf));

        let invalid_pdf = b"Not a PDF";
        assert!(!scanner.validate_pdf_header(invalid_pdf));
    }

    #[test]
    fn test_file_size_limit() {
        let scanner = SecurityScanner::new(100, 10, 100);
        
        let large_file = vec![0u8; 200];
        let result = scanner.scan(&large_file);
        
        assert!(matches!(result, Err(SecurityThreat::FileTooLarge { .. })));
    }

    #[test]
    fn test_javascript_detection() {
        let scanner = SecurityScanner::new(10000, 100, 1000);
        
        let js_pdf = b"%PDF-1.4\n/JavaScript /JS (alert('xss'))";
        assert!(scanner.contains_javascript(js_pdf));

        let clean_pdf = b"%PDF-1.4\n/Type/Page";
        assert!(!scanner.contains_javascript(clean_pdf));
    }
}
