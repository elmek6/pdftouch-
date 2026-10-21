//! Printing without a person at the printer: the driver's settings as numbers, the pixels
//! made ready for GDI, the form and how it is kept, the Print window run frame by frame, and
//! a real job sent to "Microsoft Print to PDF" with a file for its output (never to a paper
//! printer). The parts that need `pdfium.dll` or that printer say so and pass without them.

use eframe::egui::{self, Rect, pos2, vec2};
use pdftouch_app::printdialog::{Ended, PrintDialog};
use pdftouch_app::printjob::{
    DevField, DevMode, PrintForm, PrintRequest, PrintRun, Raster, Scaling, Step, capped_scale,
    parse_percent,
};
use pdftouch_app::shell::{Position, Shell};
use pdftouch_app::store::Store;
use pdftouch_app::winprint;
use pdftouch_core::pagerange::PageSize;
use pdftouch_pdfium::Bitmap;
use pdftouch_print::{RangeMode, Scale, Subset, layout, select_pages, with_copies};

/// A `DEVMODEW`-sized block of zeros.
fn blank_mode() -> DevMode {
    DevMode::from_bytes(vec![0; 220]).expect("long enough")
}

#[test]
fn a_devmode_gives_only_the_fields_the_driver_set() {
    let mode = blank_mode();
    assert_eq!(mode.get(DevField::Orientation), None);
    let mode = mode
        .with(DevField::Orientation, 2)
        .with(DevField::Copies, 3);
    assert_eq!(mode.get(DevField::Orientation), Some(2));
    assert_eq!(mode.get(DevField::Copies), Some(3));
    assert_eq!(mode.get(DevField::Collate), None);
    assert_eq!(mode.get(DevField::PaperSize), None);
    // the bytes go back to the driver whole: only the field and its flag changed
    let again = mode.clone().with(DevField::Copies, 1);
    assert_eq!(again.get(DevField::Copies), Some(1));
    assert_eq!(again.get(DevField::Orientation), Some(2));
    assert_eq!(again.bytes().len(), 220);
}

#[test]
fn a_devmode_that_is_too_short_is_refused() {
    assert_eq!(DevMode::from_bytes(vec![0; 10]), None);
    assert_eq!(DevMode::from_bytes(Vec::new()), None);
}

/// A 2 by 3 picture whose pixel at (x, y) is `[x, y, 9]`, so any turn can be checked.
fn picture() -> Raster {
    let mut rgb = Vec::new();
    for y in 0..3u8 {
        for x in 0..2u8 {
            rgb.extend_from_slice(&[x, y, 9]);
        }
    }
    Raster {
        width: 2,
        height: 3,
        rgb,
    }
}

fn pixel(raster: &Raster, x: usize, y: usize) -> [u8; 3] {
    let at = (y * raster.width + x) * 3;
    [raster.rgb[at], raster.rgb[at + 1], raster.rgb[at + 2]]
}

#[test]
fn a_page_is_turned_clockwise() {
    let turned = picture().rotated(90);
    assert_eq!((turned.width, turned.height), (3, 2));
    // the old bottom-left corner (0, 2) is the new top-left corner
    assert_eq!(pixel(&turned, 0, 0), [0, 2, 9]);
    // the old top-left corner (0, 0) is the new top-right corner
    assert_eq!(pixel(&turned, 2, 0), [0, 0, 9]);

    let turned = picture().rotated(180);
    assert_eq!((turned.width, turned.height), (2, 3));
    assert_eq!(pixel(&turned, 0, 0), [1, 2, 9]);

    let turned = picture().rotated(270);
    assert_eq!((turned.width, turned.height), (3, 2));
    assert_eq!(pixel(&turned, 0, 0), [1, 0, 9]);
    assert_eq!(pixel(&turned, 2, 1), [0, 2, 9]);
}

#[test]
fn turns_add_up_and_a_full_turn_changes_nothing() {
    assert_eq!(picture().rotated(0), picture());
    assert_eq!(picture().rotated(360), picture());
    assert_eq!(picture().rotated(45), picture(), "an odd angle is no turn");
    assert_eq!(picture().rotated(90).rotated(270), picture());
    assert_eq!(picture().rotated(-90), picture().rotated(270));
    assert_eq!(picture().rotated(180).rotated(180), picture());
}

