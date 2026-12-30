//! Variable row-height geometry for word wrap plus the shared wrap caches
//! filled by the custom painters and read by scroll/hit-test code.

use std::ops::Range;

pub const ROW_HEIGHT: f32 = 22.0;

/// Per-row heights (wrap segments × `ROW_HEIGHT`), prefix tops and wrap
/// counts. Single source of truth for paint, hit testing, scrolling and the
/// overview bar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowMetrics {
    counts: Vec<u16>,
    heights: Vec<f32>,
    tops: Vec<f32>,
}

impl RowMetrics {
    pub fn uniform(rows: usize) -> Self {
        Self::from_counts(vec![1; rows])
    }

    pub fn from_counts(counts: Vec<u16>) -> Self {
        let counts: Vec<u16> = counts.into_iter().map(|count| count.max(1)).collect();
        let heights: Vec<f32> = counts
            .iter()
            .map(|count| f32::from(*count) * ROW_HEIGHT)
            .collect();
        let mut tops = Vec::with_capacity(counts.len() + 1);
        let mut acc = 0.0f32;
        tops.push(0.0);
        for height in &heights {
            acc += *height;
            tops.push(acc);
        }
        Self {
            counts,
            heights,
            tops,
        }
    }

    pub fn row_count(&self) -> usize {
        self.counts.len()
    }

    #[cfg(test)]
    pub fn wrap_count(&self, row: usize) -> u16 {
        self.counts.get(row).copied().unwrap_or(1)
    }

    pub fn row_height(&self, row: usize) -> f32 {
        self.heights.get(row).copied().unwrap_or(ROW_HEIGHT)
    }

    pub fn row_top(&self, row: usize) -> f32 {
        self.tops
            .get(row)
            .copied()
            .unwrap_or_else(|| self.tops.last().copied().unwrap_or(0.0))
    }

    pub fn total_height(&self) -> f32 {
        self.tops.last().copied().unwrap_or(0.0)
    }

    pub fn max_scroll(&self, viewport_height: f32) -> f32 {
        (self.total_height() - viewport_height).max(0.0)
    }

    pub fn clamp_scroll(&self, scroll_y: f32, viewport_height: f32) -> f32 {
        if !scroll_y.is_finite() {
            return 0.0;
        }
        scroll_y.clamp(0.0, self.max_scroll(viewport_height))
    }

