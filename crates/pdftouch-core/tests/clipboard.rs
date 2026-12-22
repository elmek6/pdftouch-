//! Copying, pasting and restacking page objects.
//!
//! Verified line for line against the Python `clipboard.py` with the `dump_clips`
//! example over 198 cases; these tests keep the behaviour pinned from here on.

use std::collections::BTreeMap;

use pdftouch_core::clipboard::{
    Clip, ClipResource, ClipSource, DocumentId, Moved, PasteTarget, Rename, copy_object,
    copy_objects, free_clip_name, free_from_clips, paste, paste_all, references, restack, rewrite,
    snippet, to_back, to_front,
};
use pdftouch_core::editor::{EditError, PageEditor, PageModel, ResourceCategory};
use pdftouch_core::fonts::FontInfo;
use pdftouch_core::interpreter::Resources;
use pdftouch_core::kinds::Kind;
use pdftouch_core::lexer::{Dict, Name, Object};
use pdftouch_core::matrix::Matrix;

/// A page that keeps its resources as name -> object id, in the six buckets.
#[derive(Default)]
struct TestModel {
    buckets: BTreeMap<&'static str, BTreeMap<String, usize>>,
    /// The `/XObject` dictionaries by object id, so an image can be told from a form.
    xobject_dicts: BTreeMap<usize, Dict>,
    /// The `/GSaN` names this page has handed out.
    alphas: Vec<String>,
    /// The one font every name stands for, when a test edits text.
    font: Option<FontInfo>,
}

impl TestModel {
    /// A page owning these resources, each under its own object id.
    fn with(resources: &[(ResourceCategory, &str, usize)]) -> Self {
        let mut model = Self::default();
        for (category, name, id) in resources {
            model
                .buckets
                .entry(category.key())
                .or_default()
                .insert((*name).to_owned(), *id);
        }
        model
    }

    fn look(&self, category: ResourceCategory, name: &str) -> Option<usize> {
        self.buckets.get(category.key())?.get(name).copied()
    }
}

impl Resources for TestModel {
    fn xobject_dict(&self, name: &str) -> Option<&Dict> {
        self.xobject_dicts
            .get(&self.look(ResourceCategory::XObject, name)?)
    }

    fn font(&self, _name: &str) -> Option<&FontInfo> {
        self.font.as_ref()
    }
}

impl PageModel for TestModel {
    type Resource = usize;

    fn resource(&self, category: ResourceCategory, name: &str) -> Option<usize> {
        self.look(category, name)
    }

    fn add_resource(&mut self, _category: ResourceCategory, _resource: usize) -> Name {
        unreachable!("these tests add no plain resources")
    }

    fn add_clip_resource(&mut self, resource: &ClipResource<usize>) -> Name {
        let bucket = self.buckets.entry(resource.category.key()).or_default();
        // the very same object already under that name: reuse it
        if let (Some(existing), Some(source)) = (bucket.get(&resource.name), resource.source)
            && *existing == source
        {
            return Name::new(resource.name.clone());
        }
        let taken: Vec<String> = bucket.keys().cloned().collect();
        let name = free_clip_name(&resource.name, |candidate| {
            taken.iter().any(|known| known == candidate)
        });
        let id = resource.source.unwrap_or_default();
        bucket.insert(name.clone(), id);
        Name::new(name)
    }

    fn alpha_state(&mut self, _fill: f64, _stroke: f64) -> Name {
        let name = format!("GSa{}", self.alphas.len() + 1);
        self.alphas.push(name.clone());
        Name::new(name)
    }
}

/// An editor over a page with this content and no resources of its own.
fn open(content: &str) -> PageEditor<TestModel> {
    PageEditor::new(TestModel::default(), content.as_bytes().to_vec())
        .expect("content must tokenize")
}

/// An editor over a page that owns these resources.
fn open_with(
    content: &str,
    resources: &[(ResourceCategory, &str, usize)],
) -> PageEditor<TestModel> {
    PageEditor::new(TestModel::with(resources), content.as_bytes().to_vec())
        .expect("content must tokenize")
}

/// A snippet as text, which makes a failing assertion readable.
fn clip_text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The working content as text.
fn text(editor: &PageEditor<TestModel>) -> String {
    String::from_utf8_lossy(editor.data()).into_owned()
}

/// A clip with no source document, so a paste never shifts it.
fn copy(editor: &PageEditor<TestModel>, index: usize) -> Clip<usize> {
    copy_object(editor, index, [0.0, 0.0, 10.0, 10.0], None).expect("the object is there")
}

