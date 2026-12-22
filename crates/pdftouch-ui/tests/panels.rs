//! The property list and the page thumbnails without the window: what the rows say, what an
//! edit of a row does, and the thumbnails' arithmetic. A page has to be drawn before an object
//! on it can be selected, so most of these need `pdfium.dll`; without it they say so and pass.

use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::Point;
use pdftouch_core::matrix::Matrix;
use pdftouch_core::pagerange::{InfoField, PageSize};
use pdftouch_ui::shell::{
    Edit, Group, NewText, Prop, Row, Shell, TextStyle, Value, geometry_change, group_origin,
};
use pdftouch_ui::thumbs;

#[path = "../../pdftouch-core/tests/support/ttf.rs"]
mod ttf;

/// A new document with the text "AB" (object 0); `None` without PDFium.
fn with_text() -> Option<Shell> {
    let folder = std::env::temp_dir().join("pdftouch-b3-text");
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    std::fs::write(folder.join("test.ttf"), ttf::ttf(&ttf::Builder::default())).expect("font");
    let mut shell = Shell::new();
    shell.set_font_folder(&folder);
    shell.new_document(PageSize::A4).expect("a new document");
    let face = shell.default_face();
    let new = NewText {
        text: "AB".to_owned(),
        style: TextStyle {
            face,
            size: 20.0,
            color: Rgb::new(0.0, 1.0, 0.0),
        },
    };
    shell
        .add_text(Point::new(100.0, 600.0), &new)
        .expect("the text is added");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return None;
    }
    Some(shell)
}

/// A new A4 document with a blue square (0) and a red rectangle (1); `None` without PDFium.
fn staged() -> Option<Shell> {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    shell
        .current_mut()
        .expect("it is shown")
        .document
        .edit(0, |editor| {
            editor.append(b"0 0 1 rg 100 100 50 50 re f 1 0 0 rg 300 300 80 40 re f")
        })
        .expect("the rectangles are drawn");
    if !shell.editable() {
        eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
        return None;
    }
    Some(shell)
}

fn row(groups: &[Group], prop: Prop) -> &Row {
    groups
        .iter()
        .flat_map(|group| &group.rows)
        .find(|row| row.prop == Some(prop))
        .unwrap_or_else(|| panic!("no row for {prop:?}"))
}

fn number(groups: &[Group], prop: Prop) -> f64 {
    match &row(groups, prop).value {
        Some(Value::Number(number)) => *number,
        other => panic!("{prop:?} holds {other:?}"),
    }
}

// ---------------------------------------------------------------- the thumbnails' arithmetic

#[test]
fn the_longest_side_of_a_thumbnail_is_96_pixels() {
    let a4 = thumbs::fit(595.0, 842.0);
    assert_eq!((a4.width, a4.height), (68, 96));
    let wide = thumbs::fit(842.0, 595.0);
    assert_eq!((wide.width, wide.height), (96, 68));
    assert!((a4.scale - 96.0 / 842.0).abs() < 1e-12);
}

#[test]
fn a_thumbnail_is_never_empty_and_a_page_without_size_is_square() {
    let thin = thumbs::fit(1.0, 1000.0);
    assert_eq!((thin.width, thin.height), (1, 96));
    for bad in [
        (0.0, 0.0),
        (-5.0, 3.0),
        (f64::NAN, 10.0),
        (f64::INFINITY, 1.0),
    ] {
        let fit = thumbs::fit(bad.0, bad.1);
        assert_eq!((fit.width, fit.height), (96, 96), "{bad:?}");
    }
}

#[test]
fn the_cells_in_view_are_counted_with_the_partly_shown_ones() {
    let row = 100.0;
    assert_eq!(thumbs::visible_rows(10, row, 0.0, 250.0), 0..3);
    assert_eq!(thumbs::visible_rows(10, row, 150.0, 250.0), 1..4);
    assert_eq!(thumbs::visible_rows(10, row, 900.0, 250.0), 9..10);
    assert_eq!(thumbs::visible_rows(2, row, 0.0, 250.0), 0..2);
    assert_eq!(thumbs::visible_rows(0, row, 0.0, 250.0), 0..0);
    assert_eq!(thumbs::visible_rows(10, row, -40.0, 100.0), 0..1);
    assert_eq!(thumbs::visible_rows(10, row, 5.0, 0.0), 0..0);
}

#[test]
fn a_page_out_of_view_is_scrolled_to_and_one_in_view_is_left_alone() {
    let row = 100.0;
    assert_eq!(thumbs::offset_to_show(1, row, 0.0, 250.0), None);
    assert_eq!(thumbs::offset_to_show(5, row, 0.0, 250.0), Some(350.0));
    assert_eq!(thumbs::offset_to_show(0, row, 300.0, 250.0), Some(0.0));
    assert_eq!(thumbs::offset_to_show(2, row, 150.0, 250.0), None);
}

