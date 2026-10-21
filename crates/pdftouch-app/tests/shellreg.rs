//! Explorer integration against a registry that lives in memory: the tests never touch the
//! real one.

use std::collections::BTreeMap;

use pdftouch_app::shellreg::{
    EXTENSIONS, LABEL, Registry, VERB, add_args, command, delete_args, is_registered, parse_query,
    query_args, register, unregister, verb_key,
};

const EXE: &str = r"C:\Program Files\PDFTouch+\pdftouch.exe";

/// Keys (lower case, as Windows compares them) and their values.
#[derive(Default)]
struct Fake {
    keys: BTreeMap<String, BTreeMap<String, String>>,
}

impl Registry for Fake {
    fn set(&mut self, key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        self.keys
            .entry(key.to_lowercase())
            .or_default()
            .insert(name.unwrap_or("").to_owned(), value.to_owned());
        Ok(())
    }

    fn get(&mut self, key: &str, name: Option<&str>) -> Option<String> {
        self.keys
            .get(&key.to_lowercase())?
            .get(name.unwrap_or(""))
            .cloned()
    }

    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.keys.remove(&key.to_lowercase());
        Ok(())
    }

    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
        if let Some(values) = self.keys.get_mut(&key.to_lowercase()) {
            values.remove(name);
        }
        Ok(())
    }
}

#[test]
fn offering_the_program_as_a_viewer_lists_it_for_pdf_and_can_be_undone() {
    use pdftouch_app::shellreg::{
        CAPABILITIES, PROG_ID, is_viewer, register_viewer, unregister_viewer,
    };
    let mut registry = Fake::default();
    assert!(!is_viewer(&mut registry, EXE));
    register_viewer(&mut registry, EXE).expect("registered");
    assert!(is_viewer(&mut registry, EXE));
    assert_eq!(
        registry
            .get(r"Software\Classes\.pdf\OpenWithProgids", Some(PROG_ID))
            .as_deref(),
        Some("")
    );
    assert_eq!(
        registry
            .get(&format!(r"{CAPABILITIES}\FileAssociations"), Some(".pdf"))
            .as_deref(),
        Some(PROG_ID)
    );
    assert_eq!(
        registry
            .get(r"Software\RegisteredApplications", Some("PDFTouchPlus"))
            .as_deref(),
        Some(CAPABILITIES)
    );
    // the other entry (Edit with) is not touched by either call
    register(&mut registry, EXE).expect("registered");
    unregister_viewer(&mut registry, EXE).expect("removed");
    assert!(!is_viewer(&mut registry, EXE));
    assert!(is_registered(&mut registry, EXE));
    assert_eq!(
        registry.get(r"Software\RegisteredApplications", Some("PDFTouchPlus")),
        None
    );
    assert!(
        registry
            .keys
            .keys()
            .all(|key| !key.contains("pdftouchplus.document")
                && !key.contains(r"applications\pdftouch.exe")),
        "{:?}",
        registry.keys.keys().collect::<Vec<_>>()
    );
}

#[test]
fn the_command_quotes_the_program_and_the_file() {
    assert_eq!(command(EXE), format!("\"{EXE}\" \"%1\""));
}

#[test]
fn the_entry_is_for_pdf_files_under_a_verb_of_its_own() {
    assert!(EXTENSIONS.contains(&".pdf"));
    assert_ne!(
        VERB, "PDFTouch.Edit",
        "the Python version's entry is left alone"
    );
    assert_eq!(
        verb_key(".pdf"),
        format!(r"Software\Classes\SystemFileAssociations\.pdf\shell\{VERB}")
    );
}

#[test]
fn the_entry_is_also_for_the_pictures_that_open_as_documents() {
    for extension in [".png", ".jpg", ".jpeg"] {
        assert!(EXTENSIONS.contains(&extension), "{extension}");
    }
}

#[test]
fn registering_writes_the_label_the_icon_and_the_command_and_unregistering_takes_them_away() {
    let mut registry = Fake::default();
    assert!(!is_registered(&mut registry, EXE));

    register(&mut registry, EXE).expect("registered");
    assert!(is_registered(&mut registry, EXE));
    for extension in EXTENSIONS {
        let key = verb_key(extension);
        assert_eq!(registry.get(&key, None).as_deref(), Some(LABEL));
        assert_eq!(
            registry.get(&key, Some("Icon")).as_deref(),
            Some(format!("{EXE},0").as_str())
        );
        assert_eq!(
            registry.get(&format!(r"{key}\command"), None),
            Some(command(EXE))
        );
    }
    assert!(
        !is_registered(&mut registry, r"C:\other\pdftouch.exe"),
        "another path is not this registration"
    );
    assert_eq!(
        registry.keys.len(),
        EXTENSIONS.len() * 2,
        "the verb and its command"
    );

    register(&mut registry, EXE).expect("again");
    assert_eq!(
        registry.keys.len(),
        EXTENSIONS.len() * 2,
        "registering twice adds nothing"
    );

    unregister(&mut registry).expect("removed");
    assert!(registry.keys.is_empty());
    unregister(&mut registry).expect("nothing to remove is fine");
}

#[test]
fn reg_exe_is_asked_the_way_it_is_spoken_to() {
    assert_eq!(
        add_args(r"Software\X", None, "v"),
        [
            "add",
            r"HKCU\Software\X",
            "/ve",
            "/t",
            "REG_SZ",
            "/d",
            "v",
            "/f"
        ]
    );
    assert_eq!(
        add_args(r"Software\X", Some("Icon"), "a,0"),
        [
            "add",
            r"HKCU\Software\X",
            "/v",
            "Icon",
            "/t",
            "REG_SZ",
            "/d",
            "a,0",
            "/f"
        ]
    );
    assert_eq!(
        query_args(r"Software\X", None),
        ["query", r"HKCU\Software\X", "/ve"]
    );
    assert_eq!(
        delete_args(r"Software\X"),
        ["delete", r"HKCU\Software\X", "/f"]
    );
}

#[test]
fn the_answer_of_reg_query_is_read_whatever_the_spacing() {
    let output = "\r\nHKEY_CURRENT_USER\\Software\\X\\command\r\n    (Default)    REG_SZ    \"C:\\a b\\p.exe\" \"%1\"\r\n\r\n";
    assert_eq!(
        parse_query(output).as_deref(),
        Some("\"C:\\a b\\p.exe\" \"%1\"")
    );
    assert_eq!(
        parse_query("ERROR: The system was unable to find the specified registry key"),
        None
    );
    assert_eq!(parse_query(""), None);
}
