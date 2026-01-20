//! Semantic chunker implementation
//!
//! Maintains heading context and splits by logical sections.

use std::collections::HashMap;
use uuid::Uuid;

use crate::models::{DocumentNode, NodeType, SemanticChunk};
use crate::extraction::TableDetector;

/// Configuration for semantic chunking
#[derive(Debug, Clone)]
pub struct ChunkConfig {
    /// Maximum tokens per chunk
    pub max_tokens: usize,
    /// Overlap tokens between chunks
    pub overlap_tokens: usize,
    /// Include heading breadcrumb in content
    pub include_heading_context: bool,
    /// Separator between heading levels
    pub heading_separator: String,
}

impl Default for ChunkConfig {
    fn default() -> Self {
        Self {
            max_tokens: 512,
            overlap_tokens: 50,
            include_heading_context: true,
            heading_separator: " > ".to_string(),
        }
    }
}

/// Semantic chunker that preserves document structure
pub struct SemanticChunker {
    config: ChunkConfig,
}

impl SemanticChunker {
    /// Create with token limits
    pub fn new(max_tokens: usize, overlap_tokens: usize) -> Self {
        Self {
            config: ChunkConfig {
                max_tokens,
                overlap_tokens,
                ..Default::default()
            },
        }
    }

    /// Create with full config
    pub fn with_config(config: ChunkConfig) -> Self {
        Self { config }
    }

    /// Process document tree into semantic chunks
    pub fn chunk_document(&self, root: &DocumentNode) -> Vec<SemanticChunk> {
        let mut chunks = Vec::new();
        let mut heading_stack: Vec<String> = Vec::new();
        let mut current_buffer = ChunkBuffer::new(self.config.max_tokens);

        self.traverse_and_chunk(
            root,
            &mut heading_stack,
            &mut current_buffer,
            &mut chunks,
        );

        // Flush remaining buffer
        if !current_buffer.is_empty() {
            chunks.push(self.flush_buffer(&current_buffer, &heading_stack));
        }

        chunks
    }

    /// Recursive traversal of document tree
    fn traverse_and_chunk(
        &self,
        node: &DocumentNode,
        heading_stack: &mut Vec<String>,
        buffer: &mut ChunkBuffer,
        chunks: &mut Vec<SemanticChunk>,
    ) {
        match &node.node_type {
            NodeType::Header { level } => {
                // Flush buffer on new header (semantic boundary)
                if !buffer.is_empty() {
                    chunks.push(self.flush_buffer(buffer, heading_stack));
                    buffer.clear();
                }

                // Update heading stack
                let level = *level as usize;
                while heading_stack.len() >= level {
                    heading_stack.pop();
                }
                heading_stack.push(node.content.clone());

                // Add header to new buffer
                let header_md = self.render_header(*level as u8, &node.content);
                buffer.add_content(&header_md, self.estimate_tokens(&header_md), node);
            }

            NodeType::Table => {
                // Tables are kept together if possible
                if let Some(ref table_data) = node.table_data {
                    let table_md = TableDetector::to_markdown(table_data);
                    let table_tokens = self.estimate_tokens(&table_md);

                    if buffer.tokens + table_tokens > self.config.max_tokens && !buffer.is_empty() {
                        chunks.push(self.flush_buffer(buffer, heading_stack));
                        buffer.clear();
                    }

                    buffer.add_content(&table_md, table_tokens, node);
                }
            }

            NodeType::Paragraph => {
                let para_tokens = self.estimate_tokens(&node.content);

                // Check if adding this would exceed limit
                if buffer.tokens + para_tokens > self.config.max_tokens {
                    if !buffer.is_empty() {
                        chunks.push(self.flush_buffer(buffer, heading_stack));
                        buffer.clear();
                    }

                    // If single paragraph exceeds limit, split it
                    if para_tokens > self.config.max_tokens {
                        let sub_chunks = self.split_long_paragraph(&node.content);
                        for sub in sub_chunks {
                            let tokens = self.estimate_tokens(&sub);
                            chunks.push(SemanticChunk {
                                id: Uuid::new_v4(),
                                content: self.with_heading_context(&sub, heading_stack),
                                token_count: tokens,
                                heading_context: heading_stack.clone(),
                                page_start: node.bbox.map(|b| b.page).unwrap_or(1),
                                page_end: node.bbox.map(|b| b.page).unwrap_or(1),
                                metadata: node.metadata.clone(),
                            });
                        }
                        return;
                    }
                }

                buffer.add_content(&node.content, para_tokens, node);
            }

            NodeType::ListItem { ordered, index } => {
                let prefix = if *ordered {
                    format!("{}. ", index.unwrap_or(1))
                } else {
                    "- ".to_string()
                };
                let list_content = format!("{}{}", prefix, node.content);
                let tokens = self.estimate_tokens(&list_content);
                buffer.add_content(&list_content, tokens, node);
            }

            NodeType::CodeBlock { language } => {
                let lang = language.as_deref().unwrap_or("");
                let code_md = format!("```{}\n{}\n```", lang, node.content);
                let tokens = self.estimate_tokens(&code_md);

                if buffer.tokens + tokens > self.config.max_tokens && !buffer.is_empty() {
                    chunks.push(self.flush_buffer(buffer, heading_stack));
                    buffer.clear();
                }

                buffer.add_content(&code_md, tokens, node);
            }

            _ => {}
        }

        // Process children
        for child in &node.children {
            self.traverse_and_chunk(child, heading_stack, buffer, chunks);
        }
    }

