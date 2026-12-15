//! The user's settings on disk, and taking over the Python version's.
//!
//! The names of the keys are [`pdftouch_settings`]'s; this module keeps their values. The file is
//! plain text, one setting a line: the stored name, then its values, separated by tabs (a
//! setting is a list of texts; a flag is `true` or `false`). A line that cannot be read is
//! skipped, a file that cannot be read is an empty one, and a file that cannot be written is
//! no reason to stop: settings are a convenience, never a cause of a crash.
//!
//! The Python version kept its settings in the registry (`QSettings`). The first time this
//! program runs, without a file of its own, it asks `reg.exe` for that key and takes over what
//! it understands (the recent files, the last folder, the filter and the thumbnails), so the
//! person does not start from nothing. Qt's own binary window state cannot be read and is left.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pdftouch_settings::{Setting, SettingKey};

/// The folder under `%LOCALAPPDATA%` the file lives in.
const FOLDER: &str = "PDFTouch";
/// The file's name.
const FILE: &str = "settings.txt";
/// The registry key the Python version stored its settings under.
pub const QSETTINGS_KEY: &str = r"HKCU\Software\PDFTouch\PDFTouch";

/// The settings and where they are kept.
#[derive(Debug, Default)]
pub struct Store {
    values: BTreeMap<String, Vec<String>>,
    path: Option<PathBuf>,
}

impl Store {
    /// Settings kept in memory only: what tests and a window without a profile use.
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// The settings of the person running the program, taking over the Python version's when
    /// there is no file yet.
    pub fn open() -> Self {
        let Some(path) = default_path() else {
            return Self::in_memory();
        };
        let mut store = Self::load(&path);
        if !path.exists()
            && let Some(dump) = query_qsettings()
        {
            store.import_qsettings(&dump);
            store.save();
        }
        store
    }

    /// Read a settings file; one that is missing or unreadable gives an empty store that
    /// will write to that path.
    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        Self {
            values: parse(&text),
            path: Some(path.to_path_buf()),
        }
    }

    /// The values of a setting; empty when it was never set.
    pub fn list<K: SettingKey>(&self, key: K) -> Vec<String> {
        self.values
            .get(&normal(key.stored_name()))
            .cloned()
            .unwrap_or_default()
    }

    /// The first value of a setting.
    pub fn text<K: SettingKey>(&self, key: K) -> Option<String> {
        self.list(key).into_iter().next()
    }

    /// A yes/no setting, `default` when it was never set or is not one.
    pub fn flag<K: SettingKey>(&self, key: K, default: bool) -> bool {
        match self.text(key).as_deref().map(str::to_ascii_lowercase) {
            Some(value) if value == "true" || value == "1" => true,
            Some(value) if value == "false" || value == "0" => false,
            _ => default,
        }
    }

    /// Set a setting to a list of values, and write the file.
    pub fn put_list<K: SettingKey>(&mut self, key: K, values: Vec<String>) {
        self.values.insert(normal(key.stored_name()), values);
        self.save();
    }

    /// Set a setting to one text.
    pub fn put_text<K: SettingKey>(&mut self, key: K, value: &str) {
        self.put_list(key, vec![value.to_owned()]);
    }

    /// Set a yes/no setting.
    pub fn put_flag<K: SettingKey>(&mut self, key: K, on: bool) {
        self.put_text(key, if on { "true" } else { "false" });
    }

    /// Write the file: to a neighbour first, then over the old one, so a crash in between
    /// leaves the old settings and not half of the new.
    pub fn save(&self) {
        let Some(path) = &self.path else { return };
        if let Some(folder) = path.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let temporary = path.with_extension("tmp");
        if std::fs::write(&temporary, render(&self.values)).is_ok()
            && std::fs::rename(&temporary, path).is_err()
        {
            let _ = std::fs::remove_file(&temporary);
        }
    }

    /// Take over what `reg query` printed for the Python version's key. Only the settings
    /// the two programs share, and only the ones that are not set here yet.
    pub fn import_qsettings(&mut self, dump: &str) {
        for (name, values) in parse_registry(dump) {
            let Some(key) = Setting::from_stored_name(&name) else {
                continue;
            };
            let shared = matches!(
                key,
                Setting::HiddenKinds
                    | Setting::Continuous
                    | Setting::Thumbnails
                    | Setting::LastDir
                    | Setting::Recent
            );
            if shared && !self.values.contains_key(&normal(key.stored_name())) {
                self.values.insert(normal(key.stored_name()), values);
            }
        }
    }
}

/// How large the window was when it was closed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowState {
    /// The inner width, in points.
    pub width: f32,
    /// The inner height, in points.
    pub height: f32,
    /// Whether the window was maximized.
    pub maximized: bool,
    /// Where the window's top left corner was, in screen pixels; `None` when never stored (the
    /// Slint program stores none). Older records have no position.
    pub position: Option<(i32, i32)>,
}

