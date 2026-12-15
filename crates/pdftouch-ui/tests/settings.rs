//! The settings kept between runs, without a window: the file, taking over the Python
//! version's registry values, and what the shell remembers (recent files, last folder, the
//! filter, the style of the last text).

use std::path::PathBuf;

use pdftouch_core::kinds::Kind;
use pdftouch_core::pagerange::PageSize;
use pdftouch_settings::{PrintSetting, Setting};
use pdftouch_ui::shell::{FaceId, MAX_RECENT, Shell};
use pdftouch_ui::store::{Store, WindowState};

/// A folder of its own for a test, empty.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("pdftouch-b5-{name}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    folder
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

#[test]
fn values_survive_a_round_trip_through_the_file() {
    let file = folder("round").join("settings.txt");
    let mut store = Store::load(&file);
    store.put_flag(Setting::Thumbnails, false);
    store.put_text(Setting::LastDir, "C:\\Some folder\\tab\there");
    store.put_list(Setting::Recent, strings(&["a\nb", "", "c"]));
    let again = Store::load(&file);
    assert!(!again.flag(Setting::Thumbnails, true));
    assert_eq!(
        again.text(Setting::LastDir).as_deref(),
        Some("C:\\Some folder\\tab\there")
    );
    assert_eq!(again.list(Setting::Recent), ["a\nb", "", "c"]);
}

#[test]
fn what_was_never_set_is_the_default_and_a_flag_reads_both_spellings() {
    let mut store = Store::in_memory();
    assert!(store.flag(Setting::Thumbnails, true));
    assert!(!store.flag(Setting::Thumbnails, false));
    assert!(store.list(Setting::Recent).is_empty());
    assert_eq!(store.text(Setting::LastDir), None);
    store.put_text(Setting::Continuous, "TRUE");
    assert!(store.flag(Setting::Continuous, false));
    store.put_text(Setting::Continuous, "0");
    assert!(!store.flag(Setting::Continuous, true));
    store.put_text(Setting::Continuous, "maybe");
    assert!(store.flag(Setting::Continuous, true));
}

#[test]
fn a_damaged_file_is_an_empty_one_and_the_next_save_repairs_it() {
    let file = folder("damaged").join("settings.txt");
    std::fs::write(&file, b"\xff\xfe\x00garbage without tabs\n\n\t\tx\n").expect("written");
    let mut store = Store::load(&file);
    assert!(store.list(Setting::Recent).is_empty());
    store.put_flag(Setting::Thumbnails, true);
    assert!(Store::load(&file).flag(Setting::Thumbnails, false));
    let missing = Store::load(&folder("none").join("nothing.txt"));
    assert!(missing.list(Setting::Recent).is_empty());
}

#[test]
fn an_old_spelling_of_a_key_finds_the_same_setting() {
    let file = folder("case").join("settings.txt");
    std::fs::write(&file, "HIDDENKINDS\tTEXT\n").expect("written");
    assert_eq!(Store::load(&file).list(Setting::HiddenKinds), ["TEXT"]);
}

#[test]
fn the_python_versions_registry_values_are_taken_over_once() {
    let dump = [
        "",
        "HKEY_CURRENT_USER\\Software\\PDFTouch\\PDFTouch",
        "    geometry    REG_BINARY    01D9D0CB",
        "    thumbnails    REG_SZ    false",
        "    lastDir    REG_SZ    C:\\Users\\me\\Documents",
        "    recent    REG_MULTI_SZ    C:\\a.pdf\\0C:\\b.pdf",
        "    hiddenKinds    REG_MULTI_SZ    TEXT\\0IMAGE",
        "    addText    REG_SZ    whatever",
        "",
        "HKEY_CURRENT_USER\\Software\\PDFTouch\\PDFTouch\\print",
        "    printer    REG_SZ    Some printer",
    ]
    .join("\n");
    let mut store = Store::in_memory();
    store.put_flag(Setting::Continuous, true);
    store.import_qsettings(&dump);
    assert!(!store.flag(Setting::Thumbnails, true));
    assert_eq!(
        store.text(Setting::LastDir).as_deref(),
        Some("C:\\Users\\me\\Documents")
    );
    assert_eq!(store.list(Setting::Recent), ["C:\\a.pdf", "C:\\b.pdf"]);
    assert_eq!(store.list(Setting::HiddenKinds), ["TEXT", "IMAGE"]);
    // what is not shared stays out, and what is already set here is not overwritten
    assert!(store.list(Setting::Geometry).is_empty());
    assert!(store.list(Setting::AddText).is_empty());
    assert!(store.list(Setting::Splitter4).is_empty());
    assert!(store.text(PrintSetting::Printer).is_none());
    store.put_flag(Setting::Thumbnails, true);
    store.import_qsettings(&dump);
    assert!(store.flag(Setting::Thumbnails, false));
}

