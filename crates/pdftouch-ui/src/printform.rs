//! The Print window and the printing progress as forms for [`crate::dialogform`]: the fields
//! of the printer, the range and the handling on one side, a drawn picture of the sheet on the
//! other. No window library is known here.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use pdftouch_print::{ARRANGE, RangeMode, Sheet, Subset, fmt_mm};

use crate::controller::{Controller, Dialog};
use crate::dialogform::{Event, Field, Form, Id, Kind, Mark, Picture, frame_groups, number_of};
use crate::printdialog::{
    Ended, KEPT, Made, PREVIEW, PreviewFit, PrintDialog, SheetStep, ZOOMS, arrange_label,
};
use crate::printjob::{
    IMAGE_DPIS, PERCENTS, ROTATIONS, Raster, Scaling, parse_percent, rotation_label,
};
use crate::shell::Shell;

/// The page pictures of the preview, kept while the window is open.
pub type Pictures = HashMap<Made, Option<Rc<Raster>>>;

/// How the sheet list of the scaling box is laid out: the named ways, the usual percentages and
/// "Custom percentage" last.
fn scaling_options() -> Vec<String> {
    let mut options: Vec<String> = Scaling::NAMED.iter().map(|named| named.label()).collect();
    options.extend(
        PERCENTS
            .iter()
            .map(|percent| Scaling::Percent(*percent).label()),
    );
    options.push("Custom percentage".to_owned());
    options
}

/// The entry of the scaling list a scaling is.
fn scaling_index(scaling: Scaling) -> usize {
    match scaling {
        Scaling::Fit => 0,
        Scaling::Actual => 1,
        Scaling::Shrink => 2,
        Scaling::Percent(value) => PERCENTS
            .iter()
            .position(|percent| (percent - value).abs() < 1e-9)
            .map_or(Scaling::NAMED.len() + PERCENTS.len(), |at| {
                Scaling::NAMED.len() + at
            }),
    }
}

/// The scaling an entry of the list stands for. `current` is what the form has now, so that
/// "Custom percentage" keeps a percentage that is already there.
fn scaling_at(index: usize, current: Scaling) -> Option<Scaling> {
    let named = Scaling::NAMED.len();
    if let Some(scaling) = Scaling::NAMED.get(index) {
        return Some(*scaling);
    }
    if let Some(percent) = PERCENTS.get(index.checked_sub(named)?) {
        return Some(Scaling::Percent(*percent));
    }
    Some(match current {
        Scaling::Percent(value) => Scaling::Percent(value),
        _ => Scaling::Percent(100.0),
    })
}

/// The picture of the sheet as a field, with its measures written on the dimension lines. Two
/// pictures are the same when their pixels are.
fn picture_field(raster: Raster, marks: Vec<Mark>, drag: bool) -> Field {
    let mut hasher = DefaultHasher::new();
    raster.rgb.hash(&mut hasher);
    Field {
        picture: Some(Picture {
            key: (hasher.finish(), 0),
            raster: Some(Rc::new(raster)),
        }),
        drag,
        marks,
        color: GROUND,
        ..Field::new(Id::Sheet, Kind::Picture)
    }
}

/// The progress window of a job under way, worded as Python's: `Printing...` over a bar
/// that says `30%`.
pub fn progress(done: usize, total: usize) -> Form {
    Form {
        title: "Print".to_owned(),
        fields: vec![Field {
            text: "Printing\u{2026}".to_owned(),
            hint: format!("{}%", done.min(total) * 100 / total.max(1)),
            fraction: done as f32 / total.max(1) as f32,
            ..Field::new(Id::Progress, Kind::Progress)
        }],
        side: Vec::new(),
        ok: String::new(),
        ok_enabled: false,
        close: false,
        width: 320.0,
    }
}