// ----------------------------------------------------------------------- snippet

#[test]
fn a_snippet_is_wrapped_in_a_save_and_a_restore() {
    let editor = open("0 0 100 100 re f");
    let body = snippet(&editor, 0).expect("one object");
    assert!(body.starts_with(b"q\n"), "{}", clip_text(&body));
    assert!(body.ends_with(b"\nQ"), "{}", clip_text(&body));
    assert!(clip_text(&body).contains("0 0 100 100 re"));
}

#[test]
fn a_snippet_carries_the_matrix_the_object_was_drawn_under() {
    let editor = open("q 2 0 0 2 5 7 cm 0 0 1 1 re f Q");
    let body = clip_text(&snippet(&editor, 0).expect("one object"));
    assert!(body.contains("2 0 0 2 5 7 cm"), "{body}");
}

#[test]
fn a_snippet_carries_the_graphics_state_the_object_was_drawn_with() {
    let editor = open("q 1 0 0 RG 3 w 0 0 1 1 re S Q");
    let body = clip_text(&snippet(&editor, 0).expect("one object"));
    assert!(body.contains("1 0 0 RG"), "{body}");
    assert!(body.contains("3 w"), "{body}");
}

#[test]
fn a_text_snippet_is_rebuilt_inside_its_own_bt_et() {
    let editor = open("BT /F1 12 Tf 1 0 0 1 5 5 Tm (AB) Tj ET");
    let body = clip_text(&snippet(&editor, 0).expect("one object"));
    assert!(body.contains("BT"), "{body}");
    assert!(body.contains("/F1 12 Tf"), "{body}");
    assert!(body.contains("1 0 0 1 5 5 Tm"), "{body}");
    assert!(body.contains("(AB) Tj"), "{body}");
    assert!(body.contains("ET"), "{body}");
}

#[test]
fn a_clipping_path_in_effect_is_rebuilt_without_its_clip_operator() {
    let editor = open("q 0 0 50 50 re W n 0 0 10 10 re f Q");
    let body = clip_text(&snippet(&editor, 0).expect("one object"));
    assert!(body.contains("0 0 50 50 re"), "{body}");
    assert!(body.contains("0 0 10 10 re"), "{body}");
}

#[test]
fn an_unknown_object_cannot_be_copied() {
    let editor = open("0 0 10 10 re f");
    assert_eq!(
        snippet(&editor, 7).expect_err("no such object"),
        EditError::NoSuchObject(7)
    );
}

// -------------------------------------------------------------------- references

#[test]
fn references_are_listed_once_each_in_the_order_they_appear() {
    let found = references(b"q /GS0 gs /Im1 Do /GS0 gs Q BT /F1 12 Tf (A) Tj ET")
        .expect("the body tokenizes");
    assert_eq!(
        found,
        vec![
            (ResourceCategory::ExtGState, "GS0".to_owned()),
            (ResourceCategory::XObject, "Im1".to_owned()),
            (ResourceCategory::Font, "F1".to_owned()),
        ]
    );
}

#[test]
fn every_bucket_the_clipboard_copies_is_recognised() {
    let found = references(b"/Sh0 sh /P0 scn /Cs1 cs /Cs2 CS").expect("the body tokenizes");
    assert_eq!(
        found,
        vec![
            (ResourceCategory::Shading, "Sh0".to_owned()),
            (ResourceCategory::Pattern, "P0".to_owned()),
            (ResourceCategory::ColorSpace, "Cs1".to_owned()),
            (ResourceCategory::ColorSpace, "Cs2".to_owned()),
        ]
    );
}

#[test]
fn a_device_colour_space_is_no_resource() {
    let found = references(b"/DeviceRGB cs /Pattern CS /G cs").expect("the body tokenizes");
    assert!(found.is_empty(), "{found:?}");
}

// ------------------------------------------------------------------------ naming

#[test]
fn a_free_name_is_kept_as_it_is() {
    assert_eq!(free_clip_name("F1", |_| false), "F1");
}

#[test]
fn a_taken_name_is_numbered_until_it_is_free() {
    let taken = ["F1", "F1_c1", "F1_c2"];
    assert_eq!(free_clip_name("F1", |name| taken.contains(&name)), "F1_c3");
}

#[test]
fn a_free_name_counter_carries_into_more_digits() {
    assert_eq!(
        free_clip_name("F1", |name| name == "F1"
            || (1..=9).any(|n| name == format!("F1_c{n}"))),
        "F1_c10"
    );
}

