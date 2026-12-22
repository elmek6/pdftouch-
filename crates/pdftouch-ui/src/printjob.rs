//! What printing decides without a printer or a window: the driver's settings as numbers, a
//! rendered page turned and made ready for GDI, and the print form with the way it is kept.
//!
//! [`crate::winprint`] is the Windows half (printers, the device, the job); [`crate::printdialog`]
//! draws the form. This module has neither, so everything here is tested on its own.

use std::path::Path;

use pdftouch_pdfium::Bitmap;
use pdftouch_print::{PrintOptions, RangeMode, Scale, Sheet, Subset, render_scale};
use pdftouch_settings::PrintSetting;

use crate::shell::Shell;
use crate::store::Store;
use crate::winprint::Job;

/// Offset of `dmFields` in a `DEVMODEW`: which of the fields below the driver has set.
const FIELDS_OFFSET: usize = 72;
/// Smallest size a `DEVMODEW` can have and still hold every field read here.
const MIN_LEN: usize = 104;

/// A `DEVMODEW` field the program reads or writes; all are 16-bit signed numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DevField {
    /// Portrait (1) or landscape (2).
    Orientation,
    /// A `DMPAPER_*` paper size.
    PaperSize,
    /// Custom paper length, tenths of a millimetre.
    PaperLength,
    /// Custom paper width, tenths of a millimetre.
    PaperWidth,
    /// Number of copies.
    Copies,
    /// Number of copies collated.
    Collate,
}

impl DevField {
    /// The byte offset of the field in the structure (`wingdi.h`, after the 32-character
    /// device name) and the `dmFields` bit that says it is set.
    const fn place(self) -> (usize, u32) {
        match self {
            Self::Orientation => (76, 0x1),
            Self::PaperSize => (78, 0x2),
            Self::PaperLength => (80, 0x4),
            Self::PaperWidth => (82, 0x8),
            Self::Copies => (86, 0x100),
            Self::Collate => (100, 0x8000),
        }
    }
}

/// The settings a printer driver handed back, as the driver wrote them.
///
/// The bytes are kept whole, so the very same settings go back to the driver when the job
/// starts; only the common fields are looked into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DevMode(Vec<u8>);

impl DevMode {
    /// The bytes of a `DEVMODEW`; `None` when they are too short to be one.
    pub fn from_bytes(bytes: Vec<u8>) -> Option<Self> {
        (bytes.len() >= MIN_LEN).then_some(Self(bytes))
    }

    /// The bytes, to be given back to the driver.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    fn word(&self, at: usize) -> Option<[u8; 2]> {
        self.0.get(at..at + 2)?.try_into().ok()
    }

    fn fields(&self) -> u32 {
        self.0
            .get(FIELDS_OFFSET..FIELDS_OFFSET + 4)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .map_or(0, u32::from_le_bytes)
    }

    /// A field, when the driver set it.
    pub fn get(&self, field: DevField) -> Option<i16> {
        let (at, flag) = field.place();
        if self.fields() & flag == 0 {
            return None;
        }
        self.word(at).map(i16::from_le_bytes)
    }

    /// The same settings with a field set to `value` (and marked as set).
    #[must_use]
    pub fn with(mut self, field: DevField, value: i16) -> Self {
        let (at, flag) = field.place();
        if let Some(slot) = self.0.get_mut(at..at + 2) {
            slot.copy_from_slice(&value.to_le_bytes());
            let fields = (self.fields() | flag).to_le_bytes();
            if let Some(slot) = self.0.get_mut(FIELDS_OFFSET..FIELDS_OFFSET + 4) {
                slot.copy_from_slice(&fields);
            }
        }
        self
    }
}

/// The most pixels a page is printed from. A page of A4 at 600 dpi is 35 million; above this
/// the picture is made a little coarser rather than asking for gigabytes.
pub const MAX_PIXELS: f64 = 64_000_000.0;

/// A rendered page: red, green, blue, rows packed, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Three bytes a pixel.
    pub rgb: Vec<u8>,
}

impl Raster {
    /// The pixels of a bitmap, without the padding at the end of its rows. A bitmap that does
    /// not hold the pixels it says (it cannot come from PDFium) is a white one of that size.
    pub fn of(bitmap: &Bitmap) -> Self {
        let row = bitmap.width.saturating_mul(3);
        let mut rgb = Vec::with_capacity(row.saturating_mul(bitmap.height));
        for y in 0..bitmap.height {
            let start = y.saturating_mul(bitmap.stride);
            match bitmap.data.get(start..start.saturating_add(row)) {
                Some(line) => rgb.extend_from_slice(line),
                None => rgb.resize(rgb.len() + row, 255),
            }
        }
        Self {
            width: bitmap.width,
            height: bitmap.height,
            rgb,
        }
    }