/// The Print window's form for what the dialog holds now.
pub fn form(dialog: &mut PrintDialog, shell: &mut Shell, pictures: &mut Pictures) -> Form {
    let frame = dialog.begin_frame();
    let current = dialog.source.current + 1;
    let free = dialog.page_is_free();
    let count = dialog.source.sizes.len().max(1);
    let values = dialog.form.clone();

    let printers: Vec<String> = if dialog.printers.is_empty() {
        vec!["No printer installed".to_owned()]
    } else {
        dialog.printers.clone()
    };
    let printer_at = dialog
        .printers
        .iter()
        .position(|name| *name == values.printer)
        .unwrap_or(0);
    let mut fields = vec![
        Field::group("Printer"),
        Field::choice(Id::Printer, "Name:", printers, printer_at),
        Field {
            enabled: !values.printer.is_empty(),
            ..Field::button(Id::PrinterProperties, "Properties…").beside()
        },
        Field::note(format!("Status: {}", dialog.info.status)),
        Field::note(format!("Type: {}", dialog.info.kind)),
        Field::group("Print Range"),
        Field::radio(
            Id::RangeMode,
            "",
            vec!["All".to_owned(), format!("Current page ({current})")],
            match values.range_mode {
                RangeMode::All => 0,
                RangeMode::Current => 1,
                RangeMode::Range => usize::MAX,
            },
        ),
        Field::number(Id::First, "Pages from", values.first as f64, "")
            .spin(1.0, count as f64, 1.0)
            .pick(values.range_mode == RangeMode::Range),
        Field::number(Id::Last, "to:", values.last as f64, "")
            .spin(1.0, count as f64, 1.0)
            .beside(),
        Field {
            narrow: true,
            ..Field::choice(
                Id::Subset,
                "Subset:",
                vec![
                    "All pages in range".to_owned(),
                    "Odd pages only".to_owned(),
                    "Even pages only".to_owned(),
                ],
                match values.subset {
                    Subset::All => 0,
                    Subset::Odd => 1,
                    Subset::Even => 2,
                },
            )
        },
        Field::check(Id::Reverse, "Reverse pages", values.reverse).beside(),
        Field::group("Print Handling"),
        Field::number(Id::Copies, "Copies:", f64::from(values.copies), "").spin(1.0, 999.0, 1.0),
        Field {
            enabled: values.copies > 1,
            ..Field::check(Id::Collate, "Collate", values.collate).beside()
        },
        Field {
            enabled: true,
            ..Field::choice(
                Id::Scaling,
                "Page Scaling:",
                scaling_options(),
                scaling_index(values.scaling),
            )
        },
    ];
    if let Scaling::Percent(percent) = values.scaling {
        fields.push(Field::number(Id::Percent, "Percentage:", percent, "%").spin(1.0, 1000.0, 1.0));
    }
    if let Some(file_dpi) = values.file_dpi {
        let own = format!("As in the file ({} dpi)", (file_dpi * 10.0).round() / 10.0);
        let mut options = vec![own];
        options.extend(IMAGE_DPIS.iter().map(|dpi| format!("{dpi} dpi")));
        let selected = values
            .resolution
            .and_then(|dpi| IMAGE_DPIS.iter().position(|known| *known == dpi))
            .map_or(0, |at| at + 1);
        fields.push(Field {
            enabled: values.scaling == Scaling::Actual,
            ..Field::choice(Id::Resolution, "Resolution:", options, selected)
        });
    }
    fields.extend([
        Field {
            enabled: true,
            ..Field::choice(
                Id::Arrange,
                "Page Arrange:",
                ARRANGE.iter().map(|count| arrange_label(*count)).collect(),
                ARRANGE
                    .iter()
                    .position(|count| *count == values.per_sheet)
                    .unwrap_or(0),
            )
        },
        Field {
            enabled: true,
            ..Field::choice(
                Id::RotatePages,
                "Page Rotate:",
                ROTATIONS
                    .iter()
                    .map(|degrees| rotation_label(*degrees).to_owned())
                    .collect(),
                ROTATIONS
                    .iter()
                    .position(|degrees| *degrees == values.rotate)
                    .unwrap_or(0),
            )
        },
        Field::check(Id::AutoRotate, "Auto-Rotate", values.auto_rotate),
        Field::check(Id::AutoCenter, "Auto-Center", values.auto_center).beside(),
        Field {
            enabled: free,
            ..Field::number(Id::PositionX, "Position X:", values.position_mm.0, "mm")
                .spin(0.0, 2000.0, 1.0)
        },
        Field {
            enabled: free,
            ..Field::number(Id::PositionY, "Y:", values.position_mm.1, "mm")
                .spin(0.0, 2000.0, 1.0)
                .beside()
        },
    ]);

    let (paper_w, paper_h) = dialog.caps.paper;
    let (document_w, document_h) = dialog.reference_size(&frame.sheets);
    let sheets = frame.sheets.len();
    let at = dialog.sheet;
    let raster = preview(dialog, shell, &frame.sheets, pictures);
    let zoomed = dialog.zoom() > 1.0;
    // the measures belong to the whole sheet: a magnified one has none
    let marks = if zoomed {
        Vec::new()
    } else {
        measures(dialog.caps.paper)
    };
    let percent = (dialog.zoom() * 100.0).round() as u32;
    let mut zooms: Vec<u32> = ZOOMS.to_vec();
    if !zooms.contains(&percent) {
        zooms.push(percent);
        zooms.sort_unstable();
    }
    let zoom_at = zooms.iter().position(|z| *z == percent).unwrap_or(0);
    let zoom_names = zooms
        .iter()
        .map(|z| match z {
            100 => "Fit Page".to_owned(),
            other => format!("{other}%"),
        })
        .collect();
    let mut side = vec![
        Field::group("Preview"),
        Field {
            zoom: true,
            ..picture_field(raster, marks, free || zoomed)
        },
        Field {
            options: ["First sheet", "Previous sheet", "Next sheet", "Last sheet"]
                .map(String::from)
                .to_vec(),
            flags: vec![at > 0, at > 0, at + 1 < sheets, at + 1 < sheets],
            text: format!("{} of {sheets}", if sheets == 0 { 0 } else { at + 1 }),
            ..Field::new(Id::Sheet, Kind::Steps)
        },
        Field::note(format!(
            "Document: {} × {} mm",
            fmt_mm(document_w),
            fmt_mm(document_h)
        )),
        Field::note(format!(
            "Paper: {} × {} mm",
            fmt_mm(paper_w),
            fmt_mm(paper_h)
        )),
        Field::choice(Id::PreviewZoom, "Zoom:", zoom_names, zoom_at),
    ];
    if zoomed {
        side.push(Field::note("Drag the preview to move around."));
    } else if free {
        side.push(Field::note("Drag the page in the preview to place it."));
    }
    if let Some(message) = dialog.message() {
        side.push(Field::error(message.to_owned()));
    }
    frame_groups(&mut fields);
    frame_groups(&mut side);
    // like Python's window, "Print What" stands under the boxes, not in one
    fields.push(Field {
        narrow: true,
        ..Field::choice(
            Id::PrintWhat,
            "Print What:",
            vec!["Document and Markups".to_owned(), "Document".to_owned()],
            usize::from(!values.annotations),
        )
    });
    let refusal = if dialog.setup {
        None
    } else {
        dialog.print_refusal(&frame)
    };
    if let Some(why) = refusal {
        side.push(Field::error(why));
    }
    Form {
        title: dialog.title().to_owned(),
        fields,
        side,
        ok: if dialog.setup { "Save" } else { "Print" }.to_owned(),
        ok_enabled: refusal.is_none(),
        close: false,
        width: 788.0,
    }
}