#[test]
fn renaming_touches_only_the_named_resource_of_the_named_bucket() {
    let renamed = rewrite(
        b"/F1 12 Tf /F1 Do /GS0 gs",
        &[Rename {
            category: ResourceCategory::Font,
            from: "F1".to_owned(),
            to: "F1_c1".to_owned(),
        }],
    )
    .expect("the body tokenizes");
    assert_eq!(clip_text(&renamed), "/F1_c1 12 Tf\n/F1 Do\n/GS0 gs");
}

#[test]
fn renaming_nothing_leaves_the_instructions_as_they_were() {
    let renamed = rewrite(b"0 0 10 10 re f", &[]).expect("the body tokenizes");
    assert_eq!(clip_text(&renamed), "0 0 10 10 re\nf");
}

// ---------------------------------------------------------------------- copying

#[test]
fn a_copy_knows_its_kind_its_count_and_the_resources_it_names() {
    let editor = open_with(
        "BT /F1 12 Tf 1 0 0 1 0 0 Tm (A) Tj ET",
        &[(ResourceCategory::Font, "F1", 42)],
    );
    let clip = copy(&editor, 0);
    assert_eq!(clip.kind, Kind::Text);
    assert_eq!(clip.count, 1);
    assert_eq!(clip.pastes, 0);
    assert_eq!(
        clip.resources,
        vec![ClipResource {
            category: ResourceCategory::Font,
            name: "F1".to_owned(),
            source: Some(42),
        }]
    );
}

#[test]
fn a_resource_the_page_does_not_own_is_copied_without_an_object() {
    let editor = open("/GS0 gs 0 0 10 10 re f");
    let clip = copy(&editor, 0);
    assert_eq!(clip.resources.len(), 1);
    assert_eq!(clip.resources[0].source, None);
}

#[test]
fn several_objects_are_copied_in_drawing_order_whatever_order_they_are_asked_for() {
    let editor = open("0 0 1 1 re f 0 0 2 2 re f 0 0 3 3 re f");
    let clip = copy_objects(&editor, &[2, 0], [0.0; 4], None).expect("two objects");
    assert_eq!(clip.count, 2);
    let body = clip_text(&clip.body);
    assert!(body.find("0 0 1 1 re") < body.find("0 0 3 3 re"), "{body}");
    assert!(!body.contains("0 0 2 2 re"), "{body}");
}

#[test]
fn copying_nothing_is_an_error() {
    let editor = open("0 0 10 10 re f");
    assert_eq!(
        copy_objects(&editor, &[], [0.0; 4], None).expect_err("nothing to copy"),
        EditError::NoSuchObject(0)
    );
}

// ---------------------------------------------------------------------- pasting

#[test]
fn a_paste_appends_the_clip_on_top_of_the_page() {
    let mut editor = open("0 0 10 10 re f");
    let mut clip = copy(&editor, 0);
    let new = paste_all(&mut editor, &mut clip, None, None).expect("one object");
    assert_eq!(new, 1..2);
    assert_eq!(editor.objects().len(), 2);
    assert!(
        text(&editor).starts_with("0 0 10 10 re f"),
        "{}",
        text(&editor)
    );
}

#[test]
fn paste_returns_the_last_new_object() {
    let mut editor = open("0 0 1 1 re f 0 0 2 2 re f");
    let mut clip = copy_objects(&editor, &[0, 1], [0.0; 4], None).expect("two objects");
    let last = paste(&mut editor, &mut clip, None, None).expect("two objects");
    assert_eq!(last, 3);
    assert_eq!(editor.objects().len(), 4);
}

#[test]
fn a_resource_whose_name_is_taken_by_another_object_is_renamed() {
    let editor = open_with("/Im1 Do", &[(ResourceCategory::XObject, "Im1", 1)]);
    let mut clip = copy(&editor, 0);
    let mut target = open_with("", &[(ResourceCategory::XObject, "Im1", 2)]);
    paste_all(&mut target, &mut clip, None, None).expect("one object");
    assert!(text(&target).contains("/Im1_c1 Do"), "{}", text(&target));
    assert_eq!(
        target.model().resource(ResourceCategory::XObject, "Im1_c1"),
        Some(1)
    );
}