impl WindowState {
    /// The smallest window the program asks for, the same as the window's own minimum.
    pub const MIN: (f32, f32) = (640.0, 420.0);
    /// The largest size believed; a stored size beyond it is a damaged one.
    pub const MAX: f32 = 20_000.0;
    /// The furthest a stored position may be from the origin, in pixels; beyond it is damaged.
    pub const MAX_POSITION: i32 = 100_000;
    /// The window before one was ever stored (Python `resize(1280, 860)`).
    pub const FIRST: Self = Self {
        width: 1280.0,
        height: 860.0,
        maximized: false,
        position: None,
    };

    /// The same window no larger than `room` (the screen's work area, or a smaller screen
    /// than the one it was closed on), and never smaller than `MIN`.
    pub fn fit_into(self, room: (f32, f32)) -> Self {
        let fit = |value: f32, room: f32, least: f32| {
            if room.is_finite() && room > 0.0 {
                value.min(room).max(least)
            } else {
                value
            }
        };
        Self {
            width: fit(self.width, room.0, Self::MIN.0),
            height: fit(self.height, room.1, Self::MIN.1),
            ..self
        }
    }
}

impl Store {
    /// The window as it was last closed; `None` when never stored or not believable.
    pub fn window(&self) -> Option<WindowState> {
        let list = self.list(Setting::Window);
        // an old record has three values; the position (x, y) is the fourth and fifth
        let (width, height, maximized, place) = match &list[..] {
            [width, height, maximized] => (width, height, maximized, None),
            [width, height, maximized, x, y] => (width, height, maximized, Some((x, y))),
            _ => return None,
        };
        let position = place.and_then(|(x, y)| {
            let (x, y) = (x.parse::<i32>().ok()?, y.parse::<i32>().ok()?);
            let near = |value: i32| value.abs() <= WindowState::MAX_POSITION;
            (near(x) && near(y)).then_some((x, y))
        });
        let (width, height) = (width.parse::<f32>().ok()?, height.parse::<f32>().ok()?);
        let sane = |value: f32, least: f32| {
            value.is_finite() && value >= least && value <= WindowState::MAX
        };
        (sane(width, WindowState::MIN.0) && sane(height, WindowState::MIN.1)).then_some(
            WindowState {
                width,
                height,
                maximized: maximized == "true",
                position,
            },
        )
    }

    /// Remember the window.
    pub fn put_window(&mut self, window: WindowState) {
        let mut values = vec![
            window.width.to_string(),
            window.height.to_string(),
            window.maximized.to_string(),
        ];
        if let Some((x, y)) = window.position {
            values.push(x.to_string());
            values.push(y.to_string());
        }
        self.put_list(Setting::Window, values);
    }
}

/// A key as it is looked up: the old settings spelled some keys in other letter case.
fn normal(name: &str) -> String {
    name.to_ascii_lowercase()
}

/// `%LOCALAPPDATA%\PDFTouch\settings.txt`.
pub fn default_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join(FOLDER).join(FILE))
}

/// The text of a settings file.
fn render(values: &BTreeMap<String, Vec<String>>) -> String {
    let mut text = String::new();
    for (name, list) in values {
        text.push_str(name);
        for value in list {
            text.push('\t');
            text.push_str(&escape(value));
        }
        text.push('\n');
    }
    text
}

/// The settings in the text of a file; what cannot be read is left out.
fn parse(text: &str) -> BTreeMap<String, Vec<String>> {
    let mut values = BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let Some(name) = parts.next().filter(|name| !name.is_empty()) else {
            continue;
        };
        values.insert(normal(name), parts.map(unescape).collect());
    }
    values
}

/// A value that may hold tabs, new lines and backslashes, written on one line.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// What [`escape`] wrote.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// The values of `reg query`'s output: `    name    REG_SZ    value` a line. A multi-string
/// (`REG_MULTI_SZ`) is printed with `\0` between its items.
fn parse_registry(dump: &str) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    for line in dump.lines() {
        let Some(line) = line.strip_prefix("    ") else {
            continue;
        };
        let mut parts = line.splitn(3, "    ");
        let (Some(name), Some(kind), Some(data)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let values = match kind.trim() {
            "REG_SZ" => vec![data.trim().to_owned()],
            "REG_MULTI_SZ" => data
                .trim()
                .split("\\0")
                .filter(|item| !item.is_empty())
                .map(str::to_owned)
                .collect(),
            _ => continue,
        };
        found.push((name.trim().to_owned(), values));
    }
    found
}

/// Ask Windows for the Python version's settings; `None` when there are none.
fn query_qsettings() -> Option<String> {
    let output = crate::shellreg::quiet("reg")
        .args(["query", QSETTINGS_KEY])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
