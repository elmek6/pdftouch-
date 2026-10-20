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
/// The file types the entry is added for. Images follow with image documents (B0/2b).
pub const EXTENSIONS: &[&str] = &[".pdf"];

/// What the program needs from the registry (always under `HKEY_CURRENT_USER`).
pub trait Registry {
    /// Make a key and set one of its values; `None` is the key's default value.
    fn set(&mut self, key: &str, name: Option<&str>, value: &str) -> Result<(), String>;

    /// A value of a key, if the key and the value are there.
    fn get(&mut self, key: &str, name: Option<&str>) -> Option<String>;

    /// Delete a key that has no subkeys. A key that is not there is not an error.
    fn delete(&mut self, key: &str) -> Result<(), String>;
}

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

fn run(args: &[String]) -> Result<std::process::Output, String> {
    Command::new("reg")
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
}