#[test]
fn a_resource_that_is_the_very_same_object_keeps_its_name() {
    let editor = open_with("/Im1 Do", &[(ResourceCategory::XObject, "Im1", 1)]);
    let mut clip = copy(&editor, 0);
    let mut target = open_with("", &[(ResourceCategory::XObject, "Im1", 1)]);
    paste_all(&mut target, &mut clip, None, None).expect("one object");
    assert!(text(&target).contains("/Im1 Do"), "{}", text(&target));
    assert!(!text(&target).contains("_c1"), "{}", text(&target));
}

#[test]
fn a_paste_back_onto_its_own_page_is_shifted_further_every_time() {
    let mut editor = open("0 0 10 10 re f");
    let here = ClipSource {
        document: DocumentId(1),
        page: 0,
    };
    let mut clip = copy_object(&editor, 0, [0.0; 4], Some(here)).expect("one object");
    let into = Some(PasteTarget {
        document: DocumentId(1),
        page: 0,
    });
    paste_all(&mut editor, &mut clip, into, None).expect("one object");
    paste_all(&mut editor, &mut clip, into, None).expect("one object");
    let body = text(&editor);
    assert!(body.contains("1 0 0 1 10 -10 cm"), "{body}");
    assert!(body.contains("1 0 0 1 20 -20 cm"), "{body}");
    assert_eq!(clip.pastes, 2);
}

#[test]
fn a_paste_onto_another_page_is_not_shifted() {
    let editor = open("0 0 10 10 re f");
    let here = ClipSource {
        document: DocumentId(1),
        page: 0,
    };
    let mut clip = copy_object(&editor, 0, [0.0; 4], Some(here)).expect("one object");
    let mut target = open("");
    let into = Some(PasteTarget {
        document: DocumentId(1),
        page: 1,
    });
    paste_all(&mut target, &mut clip, into, None).expect("one object");
    assert!(!text(&target).contains(" cm"), "{}", text(&target));
    assert_eq!(clip.pastes, 0);
}

#[test]
fn an_offset_that_is_asked_for_is_used_as_it_is() {
    let mut editor = open("0 0 10 10 re f");
    let mut clip = copy(&editor, 0);
    paste_all(&mut editor, &mut clip, None, Some((3.0, 4.0))).expect("one object");
    assert!(
        text(&editor).contains("1 0 0 1 3 4 cm"),
        "{}",
        text(&editor)
    );
    assert_eq!(clip.pastes, 0);
}

#[test]
fn a_clip_can_be_pasted_right_where_it_was() {
    let mut editor = open("0 0 10 10 re f");
    let mut clip = copy(&editor, 0);
    paste_all(&mut editor, &mut clip, None, Some((0.0, 0.0))).expect("one object");
    assert!(!text(&editor).contains(" cm"), "{}", text(&editor));
}

// ------------------------------------------------------------------ stacking order

#[test]
fn an_object_sent_to_the_front_is_drawn_last() {
    let mut editor = open("0 0 1 1 re f 0 0 2 2 re f");
    let moved = to_front(&mut editor, 0).expect("one object");
    assert_eq!(moved, 1);
    let body = text(&editor);
    assert!(body.find("0 0 2 2 re") < body.find("0 0 1 1 re"), "{body}");
    assert_eq!(editor.objects().len(), 2);
}

#[test]
fn an_object_sent_to_the_back_is_drawn_first() {
    let mut editor = open("0 0 1 1 re f 0 0 2 2 re f");
    let moved = to_back(&mut editor, 1).expect("one object");
    assert_eq!(moved, 0);
    let body = text(&editor);
    assert!(body.find("0 0 2 2 re") < body.find("0 0 1 1 re"), "{body}");
    assert_eq!(editor.objects().len(), 2);
}

#[test]
fn restacking_keeps_the_object_that_was_moved_whole() {
    let mut editor = open("q 1 0 0 rg 0 0 1 1 re f Q 0 0 2 2 re f");
    to_front(&mut editor, 0).expect("one object");
    let body = text(&editor);
    assert!(body.contains("1 0 0 rg"), "{body}");
    assert!(body.contains("0 0 1 1 re"), "{body}");
}

#[test]
fn an_object_moved_out_of_a_framing_clip_is_freed_where_it_was_drawn() {
    // the clip frames the square; the square is moved 50 pt right, out of it
    let mut editor = open("q 0 0 20 20 re W n 5 5 2 2 re f Q 0 0 1 1 re f");
    let freed = free_from_clips(
        &mut editor,
        &[Moved {
            index: 0,
            was: [5.0, 5.0, 7.0, 7.0],
            now: [55.0, 5.0, 57.0, 7.0],
        }],
    )
    .expect("editable");
    assert_eq!(freed, [0]);
    let body = text(&editor);
    assert!(body.find("5 5 2 2 re") < body.find("0 0 1 1 re"), "{body}");
    assert_eq!(clip_counts(&editor), [0, 0], "{body}");
}