// ---------------------------------------------------------------- geometry

#[test]
fn moving_is_a_translation_and_changing_nothing_is_nothing() {
    let placed = Matrix::new(50.0, 0.0, 0.0, 50.0, 100.0, 100.0);
    let moved = geometry_change(placed, Prop::X, 130.0).expect("fine");
    assert_eq!(moved, Some(Matrix::translate(30.0, 0.0)));
    assert_eq!(geometry_change(placed, Prop::X, 100.0), Ok(None));
}

#[test]
fn a_scale_of_zero_and_a_skew_of_ninety_degrees_are_refused() {
    let placed = Matrix::new(50.0, 0.0, 0.0, 50.0, 100.0, 100.0);
    assert!(geometry_change(placed, Prop::ScaleX, 0.0).is_err());
    assert!(geometry_change(placed, Prop::Shear, 90.0).is_err());
    assert!(geometry_change(placed, Prop::Shear, -270.0).is_err());
    assert!(geometry_change(placed, Prop::Rotate, f64::NAN).is_err());
    let flat = Matrix::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    assert!(geometry_change(flat, Prop::Rotate, 5.0).is_err());
}

#[test]
fn a_rotation_carries_the_placement_to_the_rotated_one() {
    let placed = Matrix::new(50.0, 0.0, 0.0, 50.0, 100.0, 100.0);
    let by = geometry_change(placed, Prop::Rotate, 90.0)
        .expect("fine")
        .expect("it changes");
    let parts = placed.then(by).decompose();
    assert!((parts.rotate - 90.0).abs() < 1e-9);
    assert!((parts.x - 100.0).abs() < 1e-9 && (parts.y - 100.0).abs() < 1e-9);
    assert!((parts.scale_x - 50.0).abs() < 1e-9);
}

#[test]
fn the_box_around_several_objects_starts_at_its_lower_left_corner() {
    let bounds = [[10.0, 20.0, 30.0, 40.0], [5.0, 50.0, 6.0, 60.0]];
    assert_eq!(group_origin(&bounds, &[0, 1]), Some((5.0, 20.0)));
    assert_eq!(group_origin(&bounds, &[1]), Some((5.0, 50.0)));
    assert_eq!(group_origin(&bounds, &[]), None);
    assert_eq!(group_origin(&bounds, &[9]), None);
}

// ---------------------------------------------------------------- the rows

#[test]
fn the_document_group_names_the_version_and_whether_it_was_encrypted() {
    let mut shell = Shell::new();
    shell.new_document(PageSize::A4).expect("a new document");
    let groups = shell.properties();
    let shown = |label: &str| {
        groups
            .iter()
            .flat_map(|group| &group.rows)
            .find(|row| row.label == label)
            .map(|row| row.shown.clone())
    };
    let version = shown("PDF version").expect("a version row");
    assert!(
        version.starts_with("1.") || version.starts_with("2."),
        "{version}"
    );
    assert_eq!(shown("Encrypted").as_deref(), Some("No"));
}

#[test]
fn with_nothing_selected_the_document_and_the_page_are_shown() {
    let Some(mut shell) = staged() else { return };
    let groups = shell.properties();
    let titles: Vec<&str> = groups.iter().map(|group| group.title).collect();
    assert_eq!(titles, ["Document", "Page"]);
    assert!((number(&groups, Prop::PageWidth) - 210.0).abs() < 0.11);
    assert!((number(&groups, Prop::PageHeight) - 297.0).abs() < 0.11);
    assert_eq!(number(&groups, Prop::PageRotation), 0.0);
    assert_eq!(row(&groups, Prop::PageRotation).edit, Some(Edit::Rotation));
    assert_eq!(
        row(&groups, Prop::Info(InfoField::Title)).edit,
        Some(Edit::Text)
    );
}

#[test]
fn one_object_shows_its_position_and_look() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0]);
    let groups = shell.properties();
    let titles: Vec<&str> = groups.iter().map(|group| group.title).collect();
    assert_eq!(titles, ["Object", "Position and transform", "Appearance"]);
    // a rectangle drawn with `re` carries its place in the path, not in the matrix
    assert_eq!(number(&groups, Prop::X), 0.0);
    assert_eq!(number(&groups, Prop::Y), 0.0);
    assert_eq!(number(&groups, Prop::ScaleX), 100.0);
    assert_eq!(number(&groups, Prop::Opacity), 100.0);
    assert_eq!(row(&groups, Prop::Fill).edit, Some(Edit::Color));
    assert_eq!(row(&groups, Prop::Fill).shown, "R:0  G:0  B:255");
    assert!(row(&groups, Prop::Fill).swatch.is_some());
    assert!(
        groups
            .iter()
            .flat_map(|group| &group.rows)
            .any(|row| row.label == "Painting" && row.shown == "Fill")
    );
}