#[test]
fn a_window_size_that_cannot_be_right_is_not_believed() {
    let mut store = Store::in_memory();
    assert_eq!(store.window(), None);
    let good = WindowState {
        width: 1200.0,
        height: 800.0,
        maximized: true,
        position: None,
    };
    store.put_window(good);
    assert_eq!(store.window(), Some(good));
    for (width, height) in [
        (10.0, 800.0),
        (1200.0, 5.0),
        (f32::NAN, 800.0),
        (99_999.0, 800.0),
    ] {
        store.put_window(WindowState {
            width,
            height,
            maximized: false,
            position: None,
        });
        assert_eq!(store.window(), None, "{width} x {height}");
    }
}

#[test]
fn a_window_position_is_stored_and_an_old_record_without_one_still_reads() {
    let mut store = Store::in_memory();
    let placed = WindowState {
        width: 1200.0,
        height: 800.0,
        maximized: false,
        position: Some((-1920, 40)),
    };
    store.put_window(placed);
    assert_eq!(store.window(), Some(placed));
    // an old three-value record
    store.put_list(
        Setting::Window,
        vec!["900".to_owned(), "700".to_owned(), "true".to_owned()],
    );
    assert_eq!(store.window().map(|window| window.position), Some(None));
    // a damaged position drops only the position
    store.put_list(
        Setting::Window,
        ["900", "700", "false", "9999999", "1"]
            .map(str::to_owned)
            .to_vec(),
    );
    let read = store.window();
    assert_eq!(read.map(|window| window.position), Some(None));
    assert_eq!(read.map(|window| window.width), Some(900.0));
}

#[test]
fn the_shell_remembers_the_folder_and_keeps_the_recent_list_short_and_without_repeats() {
    let dir = folder("recent");
    let mut shell = Shell::with_store(Store::load(&dir.join("settings.txt")));
    let mut paths = Vec::new();
    for number in 0..(MAX_RECENT + 3) {
        let mut seed = Shell::new();
        seed.new_document(PageSize::A4).expect("new");
        let path = dir.join(format!("file{number}.pdf"));
        seed.save(Some(path.clone())).expect("saved");
        paths.push(path);
    }
    for path in &paths {
        shell.open_path(path).expect("opened");
    }
    let recent = shell.recent();
    assert_eq!(recent.len(), MAX_RECENT);
    assert_eq!(recent[0], *paths.last().expect("some"));
    // opening a file again moves it to the top, not twice into the list
    shell.open_path(&paths[5]).expect("opened again");
    let recent = shell.recent();
    assert_eq!(recent[0], paths[5]);
    assert_eq!(recent.iter().filter(|path| **path == paths[5]).count(), 1);
    assert_eq!(shell.last_dir().as_deref(), Some(dir.as_path()));
    // the next run starts from the same list
    let next = Shell::with_store(Store::load(&dir.join("settings.txt")));
    assert_eq!(next.recent(), shell.recent());
    // a file that is gone is not offered
    std::fs::remove_file(&paths[5]).expect("removed");
    assert!(!shell.recent().contains(&paths[5]));
    shell.clear_recent();
    assert!(shell.recent().is_empty());
}

#[test]
fn saving_a_new_document_puts_it_on_the_recent_list() {
    let dir = folder("saved");
    let mut shell = Shell::with_store(Store::in_memory());
    shell.new_document(PageSize::A4).expect("new");
    let path = dir.join("made.pdf");
    shell.save(Some(path.clone())).expect("saved");
    assert_eq!(shell.recent(), [path]);
}

#[test]
fn the_filter_comes_back_the_way_it_was_left() {
    let file = folder("filter").join("settings.txt");
    let mut shell = Shell::with_store(Store::load(&file));
    shell.toggle_kind(Kind::Text);
    shell.toggle_kind(Kind::Image);
    let next = Shell::with_store(Store::load(&file));
    assert!(next.hidden().contains(&Kind::Text));
    assert!(next.hidden().contains(&Kind::Image));
    assert_eq!(next.hidden().len(), 2);
    shell.show_all_kinds();
    assert!(Shell::with_store(Store::load(&file)).hidden().is_empty());
}

#[test]
fn the_style_of_the_last_text_is_read_back_and_nonsense_gives_the_default() {
    let mut store = Store::in_memory();
    store.put_list(
        Setting::AddText,
        strings(&["C:\\Fonts\\a.ttf", "1", "18", "1", "0.5", "0"]),
    );
    let shell = Shell::with_store(store);
    let style = shell.text_style();
    assert_eq!(
        style.face,
        Some(FaceId {
            path: PathBuf::from("C:\\Fonts\\a.ttf"),
            index: 1
        })
    );
    assert_eq!(style.size, 18.0);
    assert_eq!(style.color.g, 0.5);
    for bad in [
        strings(&["x"]),
        strings(&["", "0", "nan", "0", "0", "0"]),
        strings(&["", "-1", "12", "0", "0", "0"]),
    ] {
        let mut store = Store::in_memory();
        store.put_list(Setting::AddText, bad);
        assert_eq!(Shell::with_store(store).text_style().size, 12.0);
    }
    let mut store = Store::in_memory();
    store.put_list(
        Setting::AddText,
        strings(&["", "0", "99999", "7", "-3", "0"]),
    );
    let style = Shell::with_store(store).text_style().clone();
    assert_eq!(style.size, 500.0);
    assert_eq!((style.color.r, style.color.g), (1.0, 0.0));
}
