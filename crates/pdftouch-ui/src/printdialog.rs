//! Print and Print Setup & Preview: the printer, the pages, how they are handled and a
//! measured picture of each sheet, in millimetres.
//!
//! The form's values are [`PrintForm`]'s and the arithmetic is `pdftouch-print`'s; this module
//! decides what the window does with them and knows no window library. [`crate::printform`] shows
//! it. Print Setup is the same window with a Save button: it keeps the choices and prints nothing.

use std::collections::HashMap;

use pdftouch_core::clipboard::DocumentId;
use pdftouch_doc::PageVersion;
use pdftouch_print::{Placement, RangeMode, Sheet, layout, select_pages, with_copies};

use crate::printjob::{DevField, DevMode, PrintForm, PrintRequest, Raster, capped_scale};
use crate::render;
use crate::shell::{PrintSource, Shell};
use crate::winprint::{self, Caps};

/// The preview's fixed size, like Foxit's: it always shows the whole sheet.
pub const PREVIEW: (f32, f32) = (300.0, 396.0);
/// Room left around the sheet for the dimension lines: left and right, top and bottom.
pub const MARGIN: (f32, f32) = (40.0, 34.0);
/// The most the preview is magnified (1 shows the whole sheet).
pub const ZOOM_MAX: f32 = 8.0;
/// The magnifications the list under the preview offers, in percent.
pub const ZOOMS: [u32; 7] = [100, 125, 150, 200, 300, 400, 500];
/// What a click in the preview magnifies to until another percentage is chosen.
const CLICK_ZOOM: f32 = 5.0;
/// How many page pictures the preview keeps before it starts again.
pub const KEPT: usize = 40;

/// What the window ended with this frame.
#[derive(Debug)]
pub enum Ended {
    /// Still open.
    Open,
    /// Print Setup was saved.
    Saved,
    /// The pages are to be printed.
    Print(Box<PrintRequest>),
}

/// What a page picture in the preview was made for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Made {
    document: DocumentId,
    version: PageVersion,
    page: usize,
    annotations: bool,
    pixels: u32,
    rotation: i32,
}

/// The sheets of one copy and the pages they hold, as the form says this frame.
#[derive(Debug, Clone, Default)]
pub struct Frame {
    /// One entry per sheet.
    pub sheets: Vec<Sheet>,
    /// The pages the range selects, from zero.
    pub pages: Vec<usize>,
}

/// The buttons under the preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SheetStep {
    /// To the first sheet.
    First,
    /// One back.
    Previous,
    /// One on.
    Next,
    /// To the last sheet.
    Last,
}

/// Where the paper sits in the preview: scale from points to screen units, the paper's top-left
/// corner from the preview's, and its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewFit {
    /// Screen units per point of paper.
    pub scale: f32,
    /// Paper's top-left corner, from the top-left corner of the preview.
    pub offset: (f32, f32),
    /// Paper's size on screen.
    pub size: (f32, f32),
}

impl PreviewFit {
    /// Fit a sheet of this size (points) into the preview, centred, with room for its labels.
    pub fn of(paper: (f64, f64)) -> Self {
        let room = (PREVIEW.0 - MARGIN.0 * 2.0, PREVIEW.1 - MARGIN.1 * 2.0);
        let (width, height) = (paper.0 as f32, paper.1 as f32);
        let scale = if width > 0.0 && height > 0.0 {
            (room.0 / width).min(room.1 / height).max(0.01)
        } else {
            0.01
        };
        let size = (width * scale, height * scale);
        Self {
            scale,
            offset: (
                MARGIN.0 + (room.0 - size.0) / 2.0,
                MARGIN.1 + (room.1 - size.1) / 2.0,
            ),
            size,
        }
    }
}

