//! Qt-free print page selection, placement, n-up layout, and copy ordering.
//!
//! Coordinates are points on the paper, with the origin at the top-left and y increasing
//! downwards. Drawing pages through a printer remains the responsibility of the UI layer.

use std::fmt;

/// Supported arrangements, listed as pages per sheet.
pub const ARRANGE: [usize; 5] = [1, 2, 4, 6, 9];

/// Which pages to select for printing.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum RangeMode {
    /// Select every page.
    #[default]
    All,
    /// Select only the current page.
    Current,
    /// Select the inclusive one-based range in [`PrintOptions::first`] through
    /// [`PrintOptions::last`].
    Range,
}

/// Which members of a selected range to print.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Subset {
    /// Print every selected page.
    #[default]
    All,
    /// Print odd-numbered pages.
    Odd,
    /// Print even-numbered pages.
    Even,
}

/// Page scaling behavior.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Scale {
    /// Fit the page inside its paper area.
    #[default]
    Fit,
    /// Preserve the page's displayed size.
    None,
    /// Shrink pages that do not fit, but never enlarge them.
    Shrink,
    /// Use a fixed scale, where 1.0 is 100%.
    Zoom(f64),
}

/// Options for page selection and placement on paper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrintOptions {
    /// Which pages to select.
    pub range_mode: RangeMode,
    /// First one-based page when [`RangeMode::Range`] is selected.
    pub first: usize,
    /// Last one-based page when [`RangeMode::Range`] is selected.
    pub last: usize,
    /// Which selected pages to include.
    pub subset: Subset,
    /// Print selected pages in reverse order.
    pub reverse: bool,
    /// Number of copies.
    pub copies: i32,
    /// Collate complete document copies.
    pub collate: bool,
    /// How pages are scaled.
    pub scaling: Scale,
    /// Number of pages per sheet.
    pub per_sheet: usize,
    /// Additional clockwise rotation in degrees.
    pub rotate: i32,
    /// Rotate pages to match their target cell when no explicit rotation is set.
    pub auto_rotate: bool,
    /// Center the page in its target cell.
    pub auto_center: bool,
    /// Optional top-left position on paper for one-up printing when not centered.
    pub position: Option<(f64, f64)>,
    /// Include document content and markups.
    pub annotations: bool,
    /// Requested render resolution; zero means automatic.
    pub dpi: i32,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            range_mode: RangeMode::All,
            first: 1,
            last: 1,
            subset: Subset::All,
            reverse: false,
            copies: 1,
            collate: true,
            scaling: Scale::Fit,
            per_sheet: 1,
            rotate: 0,
            auto_rotate: true,
            auto_center: true,
            position: None,
            annotations: true,
            dpi: 0,
        }
    }
}

/// A page's fitted rectangle, rotation, and scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// Page rectangle `(x, y, width, height)` on paper, after rotation.
    pub rect: (f64, f64, f64, f64),
    /// Clockwise rotation applied to the page in degrees.
    pub rotation: i32,
    /// Points on paper per point in the displayed page.
    pub scale: f64,
}

/// One page's position on a sheet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Zero-based source page index.
    pub page: usize,
    /// Page rectangle on paper: `(x, y, width, height)`.
    pub rect: (f64, f64, f64, f64),
    /// Clockwise rotation in degrees.
    pub rotation: i32,
    /// Points on paper per page point.
    pub scale: f64,
}

/// A printed sheet containing zero or more page placements.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sheet {
    /// Page placements in reading order.
    pub placements: Vec<Placement>,
}

/// Invalid print-layout input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayoutError {
    /// The number of pages per sheet is not one of [`ARRANGE`].
    UnsupportedArrange(usize),
    /// A requested source page is not in `sizes`.
    PageOutOfBounds {
        /// The requested zero-based page index.
        page: usize,
        /// Number of page sizes supplied.
        page_count: usize,
    },
    /// The displayed page width or height is zero.
    ZeroPageDimension,
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedArrange(count) => {
                write!(f, "unsupported pages-per-sheet arrangement: {count}")
            }
            Self::PageOutOfBounds { page, page_count } => {
                write!(f, "page index {page} is outside {page_count} page sizes")
            }
            Self::ZeroPageDimension => f.write_str("page width and height must be nonzero"),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Select zero-based page indices in print order, before copies.
pub fn select_pages(count: usize, current: usize, options: PrintOptions) -> Vec<usize> {
    let mut pages = match options.range_mode {
        RangeMode::Current => vec![current],
        RangeMode::Range => {
            let first = options.first.max(1).min(count.max(1));
            let last = options.last.max(first).min(count.max(1));
            (first - 1..last).collect()
        }
        RangeMode::All => (0..count).collect(),
    };
    match options.subset {
        Subset::All => {}
        Subset::Odd => pages.retain(|page| (page + 1) % 2 == 1),
        Subset::Even => pages.retain(|page| (page + 1) % 2 == 0),
    }
    if options.reverse {
        pages.reverse();
    }
    pages
}