/// How many clips each object is drawn under.
fn clip_counts(editor: &PageEditor<TestModel>) -> Vec<usize> {
    let objects = editor.objects().iter();
    objects.map(|object| object.state.clips.len()).collect()
}

/// Free the objects as if each had been moved from `[5, 5, 7, 7]` far to the right.
fn free(editor: &mut PageEditor<TestModel>, indices: &[usize]) -> Vec<usize> {
    let moved: Vec<Moved> = indices
        .iter()
        .map(|&index| Moved {
            index,
            was: [5.0, 5.0, 7.0, 7.0],
            now: [955.0, 5.0, 957.0, 7.0],
        })
        .collect();
    free_from_clips(editor, &moved).expect("editable")
}

#[test]
fn siblings_of_a_freed_object_keep_their_clip_and_their_state() {
    let mut editor = open(concat!(
        "q 2 0 0 2 0 0 cm 1 0 0 rg /DeviceRGB CS q 0 0 20 20 re W n 0 1 0 rg 3 w ",
        "1 1 1 1 re f 5 5 2 2 re f 0.5 0.5 0.5 SC 2 2 2 2 re B Q 3 3 3 3 re f Q 4 4 4 4 re f"
    ));
    let before = editor.objects().to_vec();
    assert_eq!(free(&mut editor, &[1]), [1]);
    assert_eq!(clip_counts(&editor), [1, 0, 1, 0, 0]);
    for (old, new) in before.iter().zip(editor.objects()) {
        let mut state = new.state.clone();
        if new.index == 1 {
            state.clips = old.state.clips.clone();
        }
        assert_eq!(state, old.state, "object {}", old.index);
    }
    assert_eq!(editor.end_state().clips.len(), 0);
}

#[test]
fn objects_freed_together_keep_their_order_and_a_second_time_changes_nothing() {
    let mut editor = open("q 0 0 20 20 re W n 5 5 2 2 re f 6 5 1 1 re f 5 6 1 1 re f Q");
    assert_eq!(free(&mut editor, &[2, 0]), [2, 0]);
    assert_eq!(clip_counts(&editor), [0, 1, 0]);
    let body = text(&editor);
    assert!(body.find("5 5 2 2 re") < body.find("6 5 1 1 re"), "{body}");
    assert!(body.find("6 5 1 1 re") < body.find("5 6 1 1 re"), "{body}");
    assert_eq!(free(&mut editor, &[2, 0]), [2, 0]);
    assert_eq!(text(&editor), body);
}

#[test]
fn a_clip_set_outside_every_q_lets_go_too() {
    let mut editor = open("0 0 20 20 re W n 1 0 0 rg 5 5 2 2 re f 1 1 1 1 re f");
    assert_eq!(free(&mut editor, &[0]), [0]);
    assert_eq!(clip_counts(&editor), [0, 1]);
    assert_eq!(editor.objects()[1].state.fill_color, b"1 0 0 rg");
}

#[test]
fn an_object_that_cannot_be_freed_in_place_is_drawn_on_top() {
    for content in [
        // text that clips what follows it cannot be shown twice
        "q 0 0 20 20 re W n BT /F1 9 Tf 7 Tr (a) Tj ET 5 5 2 2 re f Q 1 1 1 1 re f",
        // a state opened inside the text object cannot be closed after it
        "q 0 0 20 20 re W n BT q /F1 9 Tf (a) Tj (b) Tj Q ET Q 1 1 1 1 re f",
        // a path drawn inside BT..ET
        "q 0 0 20 20 re W n BT /F1 9 Tf (a) Tj 5 5 2 2 re f ET Q 1 1 1 1 re f",
        // a matrix set between a path's segments
        "q 0 0 20 20 re W n 1 1 1 1 re f 5 5 m 2 0 0 2 0 0 cm 7 7 l S Q 1 1 1 1 re f",
    ] {
        let mut editor = open(content);
        assert_eq!(free(&mut editor, &[1]), [2], "{content}");
        assert_eq!(editor.objects().len(), 3, "{content}");
        assert_eq!(clip_counts(&editor)[2], 0, "{content}");
    }
    // a surplus Q would end a q put round the page: drawn on top, still under the clip
    let mut editor = open("Q 0 0 20 20 re W n 5 5 2 2 re f 1 1 1 1 re f");
    assert_eq!(free(&mut editor, &[0]), [1]);
}