    /// Row containing content-space `y` (scroll offset already added by the
    /// caller). Clamps to the last row past the end.
    pub fn row_at_y(&self, y: f32) -> Option<usize> {
        if self.counts.is_empty() {
            return None;
        }
        let y = y.max(0.0);
        if y >= self.total_height() {
            return Some(self.counts.len() - 1);
        }
        let mut lo = 0usize;
        let mut hi = self.counts.len();
        while lo + 1 < hi {
            let mid = lo + (hi - lo) / 2;
            if self.tops[mid] <= y {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(lo)
    }

    /// Visible row range for a viewport `[scroll_y, scroll_y + viewport_h)`.
    pub fn visible_rows(&self, scroll_y: f32, viewport_height: f32) -> Range<usize> {
        if self.counts.is_empty() {
            return 0..0;
        }
        let scroll_y = scroll_y.max(0.0);
        let start = self.row_at_y(scroll_y).unwrap_or(0);
        if viewport_height <= 0.0 {
            return start..start;
        }
        let end_y = scroll_y + viewport_height;
        let last = self
            .row_at_y((end_y - 0.001).max(scroll_y))
            .unwrap_or(start)
            .min(self.counts.len() - 1);
        start..(last + 1).max(start)
    }

    /// Scroll offset that brings `row` fully into view, nudging as little as
    /// possible.
    pub fn scroll_to_show(&self, scroll_y: f32, viewport_height: f32, row: usize) -> f32 {
        if self.counts.is_empty() {
            return 0.0;
        }
        let row = row.min(self.counts.len() - 1);
        let top = self.row_top(row);
        let height = self.row_height(row);
        let bottom = top + height;
        let mut next = scroll_y;
        if height > viewport_height || top < next {
            next = top;
        } else if bottom > next + viewport_height {
            next = bottom - viewport_height;
        }
        self.clamp_scroll(next, viewport_height)
    }

    /// Max wrap count per row across visible sides (missing/unequal side
    /// counts are ignored, falling back to 1).
    pub fn counts_combined(rows: usize, sides: &[Option<&[u16]>]) -> Vec<u16> {
        let mut out = vec![1u16; rows];
        for counts in sides.iter().flatten() {
            for (idx, count) in counts.iter().take(rows).enumerate() {
                out[idx] = out[idx].max((*count).max(1));
            }
        }
        out
    }
}

/// Shared cache for input-pane wrap counts, combined row metrics and
/// horizontal content widths.
#[derive(Clone, Debug, Default)]
pub struct InputWrapStore {
    /// Incremented whenever input lines/alignment rows change.
    pub data_version: u64,
    pub wrap: bool,
    pub show_line_numbers: bool,
    pub visible: [bool; 3],
    pub side_versions: [u64; 3],
    pub side_widths: [f32; 3],
    pub side_font_keys: [u64; 3],
    pub side_counts: [Vec<u16>; 3],
    pub side_content_widths: [f32; 3],
    pub metrics: RowMetrics,
}

impl InputWrapStore {
    pub fn new(rows: usize) -> Self {
        Self {
            data_version: 1,
            wrap: false,
            show_line_numbers: true,
            visible: [true; 3],
            side_versions: [0; 3],
            side_widths: [-1.0; 3],
            side_font_keys: [0; 3],
            side_counts: [Vec::new(), Vec::new(), Vec::new()],
            side_content_widths: [0.0; 3],
            metrics: RowMetrics::uniform(rows),
        }
    }

    /// Recompute display-row metrics from cached per-model-row wrap counts.
    /// Returns true when the metrics changed.
    pub fn recompute_combined(&mut self, model_rows: usize, visible_rows: &[usize]) -> bool {
        let old = self.metrics.clone();
        if !self.wrap {
            self.metrics = RowMetrics::uniform(visible_rows.len());
        } else {
            let sides: Vec<Option<&[u16]>> = (0..3)
                .map(|side| {
                    if self.visible[side]
                        && self.side_versions[side] == self.data_version
                        && self.side_counts[side].len() == model_rows
                    {
                        Some(self.side_counts[side].as_slice())
                    } else {
                        None
                    }
                })
                .collect();
            let combined = RowMetrics::counts_combined(model_rows, &sides);
            let display_counts: Vec<u16> = visible_rows
                .iter()
                .map(|&row| combined.get(row).copied().unwrap_or(1))
                .collect();
            self.metrics = RowMetrics::from_counts(display_counts);
        }
        self.metrics != old
    }

    pub fn set_visible(
        &mut self,
        visible: [bool; 3],
        model_rows: usize,
        visible_rows: &[usize],
    ) -> bool {
        if self.visible == visible {
            return false;
        }
        self.visible = visible;
        self.recompute_combined(model_rows, visible_rows)
    }

    pub fn invalidate_widths(&mut self) {
        self.side_widths = [-1.0; 3];
        self.side_font_keys = [0; 3];
    }
}

/// Shared cache for output-pane wrap counts and row metrics.
#[derive(Clone, Debug, Default)]
pub struct OutputWrapStore {
    /// Incremented whenever output rows change.
    pub data_version: u64,
    pub wrap: bool,
    pub width: f32,
    pub font_key: u64,
    pub version: u64,
    pub counts: Vec<u16>,
    pub content_width: f32,
    pub metrics: RowMetrics,
}

impl OutputWrapStore {
    pub fn new(rows: usize) -> Self {
        Self {
            data_version: 1,
            wrap: false,
            width: -1.0,
            font_key: 0,
            version: 0,
            counts: Vec::new(),
            content_width: 0.0,
            metrics: RowMetrics::uniform(rows),
        }
    }

    pub fn recompute_combined(&mut self, rows: usize) -> bool {
        let old = self.metrics.clone();
        if !self.wrap {
            self.metrics = RowMetrics::uniform(rows);
        } else if self.version == self.data_version && self.counts.len() == rows {
            self.metrics = RowMetrics::from_counts(self.counts.clone());
        } else {
            self.metrics = RowMetrics::uniform(rows);
        }
        self.metrics != old
    }

    pub fn invalidate(&mut self) {
        self.width = -1.0;
        self.font_key = 0;
        self.version = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_rows_heights_tops_and_hit_testing() {
        let metrics = RowMetrics::from_counts(vec![1, 3, 2]);
        assert_eq!(metrics.row_count(), 3);
        assert_eq!(metrics.row_height(0), 22.0);
        assert_eq!(metrics.row_height(1), 66.0);
        assert_eq!(metrics.row_height(2), 44.0);
        assert_eq!(metrics.row_top(0), 0.0);
        assert_eq!(metrics.row_top(1), 22.0);
        assert_eq!(metrics.row_top(2), 88.0);
        assert_eq!(metrics.total_height(), 132.0);

        assert_eq!(metrics.row_at_y(0.0), Some(0));
        assert_eq!(metrics.row_at_y(21.9), Some(0));
        assert_eq!(metrics.row_at_y(22.0), Some(1));
        assert_eq!(metrics.row_at_y(87.9), Some(1));
        assert_eq!(metrics.row_at_y(88.0), Some(2));
        assert_eq!(metrics.row_at_y(131.9), Some(2));
        assert_eq!(metrics.row_at_y(999.0), Some(2));
        assert_eq!(RowMetrics::uniform(0).row_at_y(0.0), None);

        assert_eq!(metrics.visible_rows(0.0, 60.0), 0..2);
        assert_eq!(metrics.visible_rows(22.0, 66.0), 1..2);
        assert_eq!(metrics.visible_rows(22.0, 67.0), 1..3);
        assert_eq!(metrics.visible_rows(0.0, 22.0), 0..1);
        assert_eq!(metrics.visible_rows(132.0, 22.0), 2..3);
    }

    #[test]
    fn scroll_clamping_and_show_row() {
        let metrics = RowMetrics::from_counts(vec![1, 3, 2]);
        assert_eq!(metrics.max_scroll(100.0), 32.0);
        assert_eq!(metrics.clamp_scroll(-5.0, 100.0), 0.0);
        assert_eq!(metrics.clamp_scroll(80.0, 100.0), 32.0);
        // Row 2 bottom is 132; showing it in 60px viewport scrolls to 72.
        assert_eq!(metrics.scroll_to_show(0.0, 60.0, 2), 72.0);
        // Row 0 is above the viewport: scroll back to its top.
        assert_eq!(metrics.scroll_to_show(22.0, 60.0, 0), 0.0);
        // Row 1 already visible from scroll 22.
        assert_eq!(metrics.scroll_to_show(22.0, 66.0, 1), 22.0);
        // Wrapped row taller than viewport: align top.
        let tall = RowMetrics::from_counts(vec![5]);
        assert_eq!(tall.scroll_to_show(0.0, 40.0, 0), 0.0);
        assert_eq!(tall.scroll_to_show(50.0, 40.0, 0), 0.0);
    }

    #[test]
    fn combined_counts_take_max_over_visible_sides() {
        let a = vec![1, 2, 1];
        let b = vec![3, 1, 2];
        let counts = RowMetrics::counts_combined(3, &[Some(&a), Some(&b), None]);
        assert_eq!(counts, vec![3, 2, 2]);
        let only_b = RowMetrics::counts_combined(3, &[None, Some(&b)]);
        assert_eq!(only_b, vec![3, 1, 2]);
        let metrics = RowMetrics::from_counts(counts);
        assert_eq!(metrics.total_height(), (3.0 + 2.0 + 2.0) * ROW_HEIGHT);
    }

    #[test]
    fn input_store_combines_only_visible_current_sides() {
        let mut store = InputWrapStore::new(3);
        store.wrap = true;
        store.data_version = 2;
        store.side_counts[0] = vec![1, 2, 1];
        store.side_counts[1] = vec![3, 1, 2];
        store.side_versions[0] = 2;
        store.side_versions[1] = 2;
        store.visible = [true, true, false];
        assert!(store.recompute_combined(3, &[0, 1, 2]));
        assert_eq!(store.metrics.wrap_count(0), 3);
        assert_eq!(store.metrics.wrap_count(1), 2);

        // Display subset maps model rows and combines visible sides.
        assert!(store.recompute_combined(3, &[1, 2]));
        assert_eq!(store.metrics.row_count(), 2);
        assert_eq!(store.metrics.wrap_count(0), 2);
        assert_eq!(store.metrics.wrap_count(1), 2);

        // Hiding side B recomputes from A only.
        assert!(store.set_visible([true, false, false], 3, &[0, 1, 2]));
        assert_eq!(store.metrics.wrap_count(0), 1);
        assert_eq!(store.metrics.wrap_count(1), 2);

        // Stale version falls back to 1.
        store.data_version = 3;
        assert!(store.recompute_combined(3, &[0, 1, 2]));
        assert_eq!(store.metrics.wrap_count(1), 1);
        assert!(!store.recompute_combined(3, &[0, 1, 2]));

        // Disabling wrap yields uniform metrics.
        store.wrap = false;
        store.recompute_combined(3, &[0, 1, 2]);
        assert_eq!(store.metrics.total_height(), 66.0);
    }

    #[test]
    fn output_store_cache_and_invalidation() {
        let mut store = OutputWrapStore::new(2);
        store.wrap = true;
        store.data_version = 4;
        store.version = 4;
        store.width = 200.0;
        store.counts = vec![2, 1];
        assert!(store.recompute_combined(2));
        assert_eq!(store.metrics.wrap_count(0), 2);
        store.invalidate();
        assert!(store.recompute_combined(2));
        assert_eq!(store.metrics.total_height(), 44.0);
        assert!(!store.recompute_combined(2));
        store.wrap = false;
        assert!(!store.recompute_combined(2));
        assert_eq!(store.metrics.total_height(), 44.0);
    }
}
