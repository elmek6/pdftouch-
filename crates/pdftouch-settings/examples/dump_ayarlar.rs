//! Dump the persisted setting names for `tools/karsilastir_ayarlar.py`.
//!
//! Output: one `KEY <variant> <stored name>` line per `Setting` and `PrintSetting`, then for every
//! candidate read from stdin (one hex-encoded UTF-8 name per line) a
//! `LOOKUP <hex> <stored name>|NONE` line. Text goes out as hex, so nothing is ambiguous.

use std::io::{self, BufRead, Write};

use pdftouch_settings::{PrintSetting, Setting, SettingKey};

const MAIN: [Setting; 11] = [
    Setting::Geometry,
    Setting::Splitter4,
    Setting::HiddenKinds,
    Setting::Continuous,
    Setting::Thumbnails,
    Setting::LastDir,
    Setting::Recent,
    Setting::AddText,
    Setting::Theme,
    Setting::Window,
    Setting::Tabs,
];

const PRINT: [PrintSetting; 12] = [
    PrintSetting::Printer,
    PrintSetting::Subset,
    PrintSetting::Arrange,
    PrintSetting::Rotate,
    PrintSetting::What,
    PrintSetting::PageScaling,
    PrintSetting::Reverse,
    PrintSetting::Collate,
    PrintSetting::AutoRotate,
    PrintSetting::AutoCenter,
    PrintSetting::PositionX,
    PrintSetting::PositionY,
];

fn unhex(text: &str) -> Option<String> {
    let bytes = (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

fn resolve(name: &str) -> Option<&'static str> {
    Setting::from_stored_name(name)
        .map(Setting::stored_name)
        .or_else(|| PrintSetting::from_stored_name(name).map(PrintSetting::stored_name))
}

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for key in MAIN {
        writeln!(out, "KEY {key:?} {}", key.stored_name())?;
    }
    for key in PRINT {
        writeln!(out, "KEY {key:?} {}", key.stored_name())?;
    }
    for line in io::stdin().lock().lines() {
        let line = line?;
        let hex = line.trim();
        let found = unhex(hex).as_deref().and_then(resolve).unwrap_or("NONE");
        writeln!(out, "LOOKUP {hex} {found}")?;
    }
    out.flush()
}
