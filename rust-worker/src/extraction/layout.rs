//! Layout analysis for semantic element classification
//!
//! Uses font metrics and spatial positioning to classify text elements.

use crate::models::{BoundingBox, DocumentNode, NodeType, TextStyle};

/// Configuration for layout analysis
#[derive(Debug, Clone)]
pub struct LayoutConfig {
    /// Font size ratio threshold for H1 (relative to median)
    pub h1_ratio: f32,
    /// Font size ratio threshold for H2
    pub h2_ratio: f32,
    /// Font size ratio threshold for H3
    pub h3_ratio: f32,
    /// Minimum vertical gap to consider a new paragraph (in points)
    pub paragraph_gap: f32,
    /// Page margin to detect header/footer regions (in points)
    pub page_margin: f32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            h1_ratio: 1.8,
            h2_ratio: 1.4,
            h3_ratio: 1.2,
            paragraph_gap: 12.0,
            page_margin: 50.0,
        }
    }
}

/// Raw text element extracted from PDF
#[derive(Debug, Clone)]
pub struct TextElement {
    pub text: String,
    pub style: TextStyle,
    pub bbox: BoundingBox,
}

/// Layout analyzer for semantic classification
pub struct LayoutAnalyzer {
    config: LayoutConfig,
    median_font_size: f32,
    page_height: f32,
}

impl Default for LayoutAnalyzer {
    fn default() -> Self {
        Self {
            config: LayoutConfig::default(),
            median_font_size: 12.0, // Will be computed from document
            page_height: 792.0,     // US Letter default
        }
    }
}

impl LayoutAnalyzer {
    /// Create analyzer with custom config
    pub fn with_config(config: LayoutConfig) -> Self {
        Self {
            config,
            median_font_size: 12.0,
            page_height: 792.0,
        }
    }

    /// Analyze a page of text elements and compute median font size
    pub fn calibrate(&mut self, elements: &[TextElement]) {
        if elements.is_empty() {
            return;
        }

        // Collect font sizes
        let mut sizes: Vec<f32> = elements
            .iter()
            .map(|e| e.style.font_size)
            .filter(|&s| s > 0.0)
            .collect();

        if sizes.is_empty() {
            return;
        }

        sizes.sort_by(|a, b| a.partial_cmp(b).unwrap());
        self.median_font_size = sizes[sizes.len() / 2];

        // Detect page height from bounding boxes
        if let Some(max_y) = elements
            .iter()
            .map(|e| e.bbox.y + e.bbox.height)
            .max_by(|a, b| a.partial_cmp(b).unwrap())
        {
            self.page_height = max_y.max(self.page_height);
        }
    }

    /// Classify a single text element
    pub fn classify_element(&self, element: &TextElement) -> NodeType {
        let style = &element.style;
        let bbox = &element.bbox;

        // Check if in header/footer region
        if self.is_page_decoration(bbox) {
            return NodeType::PageDecoration {
                is_header: bbox.y < self.config.page_margin,
            };
        }

        // Check for monospace (likely code)
        if style.is_monospace {
            return NodeType::CodeBlock { language: None };
        }

        // Compute font size ratio
        let size_ratio = style.font_size / self.median_font_size;

        // Classify based on size and weight
        match (size_ratio, style.is_bold) {
            (r, _) if r >= self.config.h1_ratio => NodeType::Header { level: 1 },
            (r, true) if r >= self.config.h2_ratio => NodeType::Header { level: 2 },
            (r, _) if r >= self.config.h2_ratio => NodeType::Header { level: 2 },
            (r, true) if r >= self.config.h3_ratio => NodeType::Header { level: 3 },
            (_, true) if size_ratio >= 1.0 => NodeType::Header { level: 4 },
            _ => NodeType::Paragraph,
        }
    }

    /// Check if bounding box is in header/footer region
    fn is_page_decoration(&self, bbox: &BoundingBox) -> bool {
        bbox.y < self.config.page_margin
            || bbox.y > self.page_height - self.config.page_margin
    }

    /// Group elements into document nodes by vertical proximity
    pub fn group_elements(&self, elements: Vec<TextElement>) -> Vec<DocumentNode> {
        if elements.is_empty() {
            return Vec::new();
        }

        let mut nodes = Vec::new();
        let mut current_elements: Vec<TextElement> = Vec::new();
        let mut last_bottom: f32 = 0.0;

        for element in elements {
            let gap = element.bbox.y - last_bottom;

            // Start new group if gap exceeds threshold
            if !current_elements.is_empty() && gap > self.config.paragraph_gap {
                if let Some(node) = self.merge_elements(current_elements) {
                    nodes.push(node);
                }
                current_elements = Vec::new();
            }

            last_bottom = element.bbox.y + element.bbox.height;
            current_elements.push(element);
        }

        // Don't forget last group
        if !current_elements.is_empty() {
            if let Some(node) = self.merge_elements(current_elements) {
                nodes.push(node);
            }
        }

        nodes
    }

