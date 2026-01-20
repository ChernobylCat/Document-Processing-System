//! Table detection and reconstruction
//!
//! Detects grid lines and reconstructs tables into structured data.

use crate::models::{BoundingBox, CellAlignment, DocumentNode, TableCell};

/// Line segment for table detection
#[derive(Debug, Clone, Copy)]
pub struct LineSegment {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub thickness: f32,
}

impl LineSegment {
    /// Check if line is horizontal (within tolerance)
    pub fn is_horizontal(&self, tolerance: f32) -> bool {
        (self.y1 - self.y2).abs() < tolerance
    }

    /// Check if line is vertical (within tolerance)
    pub fn is_vertical(&self, tolerance: f32) -> bool {
        (self.x1 - self.x2).abs() < tolerance
    }
}

/// Text element within potential table region
#[derive(Debug, Clone)]
pub struct TableTextElement {
    pub text: String,
    pub bbox: BoundingBox,
}

/// Cell in the detected grid
#[derive(Debug, Clone)]
pub struct GridCell {
    pub row: usize,
    pub col: usize,
    pub bbox: BoundingBox,
    pub content: String,
}

/// Table detector for PDF grid-based tables
pub struct TableDetector {
    /// Tolerance for line alignment (in points)
    line_tolerance: f32,
    /// Padding within cells
    cell_padding: f32,
    /// Minimum lines to consider as table
    min_lines: usize,
}

impl Default for TableDetector {
    fn default() -> Self {
        Self {
            line_tolerance: 3.0,
            cell_padding: 2.0,
            min_lines: 4, // At least 2 horizontal + 2 vertical
        }
    }
}

impl TableDetector {
    /// Create with custom tolerances
    pub fn new(line_tolerance: f32, cell_padding: f32) -> Self {
        Self {
            line_tolerance,
            cell_padding,
            min_lines: 4,
        }
    }

    /// Detect tables from line segments and text elements
    pub fn detect_tables(
        &self,
        lines: &[LineSegment],
        text_elements: &[TableTextElement],
        page: u32,
    ) -> Vec<DocumentNode> {
        // Separate horizontal and vertical lines
        let h_lines: Vec<_> = lines
            .iter()
            .filter(|l| l.is_horizontal(self.line_tolerance))
            .collect();
        let v_lines: Vec<_> = lines
            .iter()
            .filter(|l| l.is_vertical(self.line_tolerance))
            .collect();

        if h_lines.len() < 2 || v_lines.len() < 2 {
            return Vec::new();
        }

        // Extract unique Y positions for rows and X positions for columns
        let mut row_positions: Vec<f32> = h_lines.iter().map(|l| l.y1).collect();
        row_positions.sort_by(|a, b| a.partial_cmp(b).unwrap());
        row_positions.dedup_by(|a, b| (*a - *b).abs() < self.line_tolerance);

        let mut col_positions: Vec<f32> = v_lines.iter().map(|l| l.x1).collect();
        col_positions.sort_by(|a, b| a.partial_cmp(b).unwrap());
        col_positions.dedup_by(|a, b| (*a - *b).abs() < self.line_tolerance);

        if row_positions.len() < 2 || col_positions.len() < 2 {
            return Vec::new();
        }

        // Build grid cells
        let grid = self.build_grid(&row_positions, &col_positions, page);

        // Assign text to cells
        let cells = self.assign_text_to_grid(grid, text_elements);

        // Convert to DocumentNode
        if cells.is_empty() {
            return Vec::new();
        }

        let table_data = self.cells_to_table_data(&cells, row_positions.len() - 1, col_positions.len() - 1);
        
        // Compute table bounding box
        let table_bbox = BoundingBox::new(
            col_positions[0],
            row_positions[0],
            col_positions.last().unwrap() - col_positions[0],
            row_positions.last().unwrap() - row_positions[0],
            page,
        );

        vec![DocumentNode::new_table(table_data, table_bbox)]
    }