#[test]
fn gdi_gets_blue_green_red_with_rows_padded_to_four_bytes() {
    let dib = picture().dib();
    // 2 pixels of 3 bytes is 6 bytes, padded to 8; three rows
    assert_eq!(dib.len(), 8 * 3);
    assert_eq!(&dib[0..6], &[9, 0, 0, 9, 0, 1]);
    assert_eq!(&dib[6..8], &[0, 0], "the padding is empty");
    assert_eq!(&dib[8..14], &[9, 1, 0, 9, 1, 1]);
}

#[test]
fn a_bitmap_loses_the_padding_of_its_rows() {
    let bitmap = Bitmap {
        data: vec![1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0],
        width: 2,
        height: 2,
        stride: 8,
    };
    let raster = Raster::of(&bitmap);
    assert_eq!(raster.rgb, (1..=12).collect::<Vec<u8>>());
    // a bitmap shorter than it says is white where it is missing, not a crash
    let short = Bitmap {
        data: vec![1, 2, 3],
        width: 2,
        height: 2,
        stride: 6,
    };
    let raster = Raster::of(&short);
    assert_eq!(raster.rgb.len(), 12);
    assert!(raster.rgb[6..].iter().all(|byte| *byte == 255));
}

#[test]
fn a_page_is_never_asked_for_more_than_the_pixel_cap() {
    let a4 = (595.0, 842.0);
    assert!((capped_scale(1.0, a4) - 1.0).abs() < f64::EPSILON);
    let huge = capped_scale(40.0, a4);
    assert!(huge < 40.0);
    assert!(a4.0 * a4.1 * huge * huge <= pdftouch_app::printjob::MAX_PIXELS * 1.0001);
}

#[test]
fn a_typed_percentage_is_read_the_way_the_python_form_reads_it() {
    assert_eq!(parse_percent("137"), Some(137.0));
    assert_eq!(parse_percent("137%"), Some(137.0));
    assert_eq!(parse_percent(" 66,5 % "), Some(66.5));
    assert_eq!(parse_percent("0"), None);
    assert_eq!(parse_percent("1001"), None);
    assert_eq!(parse_percent("abc"), None);
    assert_eq!(parse_percent("inf"), None);
    assert_eq!(parse_percent(""), None);
}

#[test]
fn the_form_is_kept_and_found_again() {
    let mut store = Store::in_memory();
    let mut form = PrintForm::new(10);
    form.printer = "Some Printer".to_owned();
    form.subset = Subset::Odd;
    form.per_sheet = 4;
    form.rotate = 90;
    form.annotations = false;
    form.reverse = true;
    form.collate = false;
    form.auto_rotate = false;
    form.auto_center = false;
    form.position_mm = (12.5, 30.0);
    form.scaling = Scaling::Percent(137.5);
    form.keep(&mut store);

    let back = PrintForm::restored(&store, 10);
    assert_eq!(back.printer, "Some Printer");
    assert_eq!(back.subset, Subset::Odd);
    assert_eq!(back.per_sheet, 4);
    assert_eq!(back.rotate, 90);
    assert!(!back.annotations && back.reverse && !back.collate);
    assert!(!back.auto_rotate && !back.auto_center);
    assert_eq!(back.position_mm, (12.5, 30.0));
    assert_eq!(back.scaling, Scaling::Percent(137.5));
    // what is for one job only is not kept
    assert_eq!(back.range_mode, RangeMode::All);
    assert_eq!(back.copies, 1);
}

#[test]
fn the_named_scalings_are_stored_as_the_python_version_spells_them() {
    for (scaling, spelled) in [
        (Scaling::Fit, "FIT"),
        (Scaling::Actual, "NONE"),
        (Scaling::Shrink, "SHRINK"),
    ] {
        let mut store = Store::in_memory();
        let mut form = PrintForm::new(1);
        form.scaling = scaling;
        form.keep(&mut store);
        assert_eq!(
            store
                .text(pdftouch_settings::PrintSetting::PageScaling)
                .as_deref(),
            Some(spelled)
        );
        assert_eq!(PrintForm::restored(&store, 1).scaling, scaling);
    }
}

#[test]
fn settings_that_do_not_read_leave_the_form_as_it_was() {
    use pdftouch_settings::PrintSetting::{Arrange, PageScaling, PositionX, Rotate, Subset as Sub};
    let mut store = Store::in_memory();
    store.put_text(Arrange, "7");
    store.put_text(Rotate, "45");
    store.put_text(PositionX, "-3");
    store.put_text(PageScaling, "wide");
    store.put_text(Sub, "nonsense");
    let form = PrintForm::restored(&store, 5);
    let fresh = PrintForm::new(5);
    assert_eq!(form.per_sheet, fresh.per_sheet);
    assert_eq!(form.rotate, fresh.rotate);
    assert_eq!(form.position_mm, fresh.position_mm);
    assert_eq!(
        form.scaling,
        Scaling::Actual,
        "Actual Size unless chosen otherwise"
    );
    assert_eq!(form.subset, Subset::All);
}

