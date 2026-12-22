//! Filling in a form with the keyboard alone: the keys go through the widgets first, as in the
//! real window, and what no widget takes becomes the program's own message.

use iced::keyboard::{Key, Modifiers as Keys, key::Named};

use super::*;

/// A form of a text box, two check boxes, a box of several lines and a list, made by hand.
pub(super) fn form_pdf() -> Vec<u8> {
    let tick = "<< /Type /XObject /Subtype /Form /BBox [0 0 16 16] /Length 41 >>\nstream\n2 w 3 8 m 7 3 l 13 13 l S                \nendstream";
    let off =
        "<< /Type /XObject /Subtype /Form /BBox [0 0 16 16] /Length 1 >>\nstream\n \nendstream";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R 7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 9 0 R >> >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 400] /Annots [4 0 R 5 0 R 6 0 R 7 0 R 8 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Ff 2 /F 4 /Rect [40 340 240 360] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /AS /Off /F 4 /Rect [40 300 56 316] /AP << /N << /Yes 10 0 R /Off 11 0 R >> >> /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (news) /AS /Off /F 4 /Rect [80 300 96 316] /AP << /N << /Yes 10 0 R /Off 11 0 R >> >> /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (notes) /Ff 4096 /MaxLen 40 /F 4 /Rect [40 180 340 280] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (city) /Ff 131072 /Opt [(Berlin) (Ankara)] /F 4 /Rect [40 140 200 160] /P 3 0 R >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        tick,
        off,
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", index + 1).into_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
    for offset in offsets {
        out.extend(format!("{offset:010} 00000 n \n").into_bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .into_bytes(),
    );
    out
}

impl TestWindow {
    /// Press a key the way iced hands it on: to the widgets, then to the subscription.
    fn press(&mut self, key: Key, keys: Keys, text: Option<&str>) {
        use iced::keyboard::{Event, Location, key};
        // a widget learns that it is focused from a redraw
        let redraw = iced::Event::Window(iced::window::Event::RedrawRequested(
            iced::time::Instant::now(),
        ));
        let down = iced::Event::Keyboard(Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers: keys,
            text: text.map(Into::into),
            repeat: false,
        });
        let cache = std::mem::take(&mut self.cache);
        let mut interface =
            UserInterface::build(self.app.view(), self.app.window, cache, &mut self.renderer);
        let mut messages = Vec::new();
        let (_, statuses) = interface.update(
            &[redraw, down],
            iced::mouse::Cursor::Unavailable,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        self.cache = interface.into_cache();
        if statuses.last() != Some(&iced::event::Status::Captured) {
            messages.extend(crate::key_message(key.as_ref(), keys));
        }
        for message in messages {
            self.send(message);
        }
    }

    pub(super) fn named(&mut self, key: Named, keys: Keys) {
        let text = match key {
            Named::Space => Some(" "),
            Named::Enter => Some("\r"),
            Named::Tab => Some("\t"),
            _ => None,
        };
        self.press(Key::Named(key), keys, text);
    }

    pub(super) fn type_text(&mut self, text: &str) {
        for letter in text.chars() {
            if letter == ' ' {
                self.named(Named::Space, Keys::empty());
            } else {
                let letter = letter.to_string();
                self.press(
                    Key::Character(letter.as_str().into()),
                    Keys::empty(),
                    Some(&letter),
                );
            }
        }
    }

    fn field(&self, name: &str) -> String {
        let open = self.app.ctl.shell.current().expect("open");
        let fields = open.document.form_fields();
        let field = fields.into_iter().find(|field| field.name == name);
        field.expect("the field").value
    }
}

#[test]
fn a_form_is_filled_in_with_the_keyboard_alone() {
    let dir = std::env::var_os("PDFTOUCH_SHOTS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("pdftouch-rust-ekran"));
    std::fs::create_dir_all(&dir).expect("the folder");
    let pdf = dir.join("form.pdf");
    std::fs::write(&pdf, form_pdf()).expect("the form is written");
    let mut window = TestWindow::new(1000.0, 800.0);
    window.with(|ctl| ctl.open_files(vec![pdf]));
    let none = Keys::empty();

    window.named(Named::Tab, none);
    window.type_text("Ada L");
    window.named(Named::Tab, none);
    assert_eq!(window.field("name"), "Ada L", "Space is a letter here");
    window.named(Named::Space, none);
    assert_eq!(window.field("agree"), "Yes");
    window.named(Named::Tab, none);
    window.named(Named::Space, none);
    window.named(Named::Space, none);
    assert_eq!(window.field("news"), "", "ticked and cleared");

    window.named(Named::Tab, none);
    window.type_text("one");
    window.named(Named::Enter, none);
    window.type_text("two x");
    assert_eq!(window.field("notes"), "", "Enter only starts a line");
    let picture = window.picture();
    picture
        .write_png(&dir.join("form_filling.png"))
        .expect("the picture is written");
    window.named(Named::Enter, Keys::CTRL);
    assert_eq!(window.field("notes"), "one\ntwo x");
    assert!(window.app.ctl.shell.form_edit().is_none());

    // Escape drops what was typed; the box takes no more than its 40 characters
    window.with(|ctl| assert!(ctl.shell.form_click(100.0, 230.0)));
    window.type_text("zzz");
    window.named(Named::Escape, none);
    assert!(window.app.ctl.shell.form_edit().is_none());
    assert_eq!(window.field("notes"), "one\ntwo x");
    window.with(|ctl| assert!(ctl.shell.form_click(100.0, 230.0)));
    window.type_text(&"y".repeat(60));
    window.named(Named::Tab, none);
    assert_eq!(window.field("notes").chars().count(), 40);
    let edit = window.app.ctl.shell.form_edit().map(|edit| &edit.name);
    assert_eq!(edit.map(String::as_str), Some("city"));
    window.named(Named::Tab, Keys::SHIFT);
    window.named(Named::Escape, none);
    let picture = window.picture();
    picture
        .write_png(&dir.join("form_filled.png"))
        .expect("the picture is written");
}
