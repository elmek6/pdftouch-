//! Pictures of the window, drawn without a screen, to set beside the Python version's
//! (`docs/python-ekran/`). Same file names as there. They are written to `$PDFTOUCH_SHOTS` when
//! that is set, else to the temporary folder; the test fails only when a picture cannot be
//! made or a window does not open, never over how it looks (that is read by eye).

use std::path::{Path, PathBuf};

use pdftouch_ui::action::Action;
use pdftouch_ui::controller::{CloseTarget, Dialog};
use pdftouch_ui::dialogform::{self, Event};
use pdftouch_ui::pagedialog::PageKind;

use super::TestWindow;
use crate::Message;

/// A two-page PDF with a line of Helvetica text, made by hand.
fn sample_pdf() -> Vec<u8> {
    let content = "BT /F1 24 Tf 72 700 Td (Hello PDF Touch) Tj ET";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R \
         /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>"
            .to_owned(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", index + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn out_dir() -> PathBuf {
    let dir = std::env::var_os("PDFTOUCH_SHOTS")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("pdftouch-rust-ekran"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn shoot(window: &mut TestWindow, path: &Path) {
    window
        .picture()
        .write_png(path)
        .expect("the picture is written");
}

#[test]
fn the_window_is_drawn_without_a_screen() {
    let mut window = TestWindow::new(1280.0, 860.0);
    let dir = out_dir();
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, sample_pdf()).expect("the sample is written");

    shoot(&mut window, &dir.join("view_empty.png"));
    window.with(|ctl| ctl.open_files(vec![pdf.clone()]));
    assert!(window.app.ctl.shell.current().is_some(), "the sample opens");
    shoot(&mut window, &dir.join("view_main_window.png"));
    window.send(Message::Perform(Action::EditMode));
    shoot(&mut window, &dir.join("edit_main_window.png"));
    // the windows that open from a command alone (no file picker, no click on a page)
    let dialogs = [
        (Action::Print, "Print"),
        (Action::PrintSetup, "PrintSetup"),
        (Action::Settings, "Settings"),
        (Action::Shortcuts, "Shortcuts"),
        (Action::About, "About"),
        (Action::New, "New"),
        (Action::InsertPage, "InsertPage"),
        (Action::DeletePages, "DeletePages"),
        (Action::RotatePages, "RotatePages"),
        (Action::MovePage, "MovePage"),
        (Action::ExportPages, "ExportPages"),
        (Action::Layout, "Layout"),
    ];
    for (action, name) in dialogs {
        window.send(Message::Perform(action));
        assert!(window.app.dialogs.open(), "{name} opens");
        shoot(&mut window, &dir.join(format!("edit_dialog_{name}.png")));
        window.with(|ctl| dialogform::handle(ctl, Event::Cancel));
        assert!(!window.app.dialogs.open(), "{name} closes");
    }
    // Go To Page has no window: the page box of the status bar takes the keyboard
    window.send(Message::Perform(Action::GoToPage));
    assert!(!window.app.dialogs.open());
    shoot(&mut window, &dir.join("edit_dialog_GoToPage.png"));
    // Import Page(s) asks for a file first, so the sample is the file
    window.with(|ctl| {
        let source = ctl.shell.inspect_pdf(&pdf, "").expect("the sample is read");
        ctl.open_page_dialog(PageKind::Import(pdf.clone(), source));
    });
    shoot(&mut window, &dir.join("edit_dialog_ImportPages.png"));
    window.with(|ctl| dialogform::handle(ctl, Event::Cancel));
    window.send(Message::ToggleMenu(0));
    shoot(&mut window, &dir.join("edit_menu_File.png"));
    window.send(Message::CloseMenu);
    // the question that is not a form, asked about a document with a change
    window.send(Message::Perform(Action::RotateRight));
    window.with(|ctl| ctl.dialog = Some(Dialog::Unsaved(CloseTarget::Quit)));
    assert!(window.app.dialogs.open(), "the question opens");
    shoot(&mut window, &dir.join("edit_dialog_UnsavedChanges.png"));
}
