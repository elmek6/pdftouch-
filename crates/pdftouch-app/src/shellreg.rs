//! Windows Explorer integration: "Edit with PDF Touch+" in the right-click menu of PDF files.
//!
//! Writes only under `HKEY_CURRENT_USER\Software\Classes\SystemFileAssociations`, so it
//! needs no administrator rights, touches no other program's file association and affects
//! the current Windows user only. The verb has a name of its own, so the Python version's
//! entry (`PDFTouch.Edit`) and this one live side by side.
//!
//! What is written is worked out here and handed to a [`Registry`]; the real one,
//! [`RegExe`], asks Windows' own `reg.exe`, which needs no unsafe code and no extra
//! library. Tests use an in-memory registry, so no test ever touches the real one.

use std::process::Command;

/// The verb under `shell\`.
pub const VERB: &str = "PDFTouchPlus.Edit";
/// What the menu entry says.
pub const LABEL: &str = "Edit with PDF Touch+";
/// The file types the "Edit with" entry is added for: PDF and the pictures that open as
/// documents (the Python version also lists BMP, GIF, TIFF and WebP, which this one cannot read).
pub const EXTENSIONS: &[&str] = &[".pdf", ".png", ".jpg", ".jpeg"];
/// The file types the program is offered as a viewer for in Default apps.
pub const VIEWER_EXTENSIONS: &[&str] = &[".pdf"];

/// What the program needs from the registry (always under `HKEY_CURRENT_USER`).
pub trait Registry {
    /// Make a key and set one of its values; `None` is the key's default value.
    fn set(&mut self, key: &str, name: Option<&str>, value: &str) -> Result<(), String>;

    /// A value of a key, if the key and the value are there.
    fn get(&mut self, key: &str, name: Option<&str>) -> Option<String>;

    /// Delete a key that has no subkeys. A key that is not there is not an error.
    fn delete(&mut self, key: &str) -> Result<(), String>;

    /// Delete one value of a key. A value that is not there is not an error.
    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String>;
}

/// The program id the PDF viewer entry points at.
pub const PROG_ID: &str = "PDFTouchPlus.Document";
/// The name the program is listed under in Windows' Default apps.
pub const APP_NAME: &str = "PDF Touch+";
/// The key the program's capabilities are described under.
pub const CAPABILITIES: &str = r"Software\PDFTouchPlus\Capabilities";

/// The keys of the viewer entry, children before parents, so they can be deleted in order.
fn viewer_keys(exe_name: &str) -> Vec<String> {
    let classes = format!(r"Software\Classes\{PROG_ID}");
    let app = format!(r"Software\Classes\Applications\{exe_name}");
    vec![
        format!(r"{classes}\shell\open\command"),
        format!(r"{classes}\shell\open"),
        format!(r"{classes}\shell"),
        format!(r"{classes}\DefaultIcon"),
        classes,
        format!(r"{app}\shell\open\command"),
        format!(r"{app}\shell\open"),
        format!(r"{app}\shell"),
        format!(r"{app}\SupportedTypes"),
        app,
        format!(r"{CAPABILITIES}\FileAssociations"),
        CAPABILITIES.to_owned(),
        r"Software\PDFTouchPlus".to_owned(),
    ]
}

/// The file name of the program, as Windows lists it among the applications.
fn exe_name(exe: &str) -> &str {
    exe.rsplit(['\\', '/']).next().unwrap_or(exe)
}

/// Whether the program is offered as a PDF viewer.
pub fn is_viewer(registry: &mut dyn Registry, exe: &str) -> bool {
    let key = format!(r"Software\Classes\{PROG_ID}\shell\open\command");
    registry
        .get(&key, None)
        .is_some_and(|value| value.eq_ignore_ascii_case(&command(exe)))
}

/// Offer the program as a PDF viewer: it is then listed in Windows' Default apps and in
/// "Open with". Windows keeps the *choice* of the default program to the person (an
/// application may not make it for them), so this is the half a program can do; the other
/// half is picking it under Settings > Apps > Default apps.
pub fn register_viewer(registry: &mut dyn Registry, exe: &str) -> Result<(), String> {
    let classes = format!(r"Software\Classes\{PROG_ID}");
    registry.set(&classes, None, "PDF Document (PDF Touch+)")?;
    registry.set(
        &format!(r"{classes}\DefaultIcon"),
        None,
        &format!("{exe},0"),
    )?;
    registry.set(
        &format!(r"{classes}\shell\open\command"),
        None,
        &command(exe),
    )?;
    let app = format!(r"Software\Classes\Applications\{}", exe_name(exe));
    registry.set(&app, Some("FriendlyAppName"), APP_NAME)?;
    registry.set(&format!(r"{app}\shell\open\command"), None, &command(exe))?;
    registry.set(&format!(r"{app}\SupportedTypes"), Some(".pdf"), "")?;
    for extension in VIEWER_EXTENSIONS {
        registry.set(
            &format!(r"Software\Classes\{extension}\OpenWithProgids"),
            Some(PROG_ID),
            "",
        )?;
        registry.set(
            &format!(r"{CAPABILITIES}\FileAssociations"),
            Some(extension),
            PROG_ID,
        )?;
    }
    registry.set(CAPABILITIES, Some("ApplicationName"), APP_NAME)?;
    registry.set(
        CAPABILITIES,
        Some("ApplicationDescription"),
        "PDF object editor and viewer",
    )?;
    registry.set(
        r"Software\RegisteredApplications",
        Some("PDFTouchPlus"),
        CAPABILITIES,
    )
}