    /// The page turned clockwise by a multiple of 90 degrees; any other angle is no turn.
    #[must_use]
    pub fn rotated(self, degrees: i32) -> Self {
        let (width, height) = (self.width, self.height);
        let at = |x: usize, y: usize| (y * width + x) * 3;
        let turn = degrees.rem_euclid(360);
        let (new_width, new_height) = match turn {
            90 | 270 => (height, width),
            180 => (width, height),
            _ => return self,
        };
        let mut rgb = vec![255; new_width * new_height * 3];
        for y in 0..new_height {
            for x in 0..new_width {
                // where the pixel at (x, y) of the turned page came from
                let (source_x, source_y) = match turn {
                    90 => (y, height - 1 - x),
                    180 => (width - 1 - x, height - 1 - y),
                    _ => (width - 1 - y, x),
                };
                let to = (y * new_width + x) * 3;
                if let (Some(from), Some(slot)) = (
                    self.rgb
                        .get(at(source_x, source_y)..at(source_x, source_y) + 3),
                    rgb.get_mut(to..to + 3),
                ) {
                    slot.copy_from_slice(from);
                }
            }
        }
        Self {
            width: new_width,
            height: new_height,
            rgb,
        }
    }

    /// The pixels as GDI wants a 24-bit picture: blue, green, red, every row padded to four
    /// bytes. Rows run top down, which the caller says with a negative height.
    pub fn dib(&self) -> Vec<u8> {
        let row = self.width * 3;
        let padded = row.div_ceil(4) * 4;
        let mut out = vec![0; padded * self.height];
        for (line, packed) in out.chunks_exact_mut(padded).zip(self.rgb.chunks_exact(row)) {
            let (to, _) = line.as_chunks_mut::<3>();
            let (from, _) = packed.as_chunks::<3>();
            for ([blue, green, red], [r, g, b]) in to.iter_mut().zip(from) {
                (*blue, *green, *red) = (*b, *g, *r);
            }
        }
        out
    }
}

/// The render scale, brought down when the page would be too many pixels.
pub fn capped_scale(scale: f64, size: (f64, f64)) -> f64 {
    let pixels = size.0 * size.1 * scale * scale;
    if pixels.is_finite() && pixels > MAX_PIXELS {
        scale * (MAX_PIXELS / pixels).sqrt()
    } else {
        scale
    }
}

/// How the page is scaled, as the form shows it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scaling {
    /// "Fit to Paper".
    Fit,
    /// "Actual Size".
    Actual,
    /// "Shrink to Printable Area": only pages that do not fit are made smaller.
    Shrink,
    /// A percentage, 1 to 1000.
    Percent(f64),
}

impl Scaling {
    /// What the form's list offers besides percentages.
    pub const NAMED: [Self; 3] = [Self::Fit, Self::Actual, Self::Shrink];

    /// The name shown in the list, and the text a percentage is shown as.
    pub fn label(self) -> String {
        match self {
            Self::Fit => "Fit to Paper".to_owned(),
            Self::Actual => "Actual Size".to_owned(),
            Self::Shrink => "Shrink to Printable Area".to_owned(),
            Self::Percent(value) => format!("{value}%"),
        }
    }

    /// The layout's scale.
    pub fn scale(self) -> Scale {
        match self {
            Self::Fit => Scale::Fit,
            Self::Actual => Scale::None,
            Self::Shrink => Scale::Shrink,
            Self::Percent(value) => Scale::Zoom(value / 100.0),
        }
    }

    /// What is stored: the Python version's spelling (`FIT`, `NONE`, `SHRINK`, or the number).
    fn stored(self) -> String {
        match self {
            Self::Fit => "FIT".to_owned(),
            Self::Actual => "NONE".to_owned(),
            Self::Shrink => "SHRINK".to_owned(),
            Self::Percent(value) => value.to_string(),
        }
    }

    fn restored(text: &str) -> Option<Self> {
        match text.to_ascii_uppercase().as_str() {
            "FIT" => Some(Self::Fit),
            "NONE" => Some(Self::Actual),
            "SHRINK" => Some(Self::Shrink),
            other => parse_percent(other).map(Self::Percent),
        }
    }
}

/// `137`, `137%` or `66,5 %` as a number, when it is a sensible scale (1 to 1000 percent).
pub fn parse_percent(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches('%').trim().replace(',', ".");
    let value: f64 = text.parse().ok()?;
    (value.is_finite() && (1.0..=1000.0).contains(&value)).then_some(value)
}

/// The percentages the form's list offers, as Foxit has them.
pub const PERCENTS: [f64; 15] = [
    800.0, 600.0, 400.0, 300.0, 200.0, 150.0, 125.0, 100.0, 75.0, 66.67, 50.0, 33.33, 25.0, 12.5,
    8.33,
];

