//! Candidate window model and row layout (C-74). Portable: the window converts device-independent sizes to
//! pixels with the monitor DPI before calling `layout_row`, and paints the rectangles it returns.

use rpy_engine::CompositionView;

/// One candidate as drawn: the label (`"1"`..) and the displayed text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub text: String,
}

/// What the window shows: one page of candidates, the highlight and the paging arrows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub items: Vec<Item>,
    pub highlighted: usize,
    pub has_prev: bool,
    pub has_next: bool,
}

impl Model {
    /// Builds the model for the current composition view (C-71 shows it only while candidates exist).
    pub fn of(view: &CompositionView) -> Model {
        Model {
            items: view
                .candidates
                .iter()
                .map(|c| Item {
                    label: c.label.clone(),
                    text: c.text.clone(),
                })
                .collect(),
            highlighted: view.highlighted,
            has_prev: view.has_prev_page,
            has_next: view.has_next_page,
        }
    }

    /// True when there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Pixel metrics for the row, already scaled to the monitor DPI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowMetrics {
    pub pad_h: i32,
    pub spacing: i32,
    pub label_gap: i32,
    pub arrow_w: i32,
}

/// The horizontal placement of one candidate, in client pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub left: i32,
    pub right: i32,
}

/// Lays one row out. `widths` holds the measured `(label, text)` widths per candidate. Each candidate is
/// `label + label_gap + text`; candidates are separated by `spacing`; the paging arrows sit at the right end.
/// Returns the candidate spans and the total client width.
pub fn layout_row(
    widths: &[(i32, i32)],
    m: RowMetrics,
    has_prev: bool,
    has_next: bool,
) -> (Vec<Span>, i32) {
    let mut x = m.pad_h;
    let mut spans = Vec::with_capacity(widths.len());
    for (i, &(label_w, text_w)) in widths.iter().enumerate() {
        if i > 0 {
            x = x.saturating_add(m.spacing);
        }
        let w = label_w.saturating_add(m.label_gap).saturating_add(text_w);
        let right = x.saturating_add(w);
        spans.push(Span { left: x, right });
        x = right;
    }
    let arrows = i32::from(has_prev) + i32::from(has_next);
    if arrows > 0 {
        if !widths.is_empty() {
            x = x.saturating_add(m.spacing);
        }
        x = x.saturating_add(arrows.saturating_mul(m.arrow_w));
    }
    (spans, x.saturating_add(m.pad_h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rpy_engine::{CandidateView, SourceKind};

    fn metrics() -> RowMetrics {
        RowMetrics {
            pad_h: 10,
            spacing: 14,
            label_gap: 4,
            arrow_w: 12,
        }
    }

    #[test]
    fn empty_row_is_just_padding() {
        let (spans, width) = layout_row(&[], metrics(), false, false);
        assert!(spans.is_empty());
        assert_eq!(width, 20);
    }

    #[test]
    fn candidates_are_label_gap_text_separated_by_spacing() {
        let (spans, width) = layout_row(&[(8, 30), (8, 20)], metrics(), false, false);
        assert_eq!(
            spans[0],
            Span {
                left: 10,
                right: 10 + 8 + 4 + 30
            }
        );
        assert_eq!(spans[1].left, spans[0].right + 14);
        assert_eq!(spans[1].right, spans[1].left + 8 + 4 + 20);
        assert_eq!(width, spans[1].right + 10);
    }

    #[test]
    fn arrows_add_width_only_when_shown() {
        let (_, none) = layout_row(&[(8, 30)], metrics(), false, false);
        let (_, one) = layout_row(&[(8, 30)], metrics(), false, true);
        let (_, both) = layout_row(&[(8, 30)], metrics(), true, true);
        assert_eq!(one, none + 14 + 12);
        assert_eq!(both, one + 12);
    }

    #[test]
    fn spans_never_overlap() {
        let widths: Vec<(i32, i32)> = (1..=9).map(|i| (i * 3, i * 7)).collect();
        let (spans, _) = layout_row(&widths, metrics(), true, true);
        for pair in spans.windows(2) {
            assert!(pair[0].right < pair[1].left, "{pair:?}");
        }
    }

    #[test]
    fn model_copies_the_page_and_highlight() {
        let view = CompositionView {
            composing: true,
            inline_text: "ni".to_string(),
            candidates: vec![CandidateView {
                text: "你".to_string(),
                label: "1".to_string(),
                source: SourceKind::System,
                covers_all: false,
            }],
            highlighted: 0,
            page: 0,
            has_prev_page: false,
            has_next_page: true,
        };
        let m = Model::of(&view);
        assert_eq!(
            m.items,
            vec![Item {
                label: "1".into(),
                text: "你".into()
            }]
        );
        assert!(m.has_next);
        assert!(!m.has_prev);
        assert!(!m.is_empty());
    }
}
