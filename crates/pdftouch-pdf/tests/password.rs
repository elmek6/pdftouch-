//! Encrypted files: the password is asked for when it is missing or wrong, and a file opens
//! once it is right. The files are made here, with the user password `secret`.

use lopdf::{Dictionary, Document, EncryptionState, EncryptionVersion, Object, Permissions};
use pdftouch_pdf::{PdfFile, PdfWorkspace};

/// A one-page file encrypted with RC4, 128 bit, whose user password is `secret`.
fn encrypted() -> Vec<u8> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut page = Dictionary::new();
    page.set("Type", Object::Name(b"Page".to_vec()));
    page.set("Parent", Object::Reference(pages_id));
    page.set(
        "MediaBox",
        pdftouch_pdf::convert::box_array([0.0, 0.0, 200.0, 100.0]),
    );
    let page_id = doc.add_object(Object::Dictionary(page));
    let mut pages = Dictionary::new();
    pages.set("Type", Object::Name(b"Pages".to_vec()));
    pages.set("Kids", Object::Array(vec![Object::Reference(page_id)]));
    pages.set("Count", Object::Integer(1));
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    let catalog_id = doc.add_object(Object::Dictionary(catalog));
    doc.trailer.set("Root", Object::Reference(catalog_id));
    doc.trailer.set(
        "ID",
        Object::Array(vec![
            Object::string_literal(b"0123456789abcdef".to_vec()),
            Object::string_literal(b"0123456789abcdef".to_vec()),
        ]),
    );
    let version = EncryptionVersion::V2 {
        document: &doc,
        owner_password: "owner",
        user_password: "secret",
        key_length: 128,
        permissions: Permissions::all(),
    };
    let state = EncryptionState::try_from(version).expect("an encryption state");
    doc.encrypt(&state).expect("the file is encrypted");
    let mut out = Vec::new();
    doc.save_to(&mut out).expect("an encrypted file saves");
    out
}

#[test]
fn a_missing_or_wrong_password_asks_for_one() {
    let workspace = PdfWorkspace::new();
    let data = encrypted();
    for password in ["", "wrong"] {
        match PdfFile::open_with_password(&workspace, &data, password) {
            Err(error) => assert!(error.needs_password(), "{password:?}: {error}"),
            Ok(_) => panic!("{password:?} opened an encrypted file"),
        }
    }
}

#[test]
fn the_right_password_opens_the_file() {
    let workspace = PdfWorkspace::new();
    let file = PdfFile::open_with_password(&workspace, &encrypted(), "secret")
        .expect("the user password opens it");
    assert_eq!(file.page_count(), 1);
    assert!(file.was_encrypted());
}

#[test]
fn another_failure_does_not_ask_for_a_password() {
    let workspace = PdfWorkspace::new();
    match PdfFile::open_with_password(&workspace, b"not a pdf", "") {
        Err(error) => assert!(!error.needs_password(), "{error}"),
        Ok(_) => panic!("garbage opened"),
    }
}

#[test]
fn a_saved_copy_is_readable_without_the_password() {
    let workspace = PdfWorkspace::new();
    let mut file = PdfFile::open_with_password(&workspace, &encrypted(), "secret")
        .expect("the user password opens it");
    let saved = file.to_bytes().expect("it saves");
    let again = PdfFile::open(&workspace, &saved).expect("the copy needs no password");
    assert_eq!(again.page_count(), 1);
    assert!(!again.was_encrypted());
}