/// Return the number of columns and rows for an arrangement, oriented for the paper.
pub fn grid(
    per_sheet: usize,
    area_width: f64,
    area_height: f64,
) -> Result<(usize, usize), LayoutError> {
    let (mut columns, mut rows) = match per_sheet {
        1 => (1, 1),
        2 => (1, 2),
        4 => (2, 2),
        6 => (2, 3),
        9 => (3, 3),
        other => return Err(LayoutError::UnsupportedArrange(other)),
    };
    if area_width > area_height {
        std::mem::swap(&mut columns, &mut rows);
    }
    Ok((columns, rows))
}

/// Fit a page into a target cell.
pub fn place(
    size: (f64, f64),
    cell: (f64, f64, f64, f64),
    options: PrintOptions,
) -> Result<Fit, LayoutError> {
    let (mut width, mut height) = size;
    let mut rotation = options.rotate.rem_euclid(360);
    if rotation % 180 != 0 {
        std::mem::swap(&mut width, &mut height);
    }
    let (cell_x, cell_y, cell_width, cell_height) = cell;
    if options.auto_rotate
        && options.rotate.rem_euclid(360) == 0
        && width != height
        && cell_width != cell_height
        && (width > height) != (cell_width > cell_height)
    {
        rotation = (rotation + 90) % 360;
        std::mem::swap(&mut width, &mut height);
    }
    if width == 0.0 || height == 0.0 {
        return Err(LayoutError::ZeroPageDimension);
    }
    let fit_scale = (cell_width / width).min(cell_height / height);
    let scale = if options.scaling == Scale::Fit || options.per_sheet > 1 {
        fit_scale
    } else {
        match options.scaling {
            Scale::Fit => fit_scale,
            Scale::None => 1.0,
            Scale::Shrink => 1.0_f64.min(fit_scale),
            Scale::Zoom(zoom) => zoom,
        }
    };
    let placed_width = width * scale;
    let placed_height = height * scale;
    let (x, y) = if options.auto_center {
        (
            cell_x + (cell_width - placed_width) / 2.0,
            cell_y + (cell_height - placed_height) / 2.0,
        )
    } else if let Some((position_x, position_y)) =
        options.position.filter(|_| options.per_sheet == 1)
    {
        (
            position_x
                .max(cell_x.min(cell_x + cell_width - placed_width))
                .min(cell_x.max(cell_x + cell_width - placed_width)),
            position_y
                .max(cell_y.min(cell_y + cell_height - placed_height))
                .min(cell_y.max(cell_y + cell_height - placed_height)),
        )
    } else {
        (cell_x, cell_y)
    };
    Ok(Fit {
        rect: (x, y, placed_width, placed_height),
        rotation,
        scale,
    })
}

/// Compute the sheets for one copy.
pub fn layout(
    sizes: &[(f64, f64)],
    pages: &[usize],
    printable: (f64, f64, f64, f64),
    options: PrintOptions,
) -> Result<Vec<Sheet>, LayoutError> {
    let (area_x, area_y, area_width, area_height) = printable;
    let (columns, rows) = grid(options.per_sheet, area_width, area_height)?;
    let cell_width = area_width / columns as f64;
    let cell_height = area_height / rows as f64;
    let mut sheets = Vec::new();
    for group in pages.chunks(options.per_sheet) {
        let mut sheet = Sheet::default();
        for (index, page) in group.iter().copied().enumerate() {
            let size = sizes
                .get(page)
                .copied()
                .ok_or(LayoutError::PageOutOfBounds {
                    page,
                    page_count: sizes.len(),
                })?;
            let column = index % columns;
            let row = index / columns;
            let fit = place(
                size,
                (
                    area_x + column as f64 * cell_width,
                    area_y + row as f64 * cell_height,
                    cell_width,
                    cell_height,
                ),
                options,
            )?;
            sheet.placements.push(Placement {
                page,
                rect: fit.rect,
                rotation: fit.rotation,
                scale: fit.scale,
            });
        }
        sheets.push(sheet);
    }
    Ok(sheets)
}

/// Expand one-copy sheets according to copy and collation options.
pub fn with_copies(sheets: &[Sheet], options: PrintOptions) -> Vec<Sheet> {
    let copy_count = options.copies.max(1) as usize;
    if options.collate {
        (0..copy_count)
            .flat_map(|_| sheets.iter().cloned())
            .collect()
    } else {
        sheets
            .iter()
            .flat_map(|sheet| std::iter::repeat_n(sheet.clone(), copy_count))
            .collect()
    }
}

/// Return PDFium's render scale in pixels per page point.
pub fn render_scale(placement: Placement, device_dpi: f64, dpi: i32) -> f64 {
    let target_dpi = if dpi > 0 {
        f64::from(dpi)
    } else if device_dpi > 300.0 {
        300.0
    } else {
        device_dpi
    };
    let placement_scale = if placement.scale < 1e-3 {
        1e-3
    } else {
        placement.scale
    };
    placement_scale * target_dpi / 72.0
}

/// Convert points to a display string in millimetres using the Python formatter's precision.
pub fn fmt_mm(points: f64) -> String {
    let millimetres = points * 25.4 / 72.0;
    if millimetres >= 100.0 {
        format!("{millimetres:.0}")
    } else {
        format!("{millimetres:.1}")
    }
}