    /// Merge a group of elements into a single node
    fn merge_elements(&self, elements: Vec<TextElement>) -> Option<DocumentNode> {
        if elements.is_empty() {
            return None;
        }

        // Use first element to determine type (dominant style)
        let first = &elements[0];
        let node_type = self.classify_element(first);

        // Skip page decorations
        if matches!(node_type, NodeType::PageDecoration { .. }) {
            return None;
        }

        // Merge text content
        let content: String = elements
            .iter()
            .map(|e| e.text.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        // Merge bounding boxes
        let bbox = elements
            .iter()
            .skip(1)
            .fold(elements[0].bbox, |acc, e| {
                acc.merge(&e.bbox).unwrap_or(acc)
            });

        Some(match node_type {
            NodeType::Header { level } => {
                DocumentNode::new_header(level, content, first.style.clone(), bbox)
            }
            _ => DocumentNode::new_paragraph(content, first.style.clone(), bbox),
        })
    }

    /// Build document tree by nesting paragraphs under headers
    pub fn build_tree(&self, mut nodes: Vec<DocumentNode>) -> DocumentNode {
        let mut root = DocumentNode::new_document();

        if nodes.is_empty() {
            return root;
        }

        // Sort by page, then by Y position
        nodes.sort_by(|a, b| {
            let page_a = a.bbox.map(|b| b.page).unwrap_or(0);
            let page_b = b.bbox.map(|b| b.page).unwrap_or(0);
            match page_a.cmp(&page_b) {
                std::cmp::Ordering::Equal => {
                    let y_a = a.bbox.map(|b| b.y).unwrap_or(0.0);
                    let y_b = b.bbox.map(|b| b.y).unwrap_or(0.0);
                    y_a.partial_cmp(&y_b).unwrap_or(std::cmp::Ordering::Equal)
                }
                other => other,
            }
        });

        // Stack of (header_level, node_index)
        let mut header_stack: Vec<(u8, usize)> = Vec::new();

        for node in nodes {
            let node_type_clone = node.node_type.clone();
            match node_type_clone {
                NodeType::Header { level } => {
                    // Pop headers of equal or lower precedence
                    while header_stack
                        .last()
                        .map(|(l, _)| *l >= level)
                        .unwrap_or(false)
                    {
                        header_stack.pop();
                    }

                    // Add to parent or root
                    let idx = if let Some((_, parent_idx)) = header_stack.last() {
                        let parent = self.get_node_mut(&mut root, *parent_idx);
                        parent.add_child(node);
                        parent.children.len() - 1
                    } else {
                        root.add_child(node);
                        root.children.len() - 1
                    };

                    header_stack.push((level, idx));
                }
                _ => {
                    // Add paragraphs/tables to nearest header or root
                    if let Some((_, parent_idx)) = header_stack.last() {
                        let parent = self.get_node_mut(&mut root, *parent_idx);
                        parent.add_child(node);
                    } else {
                        root.add_child(node);
                    }
                }
            }
        }

        root
    }

    /// Helper to get mutable reference to nested node (simplified)
    fn get_node_mut<'a>(&self, root: &'a mut DocumentNode, idx: usize) -> &'a mut DocumentNode {
        // For simplicity, only handles one level deep
        // A full implementation would use recursive traversal
        &mut root.children[idx]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_header_classification() {
        let mut analyzer = LayoutAnalyzer::default();
        analyzer.median_font_size = 12.0;

        // H1: Large font
        let h1 = TextElement {
            text: "Title".into(),
            style: TextStyle {
                font_size: 24.0, // 2x median
                is_bold: true,
                ..Default::default()
            },
            bbox: BoundingBox::new(0.0, 100.0, 200.0, 30.0, 1),
        };

        // H2: Medium bold
        let h2 = TextElement {
            text: "Section".into(),
            style: TextStyle {
                font_size: 18.0, // 1.5x median
                is_bold: true,
                ..Default::default()
            },
            bbox: BoundingBox::new(0.0, 150.0, 150.0, 24.0, 1),
        };

        // Paragraph: Normal
        let para = TextElement {
            text: "Body text".into(),
            style: TextStyle {
                font_size: 12.0,
                is_bold: false,
                ..Default::default()
            },
            bbox: BoundingBox::new(0.0, 200.0, 300.0, 14.0, 1),
        };

        assert!(matches!(analyzer.classify_element(&h1), NodeType::Header { level: 1 }));
        assert!(matches!(analyzer.classify_element(&h2), NodeType::Header { level: 2 }));
        assert!(matches!(analyzer.classify_element(&para), NodeType::Paragraph));
    }
}
