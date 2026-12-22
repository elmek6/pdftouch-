//! What printing asks of the open document: how large its pages are and their pixels.

use pdftouch_pdfium::{Bitmap, fallback_layout};

use super::Shell;

/// What the print form needs to know about the document on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintSource {
    /// The document's name, for the print queue.
    pub name: String,
    /// The page on screen, counted from zero.
    pub current: usize,
    /// The displayed size of every page in points, rotation applied.
    pub sizes: Vec<(f64, f64)>,
    /// Pixels to the inch of the picture file the document was made from, if it was.
    pub image_dpi: Option<f64>,
}

impl Shell {
    /// The document on screen as printing sees it; `None` when nothing is open.
    pub fn print_source(&mut self) -> Option<PrintSource> {
        let open = self.current_mut()?;
        let current = open.page;
        let name = open.name();
        let image_dpi = open.image.as_ref().map(|image| image.dpi.0);
        let count = open.document.page_count();
        let (viewer, file) = open.document.viewer_and_file();
        let sizes = (0..count)
            .map(|page| match viewer.pdfium() {
                Some(viewer) => viewer.page_size(page, file),
                None => fallback_layout(file, page).size,
            })
            .collect();
        Some(PrintSource {
            name,
            current,
            sizes,
            image_dpi,
        })
    }

    /// A page of the current document drawn at `scale` pixels per point; `None` without the
    /// renderer or for a page that is not there.
    pub fn render_page(&mut self, page: usize, scale: f64, annotations: bool) -> Option<Bitmap> {
        let open = self.current_mut()?;
        if page >= open.document.page_count() {
            return None;
        }
        let (viewer, file) = open.document.viewer_and_file();
        viewer
            .pdfium()
            .map(|viewer| viewer.render(page, scale, annotations, file))
    }

    /// The same as it goes on paper (and in the print preview).
    pub fn render_for_paper(
        &mut self,
        page: usize,
        scale: f64,
        annotations: bool,
    ) -> Option<Bitmap> {
        let open = self.current_mut()?;
        if page >= open.document.page_count() {
            return None;
        }
        let (viewer, file) = open.document.viewer_and_file();
        viewer
            .pdfium()
            .map(|viewer| viewer.render_for_paper(page, scale, annotations, file))
    }
}
