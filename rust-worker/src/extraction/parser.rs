//! PDF binary parsing using lopdf
//!
//! Extracts text elements with styling and positioning.

use anyhow::{Context, Result};
use lopdf::Document;

use crate::extraction::layout::TextElement;
use crate::extraction::table::{LineSegment, TableTextElement};
use crate::models::{BoundingBox, TextStyle};

/// PDF parser for extracting structural elements
pub struct PdfParser {
    /// Skip pages beyond this limit
    max_pages: u32,
}

impl Default for PdfParser {
    fn default() -> Self {
        Self { max_pages: 10000 }
    }
}

impl PdfParser {
    pub fn new(max_pages: u32) -> Self {
        Self { max_pages }
    }

    /// Count pages without full parse (fast)
    pub fn count_pages(pdf_bytes: &[u8]) -> Result<u32> {
        let doc = Document::load_mem(pdf_bytes)
            .context("Failed to load PDF")?;
        Ok(doc.get_pages().len() as u32)
    }

    /// Parse PDF and extract text elements with styling
    pub fn parse(&self, pdf_bytes: &[u8]) -> Result<ParsedDocument> {
        let doc = Document::load_mem(pdf_bytes)
            .context("Failed to load PDF")?;

        let pages = doc.get_pages();
        let page_count = pages.len().min(self.max_pages as usize);

        let mut all_elements: Vec<TextElement> = Vec::new();
        let mut all_lines: Vec<LineSegment> = Vec::new();
        let mut all_table_text: Vec<TableTextElement> = Vec::new();

        for (page_num, _page_id) in pages.iter().take(page_count) {
            // Extract text content
            // Note: Real implementation would use pdf-extract or pdfium-render
            // for accurate text extraction. This is a simplified placeholder.
            let page_elements = self.extract_page_text(&doc, *page_num)?;
            all_elements.extend(page_elements.text_elements);
            all_lines.extend(page_elements.lines);
            all_table_text.extend(page_elements.table_text);
        }

        Ok(ParsedDocument {
            page_count: page_count as u32,
            text_elements: all_elements,
            lines: all_lines,
            table_text: all_table_text,
        })
    }

    /// Extract text and graphics from a single page
    fn extract_page_text(&self, _doc: &Document, page_num: u32) -> Result<PageContent> {
        // Placeholder: Real implementation would parse content streams
        // and extract text operators (Tj, TJ, etc.) with positioning (Tm, Td).
        //
        // Key operators to handle:
        // - BT/ET: Begin/End text block
        // - Tf: Set font and size
        // - Tm/Td/TD: Position
        // - Tj/TJ: Show text
        // - re/l/m/S: Rectangle and line drawing (for tables)

        Ok(PageContent {
            page: page_num,
            text_elements: Vec::new(),
            lines: Vec::new(),
            table_text: Vec::new(),
        })
    }
}

/// Content extracted from a single page
pub struct PageContent {
    pub page: u32,
    pub text_elements: Vec<TextElement>,
    pub lines: Vec<LineSegment>,
    pub table_text: Vec<TableTextElement>,
}

/// Complete parsed document
pub struct ParsedDocument {
    pub page_count: u32,
    pub text_elements: Vec<TextElement>,
    pub lines: Vec<LineSegment>,
    pub table_text: Vec<TableTextElement>,
}

/// Font information for styling detection
#[derive(Debug, Clone, Default)]
pub struct FontInfo {
    pub name: String,
    pub size: f32,
    pub is_bold: bool,
    pub is_italic: bool,
}

impl FontInfo {
    /// Detect font weight from name
    pub fn from_name(name: &str, size: f32) -> Self {
        let name_lower = name.to_lowercase();
        Self {
            name: name.to_string(),
            size,
            is_bold: name_lower.contains("bold") || name_lower.contains("heavy"),
            is_italic: name_lower.contains("italic") || name_lower.contains("oblique"),
        }
    }

    pub fn to_text_style(&self) -> TextStyle {
        TextStyle {
            font_size: self.size,
            font_name: self.name.clone(),
            is_bold: self.is_bold,
            is_italic: self.is_italic,
            is_underline: false,
            is_monospace: self.name.to_lowercase().contains("mono")
                || self.name.to_lowercase().contains("courier"),
            color: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_font_detection() {
        let bold = FontInfo::from_name("Helvetica-Bold", 12.0);
        assert!(bold.is_bold);
        assert!(!bold.is_italic);

        let italic = FontInfo::from_name("Times-Italic", 11.0);
        assert!(!italic.is_bold);
        assert!(italic.is_italic);

        let mono = FontInfo::from_name("Courier", 10.0);
        let style = mono.to_text_style();
        assert!(style.is_monospace);
    }
}