    /// Render header with Markdown formatting
    fn render_header(&self, level: u8, content: &str) -> String {
        let prefix = "#".repeat(level as usize);
        format!("{} {}\n\n", prefix, content)
    }

    /// Estimate token count (simple word-based heuristic)
    fn estimate_tokens(&self, text: &str) -> usize {
        // Rough estimate: ~4 characters per token
        (text.len() + 3) / 4
    }

    /// Split a long paragraph into smaller chunks
    fn split_long_paragraph(&self, text: &str) -> Vec<String> {
        let mut chunks = Vec::new();
        let sentences: Vec<&str> = text.split(|c| c == '.' || c == '!' || c == '?')
            .filter(|s| !s.trim().is_empty())
            .collect();

        let mut current = String::new();
        let mut current_tokens = 0;

        for sentence in sentences {
            let sentence_with_period = format!("{}. ", sentence.trim());
            let sentence_tokens = self.estimate_tokens(&sentence_with_period);

            if current_tokens + sentence_tokens > self.config.max_tokens && !current.is_empty() {
                chunks.push(current);
                current = String::new();
                current_tokens = 0;
            }

            current.push_str(&sentence_with_period);
            current_tokens += sentence_tokens;
        }

        if !current.is_empty() {
            chunks.push(current);
        }

        chunks
    }

    /// Prepend heading context to content
    fn with_heading_context(&self, content: &str, headings: &[String]) -> String {
        if !self.config.include_heading_context || headings.is_empty() {
            return content.to_string();
        }

        let context = headings.join(&self.config.heading_separator);
        format!("Context: {}\n\n{}", context, content)
    }

    /// Convert buffer to chunk
    fn flush_buffer(&self, buffer: &ChunkBuffer, headings: &[String]) -> SemanticChunk {
        let content = if self.config.include_heading_context {
            self.with_heading_context(&buffer.content, headings)
        } else {
            buffer.content.clone()
        };

        SemanticChunk {
            id: Uuid::new_v4(),
            content,
            token_count: buffer.tokens,
            heading_context: headings.to_vec(),
            page_start: buffer.page_start,
            page_end: buffer.page_end,
            metadata: buffer.metadata.clone(),
        }
    }
}

/// Buffer for accumulating content before creating a chunk
struct ChunkBuffer {
    content: String,
    tokens: usize,
    max_tokens: usize,
    page_start: u32,
    page_end: u32,
    metadata: HashMap<String, String>,
}

impl ChunkBuffer {
    fn new(max_tokens: usize) -> Self {
        Self {
            content: String::new(),
            tokens: 0,
            max_tokens,
            page_start: 1,
            page_end: 1,
            metadata: HashMap::new(),
        }
    }

    fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    fn clear(&mut self) {
        self.content.clear();
        self.tokens = 0;
        self.page_start = 1;
        self.page_end = 1;
        self.metadata.clear();
    }

    fn add_content(&mut self, content: &str, tokens: usize, node: &DocumentNode) {
        if !self.content.is_empty() {
            self.content.push_str("\n\n");
        }
        self.content.push_str(content);
        self.tokens += tokens;

        if let Some(bbox) = &node.bbox {
            if self.page_start == 1 || bbox.page < self.page_start {
                self.page_start = bbox.page;
            }
            if bbox.page > self.page_end {
                self.page_end = bbox.page;
            }
        }

        // Merge metadata
        for (k, v) in &node.metadata {
            self.metadata.insert(k.clone(), v.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BoundingBox, TextStyle};

    #[test]
    fn test_chunking_preserves_headers() {
        let mut doc = DocumentNode::new_document();
        
        let h1 = DocumentNode::new_header(
            1,
            "Introduction".into(),
            TextStyle::default(),
            BoundingBox::new(0.0, 0.0, 100.0, 20.0, 1),
        );
        
        let para = DocumentNode::new_paragraph(
            "This is the introduction text.".into(),
            TextStyle::default(),
            BoundingBox::new(0.0, 30.0, 100.0, 50.0, 1),
        );
        
        doc.add_child(h1);
        doc.add_child(para);

        let chunker = SemanticChunker::new(1000, 50);
        let chunks = chunker.chunk_document(&doc);

        assert!(!chunks.is_empty());
        assert!(chunks[0].content.contains("Introduction"));
        assert!(chunks[0].heading_context.contains(&"Introduction".to_string()));
    }
}
