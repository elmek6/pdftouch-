//! Facts a page object carries outside its content-stream bytes.
//!
//! Verified against the Python `objinfo.py` with the `dump_objinfo` example; these tests
//! keep the behaviour pinned from here on.

use pdftouch_core::interpreter::{Interpreter, PageObject, Resources};
use pdftouch_core::lexer::{Dict, Lexer, Object, Token, tokenize};
use pdftouch_core::objinfo::{DictResources, ImageInfo, base_size, image_info, opacity};

/// A dictionary written the way it appears in a PDF.
fn dict(text: &str) -> Dict {
    match Lexer::new(text.as_bytes()).read_object() {
        Ok(Token::Object(Object::Dict(dict))) => dict,
        other => panic!("not a dictionary: {other:?}"),
    }
}

/// The page every test reads: two images, a form, and two `/ExtGState`s.
fn resources() -> DictResources {
    DictResources {
        xobjects: vec![
            (
                "Im0".to_owned(),
                dict(
                    "<< /Subtype /Image /Width 640 /Height 480 /ColorSpace /DeviceRGB \
                     /BitsPerComponent 8 /Filter /DCTDecode >>",
                ),
            ),
            (
                "Im1".to_owned(),
                dict("<< /Subtype /Image /Width 8 /Height 8 /ImageMask true >>"),
            ),
            (
                "Fx".to_owned(),
                dict("<< /Subtype /Form /BBox [0 0 200 100] >>"),
            ),
            ("Fy".to_owned(), dict("<< /Subtype /Form >>")),
        ],
        ext_gstates: vec![
            ("GS0".to_owned(), dict("<< /Type /ExtGState /ca 0.4 >>")),
            (
                "GS1".to_owned(),
                dict("<< /Type /ExtGState /ca 0.25 /CA 0.5 >>"),
            ),
            ("GSx".to_owned(), dict("<< /Type /ExtGState >>")),
        ],
    }
}

/// The objects a content stream draws on that page.
fn objects(content: &str) -> Vec<PageObject> {
    let data = content.as_bytes();
    let instructions = tokenize(data).expect("content must tokenize");
    let page = Interpreter::new(data, &instructions, &resources()).run();
    page.objects
}

/// The one object a content stream draws.
fn only(content: &str) -> PageObject {
    let mut objects = objects(content);
    assert_eq!(objects.len(), 1, "expected one object in {content:?}");
    objects.remove(0)
}

// --------------------------------------------------------------------- xobject_kind

#[test]
fn subtype_image_is_an_image_everything_else_a_form() {
    let page = resources();
    assert_eq!(page.xobject_kind("Im0").name(), "IMAGE");
    assert_eq!(page.xobject_kind("Fx").name(), "FORM");
    assert_eq!(page.xobject_kind("missing").name(), "FORM");
}

// ------------------------------------------------------------------------ image_info

#[test]
fn an_image_xobject_reports_its_pixels() {
    assert_eq!(
        image_info(&resources(), &only("q 100 0 0 50 0 0 cm /Im0 Do Q")),
        Some(ImageInfo {
            width: 640,
            height: 480,
            colorspace: "DeviceRGB".to_owned(),
            bpc: 8,
            filter: "DCTDecode".to_owned(),
            mask: false,
        })
    );
}

#[test]
fn a_stencil_mask_has_no_colour_space_and_one_bit() {
    let info = image_info(&resources(), &only("/Im1 Do")).expect("an image");
    assert_eq!(info.colorspace, "Mask");
    assert_eq!(info.bpc, 1);
    assert_eq!(info.filter, "None");
    assert!(info.mask);
}

#[test]
fn an_inline_image_may_abbreviate_every_key() {
    assert_eq!(
        image_info(
            &resources(),
            &only("BI /W 4 /H 2 /CS /RGB /BPC 8 /F /AHx ID 00 EI")
        ),
        Some(ImageInfo {
            width: 4,
            height: 2,
            colorspace: "DeviceRGB".to_owned(),
            bpc: 8,
            filter: "ASCIIHexDecode".to_owned(),
            mask: false,
        })
    );
}

#[test]
fn an_inline_image_may_also_spell_its_keys_out() {
    let info = image_info(
        &resources(),
        &only("BI /Width 4 /Height 2 /ColorSpace /DeviceGray ID 00 EI"),
    )
    .expect("an image");
    assert_eq!((info.width, info.height), (4, 2));
    assert_eq!(info.colorspace, "DeviceGray");
}

#[test]
fn an_array_colour_space_shows_the_family_and_a_filter_chain_shows_every_link() {
    let info = image_info(
        &resources(),
        &only("BI /CS [/Indexed /DeviceRGB 255 <00>] /F [/A85 /Fl] ID 00 EI"),
    )
    .expect("an image");
    assert_eq!(info.colorspace, "Indexed");
    assert_eq!(info.filter, "ASCII85Decode, FlateDecode");
}

#[test]
fn an_empty_array_is_a_dash() {
    let info = image_info(&resources(), &only("BI /CS [] /F [] ID 00 EI")).expect("an image");
    assert_eq!(info.colorspace, "-");
    assert_eq!(info.filter, "-");
}