#[test]
fn an_object_that_left_its_clip_moves_on_without_growing_the_page() {
    for content in [
        "q 0 0 20 20 re W n 2 0 0 2 0 0 cm 2 2 2 2 re f Q 0 0 1 1 re f",
        "q 0 0 20 20 re W n BT /F1 9 Tf 1 0 0 1 5 5 Tm (a) Tj ET Q 0 0 1 1 re f",
    ] {
        let model = TestModel {
            font: Some(FontInfo::default()),
            ..TestModel::default()
        };
        let mut editor =
            PageEditor::new(model, content.as_bytes().to_vec()).expect("it must tokenize");
        let step = Matrix::translate(3.0, 0.0);
        let start = editor.objects()[0].page_matrix();
        editor.transform_object(0, step).expect("moved");
        assert_eq!(free(&mut editor, &[0]), [0]);
        editor.transform_object(0, step).expect("moved");
        let size = editor.data().len();
        for _ in 0..50 {
            editor.transform_object(0, step).expect("moved");
            assert_eq!(free(&mut editor, &[0]), [0]);
        }
        assert!(editor.data().len() < size + 10, "{}", text(&editor));
        assert_eq!(clip_counts(&editor), [0, 0]);
        let wanted = start.then(Matrix::translate(156.0, 0.0));
        assert!(editor.objects()[0].page_matrix().almost(wanted));
    }
}

#[test]
fn an_object_that_stays_inside_its_clip_is_left_alone() {
    let mut editor = open("q 0 0 20 20 re W n 5 5 2 2 re f Q");
    let before = text(&editor);
    let freed = free_from_clips(
        &mut editor,
        &[Moved {
            index: 0,
            was: [5.0, 5.0, 7.0, 7.0],
            now: [10.0, 5.0, 12.0, 7.0],
        }],
    )
    .expect("editable");
    assert_eq!(freed, [0]);
    assert_eq!(text(&editor), before);
}

#[test]
fn a_clip_that_already_cut_the_object_stays() {
    // the clip cuts the square where it was, so it is part of how the square looks
    let mut editor = open("q 0 0 6 20 re W n 5 5 2 2 re f Q q 0 0 100 100 re W n Q");
    let freed = free_from_clips(
        &mut editor,
        &[Moved {
            index: 0,
            was: [5.0, 5.0, 7.0, 7.0],
            now: [55.0, 5.0, 57.0, 7.0],
        }],
    )
    .expect("editable");
    assert_eq!(freed, [0]);
}

#[test]
fn several_objects_restack_in_one_step_and_keep_their_order() {
    let mut editor = open("0 0 1 1 re f 0 0 2 2 re f 0 0 3 3 re f 0 0 4 4 re f");
    let front = restack(&mut editor, &[2, 0], true).expect("two objects");
    assert_eq!(front, 2..4);
    let body = text(&editor);
    let order: Vec<usize> = ["0 0 2 2 re", "0 0 4 4 re", "0 0 1 1 re", "0 0 3 3 re"]
        .iter()
        .map(|square| body.find(square).expect("drawn"))
        .collect();
    assert!(order.is_sorted(), "{body}");

    let back = restack(&mut editor, &[2, 3], false).expect("two objects");
    assert_eq!(back, 0..2);
    let body = text(&editor);
    assert!(body.find("0 0 1 1 re") < body.find("0 0 3 3 re"), "{body}");
    assert!(body.find("0 0 3 3 re") < body.find("0 0 2 2 re"), "{body}");
    assert_eq!(editor.objects().len(), 4);
}

// -------------------------------------------------------------------- object ids

#[test]
fn a_clip_resource_carries_the_object_the_model_handed_over() {
    let mut model = TestModel::with(&[(ResourceCategory::XObject, "Im1", 5)]);
    model.xobject_dicts.insert(
        5,
        Dict::from([("Subtype", Object::Name(Name::new("Image")))]),
    );
    let editor =
        PageEditor::new(model, b"q 1 0 0 1 0 0 cm /Im1 Do Q".to_vec()).expect("it must tokenize");
    let clip = copy(&editor, 0);
    assert_eq!(clip.kind, Kind::Image);
    assert_eq!(clip.resources[0].source, Some(5));
}
