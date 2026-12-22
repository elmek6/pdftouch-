//! View mode's form filling, without a window: a click fills a check box, a click opens a
//! text box, typing and Enter write it, Tab goes on, Reset Form gives the first values back.
//! The form is written here byte by byte (this crate has no PDF writer of its own).

use std::path::PathBuf;

use pdftouch_core::pagerange::InfoField;
use pdftouch_pdf::FormValue;
use pdftouch_ui::shell::{Mode, Prop, Shell, Value};

/// A one-page form: `name` (text, max 8 characters, required), `zuzug` (a check box of two
/// widgets "nein" and "ja", default "nein") and `city` (text).
fn form_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 8 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R 6 0 R 7 0 R 8 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Ff 2 /MaxLen 8 /Rect [50 700 200 720] /P 3 0 R >>",
        "<< /FT /Btn /T (zuzug) /V /Off /DV /nein /Kids [6 0 R 7 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [50 600 64 614] /AP << /N << /nein 9 0 R /Off 9 0 R >> >> >>",
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [100 600 114 614] /AP << /N << /ja 9 0 R /Off 9 0 R >> >> >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (city) /Rect [50 500 200 520] /P 3 0 R >>",
        "<< /Length 5 >>\nstream\n0 0 m\nendstream",
    ];
    pdf_of(&objects)
}

/// The bytes of a file of these objects, the first one the catalog.
fn pdf_of(objects: &[&str]) -> Vec<u8> {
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

/// Two pages: `first` on page 1, `second` on page 2 and `both`, shown on each of them.
fn two_page_form() -> Vec<u8> {
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R 7 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [5 0 R 8 0 R] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [6 0 R 9 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (first) /Rect [50 700 200 720] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (second) /Rect [50 700 200 720] /P 4 0 R >>",
        "<< /FT /Tx /T (both) /Kids [8 0 R 9 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /Parent 7 0 R /Rect [50 500 200 520] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /Parent 7 0 R /Rect [50 500 200 520] /P 4 0 R >>",
    ])
}

/// A shell with the form open in View mode, from a file in the scratch folder of the test.
fn opened(name: &str) -> (Shell, PathBuf) {
    opened_with(name, form_pdf())
}

fn opened_with(name: &str, data: Vec<u8>) -> (Shell, PathBuf) {
    let folder = std::env::temp_dir().join("pdftouch-form-tests");
    std::fs::create_dir_all(&folder).expect("folder");
    let path = folder.join(format!("{name}.pdf"));
    std::fs::write(&path, data).expect("written");
    let mut shell = Shell::new();
    shell.open_with_password(&path, "").expect("opens");
    shell.set_mode(Mode::View);
    (shell, path)
}

fn value(shell: &Shell, field: &str) -> String {
    shell
        .current()
        .expect("open")
        .document
        .form_fields()
        .into_iter()
        .find(|f| f.name == field)
        .map(|f| f.value)
        .unwrap_or_default()
}

#[test]
fn the_form_is_noticed_and_its_fields_are_painted_in_view_mode_only() {
    let (mut shell, _path) = opened("noticed");
    assert!(shell.fillable());
    assert!(shell.highlight_fields());
    let spots = shell.form_spots(0);
    assert_eq!(
        spots.len(),
        4,
        "one text box, two check box widgets, one text box"
    );
    assert!(
        spots[0].required,
        "the empty required box gets the red edge"
    );
    shell.toggle_highlight_fields();
    assert!(shell.form_spots(0).is_empty());
    shell.toggle_highlight_fields();
    shell.set_mode(Mode::Edit);
    assert!(shell.form_spots(0).is_empty());
}

#[test]
fn a_click_ticks_the_widget_clicked_and_a_second_click_clears_it() {
    let (mut shell, _path) = opened("ticks");
    assert!(shell.form_click(107.0, 607.0), "the \"ja\" box");
    assert_eq!(value(&shell, "zuzug"), "ja");
    assert!(shell.form_click(57.0, 607.0), "the \"nein\" box");
    assert_eq!(value(&shell, "zuzug"), "nein");
    assert!(shell.form_click(57.0, 607.0));
    assert_eq!(value(&shell, "zuzug"), "");
    assert!(!shell.form_click(300.0, 300.0), "beside every field");
}