/// What the print form holds: every choice of Print and Print Setup, as typed values.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintForm {
    /// The printer's name.
    pub printer: String,
    /// Which pages.
    pub range_mode: RangeMode,
    /// First page of the range, from one.
    pub first: usize,
    /// Last page of the range.
    pub last: usize,
    /// Odd, even or all.
    pub subset: Subset,
    /// Last page first.
    pub reverse: bool,
    /// Copies.
    pub copies: i32,
    /// Whole copies one after the other.
    pub collate: bool,
    /// How pages are scaled.
    pub scaling: Scaling,
    /// Pages to a sheet.
    pub per_sheet: usize,
    /// Extra clockwise turn in degrees.
    pub rotate: i32,
    /// Turn pages to suit the paper.
    pub auto_rotate: bool,
    /// Centre pages on the paper.
    pub auto_center: bool,
    /// Where the page goes when it is not centred, in millimetres from the paper's corner.
    pub position_mm: (f64, f64),
    /// "Document and Markups" (true) or "Document".
    pub annotations: bool,
    /// Pixels to the inch of the picture file being printed; `None` for a PDF.
    pub file_dpi: Option<f64>,
    /// With "Actual Size" and a picture: the pixels to the inch wanted on paper. `None` is
    /// "as in the file". Not kept between runs: it belongs to the picture.
    pub resolution: Option<f64>,
}

/// The resolutions a picture can be printed at besides its own.
pub const IMAGE_DPIS: [f64; 4] = [150.0, 200.0, 300.0, 600.0];

impl PrintForm {
    /// The form before anything is chosen. "Actual Size" like the Python version.
    pub fn new(page_count: usize) -> Self {
        Self {
            printer: String::new(),
            range_mode: RangeMode::All,
            first: 1,
            last: page_count.max(1),
            subset: Subset::All,
            reverse: false,
            copies: 1,
            collate: true,
            scaling: Scaling::Actual,
            per_sheet: 1,
            rotate: 0,
            auto_rotate: true,
            auto_center: true,
            position_mm: (0.0, 0.0),
            annotations: true,
            file_dpi: None,
            resolution: None,
        }
    }

    /// The scale the layout gets: for a picture at "Actual Size" with a resolution chosen,
    /// the page (sized at the file's resolution) is scaled by `file dpi / wanted dpi`.
    fn layout_scale(&self) -> Scale {
        match (self.scaling, self.file_dpi, self.resolution) {
            (Scaling::Actual, Some(file), Some(wanted))
                if file.is_finite() && file > 0.0 && wanted.is_finite() && wanted > 0.0 =>
            {
                Scale::Zoom(file / wanted)
            }
            _ => self.scaling.scale(),
        }
    }

    /// The layout's options.
    pub fn options(&self) -> PrintOptions {
        let to_points = |mm: f64| mm * 72.0 / 25.4;
        PrintOptions {
            range_mode: self.range_mode,
            first: self.first,
            last: self.last,
            subset: self.subset,
            reverse: self.reverse,
            copies: self.copies.clamp(1, 999),
            collate: self.collate,
            scaling: self.layout_scale(),
            per_sheet: self.per_sheet,
            rotate: self.rotate,
            auto_rotate: self.auto_rotate,
            auto_center: self.auto_center,
            position: (!self.auto_center)
                .then(|| (to_points(self.position_mm.0), to_points(self.position_mm.1))),
            annotations: self.annotations,
            dpi: 0,
        }
    }

    /// The form as it was left last time, from the settings; whatever is missing or does not
    /// read stays as [`PrintForm::new`] has it.
    pub fn restored(store: &Store, page_count: usize) -> Self {
        let mut form = Self::new(page_count);
        if let Some(name) = store.text(PrintSetting::Printer) {
            form.printer = name;
        }
        if let Some(subset) = store.text(PrintSetting::Subset) {
            form.subset = match subset.to_ascii_uppercase().as_str() {
                "ODD" => Subset::Odd,
                "EVEN" => Subset::Even,
                _ => Subset::All,
            };
        }
        if let Some(count) = store
            .text(PrintSetting::Arrange)
            .and_then(|text| text.parse::<usize>().ok())
            .filter(|count| pdftouch_print::ARRANGE.contains(count))
        {
            form.per_sheet = count;
        }
        if let Some(degrees) = store
            .text(PrintSetting::Rotate)
            .and_then(|text| text.parse::<i32>().ok())
            .filter(|degrees| ROTATIONS.contains(degrees))
        {
            form.rotate = degrees;
        }
        form.annotations = store.flag(PrintSetting::What, form.annotations);
        form.reverse = store.flag(PrintSetting::Reverse, form.reverse);
        form.collate = store.flag(PrintSetting::Collate, form.collate);
        form.auto_rotate = store.flag(PrintSetting::AutoRotate, form.auto_rotate);
        form.auto_center = store.flag(PrintSetting::AutoCenter, form.auto_center);
        let millimetres = |key| {
            store
                .text(key)
                .and_then(|text| text.parse::<f64>().ok())
                .filter(|value| value.is_finite() && (0.0..=2000.0).contains(value))
        };
        if let Some(x) = millimetres(PrintSetting::PositionX) {
            form.position_mm.0 = x;
        }
        if let Some(y) = millimetres(PrintSetting::PositionY) {
            form.position_mm.1 = y;
        }
        if let Some(scaling) = store
            .text(PrintSetting::PageScaling)
            .and_then(|text| Scaling::restored(&text))
        {
            form.scaling = scaling;
        }
        form
    }