#[test]
fn a_missing_entry_reads_as_zero_and_a_missing_colour_space_as_a_dash() {
    assert_eq!(
        image_info(&resources(), &only("BI ID 00 EI")),
        Some(ImageInfo {
            width: 0,
            height: 0,
            colorspace: "-".to_owned(),
            bpc: 0,
            filter: "None".to_owned(),
            mask: false,
        })
    );
}

#[test]
fn only_images_have_image_info() {
    let page = resources();
    assert_eq!(image_info(&page, &only("/Fx Do")), None);
    assert_eq!(image_info(&page, &only("0 0 10 10 re f")), None);
    assert_eq!(image_info(&page, &only("BT /F1 12 Tf (A) Tj ET")), None);
}

#[test]
fn an_image_whose_dictionary_is_missing_has_no_info() {
    let page = DictResources {
        xobjects: vec![("Im0".to_owned(), dict("<< /Subtype /Image >>"))],
        ..DictResources::default()
    };
    let data = b"/Im0 Do";
    let instructions = tokenize(data).expect("content must tokenize");
    let objects = Interpreter::new(data, &instructions, &page).run().objects;
    // the object is an image, but a page that cannot hand out the dictionary says nothing
    assert!(image_info(&DictResources::default(), &objects[0]).is_none());
}

// ------------------------------------------------------------------------- base_size

#[test]
fn an_image_is_a_unit_square() {
    let page = resources();
    assert_eq!(base_size(&page, &only("/Im0 Do")), Some((1.0, 1.0)));
    assert_eq!(
        base_size(&page, &only("BI /W 4 ID 00 EI")),
        Some((1.0, 1.0))
    );
}

#[test]
fn a_form_is_its_bounding_box() {
    assert_eq!(
        base_size(&resources(), &only("/Fx Do")),
        Some((200.0, 100.0))
    );
}

#[test]
fn a_bounding_box_is_measured_however_it_is_written() {
    let page = DictResources {
        xobjects: vec![
            ("Flip".to_owned(), dict("<< /BBox [200 100 0 0] >>")),
            ("Flat".to_owned(), dict("<< /BBox [0 0 200 0] >>")),
            ("Short".to_owned(), dict("<< /BBox [0 0 200] >>")),
            ("Text".to_owned(), dict("<< /BBox [0 0 (x) 10] >>")),
        ],
        ..DictResources::default()
    };
    let size = |name: &str| {
        let data = format!("/{name} Do");
        let instructions = tokenize(data.as_bytes()).expect("content must tokenize");
        let objects = Interpreter::new(data.as_bytes(), &instructions, &page)
            .run()
            .objects;
        base_size(&page, &objects[0])
    };
    assert_eq!(size("Flip"), Some((200.0, 100.0))); // corners in either order
    assert_eq!(size("Flat"), Some((200.0, 1.0))); // a zero side counts as 1
    assert_eq!(size("Short"), None);
    assert_eq!(size("Text"), None);
}

#[test]
fn a_form_without_a_bounding_box_has_no_size_and_neither_has_a_path() {
    let page = resources();
    assert_eq!(base_size(&page, &only("/Fy Do")), None);
    assert_eq!(base_size(&page, &only("0 0 10 10 re f")), None);
}

// --------------------------------------------------------------------------- opacity

#[test]
fn nothing_in_effect_means_fully_opaque() {
    assert_eq!(opacity(&resources(), &only("0 0 10 10 re f")), (1.0, 1.0));
}

#[test]
fn an_ext_gstate_sets_the_alphas_it_names() {
    let page = resources();
    assert_eq!(opacity(&page, &only("/GS0 gs 0 0 1 1 re f")), (0.4, 1.0));
    assert_eq!(opacity(&page, &only("/GS1 gs 0 0 1 1 re f")), (0.25, 0.5));
    assert_eq!(opacity(&page, &only("/GSx gs 0 0 1 1 re f")), (1.0, 1.0));
}

#[test]
fn the_last_ext_gstate_wins_key_by_key() {
    // GS1 sets both, GS0 then overrides the fill only
    let objects = objects("/GS1 gs /GS0 gs 0 0 1 1 re f");
    assert_eq!(opacity(&resources(), &objects[0]), (0.4, 0.5));
}

#[test]
fn an_unknown_or_nameless_ext_gstate_is_passed_over() {
    let page = resources();
    assert_eq!(
        opacity(&page, &only("/Missing gs 0 0 1 1 re f")),
        (1.0, 1.0)
    );
    assert_eq!(opacity(&page, &only("/GS0 gs gs 0 0 1 1 re f")), (0.4, 1.0));
}

#[test]
fn alpha_set_outside_a_q_is_gone_after_the_matching_restore() {
    let objects = objects("q /GS0 gs 0 0 1 1 re f Q 0 0 1 1 re f");
    assert_eq!(opacity(&resources(), &objects[0]), (0.4, 1.0));
    assert_eq!(opacity(&resources(), &objects[1]), (1.0, 1.0));
}

#[test]
fn text_reads_the_alpha_in_effect_at_its_show_operator() {
    let objects = objects("/GS1 gs BT /F1 12 Tf (A) Tj ET");
    assert_eq!(opacity(&resources(), &objects[0]), (0.25, 0.5));
}