#[test]
fn a_text_box_opens_takes_typing_and_is_written_on_enter_then_tab_goes_on() {
    let (mut shell, _path) = opened("typing");
    assert!(shell.form_click(100.0, 710.0));
    assert_eq!(
        shell.form_edit().map(|edit| edit.name.as_str()),
        Some("name")
    );
    shell.form_type("Ada Lovelace".to_owned());
    assert_eq!(
        shell.form_edit().map(|edit| edit.draft.as_str()),
        Some("Ada Love"),
        "cut to /MaxLen"
    );
    shell.form_step(false);
    assert_eq!(value(&shell, "name"), "Ada Love");
    // the two boxes of "zuzug" come before "city"
    shell.form_step(false);
    shell.form_step(false);
    assert_eq!(
        shell.form_edit().map(|edit| edit.name.as_str()),
        Some("city")
    );
    shell.form_type("Berlin".to_owned());
    shell.form_commit();
    assert_eq!(value(&shell, "city"), "Berlin");
    assert!(shell.form_edit().is_none());
    // Escape drops what was typed
    shell.form_click(100.0, 510.0);
    shell.form_type("Paris".to_owned());
    assert!(shell.form_cancel());
    assert_eq!(value(&shell, "city"), "Berlin");
    // one undo step per field
    let _ = shell.undo();
    assert_eq!(value(&shell, "city"), "");
}

#[test]
fn reset_form_gives_the_first_values_back_as_one_step() {
    let (mut shell, _path) = opened("reset");
    shell.form_click(107.0, 607.0);
    shell.form_click(100.0, 510.0);
    shell.form_type("Köln".to_owned());
    shell.form_commit();
    let said = shell.reset_form().expect("reset");
    assert!(said.contains('2'), "{said}");
    assert_eq!(value(&shell, "zuzug"), "nein", "its /DV");
    assert_eq!(value(&shell, "city"), "");
    let _ = shell.undo();
    assert_eq!(value(&shell, "city"), "Köln");
    assert_eq!(value(&shell, "zuzug"), "ja");
}

fn page(shell: &Shell) -> usize {
    shell.current().expect("open").page
}

/// Fill the text box at this height of the page shown.
fn type_at(shell: &mut Shell, y: f64, text: &str) {
    assert!(shell.form_click(100.0, y));
    shell.form_type(text.to_owned());
    shell.form_commit();
}

#[test]
fn undo_and_redo_of_a_fill_show_the_page_of_the_field() {
    let (mut shell, _path) = opened_with("undo-page", two_page_form());
    shell.go_page(1);
    type_at(&mut shell, 710.0, "Ada");
    shell.go_page(0);
    let _ = shell.undo();
    assert_eq!((page(&shell), value(&shell, "second")), (1, String::new()));
    shell.go_page(0);
    let _ = shell.redo();
    assert_eq!((page(&shell), value(&shell, "second").as_str()), (1, "Ada"));
    // a field that is on both pages: the page it was filled in on
    type_at(&mut shell, 510.0, "Berlin");
    shell.go_page(0);
    let _ = shell.undo();
    assert_eq!(page(&shell), 1);
}

#[test]
fn undo_of_a_form_reset_or_of_document_information_stays_on_the_page() {
    let (mut shell, _path) = opened_with("undo-stays", two_page_form());
    type_at(&mut shell, 710.0, "Ada");
    shell.reset_form().expect("reset");
    shell.go_page(1);
    let _ = shell.undo();
    assert_eq!((page(&shell), value(&shell, "first").as_str()), (1, "Ada"));
    let _ = shell.redo();
    assert_eq!((page(&shell), value(&shell, "first").as_str()), (1, ""));

    shell.set_mode(Mode::Edit);
    shell
        .set_property(
            Prop::Info(InfoField::Title),
            Value::Text("Title".to_owned()),
        )
        .expect("set");
    let _ = shell.undo();
    assert_eq!(page(&shell), 1);
    let _ = shell.redo();
    assert_eq!(page(&shell), 1);
}

/// The field and box that have the keyboard.
fn focus(shell: &Shell) -> Option<(String, usize)> {
    shell
        .form_edit()
        .map(|edit| (edit.name.clone(), edit.widget))
}

#[test]
fn tab_stops_at_every_check_box_and_space_ticks_it() {
    let (mut shell, _path) = opened("space");
    let stop = |name: &str, at: usize| Some((name.to_owned(), at));
    assert!(!shell.form_toggle(), "nothing has the keyboard");
    for wanted in [
        stop("name", 0),
        stop("zuzug", 0),
        stop("zuzug", 1),
        stop("city", 0),
        stop("name", 0),
    ] {
        shell.form_step(false);
        assert_eq!(focus(&shell), wanted);
    }
    assert!(!shell.form_toggle(), "Space is a letter in a text box");
    shell.form_step(true);
    shell.form_step(true);
    assert_eq!(focus(&shell), stop("zuzug", 1));
    assert_eq!(value(&shell, "zuzug"), "", "passing by fills nothing");
    assert!(shell.form_toggle());
    assert_eq!(value(&shell, "zuzug"), "ja");
    assert_eq!(focus(&shell), stop("zuzug", 1), "it keeps the keyboard");
    let spots = shell.form_spots(0);
    assert_eq!(spots.iter().filter(|spot| spot.focused).count(), 1);
    assert!(shell.form_toggle());
    assert_eq!(value(&shell, "zuzug"), "", "ticked off again");
    shell.form_step(true);
    assert!(shell.form_toggle());
    assert_eq!(value(&shell, "zuzug"), "nein");
    // one undo step for each time, none for passing by
    let _ = shell.undo();
    assert_eq!(value(&shell, "zuzug"), "");
    // Tab goes on from a box that was clicked, and Escape lets go of it
    shell.form_click(107.0, 607.0);
    assert_eq!(value(&shell, "zuzug"), "ja");
    shell.form_step(false);
    assert_eq!(focus(&shell), stop("city", 0));
    shell.form_step(true);
    assert!(shell.form_cancel());
    assert_eq!(value(&shell, "zuzug"), "ja");
}