    /// Write the form down. What is meant for this one job (the range, the copies) is not.
    pub fn keep(&self, store: &mut Store) {
        store.put_text(PrintSetting::Printer, &self.printer);
        let subset = match self.subset {
            Subset::All => "ALL",
            Subset::Odd => "ODD",
            Subset::Even => "EVEN",
        };
        store.put_text(PrintSetting::Subset, subset);
        store.put_text(PrintSetting::Arrange, &self.per_sheet.to_string());
        store.put_text(PrintSetting::Rotate, &self.rotate.to_string());
        store.put_flag(PrintSetting::What, self.annotations);
        store.put_flag(PrintSetting::Reverse, self.reverse);
        store.put_flag(PrintSetting::Collate, self.collate);
        store.put_flag(PrintSetting::AutoRotate, self.auto_rotate);
        store.put_flag(PrintSetting::AutoCenter, self.auto_center);
        store.put_text(PrintSetting::PositionX, &self.position_mm.0.to_string());
        store.put_text(PrintSetting::PositionY, &self.position_mm.1.to_string());
        store.put_text(PrintSetting::PageScaling, &self.scaling.stored());
    }
}

/// The turns the form offers, with their names.
pub const ROTATIONS: [i32; 4] = [0, 90, 180, 270];

/// The name of a turn in the form's list.
pub fn rotation_label(degrees: i32) -> &'static str {
    match degrees {
        90 => "90° clockwise",
        180 => "180°",
        270 => "90° counterclockwise",
        _ => "Normal",
    }
}

/// Everything a print job needs once the form is answered.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintRequest {
    /// The printer's name.
    pub printer: String,
    /// The driver's settings chosen in the form, when it was asked.
    pub mode: Option<DevMode>,
    /// The name the job has in the print queue.
    pub title: String,
    /// Every sheet to print, copies included.
    pub sheets: Vec<Sheet>,
    /// The displayed size of every page of the document, in points.
    pub sizes: Vec<(f64, f64)>,
    /// Whether annotations and form fields are drawn.
    pub annotations: bool,
}

/// How far a job has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Sheets printed so far, of this many.
    More(usize, usize),
    /// The job is finished: this many sheets went to the printer.
    Done(usize),
    /// The job stopped, and why.
    Failed(String),
}

/// A job under way: one sheet at a time, so the window stays alive and the person can stop it.
pub struct PrintRun {
    job: Job,
    request: PrintRequest,
    next: usize,
}

impl PrintRun {
    /// Start the document on the printer. `output` writes to a file instead, which
    /// "Microsoft Print to PDF" and the tests use.
    pub fn start(request: PrintRequest, output: Option<&Path>) -> Result<Self, String> {
        let job = Job::start(
            &request.printer,
            request.mode.as_ref(),
            &request.title,
            output,
        )?;
        Ok(Self {
            job,
            request,
            next: 0,
        })
    }

    /// Print the next sheet, or finish the job.
    pub fn step(mut self, shell: &mut Shell) -> (Step, Option<Self>) {
        let total = self.request.sheets.len();
        let Some(sheet) = self.request.sheets.get(self.next).cloned() else {
            self.job.finish();
            return (Step::Done(total), None);
        };
        if let Err(error) = self.job.begin_sheet() {
            self.job.abort();
            return (Step::Failed(error), None);
        }
        let dpi = self.job.caps().dpi.0.min(self.job.caps().dpi.1);
        for placement in &sheet.placements {
            let Some(size) = self.request.sizes.get(placement.page).copied() else {
                continue;
            };
            let scale = capped_scale(render_scale(*placement, dpi, 0), size);
            let Some(bitmap) =
                shell.render_for_paper(placement.page, scale, self.request.annotations)
            else {
                continue;
            };
            let picture = Raster::of(&bitmap).rotated(placement.rotation);
            self.job.draw(&picture, placement.rect);
        }
        self.job.end_sheet();
        self.next += 1;
        (Step::More(self.next, total), Some(self))
    }

    /// Give the job up: what is not printed yet is not.
    pub fn cancel(self) {
        self.job.abort();
    }
}
