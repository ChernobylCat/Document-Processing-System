//! Markdown renderer implementation
//!
//! Renders DocumentNode trees to clean Markdown.

use crate::models::{DocumentNode, NodeType};
use crate::extraction::TableDetector;

/// Configuration for Markdown rendering
#[derive(Debug, Clone)]
pub struct RenderConfig {
    /// Add blank lines between elements
    pub blank_lines_between: bool,
    /// Include page markers
    pub include_page_markers: bool,
    /// Page marker format
    pub page_marker_format: String,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            blank_lines_between: true,
            include_page_markers: false,
            page_marker_format: "<!-- Page {} -->".to_string(),
        }
    }
}

/// Markdown renderer for document trees
pub struct MarkdownRenderer {
    config: RenderConfig,
}

impl Default for MarkdownRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl MarkdownRenderer {
    pub fn new() -> Self {
        Self {
            config: RenderConfig::default(),
        }
    }

    pub fn with_config(config: RenderConfig) -> Self {
        Self { config }
    }

    /// Render entire document tree to Markdown
    pub fn render(&self, root: &DocumentNode) -> String {
        let mut output = String::new();
        let mut current_page: u32 = 0;

        self.render_node(root, &mut output, &mut current_page);

        // Clean up excessive blank lines
        self.normalize_whitespace(&output)
    }

    /// Render a single node and its children
    fn render_node(&self, node: &DocumentNode, output: &mut String, current_page: &mut u32) {
        // Check for page change
        if self.config.include_page_markers {
            if let Some(bbox) = &node.bbox {
                if bbox.page != *current_page {
                    *current_page = bbox.page;
                    output.push_str(&self.config.page_marker_format.replace("{}", &current_page.to_string()));
                    output.push_str("\n\n");
                }
            }
        }

        // Render node content
        match &node.node_type {
            NodeType::Document => {
                // Just render children
            }

            NodeType::Header { level } => {
                let prefix = "#".repeat(*level as usize);
                output.push_str(&format!("{} {}\n", prefix, node.content.trim()));
                if self.config.blank_lines_between {
                    output.push('\n');
                }
            }

            NodeType::Paragraph => {
                output.push_str(node.content.trim());
                output.push_str("\n\n");
            }

            NodeType::Table => {
                if let Some(ref table_data) = node.table_data {
                    let table_md = TableDetector::to_markdown(table_data);
                    output.push_str(&table_md);
                    output.push('\n');
                }
            }

            NodeType::ListItem { ordered, index } => {
                let prefix = if *ordered {
                    format!("{}. ", index.unwrap_or(1))
                } else {
                    "- ".to_string()
                };
                output.push_str(&format!("{}{}\n", prefix, node.content.trim()));
            }

            NodeType::Image { alt_text } => {
                let alt = alt_text.as_deref().unwrap_or("image");
                output.push_str(&format!("![{}]()\n\n", alt));
            }

            NodeType::CodeBlock { language } => {
                let lang = language.as_deref().unwrap_or("");
                output.push_str(&format!("```{}\n{}\n```\n\n", lang, node.content));
            }

            NodeType::PageBreak => {
                output.push_str("\n---\n\n");
            }

            NodeType::PageDecoration { .. } => {
                // Skip headers/footers
            }
        }

        // Render children
        for child in &node.children {
            self.render_node(child, output, current_page);
        }
    }

    /// Normalize whitespace (collapse multiple blank lines)
    fn normalize_whitespace(&self, text: &str) -> String {
        let mut result = String::with_capacity(text.len());
        let mut blank_count = 0;

        for line in text.lines() {
            if line.trim().is_empty() {
                blank_count += 1;
                if blank_count <= 2 {
                    result.push('\n');
                }
            } else {
                blank_count = 0;
                result.push_str(line);
                result.push('\n');
            }
        }

        result.trim().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BoundingBox, TextStyle, TableCell, CellAlignment};

    #[test]
    fn test_render_headers() {
        let mut doc = DocumentNode::new_document();
        doc.add_child(DocumentNode::new_header(
            1,
            "Title".into(),
            TextStyle::default(),
            BoundingBox::default(),
        ));
        doc.add_child(DocumentNode::new_header(
            2,
            "Section".into(),
            TextStyle::default(),
            BoundingBox::default(),
        ));

        let renderer = MarkdownRenderer::new();
        let md = renderer.render(&doc);

        assert!(md.contains("# Title"));
        assert!(md.contains("## Section"));
    }

    #[test]
    fn test_render_table() {
        let table_data = vec![
            vec![
                TableCell { content: "A".into(), row_span: 1, col_span: 1, is_header: true, alignment: CellAlignment::Left },
                TableCell { content: "B".into(), row_span: 1, col_span: 1, is_header: true, alignment: CellAlignment::Left },
            ],
            vec![
                TableCell { content: "1".into(), row_span: 1, col_span: 1, is_header: false, alignment: CellAlignment::Left },
                TableCell { content: "2".into(), row_span: 1, col_span: 1, is_header: false, alignment: CellAlignment::Left },
            ],
        ];

        let mut doc = DocumentNode::new_document();
        doc.add_child(DocumentNode::new_table(table_data, BoundingBox::default()));

        let renderer = MarkdownRenderer::new();
        let md = renderer.render(&doc);

        assert!(md.contains("| A | B |"));
        assert!(md.contains("| 1 | 2 |"));
    }
}
