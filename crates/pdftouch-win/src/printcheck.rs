//! A real print job from the Print window's own answer, sent to "Microsoft Print to PDF" with a
//! file for its output in `target\tmp`. The test passes without `pdfium.dll` or without that
//! printer: it says so and does nothing else.

use std::path::{Path, PathBuf};

use pdftouch_core::pagerange::PageSize;
use pdftouch_ui::printdialog::{Ended, PrintDialog};
use pdftouch_ui::printjob::{PrintRun, Step};
use pdftouch_ui::shell::{Position, Shell};
use pdftouch_ui::winprint;

const PDF_PRINTER: &str = "Microsoft Print to PDF";

/// `target\tmp` next to the workspace's `target` folder.
fn output_folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join("tmp")
}

#[test]
fn the_print_window_answer_prints_two_sheets_to_a_pdf_file() {
    if !winprint::printers().iter().any(|name| name == PDF_PRINTER) {
        eprintln!("\"{PDF_PRINTER}\" yok, bu test atlandi");
        return;
    }
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    shell
        .current_mut()
        .expect("it is shown")
        .document
        .edit(0, |editor| editor.append(b"0 0 1 rg 100 100 200 200 re f"))
        .expect("the square is drawn");
    shell
        .insert_blank_page(Position::After, [0.0, 0.0, 595.28, 841.89], None)
        .expect("a second page");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return;
    }

    let mut dialog = PrintDialog::new(&mut shell, false).expect("a document is open");
    dialog.form.printer = PDF_PRINTER.to_owned();
    let frame = dialog.begin_frame();
    let request = match dialog.request(&frame.sheets) {
        Ended::Print(request) => request,
        _ => {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return;
        }
    };
    let total = request.sheets.len();
    assert_eq!(total, 2, "one sheet per page");

    let folder = output_folder();
    std::fs::create_dir_all(&folder).expect("target\\tmp can be made");
    let out = folder.join("pdftouch-w4b.pdf");
    let _ = std::fs::remove_file(&out);

    let mut run = Some(PrintRun::start(*request, Some(&out)).expect("the job starts"));
    let mut printed = 0;
    let mut steps = 0;
    while let Some(current) = run.take() {
        steps += 1;
        assert!(steps <= total + 1, "the job does not end");
        let (step, next) = current.step(&mut shell);
        match step {
            Step::More(done, all) => {
                assert_eq!((done, all), (steps, total));
                run = next;
            }
            Step::Done(sheets) => printed = sheets,
            Step::Failed(error) => panic!("the job failed: {error}"),
        }
    }
    assert_eq!(printed, total);
    let bytes = std::fs::read(&out).expect("the printer wrote the file");
    assert!(bytes.starts_with(b"%PDF"), "it is a PDF");
    assert!(bytes.len() > 1000);
}