#[test]
fn several_objects_show_what_they_share_and_a_mixed_colour_says_so() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0, 1]);
    let groups = shell.properties();
    let titles: Vec<&str> = groups.iter().map(|group| group.title).collect();
    assert_eq!(titles, ["Selection"]);
    let shown = |label: &str| {
        groups[0]
            .rows
            .iter()
            .find(|row| row.label == label)
            .map(|row| row.shown.clone())
            .unwrap_or_default()
    };
    assert_eq!(shown("Objects selected"), "2");
    assert_eq!(shown("Objects type"), "Path (drawing)");
    assert_eq!(shown("Fill color"), "Mixed");
    assert!((number(&groups, Prop::GroupX) - 100.0).abs() < 0.01);
    assert!((number(&groups, Prop::GroupY) - 100.0).abs() < 0.01);
}

// ---------------------------------------------------------------- editing a row

/// The content of the page, and how many clips each object is drawn under.
fn content_and_clips(shell: &mut Shell) -> (Vec<u8>, Vec<usize>) {
    let open = shell.current_mut().expect("it is shown");
    let editor = open.document.editor(0).expect("the page");
    let objects = editor.objects().iter();
    let clips = objects.map(|object| object.state.clips.len()).collect();
    (editor.data().to_vec(), clips)
}

#[test]
fn every_way_of_moving_an_object_takes_it_out_of_its_clip_in_one_undo_step() {
    let Some(mut shell) = staged() else { return };
    let open = shell.current_mut().expect("it is shown");
    // objects 2 and 3 share a clip that frames them; object 4 lies over them
    open.document
        .edit(0, |editor| {
            editor.append(
                b"q 400 400 60 60 re W n 410 410 20 20 re f 420 420 20 20 re f Q 0 0 9 9 re f",
            )
        })
        .expect("drawn");
    let before = content_and_clips(&mut shell);
    assert_eq!(before.1, [0, 0, 1, 1, 0]);

    type Change = fn(&mut Shell) -> Result<String, String>;
    let changes: [(&str, &[usize], Change); 7] = [
        ("drag", &[2], |shell| shell.move_selection(100.0, 0.0)),
        ("resize", &[2], |shell| {
            shell.resize_object(2, Matrix::new(5.0, 0.0, 0.0, 5.0, -1640.0, -1640.0))
        }),
        ("x", &[2], |shell| {
            shell.set_property(Prop::X, Value::Number(100.0))
        }),
        ("y", &[2], |shell| {
            shell.set_property(Prop::Y, Value::Number(100.0))
        }),
        ("rotate", &[2], |shell| {
            shell.set_property(Prop::Rotate, Value::Number(30.0))
        }),
        ("scale", &[2], |shell| {
            shell.set_property(Prop::ScaleX, Value::Number(300.0))
        }),
        ("group x", &[2, 3], |shell| {
            shell.set_property(Prop::GroupX, Value::Number(100.0))
        }),
    ];
    for (name, selected, change) in changes {
        shell.select(selected);
        change(&mut shell).unwrap_or_else(|error| panic!("{name}: {error}"));
        let mut clips = before.1.clone();
        for &index in selected {
            clips[index] = 0;
        }
        assert_eq!(content_and_clips(&mut shell).1, clips, "{name}");
        assert_eq!(shell.selection(), selected, "{name}");
        assert!(shell.editable(), "{name}: the order is still PDFium's");
        shell.undo().expect("undone");
        assert_eq!(content_and_clips(&mut shell), before, "{name}: one step");
    }
}

#[test]
fn a_position_typed_in_a_row_moves_the_object_as_one_undo_step() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0]);
    shell
        .set_property(Prop::X, Value::Number(30.0))
        .expect("moved");
    assert!((number(&shell.properties(), Prop::X) - 30.0).abs() < 1e-6);
    shell.undo().expect("undone");
    shell.select(&[0]);
    assert_eq!(number(&shell.properties(), Prop::X), 0.0);
}

#[test]
fn the_same_value_is_not_an_undo_step() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0]);
    let before = shell.current().expect("open").document.version();
    let said = shell
        .set_property(Prop::X, Value::Number(0.0))
        .expect("fine");
    assert_eq!(said, "Nothing changed.");
    assert_eq!(shell.current().expect("open").document.version(), before);
}

#[test]
fn an_opacity_and_a_line_width_are_written_to_the_page() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0]);
    shell
        .set_property(Prop::Opacity, Value::Number(40.0))
        .expect("opacity");
    shell.select(&[0]);
    assert!((number(&shell.properties(), Prop::Opacity) - 40.0).abs() < 1e-6);
    shell
        .set_property(Prop::LineWidth, Value::Number(3.0))
        .expect("width");
    shell.select(&[0]);
    assert!((number(&shell.properties(), Prop::LineWidth) - 3.0).abs() < 1e-6);
}