// ---------------------------------------------------------------------- the picture of a sheet

const GROUND: [u8; 3] = [236, 236, 236];
/// How far the dimension lines stand off the paper, and the half length of their end ticks.
const DIMENSION_GAP: i32 = 20;
const TICK: i32 = 7;
const LINE: [u8; 3] = [0, 0, 0];

/// A rectangle in the preview's pixels.
#[derive(Debug, Clone, Copy)]
struct Area {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
}

impl Area {
    fn of(origin: (f32, f32), x: f64, y: f64, w: f64, h: f64, scale: f32) -> Self {
        let px = |points: f64| (points as f32 * scale).round() as i32;
        Self {
            left: origin.0.round() as i32 + px(x),
            top: origin.1.round() as i32 + px(y),
            width: px(w).max(1),
            height: px(h).max(1),
        }
    }

    fn intersect(self, other: Self) -> Self {
        let left = self.left.max(other.left);
        let top = self.top.max(other.top);
        let right = (self.left + self.width).min(other.left + other.width);
        let bottom = (self.top + self.height).min(other.top + other.height);
        Self {
            left,
            top,
            width: (right - left).max(0),
            height: (bottom - top).max(0),
        }
    }
}

/// The preview's pixels while it is drawn.
struct Canvas {
    width: i32,
    height: i32,
    rgb: Vec<u8>,
}

