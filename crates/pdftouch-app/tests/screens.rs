//! Pictures of the window, drawn without a screen, to set beside the Python version's
//! (`docs/python-ekran/`). Same file names as there. They are written to
//! `$PDFTOUCH_SHOTS` when that is set, else to the build's temporary folder; the test fails only
//! when a picture cannot be made, never over how it looks (that is read by eye and by
//! `tools/`).

use std::path::{Path, PathBuf};
use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, WindowAdapter};
use slint::{PlatformError, Rgb8Pixel};

use pdftouch_app::action::Action;
use pdftouch_app::controller::{CloseTarget, Dialog};
use pdftouch_app::dialogform::{self, Event};
use pdftouch_app::pagedialog::PageKind;
use pdftouch_app::slintapp::Headless;

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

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
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("rust-ekran"));
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Draw the window as it is now and write it as a PNG.
fn shoot(window: &MinimalSoftwareWindow, size: (u32, u32), path: &Path) {
    let (width, height) = size;
    let mut pixels = vec![Rgb8Pixel::new(0, 0, 0); (width * height) as usize];
    window.request_redraw();
    let drawn = window.draw_if_needed(|renderer| {
        renderer.render(&mut pixels, width as usize);
    });
    assert!(drawn, "the window drew nothing");
    let mut raw = Vec::with_capacity(pixels.len() * 3);
    for pixel in &pixels {
        raw.extend_from_slice(&[pixel.r, pixel.g, pixel.b]);
    }
    let file = std::fs::File::create(path).expect("the picture's file is made");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("the PNG header is written");
    writer
        .write_image_data(&raw)
        .expect("the pixels are written");
}

#[test]
fn the_window_is_drawn_without_a_screen() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(Rc::clone(&window))))
        .expect("the platform is set once");
    let size = (1280u32, 860u32);
    let headless = Headless::new((size.0 as f32, size.1 as f32)).expect("the window is made");
    window.set_size(slint::PhysicalSize::new(size.0, size.1));
    headless.slint_window().show().expect("the window shows");

    let dir = out_dir();
    let pdf = dir.join("a.pdf");
    std::fs::write(&pdf, sample_pdf()).expect("the sample is written");

    shoot(&window, size, &dir.join("view_empty.png"));
    headless.with_controller(|ctl| ctl.open_files(vec![pdf.clone()]));
    shoot(&window, size, &dir.join("view_main_window.png"));
    headless.with_controller(|ctl| ctl.perform(Action::EditMode));
    shoot(&window, size, &dir.join("edit_main_window.png"));
    // the windows that open from a command alone (no file picker, no click on a page)
    let dialogs = [
        (Action::Print, "Print"),
        (Action::PrintSetup, "PrintSetup"),
        (Action::Settings, "Settings"),
        (Action::Shortcuts, "Shortcuts"),
        (Action::About, "About"),
        (Action::New, "New"),
        (Action::GoToPage, "GoToPage"),
        (Action::InsertPage, "InsertPage"),
        (Action::DeletePages, "DeletePages"),
        (Action::RotatePages, "RotatePages"),
        (Action::MovePage, "MovePage"),
        (Action::ExportPages, "ExportPages"),
        (Action::Layout, "Layout"),
    ];
    for (action, name) in dialogs {
        headless.with_controller(|ctl| ctl.perform(action));
        shoot(&window, size, &dir.join(format!("edit_dialog_{name}.png")));
        headless.with_controller(|ctl| dialogform::handle(ctl, Event::Cancel));
    }
    // Import Page(s) asks for a file first, so the sample is the file
    headless.with_controller(|ctl| {
        if let Ok(source) = ctl.shell.inspect_pdf(&pdf, "") {
            ctl.open_page_dialog(PageKind::Import(pdf.clone(), source));
        }
    });
    shoot(&window, size, &dir.join("edit_dialog_ImportPages.png"));
    headless.with_controller(|ctl| dialogform::handle(ctl, Event::Cancel));
    headless.open_menu(0, 12.0, 56.0);
    shoot(&window, size, &dir.join("edit_menu_File.png"));
    // the question that is not a form, asked about a document with a change
    headless.with_controller(|ctl| ctl.perform(Action::RotateRight));
    headless.with_controller(|ctl| ctl.dialog = Some(Dialog::Unsaved(CloseTarget::Quit)));
    shoot(&window, size, &dir.join("edit_dialog_UnsavedChanges.png"));
    headless.with_controller(|ctl| ctl.dialog = None);
}
