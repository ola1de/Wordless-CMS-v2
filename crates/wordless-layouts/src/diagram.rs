//! The live layout diagram (05 §10): generated from the resolved
//! layout — never hand-drawn — so the Writer Studio picker diagram
//! and the public page cannot drift apart.
//!
//! Rows, top to bottom: header (full width), hero (full width, only
//! when declared), body (content + sidebar side by side on desktop,
//! stacked on phone), after-content (full width, only when declared),
//! footer (full width). The body row carries the content/sidebar
//! column split (8/4 of 12 by default) and the width label.

use crate::model::{Layout, LayoutWidth, Region, SidebarSide};
use serde::{Deserialize, Serialize};

/// One box in the diagram.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramCell {
    /// Region name (`header`, `content`, `sidebar-right`, …).
    pub region: String,
    /// Human label (`Header`, `Content`, `Sidebar (right)`, …).
    pub label: String,
    /// Grid columns this cell spans (of `columns`).
    pub span: u8,
}

/// One row of boxes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagramRow {
    /// Cells left to right.
    pub cells: Vec<DiagramCell>,
}

/// The whole diagram for one resolved layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutDiagram {
    pub rows: Vec<DiagramRow>,
    /// Total grid columns (layout.grid.columns).
    pub columns: u8,
    /// Width label, e.g. `Narrow 720px`.
    pub width: String,
    /// The layout slug this diagram was generated from.
    pub layout: String,
}

impl LayoutDiagram {
    /// The region names in render order, for the acceptance check
    /// that the diagram matches the public page.
    pub fn region_order(&self) -> Vec<String> {
        self.rows
            .iter()
            .flat_map(|row| row.cells.iter().map(|c| c.region.clone()))
            .collect()
    }
}

/// Generate the diagram for a layout. The body row mirrors the
/// desktop grid (§4): content 8 / sidebar 4 of 12 columns; a left
/// sidebar mirrors the order.
pub fn diagram(layout: &Layout) -> LayoutDiagram {
    let mut rows: Vec<DiagramRow> = Vec::new();
    let full = |region: Region| DiagramRow {
        cells: vec![DiagramCell {
            region: region.name().to_string(),
            label: region.label().to_string(),
            span: layout.grid.columns,
        }],
    };
    if layout.has_region(Region::Header) {
        rows.push(full(Region::Header));
    }
    if layout.has_region(Region::Hero) {
        rows.push(full(Region::Hero));
    }
    // Body row: content + optional sidebar.
    let content_span = match layout.sidebar() {
        SidebarSide::None => layout.grid.columns,
        _ => layout.grid.columns * 2 / 3,
    };
    let sidebar_span = layout.grid.columns - content_span;
    let mut body: Vec<DiagramCell> = Vec::new();
    let sidebar_cell = |side: SidebarSide| DiagramCell {
        region: match side {
            SidebarSide::Left => Region::SidebarLeft.name().to_string(),
            SidebarSide::Right => Region::SidebarRight.name().to_string(),
            SidebarSide::None => unreachable!(),
        },
        label: match side {
            SidebarSide::Left => Region::SidebarLeft.label().to_string(),
            SidebarSide::Right => Region::SidebarRight.label().to_string(),
            SidebarSide::None => unreachable!(),
        },
        span: sidebar_span,
    };
    match layout.sidebar() {
        SidebarSide::Left => {
            body.push(sidebar_cell(SidebarSide::Left));
            body.push(DiagramCell {
                region: Region::Content.name().to_string(),
                label: Region::Content.label().to_string(),
                span: content_span,
            });
        }
        SidebarSide::Right => {
            body.push(DiagramCell {
                region: Region::Content.name().to_string(),
                label: Region::Content.label().to_string(),
                span: content_span,
            });
            body.push(sidebar_cell(SidebarSide::Right));
        }
        SidebarSide::None => {
            body.push(DiagramCell {
                region: Region::Content.name().to_string(),
                label: Region::Content.label().to_string(),
                span: content_span,
            });
        }
    }
    rows.push(DiagramRow { cells: body });
    if layout.has_region(Region::AfterContent) {
        rows.push(full(Region::AfterContent));
    }
    if layout.has_region(Region::Footer) {
        rows.push(full(Region::Footer));
    }
    LayoutDiagram {
        rows,
        columns: layout.grid.columns,
        width: layout.width.diagram_label(
            &layout.grid.max_width,
            &layout.grid.wide_max_width,
        ),
        layout: layout.slug.clone(),
    }
}

/// The width label for a resolved width (05 §10).
pub fn width_label(width: LayoutWidth, max_width: &str, wide_max_width: &str) -> String {
    width.diagram_label(max_width, wide_max_width)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{kernel_default_layouts, parse_layout};
    use serde_json::json;

    #[test]
    fn single_post_diagram_has_four_rows_with_sidebar_right() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "single-post").unwrap();
        let d = diagram(layout);
        assert_eq!(d.rows.len(), 4);
        assert_eq!(
            d.region_order(),
            vec!["header", "content", "sidebar-right", "after-content", "footer"]
        );
        // Body row: content 8, sidebar 4.
        let body = &d.rows[1];
        assert_eq!(body.cells[0].span, 8);
        assert_eq!(body.cells[1].span, 4);
        assert_eq!(d.width, "Narrow 720px");
    }

    #[test]
    fn landing_diagram_has_hero_and_full_width() {
        let layouts = kernel_default_layouts();
        let layout = layouts.iter().find(|l| l.slug == "landing").unwrap();
        let d = diagram(layout);
        assert_eq!(
            d.region_order(),
            vec!["header", "hero", "content", "footer"]
        );
        assert_eq!(d.width, "Full width");
    }

    #[test]
    fn left_sidebar_mirrors_the_body_row() {
        let (layout, _) = parse_layout(
            &json!({
                "slug": "community", "name": "Community", "kinds": ["profile"],
                "regions": ["header", "content", "sidebar-left", "after-content", "footer"],
                "width": "wide"
            }),
            "plugin socio",
        );
        let d = diagram(&layout.unwrap());
        let body = &d.rows[1];
        assert_eq!(body.cells[0].region, "sidebar-left");
        assert_eq!(body.cells[1].region, "content");
        assert_eq!(d.width, "Wide 1140px");
    }
}