impl Canvas {
    fn new(width: i32, height: i32) -> Self {
        let pixels = usize::try_from(width * height).unwrap_or(0);
        Self {
            width,
            height,
            rgb: GROUND.iter().copied().cycle().take(pixels * 3).collect(),
        }
    }

    fn put(&mut self, x: i32, y: i32, color: [u8; 3], alpha: u32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let at = usize::try_from((y * self.width + x) * 3).unwrap_or(0);
        if let Some(pixel) = self.rgb.get_mut(at..at + 3) {
            for (old, new) in pixel.iter_mut().zip(color) {
                *old = ((u32::from(*old) * (255 - alpha) + u32::from(new) * alpha) / 255) as u8;
            }
        }
    }

    fn fill(&mut self, area: Area, color: [u8; 3], alpha: u32) {
        // a magnified sheet is much larger than what is seen of it
        let area = area.intersect(Area {
            left: 0,
            top: 0,
            width: self.width,
            height: self.height,
        });
        for y in area.top..area.top + area.height {
            for x in area.left..area.left + area.width {
                self.put(x, y, color, alpha);
            }
        }
    }

    /// An outline drawn every other pixel, like a focus rectangle.
    fn dotted(&mut self, area: Area, color: [u8; 3]) {
        let right = area.left + area.width - 1;
        let bottom = area.top + area.height - 1;
        for x in (area.left..=right).step_by(2) {
            self.put(x, area.top, color, 255);
            self.put(x, bottom, color, 255);
        }
        for y in (area.top..=bottom).step_by(2) {
            self.put(area.left, y, color, 255);
            self.put(right, y, color, 255);
        }
    }

    /// A measure across from `from` to `to` at height `y`: ticks at both ends, arrowheads
    /// pointing at them.
    fn across(&mut self, from: i32, to: i32, y: i32) {
        for x in from..=to {
            self.put(x, y, LINE, 255);
        }
        for d in -TICK..=TICK {
            self.put(from, y + d, LINE, 255);
            self.put(to, y + d, LINE, 255);
        }
        for step in 1..8 {
            let half = step / 2;
            for d in -half..=half {
                self.put(from + step, y + d, LINE, 255);
                self.put(to - step, y + d, LINE, 255);
            }
        }
    }

    /// A measure down from `from` to `to` at `x`, like [`Canvas::across`] turned.
    fn down(&mut self, from: i32, to: i32, x: i32) {
        for y in from..=to {
            self.put(x, y, LINE, 255);
        }
        for d in -TICK..=TICK {
            self.put(x + d, from, LINE, 255);
            self.put(x + d, to, LINE, 255);
        }
        for step in 1..8 {
            let half = step / 2;
            for d in -half..=half {
                self.put(x + d, from + step, LINE, 255);
                self.put(x + d, to - step, LINE, 255);
            }
        }
    }

    fn outline(&mut self, area: Area, color: [u8; 3]) {
        for x in area.left..area.left + area.width {
            self.put(x, area.top, color, 255);
            self.put(x, area.top + area.height - 1, color, 255);
        }
        for y in area.top..area.top + area.height {
            self.put(area.left, y, color, 255);
            self.put(area.left + area.width - 1, y, color, 255);
        }
    }

    /// A picture stretched over `area`, cut off at `clip`.
    fn blit(&mut self, picture: &Raster, area: Area, clip: Area) {
        if picture.width == 0 || picture.height == 0 || area.width == 0 || area.height == 0 {
            return;
        }
        let shown = area.intersect(clip);
        for y in shown.top..shown.top + shown.height {
            let source_y = ((y - area.top) as usize * picture.height / area.height as usize)
                .min(picture.height - 1);
            for x in shown.left..shown.left + shown.width {
                let source_x = ((x - area.left) as usize * picture.width / area.width as usize)
                    .min(picture.width - 1);
                let at = (source_y * picture.width + source_x) * 3;
                if let Some(&[red, green, blue]) = picture.rgb.get(at..at + 3) {
                    self.put(x, y, [red, green, blue], 255);
                }
            }
        }
    }
}