/// Take the viewer entry away again.
pub fn unregister_viewer(registry: &mut dyn Registry, exe: &str) -> Result<(), String> {
    registry.delete_value(r"Software\RegisteredApplications", "PDFTouchPlus")?;
    for extension in VIEWER_EXTENSIONS {
        registry.delete_value(
            &format!(r"Software\Classes\{extension}\OpenWithProgids"),
            PROG_ID,
        )?;
    }
    for key in viewer_keys(exe_name(exe)) {
        registry.delete(&key)?;
    }
    Ok(())
}

/// The page of Windows' Settings where the default program of a file type is chosen.
pub const DEFAULT_APPS_PAGE: &str = "ms-settings:defaultapps";

/// The key of the verb for a file type.
pub fn verb_key(extension: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\{extension}\shell\{VERB}")
}

/// The command line the entry runs for a program at `exe`: the program and the file.
pub fn command(exe: &str) -> String {
    format!("\"{exe}\" \"%1\"")
}

/// Whether the entry for the first file type already runs `exe`.
pub fn is_registered(registry: &mut dyn Registry, exe: &str) -> bool {
    let Some(extension) = EXTENSIONS.first() else {
        return false;
    };
    let key = format!(r"{}\command", verb_key(extension));
    registry
        .get(&key, None)
        .is_some_and(|value| value.eq_ignore_ascii_case(&command(exe)))
}

/// Add the menu entry for every file type.
pub fn register(registry: &mut dyn Registry, exe: &str) -> Result<(), String> {
    for extension in EXTENSIONS {
        let key = verb_key(extension);
        registry.set(&key, None, LABEL)?;
        registry.set(&key, Some("Icon"), &format!("{exe},0"))?;
        registry.set(&format!(r"{key}\command"), None, &command(exe))?;
    }
    Ok(())
}

/// Take the menu entry away again.
pub fn unregister(registry: &mut dyn Registry) -> Result<(), String> {
    for extension in EXTENSIONS {
        let key = verb_key(extension);
        registry.delete(&format!(r"{key}\command"))?;
        registry.delete(&key)?;
    }
    Ok(())
}

// ----------------------------------------------------------------------------- reg.exe

/// The real registry, asked through `reg.exe`.
pub struct RegExe;

/// The arguments `reg add` takes to set a value.
pub fn add_args(key: &str, name: Option<&str>, value: &str) -> Vec<String> {
    let mut args = vec!["add".to_owned(), format!(r"HKCU\{key}")];
    match name {
        Some(name) => args.extend(["/v".to_owned(), name.to_owned()]),
        None => args.push("/ve".to_owned()),
    }
    args.extend([
        "/t".to_owned(),
        "REG_SZ".to_owned(),
        "/d".to_owned(),
        value.to_owned(),
        "/f".to_owned(),
    ]);
    args
}

/// The arguments `reg query` takes to read a value.
pub fn query_args(key: &str, name: Option<&str>) -> Vec<String> {
    let mut args = vec!["query".to_owned(), format!(r"HKCU\{key}")];
    match name {
        Some(name) => args.extend(["/v".to_owned(), name.to_owned()]),
        None => args.push("/ve".to_owned()),
    }
    args
}

/// The arguments `reg delete` takes to remove one value.
pub fn delete_value_args(key: &str, name: &str) -> Vec<String> {
    vec![
        "delete".to_owned(),
        format!(r"HKCU\{key}"),
        "/v".to_owned(),
        name.to_owned(),
        "/f".to_owned(),
    ]
}

/// The arguments `reg delete` takes to remove a key.
pub fn delete_args(key: &str) -> Vec<String> {
    vec!["delete".to_owned(), format!(r"HKCU\{key}"), "/f".to_owned()]
}

/// The value in the output of `reg query`: the text after the type on the value's line.
pub fn parse_query(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let (_, rest) = line.split_once("REG_SZ")?;
        Some(rest.trim().to_owned())
    })
}

/// A console program run without flashing a console window of its own.
pub fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

fn run(args: &[String]) -> Result<std::process::Output, String> {
    quiet("reg")
        .args(args)
        .output()
        .map_err(|error| format!("reg.exe could not be run: {error}"))
}

impl Registry for RegExe {
    fn set(&mut self, key: &str, name: Option<&str>, value: &str) -> Result<(), String> {
        let output = run(&add_args(key, name, value))?;
        if output.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
        }
    }

    fn get(&mut self, key: &str, name: Option<&str>) -> Option<String> {
        let output = run(&query_args(key, name)).ok()?;
        output
            .status
            .success()
            .then(|| parse_query(&String::from_utf8_lossy(&output.stdout)))
            .flatten()
    }

    fn delete(&mut self, key: &str) -> Result<(), String> {
        // a key that is already gone makes `reg delete` fail, which is what we wanted
        let _ = run(&delete_args(key))?;
        Ok(())
    }

    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
        let _ = run(&delete_value_args(key, name))?;
        Ok(())
    }
}
