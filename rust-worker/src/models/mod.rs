//! Core data models for DocuStream
//!
//! Defines the DocumentNode tree structure with layout semantics.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

/// Node type classification based on layout semantics
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum NodeType {
    /// Root document node
    Document,
    /// Header with hierarchy level (1-6)
    Header { level: u8 },
    /// Body paragraph text
    Paragraph,
    /// Detected table structure
    Table,
    /// List item (ordered or unordered)
    ListItem { ordered: bool, index: Option<u32> },
    /// Embedded image reference
    Image { alt_text: Option<String> },
    /// Code or monospace block
    CodeBlock { language: Option<String> },
    /// Page break marker
    PageBreak,
    /// Footer/header region (often excluded from chunking)
    PageDecoration { is_header: bool },
}

/// Bounding box for spatial positioning
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct BoundingBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub page: u32,
}

impl BoundingBox {
    pub fn new(x: f32, y: f32, width: f32, height: f32, page: u32) -> Self {
        Self { x, y, width, height, page }
    }

    /// Check if this box intersects with another
    pub fn intersects(&self, other: &BoundingBox) -> bool {
        if self.page != other.page {
            return false;
        }
        !(self.x + self.width < other.x
            || other.x + other.width < self.x
            || self.y + self.height < other.y
            || other.y + other.height < self.y)
    }

    /// Merge two bounding boxes into one containing both
    pub fn merge(&self, other: &BoundingBox) -> Option<BoundingBox> {
        if self.page != other.page {
            return None;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let x2 = (self.x + self.width).max(other.x + other.width);
        let y2 = (self.y + self.height).max(other.y + other.height);
        Some(BoundingBox {
            x,
            y,
            width: x2 - x,
            height: y2 - y,
            page: self.page,
        })
    }
}

/// Text styling information for layout classification
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TextStyle {
    pub font_size: f32,
    pub font_name: String,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_underline: bool,
    pub is_monospace: bool,
    /// Color in hex format (e.g., "#000000")
    pub color: Option<String>,
}

impl TextStyle {
    /// Compute a weight score for header detection
    pub fn visual_weight(&self) -> f32 {
        let mut weight = self.font_size;
        if self.is_bold {
            weight *= 1.2;
        }
        weight
    }
}

/// Individual table cell with span support
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TableCell {
    pub content: String,
    pub row_span: u8,
    pub col_span: u8,
    pub is_header: bool,
    pub alignment: CellAlignment,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum CellAlignment {
    #[default]
    Left,
    Center,
    Right,
}

/// Main document node structure - forms a tree
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentNode {
    /// Unique identifier for this node
    pub id: Uuid,
    /// Type classification
    pub node_type: NodeType,
    /// Text content (empty for container nodes)
    pub content: String,
    /// Text styling if applicable
    pub style: Option<TextStyle>,
    /// Spatial position in the PDF
    pub bbox: Option<BoundingBox>,
    /// Child nodes (for hierarchical structure)
    pub children: Vec<DocumentNode>,
    /// Table data (only for Table nodes)
    pub table_data: Option<Vec<Vec<TableCell>>>,
    /// Arbitrary metadata
    pub metadata: HashMap<String, String>,
}

impl DocumentNode {
    /// Create a new document root node
    pub fn new_document() -> Self {
        Self {
            id: Uuid::new_v4(),
            node_type: NodeType::Document,
            content: String::new(),
            style: None,
            bbox: None,
            children: Vec::new(),
            table_data: None,
            metadata: HashMap::new(),
        }
    }

    /// Create a header node
    pub fn new_header(level: u8, content: String, style: TextStyle, bbox: BoundingBox) -> Self {
        Self {
            id: Uuid::new_v4(),
            node_type: NodeType::Header { level: level.min(6).max(1) },
            content,
            style: Some(style),
            bbox: Some(bbox),
            children: Vec::new(),
            table_data: None,
            metadata: HashMap::new(),
        }
    }

    /// Create a paragraph node
    pub fn new_paragraph(content: String, style: TextStyle, bbox: BoundingBox) -> Self {
        Self {
            id: Uuid::new_v4(),
            node_type: NodeType::Paragraph,
            content,
            style: Some(style),
            bbox: Some(bbox),
            children: Vec::new(),
            table_data: None,
            metadata: HashMap::new(),
        }
    }

    /// Create a table node
    pub fn new_table(data: Vec<Vec<TableCell>>, bbox: BoundingBox) -> Self {
        Self {
            id: Uuid::new_v4(),
            node_type: NodeType::Table,
            content: String::new(),
            style: None,
            bbox: Some(bbox),
            children: Vec::new(),
            table_data: Some(data),
            metadata: HashMap::new(),
        }
    }

    /// Add a child node
    pub fn add_child(&mut self, child: DocumentNode) {
        self.children.push(child);
    }

    /// Count total nodes in this subtree
    pub fn node_count(&self) -> usize {
        1 + self.children.iter().map(|c| c.node_count()).sum::<usize>()
    }

    /// Get all leaf nodes (paragraphs, tables, etc.)
    pub fn leaf_nodes(&self) -> Vec<&DocumentNode> {
        if self.children.is_empty() {
            vec![self]
        } else {
            self.children.iter().flat_map(|c| c.leaf_nodes()).collect()
        }
    }
}

/// Semantic chunk ready for vector embedding
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SemanticChunk {
    /// Unique chunk ID
    pub id: Uuid,
    /// Rendered content (usually Markdown)
    pub content: String,
    /// Estimated token count
    pub token_count: usize,
    /// Breadcrumb of parent headers for context
    pub heading_context: Vec<String>,
    /// Page range this chunk spans
    pub page_start: u32,
    pub page_end: u32,
    /// Source document metadata
    pub metadata: HashMap<String, String>,
}

/// Processing job from Redis queue
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingJob {
    pub id: String,
    pub tenant_id: String,
    pub file_key: String,
    pub file_name: String,
    pub file_size: i64,
    pub webhook_url: Option<String>,
    pub created_at: String,
    pub metadata: HashMap<String, String>,
}

/// Result of processing a document
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessingResult {
    pub job_id: String,
    pub page_count: u32,
    pub chunk_count: usize,
    pub node_count: usize,
    pub output_key: String,
    pub process_time_ms: u64,
    pub error: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bounding_box_intersection() {
        let box1 = BoundingBox::new(0.0, 0.0, 100.0, 100.0, 1);
        let box2 = BoundingBox::new(50.0, 50.0, 100.0, 100.0, 1);
        let box3 = BoundingBox::new(200.0, 200.0, 50.0, 50.0, 1);
        let box4 = BoundingBox::new(0.0, 0.0, 100.0, 100.0, 2);

        assert!(box1.intersects(&box2));
        assert!(!box1.intersects(&box3));
        assert!(!box1.intersects(&box4)); // Different page
    }

    #[test]
    fn test_document_node_tree() {
        let mut doc = DocumentNode::new_document();
        let style = TextStyle::default();
        let bbox = BoundingBox::default();
        
        let header = DocumentNode::new_header(1, "Title".into(), style.clone(), bbox);
        let para = DocumentNode::new_paragraph("Body text".into(), style, bbox);
        
        doc.add_child(header);
        doc.add_child(para);
        
        assert_eq!(doc.node_count(), 3);
        assert_eq!(doc.leaf_nodes().len(), 2);
    }
}