/// The picture of the sheet on view: the paper, the area the printer can reach and the pages
/// placed on it.
fn preview(
    dialog: &mut PrintDialog,
    shell: &mut Shell,
    sheets: &[Sheet],
    pictures: &mut Pictures,
) -> Raster {
    let (width, height) = (PREVIEW.0 as i32, PREVIEW.1 as i32);
    let mut canvas = Canvas::new(width, height);
    let fit = dialog.view_fit();
    let (paper_w, paper_h) = dialog.caps.paper;
    let whole = Area {
        left: 0,
        top: 0,
        width,
        height,
    };
    let paper = Area::of(fit.offset, 0.0, 0.0, paper_w, paper_h, fit.scale);
    canvas.outline(
        Area {
            left: 0,
            top: 0,
            width,
            height,
        },
        [214, 214, 214],
    );
    let right = paper.left + paper.width - 1;
    let bottom = paper.top + paper.height - 1;
    if dialog.zoom() <= 1.0 {
        canvas.across(paper.left, right, paper.top - DIMENSION_GAP);
        canvas.down(paper.top, bottom, paper.left - DIMENSION_GAP);
    }
    for (dx, dy, alpha) in [(3, 3, 40), (2, 2, 60), (1, 1, 90)] {
        canvas.fill(
            Area {
                left: paper.left + dx,
                top: paper.top + dy,
                ..paper
            },
            [0, 0, 0],
            alpha,
        );
    }
    canvas.fill(paper, [255, 255, 255], 255);
    canvas.outline(paper, [200, 200, 200]);
    let (x, y, w, h) = dialog.caps.printable;
    canvas.dotted(Area::of(fit.offset, x, y, w, h, fit.scale), [128, 128, 128]);
    if let Some(sheet) = sheets.get(dialog.sheet) {
        for placement in &sheet.placements {
            let (x, y, w, h) = placement.rect;
            let area = Area::of(fit.offset, x, y, w, h, fit.scale);
            let wanted = area.width.max(area.height).max(1) as u32;
            let made = dialog.picture_key(shell, placement, wanted);
            let picture = made.and_then(|made| {
                if let Some(kept) = pictures.get(&made) {
                    return kept.clone();
                }
                if pictures.len() >= KEPT {
                    pictures.clear();
                }
                let drawn = dialog.picture(shell, &made, placement).map(Rc::new);
                pictures.insert(made, drawn.clone());
                drawn
            });
            if let Some(picture) = picture {
                canvas.blit(&picture, area, paper.intersect(whole));
            } else {
                canvas.outline(area, [150, 150, 150]);
            }
        }
    }
    Raster {
        width: usize::try_from(width).unwrap_or(0),
        height: usize::try_from(height).unwrap_or(0),
        rgb: canvas.rgb,
    }
}

/// The paper's width and height written on the middle of their dimension lines.
fn measures(paper: (f64, f64)) -> Vec<Mark> {
    let fit = PreviewFit::of(paper);
    let (left, top) = (fit.offset.0.round(), fit.offset.1.round());
    let gap = DIMENSION_GAP as f32;
    vec![
        Mark {
            at: (left + fit.size.0 / 2.0, top - gap),
            text: fmt_mm(paper.0),
        },
        Mark {
            at: (left - gap, top + fit.size.1 / 2.0),
            text: fmt_mm(paper.1),
        },
    ]
}

// ---------------------------------------------------------------------- what is done