#[test]
fn the_form_becomes_the_layout_options() {
    let mut form = PrintForm::new(8);
    form.range_mode = RangeMode::Range;
    form.first = 2;
    form.last = 7;
    form.subset = Subset::Even;
    form.copies = 2;
    form.scaling = Scaling::Percent(50.0);
    form.auto_center = false;
    form.position_mm = (25.4, 50.8);
    let options = form.options();
    assert_eq!(options.scaling, Scale::Zoom(0.5));
    assert_eq!(options.position, Some((72.0, 144.0)));
    assert_eq!(select_pages(8, 0, options), vec![1, 3, 5]);
    form.auto_center = true;
    assert_eq!(
        form.options().position,
        None,
        "centred pages have no position"
    );
    form.copies = 5000;
    assert_eq!(form.options().copies, 999, "a typed number cannot run away");
}

#[test]
fn copies_collate_into_whole_documents_or_stack_by_sheet() {
    let mut form = PrintForm::new(2);
    form.copies = 2;
    let sizes = [(595.0, 842.0); 2];
    let one = layout(&sizes, &[0, 1], (0.0, 0.0, 595.0, 842.0), form.options()).expect("layout");
    assert_eq!(one.len(), 2);
    let pages = |sheets: &[pdftouch_print::Sheet]| -> Vec<usize> {
        sheets
            .iter()
            .map(|sheet| sheet.placements[0].page)
            .collect()
    };
    assert_eq!(pages(&with_copies(&one, form.options())), vec![0, 1, 0, 1]);
    form.collate = false;
    assert_eq!(pages(&with_copies(&one, form.options())), vec![0, 0, 1, 1]);
}

/// A new document of `pages` A4 pages, the first with a blue square; `None` without PDFium.
fn shell_with(pages: usize) -> Option<Shell> {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    shell
        .current_mut()
        .expect("it is shown")
        .document
        .edit(0, |editor| editor.append(b"0 0 1 rg 100 100 200 200 re f"))
        .expect("the square is drawn");
    for _ in 1..pages {
        shell
            .insert_blank_page(Position::After, [0.0, 0.0, 595.28, 841.89], None)
            .expect("a page");
    }
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return None;
    }
    Some(shell)
}

#[test]
fn the_shell_tells_printing_the_size_of_every_page() {
    let Some(mut shell) = shell_with(3) else {
        return;
    };
    let source = shell.print_source().expect("a document is open");
    assert_eq!(source.sizes.len(), 3);
    assert_eq!(source.current, 2, "the inserted page was landed on");
    for (width, height) in &source.sizes {
        assert!((width - 595.28).abs() < 0.01 && (height - 841.89).abs() < 0.01);
    }
    let bitmap = shell.render_page(0, 0.5, true).expect("page 0 is drawn");
    assert!(bitmap.width > 0 && bitmap.height > 0);
    assert!(
        shell.render_page(9, 0.5, true).is_none(),
        "a page that is not there is not drawn"
    );
    assert_eq!(Shell::new().print_source(), None);
}

/// A printer that writes a file and shows no window: Windows' own PDF printer.
fn pdf_printer() -> Option<String> {
    let name = "Microsoft Print to PDF";
    winprint::printers()
        .into_iter()
        .find(|printer| printer == name)
        .or_else(|| {
            eprintln!("\"{name}\" yok, bu test atlandi");
            None
        })
}

#[test]
fn the_installed_printers_are_listed_and_know_their_paper() {
    let printers = winprint::printers();
    for name in &printers {
        assert!(!name.is_empty());
    }
    let Some(name) = pdf_printer() else {
        return;
    };
    let caps = winprint::caps(&name, None).expect("the printer answers");
    assert!(caps.paper.0 > 100.0 && caps.paper.1 > 100.0);
    let (x, y, width, height) = caps.printable;
    assert!(x >= 0.0 && y >= 0.0);
    assert!(x + width <= caps.paper.0 + 1.0 && y + height <= caps.paper.1 + 1.0);
    assert!(caps.dpi.0 >= 72.0);
    assert!(
        winprint::caps("No Such Printer", None).is_err(),
        "a printer that is not there is an error, not a crash"
    );
}