/// The Print window and what has been chosen in it.
pub struct PrintDialog {
    /// Print Setup: keeps the choices, prints nothing.
    pub setup: bool,
    /// What has been chosen.
    pub form: PrintForm,
    /// The document as printing sees it.
    pub source: PrintSource,
    /// The installed printers.
    pub printers: Vec<String>,
    /// Driver settings chosen in this window, by printer.
    modes: HashMap<String, DevMode>,
    /// The chosen printer's paper.
    pub caps: Caps,
    /// The chosen printer's status and driver.
    pub info: winprint::PrinterInfo,
    /// Why the printer's paper could not be read.
    pub caps_error: Option<String>,
    caps_stale: bool,
    /// The sheet on view, from zero.
    pub sheet: usize,
    /// What the last try was refused for.
    pub error: Option<String>,
    /// How much the preview is magnified: 1 shows the whole sheet.
    zoom: f32,
    /// The magnification a click goes to: the last one chosen.
    level: f32,
    /// How far the magnified sheet was pushed from the middle of the preview.
    pan: (f32, f32),
}

impl PrintDialog {
    /// The window for the document on screen, starting from what was chosen last time.
    /// `None` when nothing is open.
    pub fn new(shell: &mut Shell, setup: bool) -> Option<Self> {
        let source = shell.print_source()?;
        let printers = winprint::printers();
        let mut form = PrintForm::restored(shell.store(), source.sizes.len());
        if !printers.contains(&form.printer) {
            form.printer = winprint::default_printer()
                .filter(|name| printers.contains(name))
                .or_else(|| printers.first().cloned())
                .unwrap_or_default();
        }
        form.last = source.sizes.len().max(1);
        form.file_dpi = source.image_dpi;
        Some(Self {
            setup,
            form,
            source,
            printers,
            modes: HashMap::new(),
            caps: Caps::A4,
            info: winprint::PrinterInfo::default(),
            caps_error: None,
            caps_stale: true,
            sheet: 0,
            error: None,
            zoom: 1.0,
            level: CLICK_ZOOM,
            pan: (0.0, 0.0),
        })
    }

    /// The preview's magnification.
    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    /// Magnify the preview; the whole sheet is the least.
    pub fn set_zoom(&mut self, zoom: f32) {
        if zoom.is_finite() {
            let zoom = zoom.clamp(1.0, ZOOM_MAX);
            let change = zoom / self.zoom;
            self.zoom = zoom;
            if zoom > 1.0 {
                self.level = zoom;
            }
            self.pan_to((self.pan.0 * change, self.pan.1 * change));
        }
    }

    /// A click in the preview: from the whole sheet to the chosen magnification, with the
    /// point clicked brought to the middle, and from any magnification back to the whole sheet.
    pub fn click_zoom(&mut self, at: (f32, f32)) {
        if self.zoom > 1.0 {
            self.set_zoom(1.0);
            return;
        }
        let fit = PreviewFit::of(self.caps.paper);
        let part = |at: f32, from: f32, side: f32| {
            if side > 0.0 && at.is_finite() {
                ((at - from) / side).clamp(0.0, 1.0)
            } else {
                0.5
            }
        };
        let u = part(at.0, fit.offset.0, fit.size.0);
        let v = part(at.1, fit.offset.1, fit.size.1);
        self.set_zoom(self.level);
        self.pan_to((
            fit.size.0 * self.zoom * (0.5 - u),
            fit.size.1 * self.zoom * (0.5 - v),
        ));
    }

    /// Push the magnified sheet by this much (preview pixels).
    pub fn pan_by(&mut self, delta: (f32, f32)) {
        self.pan_to((self.pan.0 + delta.0, self.pan.1 + delta.1));
    }

    /// The sheet's edges stop near the preview's edges; a sheet that fits stays centred.
    fn pan_to(&mut self, pan: (f32, f32)) {
        let size = PreviewFit::of(self.caps.paper).size;
        let limit = |side: f32, room: f32| {
            if self.zoom <= 1.0 {
                0.0
            } else {
                ((side * self.zoom - room) / 2.0 + 10.0).max(0.0)
            }
        };
        let (x, y) = (limit(size.0, PREVIEW.0), limit(size.1, PREVIEW.1));
        self.pan = (pan.0.clamp(-x, x), pan.1.clamp(-y, y));
    }