/// What the person did in the Print window. The dialog goes back to the controller unless the
/// window is done.
pub fn handle(ctl: &mut Controller, mut dialog: Box<PrintDialog>, event: Event) {
    let count = dialog.source.sizes.len().max(1);
    match event {
        Event::Select(Id::Printer, at) => {
            if let Some(name) = dialog.printers.get(at).cloned() {
                dialog.choose_printer(&name);
            }
        }
        Event::Press(Id::PrinterProperties) => dialog.properties(),
        Event::Select(Id::First, _) => dialog.form.range_mode = RangeMode::Range,
        Event::Select(Id::RangeMode, at) => {
            if let Some(mode) = [RangeMode::All, RangeMode::Current, RangeMode::Range].get(at) {
                dialog.form.range_mode = *mode;
            }
        }
        Event::Text(id @ (Id::First | Id::Last), text) => {
            if let Some(page) = number_of(&text) {
                let page = (page.round().max(1.0) as usize).clamp(1, count);
                if id == Id::First {
                    dialog.form.first = page;
                } else {
                    dialog.form.last = page;
                }
                dialog.range_edited(id == Id::First);
            }
        }
        Event::Select(Id::Subset, at) => {
            if let Some(subset) = [Subset::All, Subset::Odd, Subset::Even].get(at) {
                dialog.form.subset = *subset;
            }
        }
        Event::Check(Id::Reverse, on) => dialog.form.reverse = on,
        Event::Text(Id::Copies, text) => {
            if let Some(copies) = number_of(&text) {
                dialog.form.copies = (copies.round().max(1.0) as i32).clamp(1, 999);
            }
        }
        Event::Check(Id::Collate, on) => dialog.form.collate = on,
        Event::Select(Id::Scaling, at) => {
            if let Some(scaling) = scaling_at(at, dialog.form.scaling) {
                dialog.form.scaling = scaling;
            }
        }
        Event::Text(Id::Percent, text) => {
            if let Some(percent) = parse_percent(&text) {
                dialog.form.scaling = Scaling::Percent(percent);
            }
        }
        Event::Select(Id::Resolution, at) => {
            dialog.form.resolution = at.checked_sub(1).and_then(|at| IMAGE_DPIS.get(at)).copied();
        }
        Event::Select(Id::Arrange, at) => {
            if let Some(per_sheet) = ARRANGE.get(at) {
                dialog.form.per_sheet = *per_sheet;
            }
        }
        Event::Select(Id::RotatePages, at) => {
            if let Some(degrees) = ROTATIONS.get(at) {
                dialog.form.rotate = *degrees;
            }
        }
        Event::Check(Id::AutoRotate, on) => dialog.form.auto_rotate = on,
        Event::Check(Id::AutoCenter, on) => dialog.form.auto_center = on,
        Event::Text(id @ (Id::PositionX | Id::PositionY), text) => {
            if let Some(mm) = number_of(&text) {
                let mm = mm.clamp(0.0, 2000.0);
                if id == Id::PositionX {
                    dialog.form.position_mm.0 = mm;
                } else {
                    dialog.form.position_mm.1 = mm;
                }
            }
        }
        Event::Select(Id::PrintWhat, at) => dialog.form.annotations = at == 0,
        Event::Select(Id::Sheet, at) => {
            let sheets = dialog.begin_frame().sheets.len();
            if let Some(step) = [
                SheetStep::First,
                SheetStep::Previous,
                SheetStep::Next,
                SheetStep::Last,
            ]
            .get(at)
            {
                dialog.step(*step, sheets);
            }
        }
        Event::Select(Id::PreviewZoom, at) => {
            let now = (dialog.zoom() * 100.0).round() as u32;
            let mut zooms: Vec<u32> = ZOOMS.to_vec();
            if !zooms.contains(&now) {
                zooms.push(now);
                zooms.sort_unstable();
            }
            if let Some(percent) = zooms.get(at) {
                dialog.set_zoom(*percent as f32 / 100.0);
            }
        }
        Event::Click(Id::Sheet, x, y) => dialog.click_zoom((x, y)),
        Event::Zoom(Id::Sheet, notches) => {
            if notches.is_finite() {
                let zoom = dialog.zoom() * 1.15_f32.powf(notches.clamp(-4.0, 4.0));
                dialog.set_zoom(zoom);
            }
        }
        Event::Drag(Id::Sheet, dx, dy) => {
            if dialog.zoom() > 1.0 {
                dialog.pan_by((dx, dy));
            } else if dialog.page_is_free() {
                let scale = f64::from(PreviewFit::of(dialog.caps.paper).scale);
                let frame = dialog.begin_frame();
                if scale > 0.0 {
                    dialog.drag_by(
                        (f64::from(dx) / scale, f64::from(dy) / scale),
                        &frame.sheets,
                    );
                }
            }
        }
        Event::Ok => {
            let frame = dialog.begin_frame();
            let ended = if dialog.setup {
                Ended::Saved
            } else if dialog.print_refusal(&frame).is_some() {
                Ended::Open
            } else {
                dialog.request(&frame.sheets)
            };
            dialog.finish(&mut ctl.shell, &ended);
            match ended {
                Ended::Open => ctl.dialog = Some(Dialog::Print(dialog)),
                Ended::Saved => ctl.shell.say("The print settings were saved."),
                Ended::Print(request) => ctl.start_print(*request),
            }
            return;
        }
        Event::Cancel => return,
        _ => {}
    }
    ctl.dialog = Some(Dialog::Print(dialog));
}