    /// Build grid cells from row/column positions
    fn build_grid(&self, rows: &[f32], cols: &[f32], page: u32) -> Vec<GridCell> {
        let mut cells = Vec::new();

        for (row_idx, row_pair) in rows.windows(2).enumerate() {
            for (col_idx, col_pair) in cols.windows(2).enumerate() {
                let bbox = BoundingBox::new(
                    col_pair[0] + self.cell_padding,
                    row_pair[0] + self.cell_padding,
                    col_pair[1] - col_pair[0] - 2.0 * self.cell_padding,
                    row_pair[1] - row_pair[0] - 2.0 * self.cell_padding,
                    page,
                );

                cells.push(GridCell {
                    row: row_idx,
                    col: col_idx,
                    bbox,
                    content: String::new(),
                });
            }
        }

        cells
    }

    /// Assign text elements to grid cells by bounding box containment
    fn assign_text_to_grid(
        &self,
        mut grid: Vec<GridCell>,
        text_elements: &[TableTextElement],
    ) -> Vec<GridCell> {
        for text in text_elements {
            // Find cell that contains this text
            for cell in &mut grid {
                if self.bbox_contains(&cell.bbox, &text.bbox) {
                    if !cell.content.is_empty() {
                        cell.content.push(' ');
                    }
                    cell.content.push_str(&text.text);
                    break;
                }
            }
        }

        grid
    }

    /// Check if outer bbox contains inner bbox (with tolerance)
    fn bbox_contains(&self, outer: &BoundingBox, inner: &BoundingBox) -> bool {
        if outer.page != inner.page {
            return false;
        }

        let tolerance = self.cell_padding;
        let center_x = inner.x + inner.width / 2.0;
        let center_y = inner.y + inner.height / 2.0;

        center_x >= outer.x - tolerance
            && center_x <= outer.x + outer.width + tolerance
            && center_y >= outer.y - tolerance
            && center_y <= outer.y + outer.height + tolerance
    }

    /// Convert grid cells to 2D table data
    fn cells_to_table_data(
        &self,
        cells: &[GridCell],
        num_rows: usize,
        num_cols: usize,
    ) -> Vec<Vec<TableCell>> {
        let mut table: Vec<Vec<TableCell>> = Vec::with_capacity(num_rows);

        for row_idx in 0..num_rows {
            let mut row: Vec<TableCell> = Vec::with_capacity(num_cols);
            for col_idx in 0..num_cols {
                let content = cells
                    .iter()
                    .find(|c| c.row == row_idx && c.col == col_idx)
                    .map(|c| c.content.clone())
                    .unwrap_or_default();

                row.push(TableCell {
                    content,
                    row_span: 1,
                    col_span: 1,
                    is_header: row_idx == 0,
                    alignment: CellAlignment::Left,
                });
            }
            table.push(row);
        }

        table
    }

    /// Convert table data to Markdown format
    pub fn to_markdown(table: &[Vec<TableCell>]) -> String {
        if table.is_empty() {
            return String::new();
        }

        let mut md = String::new();

        for (row_idx, row) in table.iter().enumerate() {
            let cells: Vec<String> = row
                .iter()
                .map(|c| c.content.replace('|', "\\|").replace('\n', " "))
                .collect();

            md.push_str("| ");
            md.push_str(&cells.join(" | "));
            md.push_str(" |\n");

            // Add separator after header row
            if row_idx == 0 {
                let separators: Vec<String> = row
                    .iter()
                    .map(|c| match c.alignment {
                        CellAlignment::Left => ":---".to_string(),
                        CellAlignment::Center => ":---:".to_string(),
                        CellAlignment::Right => "---:".to_string(),
                    })
                    .collect();
                md.push_str("| ");
                md.push_str(&separators.join(" | "));
                md.push_str(" |\n");
            }
        }

        md
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_to_markdown() {
        let table = vec![
            vec![
                TableCell { content: "Name".into(), row_span: 1, col_span: 1, is_header: true, alignment: CellAlignment::Left },
                TableCell { content: "Age".into(), row_span: 1, col_span: 1, is_header: true, alignment: CellAlignment::Right },
            ],
            vec![
                TableCell { content: "Alice".into(), row_span: 1, col_span: 1, is_header: false, alignment: CellAlignment::Left },
                TableCell { content: "30".into(), row_span: 1, col_span: 1, is_header: false, alignment: CellAlignment::Right },
            ],
        ];

        let md = TableDetector::to_markdown(&table);
        assert!(md.contains("| Name | Age |"));
        assert!(md.contains("| :--- | ---: |"));
        assert!(md.contains("| Alice | 30 |"));
    }
}