    /// Where the sheet is drawn now: fitted, then magnified about its middle and pushed.
    pub fn view_fit(&self) -> PreviewFit {
        let fit = PreviewFit::of(self.caps.paper);
        let size = (fit.size.0 * self.zoom, fit.size.1 * self.zoom);
        PreviewFit {
            scale: fit.scale * self.zoom,
            offset: (
                fit.offset.0 + (fit.size.0 - size.0) / 2.0 + self.pan.0,
                fit.offset.1 + (fit.size.1 - size.1) / 2.0 + self.pan.1,
            ),
            size,
        }
    }

    /// The window's title.
    pub fn title(&self) -> &'static str {
        if self.setup {
            "Print Setup & Preview"
        } else {
            "Print Preview"
        }
    }

    /// Ask the printer about its paper again if the printer or its settings changed.
    fn refresh_caps(&mut self) {
        if !self.caps_stale {
            return;
        }
        self.caps_stale = false;
        self.info = if self.form.printer.is_empty() {
            winprint::PrinterInfo::default()
        } else {
            winprint::printer_info(&self.form.printer)
        };
        if self.form.printer.is_empty() {
            self.caps = Caps::A4;
            self.caps_error = None;
            return;
        }
        match winprint::caps(&self.form.printer, self.modes.get(&self.form.printer)) {
            Ok(caps) => {
                self.caps = caps;
                self.caps_error = None;
            }
            Err(error) => {
                self.caps = Caps::A4;
                self.caps_error = Some(error);
            }
        }
    }

    /// The sheets for one copy, with the pages they hold.
    fn sheets(&self) -> Frame {
        let options = self.form.options();
        let pages = select_pages(self.source.sizes.len(), self.source.current, options);
        let sheets =
            layout(&self.source.sizes, &pages, self.caps.printable, options).unwrap_or_default();
        Frame { sheets, pages }
    }

    /// Start of a frame: the printer's paper is current, the sheets are laid out and the sheet
    /// on view is one that exists.
    pub fn begin_frame(&mut self) -> Frame {
        self.refresh_caps();
        let frame = self.sheets();
        self.sheet = self.sheet.min(frame.sheets.len().saturating_sub(1));
        frame
    }

    /// The message shown in the window: a refusal of its own, else the printer's.
    pub fn message(&self) -> Option<&str> {
        self.error
            .as_ref()
            .or(self.caps_error.as_ref())
            .map(String::as_str)
    }

    /// Why Print cannot be pressed, or `None` when it can.
    pub fn print_refusal(&self, frame: &Frame) -> Option<&'static str> {
        if frame.pages.is_empty() {
            Some("No pages to print in this selection")
        } else if self.printers.is_empty() {
            Some("No printer is installed")
        } else {
            None
        }
    }

    /// Another printer was chosen: its paper is asked again.
    pub fn choose_printer(&mut self, name: &str) {
        if self.form.printer != name {
            self.form.printer = name.to_owned();
            self.caps_stale = true;
        }
    }

    /// The first or last page of the range was changed: the range is on, and the other end
    /// gives way so that first never passes last.
    pub fn range_edited(&mut self, first_changed: bool) {
        self.form.range_mode = RangeMode::Range;
        if first_changed {
            self.form.last = self.form.last.max(self.form.first);
        } else {
            self.form.first = self.form.first.min(self.form.last);
        }
    }

    /// The driver's own window, then what it says about copies carried over to the form.
    pub fn properties(&mut self) {
        let name = self.form.printer.clone();
        match winprint::driver_dialog(&name, self.modes.get(&name)) {
            Ok(Some(mode)) => {
                if let Some(copies) = mode.get(DevField::Copies).filter(|copies| *copies > 0) {
                    self.form.copies = i32::from(copies);
                }
                if let Some(collate) = mode.get(DevField::Collate) {
                    self.form.collate = collate == 1;
                }
                self.modes.insert(name, mode);
                self.caps_stale = true;
                self.error = None;
            }
            Ok(None) => {}
            Err(error) => self.error = Some(error),
        }
    }

    /// Move to another sheet of the preview.
    pub fn step(&mut self, step: SheetStep, count: usize) {
        let last = count.saturating_sub(1);
        self.sheet = match step {
            SheetStep::First => 0,
            SheetStep::Previous => self.sheet.saturating_sub(1),
            SheetStep::Next => (self.sheet + 1).min(last),
            SheetStep::Last => last,
        };
    }

    /// The page can be dragged where it is placed by hand: Auto-Center off, one page a sheet.
    pub fn page_is_free(&self) -> bool {
        !self.form.auto_center && self.form.per_sheet == 1
    }

    /// The page in the preview was dragged by this much (points on paper): the position
    /// fields follow.
    pub fn drag_by(&mut self, delta: (f64, f64), sheets: &[Sheet]) {
        let (x, y) = sheets
            .get(self.sheet)
            .and_then(|sheet| sheet.placements.first())
            .map_or((0.0, 0.0), |placement| (placement.rect.0, placement.rect.1));
        let to_mm = |points: f64| points * 25.4 / 72.0;
        self.form.position_mm = (
            to_mm(x + delta.0).clamp(0.0, 2000.0),
            to_mm(y + delta.1).clamp(0.0, 2000.0),
        );
    }

    /// The document page the preview's size line speaks of.
    pub fn reference_size(&self, sheets: &[Sheet]) -> (f64, f64) {
        let reference = sheets
            .get(self.sheet)
            .and_then(|sheet| sheet.placements.first())
            .map_or(self.source.current, |placement| placement.page);
        self.source
            .sizes
            .get(reference)
            .copied()
            .unwrap_or((0.0, 0.0))
    }

    /// What the window ends with when Print is pressed: the sheets of one copy repeated as the
    /// copies and collation say.
    pub fn request(&mut self, sheets: &[Sheet]) -> Ended {
        if render::library().is_none() {
            self.error = Some("pdfium.dll was not found: pages cannot be printed.".to_owned());
            return Ended::Open;
        }
        let options = self.form.options();
        // the program lays copies out itself, so the driver is told to print one
        let mode = self
            .modes
            .get(&self.form.printer)
            .cloned()
            .map(|mode| mode.with(DevField::Copies, 1));
        Ended::Print(Box::new(PrintRequest {
            printer: self.form.printer.clone(),
            mode,
            title: self.source.name.clone(),
            sheets: with_copies(sheets, options),
            sizes: self.source.sizes.clone(),
            annotations: self.form.annotations,
        }))
    }

    /// The window ended: a saved or printed form is kept for next time.
    pub fn finish(&mut self, shell: &mut Shell, ended: &Ended) {
        if matches!(ended, Ended::Saved | Ended::Print(_)) {
            self.form.keep(shell.store_mut());
            shell.store().save();
        }
    }

    /// What a picture of this placed page would be made for, `None` when the page is gone.
    pub fn picture_key(&self, shell: &Shell, placement: &Placement, wanted: u32) -> Option<Made> {
        let (document, version) = shell.thumbnail_key(placement.page)?;
        Some(Made {
            document,
            version,
            page: placement.page,
            annotations: self.form.annotations,
            pixels: wanted,
            rotation: placement.rotation,
        })
    }

    /// The pixels of a placed page for the preview.
    pub fn picture(&self, shell: &mut Shell, made: &Made, placement: &Placement) -> Option<Raster> {
        let (width, height) = self.source.sizes.get(placement.page).copied()?;
        let longest = width.max(height);
        if longest <= 0.0 {
            return None;
        }
        let scale = capped_scale(f64::from(made.pixels) / longest, (width, height));
        let bitmap = shell.render_for_paper(placement.page, scale, self.form.annotations)?;
        Some(Raster::of(&bitmap).rotated(placement.rotation))
    }
}

/// How "n pages per sheet" reads in the list.
pub fn arrange_label(count: usize) -> String {
    if count == 1 {
        "None".to_owned()
    } else {
        format!("{count} pages per sheet")
    }
}