#[test]
fn a_group_is_moved_by_its_corner() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0, 1]);
    shell
        .set_property(Prop::GroupY, Value::Number(200.0))
        .expect("moved");
    shell.select(&[0, 1]);
    assert!((number(&shell.properties(), Prop::GroupY) - 200.0).abs() < 0.01);
}

#[test]
fn a_group_is_turned_together_about_its_centre() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0, 1]);
    let before = shell.current().expect("open").document.version();
    shell
        .set_property(Prop::GroupRotate, Value::Number(360.0))
        .expect("a full turn is nothing");
    assert_eq!(shell.current().expect("open").document.version(), before);
    shell
        .set_property(Prop::GroupRotate, Value::Number(90.0))
        .expect("turned");
    assert_ne!(shell.current().expect("open").document.version(), before);
    assert_eq!(shell.selection().len(), 2, "the objects stay selected");
    assert_eq!(shell.undo().expect("one undo step"), "Undone.");
}

#[test]
fn nonsense_is_refused_with_a_sentence_and_changes_nothing() {
    let Some(mut shell) = staged() else { return };
    shell.select(&[0]);
    let before = shell.current().expect("open").document.version();
    for (prop, value) in [
        (Prop::X, Value::Number(f64::NAN)),
        (Prop::X, Value::Text("12".to_owned())),
        (Prop::ScaleX, Value::Number(0.0)),
        (Prop::Shear, Value::Number(90.0)),
        (Prop::Fill, Value::Number(1.0)),
        (Prop::PageWidth, Value::Number(0.5)),
    ] {
        let outcome = shell.set_property(prop, value.clone());
        assert!(outcome.is_err(), "{prop:?} {value:?}: {outcome:?}");
    }
    assert_eq!(shell.current().expect("open").document.version(), before);
}

#[test]
fn the_page_is_rotated_and_resized_and_the_title_is_kept() {
    let Some(mut shell) = staged() else { return };
    shell
        .set_property(Prop::PageRotation, Value::Number(90.0))
        .expect("rotated");
    let groups = shell.properties();
    assert_eq!(number(&groups, Prop::PageRotation), 90.0);
    assert!((number(&groups, Prop::PageWidth) - 297.0).abs() < 0.11);
    shell
        .set_property(Prop::PageWidth, Value::Number(100.0))
        .expect("resized");
    assert!((number(&shell.properties(), Prop::PageWidth) - 100.0).abs() < 0.11);
    shell
        .set_property(
            Prop::Info(InfoField::Title),
            Value::Text("Hello".to_owned()),
        )
        .expect("titled");
    assert_eq!(
        row(&shell.properties(), Prop::Info(InfoField::Title)).shown,
        "Hello"
    );
}

#[test]
fn a_text_object_shows_its_text_and_takes_a_new_one_and_a_new_size() {
    let Some(mut shell) = with_text() else { return };
    shell.select(&[0]);
    let groups = shell.properties();
    assert!(groups.iter().any(|group| group.title == "Text"));
    assert_eq!(
        row(&groups, Prop::Text).value,
        Some(Value::Text("AB".to_owned()))
    );
    assert_eq!(number(&groups, Prop::FontSize), 20.0);
    assert_eq!(row(&groups, Prop::RenderMode).shown, "0 - Fill");
    shell
        .set_property(Prop::FontSize, Value::Number(30.0))
        .expect("resized");
    shell
        .set_property(Prop::Text, Value::Text("BA".to_owned()))
        .expect("retyped");
    shell.select(&[0]);
    let groups = shell.properties();
    assert_eq!(number(&groups, Prop::FontSize), 30.0);
    assert_eq!(
        row(&groups, Prop::Text).value,
        Some(Value::Text("BA".to_owned()))
    );
    assert!(
        shell
            .set_property(Prop::FontSize, Value::Number(-1.0))
            .is_err()
    );
    shell
        .set_property(Prop::RenderMode, Value::Number(1.0))
        .expect("mode");
    shell.select(&[0]);
    assert_eq!(
        row(&shell.properties(), Prop::RenderMode).shown,
        "1 - Stroke"
    );
}

#[test]
fn without_a_document_there_is_nothing_to_show_and_nothing_to_edit() {
    let mut shell = Shell::new();
    assert!(shell.properties().is_empty());
    assert!(shell.set_property(Prop::X, Value::Number(1.0)).is_err());
    assert_eq!(shell.thumbnail_key(0), None);
    assert!(shell.thumbnail(0).is_none());
}