#[test]
fn a_job_is_printed_to_a_file() {
    let Some(name) = pdf_printer() else {
        return;
    };
    let Some(mut shell) = shell_with(2) else {
        return;
    };
    let source = shell.print_source().expect("a document is open");
    let caps = winprint::caps(&name, None).expect("the printer answers");
    let form = PrintForm::new(2);
    let options = form.options();
    let pages = select_pages(2, source.current, options);
    let sheets = layout(&source.sizes, &pages, caps.printable, options).expect("layout");
    assert_eq!(sheets.len(), 2);
    let request = PrintRequest {
        printer: name,
        mode: None,
        title: "PDF Touch+ test".to_owned(),
        sheets,
        sizes: source.sizes,
        annotations: true,
    };
    let folder = std::env::temp_dir().join("pdftouch-b6");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let out = folder.join("out.pdf");

    let mut run = Some(PrintRun::start(request, Some(&out)).expect("the job starts"));
    let mut printed = 0;
    let mut steps = 0;
    while let Some(current) = run.take() {
        steps += 1;
        assert!(steps < 20, "the job does not end");
        let (step, next) = current.step(&mut shell);
        match step {
            Step::More(done, total) => {
                assert_eq!((done, total), (steps, 2));
                run = next;
            }
            Step::Done(total) => printed = total,
            Step::Failed(error) => panic!("the job failed: {error}"),
        }
    }
    assert_eq!(printed, 2);
    let bytes = std::fs::read(&out).expect("the printer wrote the file");
    assert!(bytes.starts_with(b"%PDF"), "it is a PDF");
    assert!(bytes.len() > 1000);
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_job_given_up_prints_nothing() {
    let Some(name) = pdf_printer() else {
        return;
    };
    let request = PrintRequest {
        printer: name,
        mode: None,
        title: "never printed".to_owned(),
        sheets: Vec::new(),
        sizes: Vec::new(),
        annotations: true,
    };
    let folder = std::env::temp_dir().join("pdftouch-b6-cancel");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let out = folder.join("out.pdf");
    PrintRun::start(request, Some(&out))
        .expect("the job starts")
        .cancel();
    assert!(!out.exists() || std::fs::metadata(&out).map_or(true, |m| m.len() == 0));
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_printer_that_is_not_there_refuses_the_job() {
    let request = PrintRequest {
        printer: "No Such Printer".to_owned(),
        mode: None,
        title: "x".to_owned(),
        sheets: Vec::new(),
        sizes: Vec::new(),
        annotations: true,
    };
    assert!(PrintRun::start(request, None).is_err());
}

#[test]
fn the_print_window_shows_the_sheets_and_answers() {
    let Some(mut shell) = shell_with(3) else {
        return;
    };
    let mut dialog = PrintDialog::new(&mut shell, false).expect("a document is open");
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut frame = |dialog: &mut PrintDialog, shell: &mut Shell| {
        time += 0.05;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 800.0))),
            time: Some(time),
            ..egui::RawInput::default()
        };
        let mut ended = Ended::Open;
        let _ = ctx.run(input, |ctx| {
            ended = dialog.show(ctx, shell, egui::Color32::RED);
        });
        ended
    };
    for _ in 0..3 {
        assert!(matches!(frame(&mut dialog, &mut shell), Ended::Open));
    }
}

#[test]
fn print_setup_without_a_document_does_not_open() {
    let mut shell = Shell::new();
    assert!(PrintDialog::new(&mut shell, true).is_none());
}

#[test]
fn a_picture_at_actual_size_is_scaled_by_file_dpi_over_wanted_dpi() {
    let mut form = PrintForm::new(1);
    assert_eq!(form.options().scaling, Scale::None);

    form.file_dpi = Some(96.0);
    assert_eq!(form.options().scaling, Scale::None, "as in the file");

    form.resolution = Some(300.0);
    assert_eq!(form.options().scaling, Scale::Zoom(96.0 / 300.0));

    form.scaling = Scaling::Fit;
    assert_eq!(
        form.options().scaling,
        Scale::Fit,
        "only Actual Size uses it"
    );

    form.scaling = Scaling::Actual;
    form.file_dpi = None;
    assert_eq!(
        form.options().scaling,
        Scale::None,
        "a PDF has no resolution"
    );
}
