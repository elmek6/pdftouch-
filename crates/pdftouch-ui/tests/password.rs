//! Opening and importing a locked file: the shell says it needs a password instead of
//! showing unreadable pages, a wrong password asks again and the right one opens it.

use pdftouch_ui::shell::{OpenError, Position, Shell};

/// A one-page file, RC4 128 bit, whose user password is `secret` (made by
/// `pdftouch-pdf/tests/password.rs`).
const LOCKED_HEX: &str = concat!(
    "255044462d312e370a25bbadc0de0a312030206f626a0a3c3c2f547970652f50616765732f4b6964735b32203020525d",
    "2f436f756e7420313e3e0a656e646f626a0a322030206f626a0a3c3c2f547970652f506167652f506172656e74203120",
    "3020522f4d65646961426f785b30203020323030203130305d3e3e0a656e646f626a0a332030206f626a0a3c3c2f5479",
    "70652f436174616c6f672f50616765732031203020523e3e0a656e646f626a0a342030206f626a0a3c3c2f46696c7465",
    "722f5374616e646172642f5620322f5220332f4c656e677468203132382f4f285c72b5855fc5326569e765906caf64e4",
    "429a4c20d6e996fdef963e9b5080f9e083292f5528371c1e2fc673ee0ea5f5dc8a4d3bf2521617b4a75c287ce8b399d1",
    "d8d046ec4a1b292f50202d343e3e0a656e646f626a0a352030206f626a0a3c3c2f526f6f742033203020522f49445b28",
    "30313233343536373839616263646566292830313233343536373839616263646566295d2f456e637279707420342030",
    "20522f547970652f585265662f53697a6520362f575b31203420325d2f496e6465785b3120355d2f4c656e6774682033",
    "353e3e73747265616d0a010000000f0000010000004200000100000083000001000000b00000010000013600000a656e",
    "6473747265616d200a656e646f626a0a0a7374617274787265660a3331300a2525454f46",
);

/// A page that says "Unlocked page", RC4 40 bit, whose user password is `test`.
const LOCKED_TEXT_HEX: &str = include_str!("locked.hex");

/// The fixture in a folder of its own.
fn locked_file(name: &str) -> std::path::PathBuf {
    written(name, LOCKED_HEX)
}

fn written(name: &str, hex: &str) -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-password-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let bytes: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex"))
        .collect();
    let path = folder.join("locked.pdf");
    std::fs::write(&path, bytes).expect("the file is written");
    path
}

#[test]
fn a_locked_file_does_not_open_without_its_password() {
    let path = locked_file("open");
    let mut shell = Shell::new();
    assert_eq!(
        shell.open_with_password(&path, ""),
        Err(OpenError::Password)
    );
    assert_eq!(
        shell.open_with_password(&path, "wrong"),
        Err(OpenError::Password)
    );
    assert!(shell.docs().is_empty());
    let said = shell.open_path(&path).expect_err("refused");
    assert!(said.contains("password protected"), "{said}");
}

#[test]
fn the_right_password_opens_a_locked_file() {
    let path = locked_file("right");
    let mut shell = Shell::new();
    shell
        .open_with_password(&path, "secret")
        .expect("the password opens it");
    assert_eq!(shell.docs().len(), 1);
    assert_eq!(
        shell.properties()[0]
            .rows
            .iter()
            .find(|row| row.label == "Encrypted")
            .map(|row| row.shown.as_str()),
        Some("Yes")
    );
    // page operations rebuild the file from its saved bytes: the unlocked copy opens again
    shell.rotate_page(90).expect("a page turns");
    shell.undo().expect("and the turn is taken back");
    assert_eq!(shell.current().expect("open").document.page_count(), 1);
}

#[test]
fn pages_of_a_locked_file_import_with_its_password() {
    let path = locked_file("import");
    let mut shell = Shell::new();
    shell
        .new_document(pdftouch_core::pagerange::PageSize::A4)
        .expect("a new document");
    assert_eq!(shell.inspect_pdf(&path, ""), Err(OpenError::Password));
    let source = shell.inspect_pdf(&path, "secret").expect("it unlocks");
    assert_eq!(source.pages, 1);
    shell
        .import_pages(&path, None, Position::After, &source.password)
        .expect("the page is imported");
    assert_eq!(shell.current().expect("open").document.page_count(), 2);
}

/// Whether anything but white was drawn.
fn has_ink(bitmap: &pdftouch_pdfium::Bitmap) -> bool {
    bitmap
        .data
        .chunks(bitmap.stride)
        .any(|row| row.iter().take(bitmap.width * 3).any(|byte| *byte < 128))
}

#[test]
fn a_locked_file_is_drawn_once_it_is_unlocked() {
    let path = written("drawn", LOCKED_TEXT_HEX.trim());
    let mut shell = Shell::new();
    shell
        .open_with_password(&path, "test")
        .expect("the password opens it");
    // without pdfium.dll there is no picture at all
    if let Some(bitmap) = shell.render(1.0) {
        assert!(has_ink(&bitmap), "the page is blank");
        let preview = shell.source_preview(&path, "test", 0, 300.0);
        assert!(
            has_ink(&preview.expect("a preview")),
            "the preview is blank"
        );
    }
}