#[test]
fn a_box_of_several_lines_keeps_its_lines_and_is_not_written_unchanged() {
    let data = pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [4 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (notes) /Ff 4096 /V (one\\rtwo) /Rect [50 600 300 700] /P 3 0 R >>",
    ]);
    let (mut shell, _path) = opened_with("lines", data);
    shell.form_click(100.0, 650.0);
    let edit = shell.form_edit().expect("open");
    assert!(edit.multiline);
    assert_eq!(edit.draft, "one\ntwo");
    shell.form_commit();
    let document = &shell.current().expect("open").document;
    assert!(!document.can_undo(), "looking at it changes nothing");
    shell.form_click(100.0, 650.0);
    shell.form_type("one\r\ntwo\nthree".to_owned());
    shell.form_commit();
    assert_eq!(value(&shell, "notes"), "one\ntwo\nthree");
}

/// A page (turned by `/Rotate`) with a filled text box, a ticked box and a list.
fn list_form(rotate: u16) -> Vec<u8> {
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /Rotate {rotate} /MediaBox [0 0 300 200] /Annots [4 0 R 5 0 R 6 0 R] >>"
    );
    pdf_of(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R] /NeedAppearances true /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 8 0 R >> >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &page,
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /F 4 /Rect [20 150 140 170] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Yes /AS /Yes /F 4 /Rect [20 110 36 126] /AP << /N << /Yes 7 0 R >> >> /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (city) /Ff 131072 /V (b) /Opt [[(b) (Berlin)] [(a) (Ankara)]] /F 4 /Rect [20 60 180 80] /P 3 0 R >>",
        "<< /Type /XObject /Subtype /Form /BBox [0 0 16 16] /Length 15 >>\nstream\n3 3 10 10 re f \nendstream",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
    ])
}

#[test]
fn a_list_goes_on_paper_without_its_arrow_button() {
    for rotate in [0, 90] {
        let (mut shell, _) = opened_with(&format!("paper-{rotate}"), list_form(rotate));
        shell
            .current_mut()
            .expect("open")
            .document
            .fill_form(&[("name".to_owned(), FormValue::Text("Ada".to_owned()))])
            .expect("filled");
        // without pdfium.dll there is no picture at all
        let Some(screen) = shell.render_page(0, 2.0, true) else {
            return;
        };
        let paper = shell.render_for_paper(0, 2.0, true).expect("drawn");
        assert_eq!((screen.width, screen.height), (paper.width, paper.height));
        let dark = |bitmap: &pdftouch_pdfium::Bitmap, area: [usize; 4]| {
            let [left, top, right, bottom] = area;
            (top..bottom)
                .flat_map(|y| (left..right).map(move |x| (x, y)))
                .filter(|(x, y)| bitmap.data[y * bitmap.stride + x * 3 + 1] < 128)
                .count()
        };
        // page points (bottom-left origin) to pixels, the page turned as `/Rotate` says
        let place = |[l, b, r, t]: [usize; 4]| {
            if rotate == 0 {
                [l * 2, (200 - t) * 2, r * 2, (200 - b) * 2]
            } else {
                [b * 2, l * 2, t * 2, r * 2]
            }
        };
        let arrow = place([165, 60, 181, 80]);
        assert!(dark(&screen, arrow) > 0, "{rotate}: the screen shows it");
        assert_eq!(dark(&paper, arrow), 0, "{rotate}: paper does not");
        for field in [[20, 150, 140, 170], [20, 110, 36, 126], [20, 60, 164, 80]] {
            let (on_screen, on_paper) = (dark(&screen, place(field)), dark(&paper, place(field)));
            assert!(on_screen > 20, "{rotate} {field:?}: {on_screen}");
            assert!(
                on_screen.abs_diff(on_paper) * 10 <= on_screen,
                "{rotate} {field:?}: {on_screen} on screen, {on_paper} on paper"
            );
        }
    }
}
