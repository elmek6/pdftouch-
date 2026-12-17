//! File > New: what it asks and what it does with the answer. A PDF page of a standard or a
//! custom size (in mm), or a picture: the one on the clipboard, or an empty white one, with its
//! resolution. As Python's `NewDocumentDialog`; no window library is known here, `dialogform`
//! draws it.

use pdftouch_core::insert::image_dpi;
use pdftouch_core::pagerange::PageSize;
use pdftouch_pdf::LoadedImage;

use crate::shell::{NewPicture, Shell};

/// Points to the millimetre's inverse: 72 points to 25.4 mm.
const MM: f64 = 72.0 / 25.4;

/// The sizes the window lists, in its order; the entry after them is the custom size.
pub const SIZES: [PageSize; 6] = [
    PageSize::A3,
    PageSize::A4,
    PageSize::A5,
    PageSize::B5,
    PageSize::Letter,
    PageSize::Legal,
];

/// The most a page may measure along a side, in points (PDF's own limit, 200 inches).
const MAX_SIDE: f64 = 14_400.0;

/// The label of the entry that lets the person type the size.
pub const CUSTOM: &str = "Custom";

/// The range of a side of a page, in mm.
pub const MM_RANGE: (f64, f64) = (1.0, 5000.0);

/// The range of a side of an empty picture, in pixels.
pub const PIXEL_RANGE: (u32, u32) = (1, 30_000);

/// The range of the resolution, in dots to the inch.
pub const DPI_RANGE: (f64, f64) = (10.0, 2400.0);

/// What the window makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    /// A PDF document of one empty page.
    Pdf,
    /// A picture document.
    Image,
}

/// The New window and what has been chosen in it.
#[derive(Debug, Clone)]
pub struct NewDocument {
    /// What is made.
    pub kind: NewKind,
    /// The entry of the size list; [`SIZES`]'s length is the custom size.
    pub size: usize,
    /// Turned on its side.
    pub landscape: bool,
    /// The page's width in mm.
    pub width_mm: f64,
    /// The page's height in mm.
    pub height_mm: f64,
    /// The picture that was on the clipboard when the window opened.
    pub clip: Option<LoadedImage>,
    /// The picture is the clipboard's rather than an empty one.
    pub from_clip: bool,
    /// The empty picture's pixels across.
    pub pixels_w: u32,
    /// The empty picture's pixels down.
    pub pixels_h: u32,
    /// Pixels to the inch.
    pub dpi: f64,
    /// What went wrong the last time Create was pressed.
    pub error: Option<String>,
}

impl NewDocument {
    /// The window as it opens: a clipboard picture is chosen when there is one, else an A4 page.
    pub fn new(clip: Option<LoadedImage>) -> Self {
        let dpi = clip.as_ref().map_or(300.0, clip_dpi);
        let mut window = Self {
            kind: if clip.is_some() {
                NewKind::Image
            } else {
                NewKind::Pdf
            },
            size: 1,
            landscape: false,
            width_mm: 0.0,
            height_mm: 0.0,
            from_clip: clip.is_some(),
            clip,
            pixels_w: 1200,
            pixels_h: 800,
            dpi,
            error: None,
        };
        window.size_chosen();
        window
    }

    /// Whether the size is typed rather than a standard one.
    pub fn custom(&self) -> bool {
        self.size >= SIZES.len()
    }

    /// A standard size was chosen (or turned): its sides fill the boxes.
    pub fn size_chosen(&mut self) {
        if let Some(size) = SIZES.get(self.size) {
            let (a, b) = size.size();
            let (short, long) = if a <= b { (a, b) } else { (b, a) };
            let (w, h) = if self.landscape {
                (long, short)
            } else {
                (short, long)
            };
            self.width_mm = (w / MM * 10.0).round() / 10.0;
            self.height_mm = (h / MM * 10.0).round() / 10.0;
        }
    }

    /// The pixels of the picture that would be made.
    pub fn pixels(&self) -> (u32, u32) {
        match (&self.clip, self.from_clip) {
            (Some(image), true) => {
                if image.orientation.swaps_sides() {
                    (image.height, image.width)
                } else {
                    (image.width, image.height)
                }
            }
            _ => (self.pixels_w, self.pixels_h),
        }
    }

    /// The size the picture takes on paper, in mm.
    pub fn paper_mm(&self) -> (f64, f64) {
        let (w, h) = self.pixels();
        (
            f64::from(w) / self.dpi * 25.4,
            f64::from(h) / self.dpi * 25.4,
        )
    }

    /// Make the document. A refusal is kept in the window, which stays open.
    pub fn create(&mut self, shell: &mut Shell) -> bool {
        let outcome = match self.kind {
            NewKind::Pdf => {
                let (w, h) = (self.width_mm * MM, self.height_mm * MM);
                if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 && w.max(h) <= MAX_SIDE {
                    shell.new_sized(w, h)
                } else {
                    Err("The page is too large.".to_owned())
                }
            }
            NewKind::Image => match (&self.clip, self.from_clip) {
                (Some(image), true) => {
                    shell.new_image(NewPicture::Clipboard(image.clone(), self.dpi))
                }
                _ => shell.new_image(NewPicture::Empty {
                    width: self.pixels_w,
                    height: self.pixels_h,
                    dpi: self.dpi,
                }),
            },
        };
        match outcome {
            Ok(said) => {
                shell.say(said);
                true
            }
            Err(problem) => {
                self.error = Some(problem);
                false
            }
        }
    }
}

/// The resolution a clipboard picture is offered with: what it says, or the screen's.
fn clip_dpi(image: &LoadedImage) -> f64 {
    let dpi = image_dpi(image.dpi).0.round();
    if (DPI_RANGE.0..=DPI_RANGE.1).contains(&dpi) {
        dpi
    } else {
        96.0
    }
}
