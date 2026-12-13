//! Where the pages sit in the scroll area: one page alone (View > Continuous Scrolling off)
//! or every page one under another. Pure arithmetic in device pixels; the window draws it.
//! The strip itself is `pdftouch_ui::strip::Strip`, reused as it is.

use pdftouch_ui::strip::Strip;

/// One page of the stack: its size in points and its size in device pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sheet {
    pub points: (f64, f64),
    pub pixels: (i32, i32),
}

/// Consecutive pages, `first` being the index of the first one.
#[derive(Debug, Clone, PartialEq)]
pub struct PageStack {
    first: usize,
    sheets: Vec<Sheet>,
    strip: Strip,
}

impl PageStack {
    /// A stack of `sheets` for the pages from `first` on, `gap` device pixels apart.
    pub fn new(first: usize, sheets: Vec<Sheet>, gap: i32) -> Self {
        let heights: Vec<f64> = sheets
            .iter()
            .map(|sheet| f64::from(sheet.pixels.1))
            .collect();
        let strip = Strip::new(&heights, f64::from(gap));
        Self {
            first,
            sheets,
            strip,
        }
    }

    /// The widest page, in device pixels.
    pub fn width(&self) -> i32 {
        self.sheets
            .iter()
            .map(|sheet| sheet.pixels.0)
            .max()
            .unwrap_or(0)
    }

    /// The whole stack's height, in device pixels.
    pub fn height(&self) -> i32 {
        self.strip.total().ceil() as i32
    }

    /// The sheet of page `page` (an index of the document), if the stack holds it.
    pub fn sheet(&self, page: usize) -> Option<Sheet> {
        self.sheets.get(page.checked_sub(self.first)?).copied()
    }

    /// The top of page `page` inside the stack, in device pixels.
    pub fn top(&self, page: usize) -> Option<i32> {
        let local = page.checked_sub(self.first)?;
        self.strip.top(local).map(|top| top.round() as i32)
    }

    /// The pages, by document index, that show in a view `view` pixels tall whose top is
    /// `scroll` down the stack. In order.
    pub fn visible(&self, scroll: i32, view: i32) -> Vec<usize> {
        self.strip
            .visible(f64::from(scroll), f64::from(view))
            .into_iter()
            .map(|seen| seen.page + self.first)
            .collect()
    }

    /// The page with most of itself in view, by document index.
    pub fn most_visible(&self, scroll: i32, view: i32) -> Option<usize> {
        self.strip
            .most_visible(f64::from(scroll), f64::from(view))
            .map(|page| page + self.first)
    }
}

#[cfg(test)]
mod tests {
    use super::{PageStack, Sheet};

    fn sheet(width: i32, height: i32) -> Sheet {
        Sheet {
            points: (f64::from(width), f64::from(height)),
            pixels: (width, height),
        }
    }

    #[test]
    fn stack_measures_its_pages_and_gaps() {
        let stack = PageStack::new(0, vec![sheet(10, 20), sheet(12, 30)], 5);
        assert!(stack.sheet(1).is_some());
        assert_eq!(stack.width(), 12);
        assert_eq!(stack.height(), 55);
        assert_eq!(stack.top(0), Some(0));
        assert_eq!(stack.top(1), Some(25));
        assert_eq!(stack.top(2), None);
        assert_eq!(stack.sheet(1).map(|s| s.pixels), Some((12, 30)));
        assert_eq!(stack.sheet(2), None);
    }

    #[test]
    fn stack_visible_and_most_visible_follow_scroll() {
        let stack = PageStack::new(0, vec![sheet(10, 20), sheet(10, 30)], 5);
        assert_eq!(stack.visible(0, 10), vec![0]);
        assert_eq!(stack.visible(22, 10), vec![1]);
        assert_eq!(stack.visible(0, 100), vec![0, 1]);
        assert_eq!(stack.most_visible(0, 100), Some(1));
        assert_eq!(stack.most_visible(22, 10), Some(1));
        assert_eq!(stack.most_visible(0, 0), None);
    }

    #[test]
    fn stack_from_a_later_page_keeps_document_indices() {
        let stack = PageStack::new(3, vec![sheet(10, 20)], 5);
        assert_eq!(stack.top(3), Some(0));
        assert_eq!(stack.top(0), None);
        assert_eq!(stack.visible(0, 50), vec![3]);
        assert_eq!(stack.most_visible(0, 50), Some(3));
    }

    #[test]
    fn empty_stack_has_no_size_and_no_page() {
        let stack = PageStack::new(0, Vec::new(), 5);
        assert!(stack.sheet(0).is_none());
        assert_eq!(stack.width(), 0);
        assert_eq!(stack.height(), 0);
        assert_eq!(stack.most_visible(0, 100), None);
        assert!(stack.visible(0, 100).is_empty());
    }
}
