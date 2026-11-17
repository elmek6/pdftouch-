//! The layer rule of `AGENTS.md`: a crate may depend only on crates of a lower layer, and
//! the window library lives in the top layer alone. Reads the `Cargo.toml` files as text,
//! so it needs neither `cargo metadata` nor a parser crate.

use std::fs;
use std::path::PathBuf;

/// One workspace crate and where it sits.
struct Layer {
    /// The crate's name.
    name: &'static str,
    /// 0 is the bottom.
    level: u8,
}

/// The table of `AGENTS.md`. A new crate must be added here, on purpose.
const LAYERS: &[Layer] = &[
    Layer {
        name: "pdftouch-core",
        level: 0,
    },
    Layer {
        name: "pdftouch-print",
        level: 0,
    },
    Layer {
        name: "pdftouch-settings",
        level: 0,
    },
    Layer {
        name: "pdftouch-pdf",
        level: 1,
    },
    Layer {
        name: "pdftouch-doc",
        level: 2,
    },
    Layer {
        name: "pdftouch-pdfium",
        level: 3,
    },
    Layer {
        name: "pdftouch-app",
        level: 4,
    },
    Layer {
        name: "pdftouch-mcp",
        level: 4,
    },
];

/// Outside crates that belong to one layer only: (dependency, the only level that may use it).
const CONFINED: &[(&str, u8)] = &[
    ("eframe", 4),
    ("slint", 4),
    ("slint-build", 4),
    ("egui", 4),
    ("rfd", 4),
    ("clipboard-win", 4),
    ("windows-sys", 4),
    ("winit", 4),
    ("wgpu", 4),
    ("glow", 4),
    ("pdfium-render", 3),
    ("winresource", 4),
    ("image", 1),
];

/// Outside crates that only the listed workspace crates may use: (dependency, crate).
const OWNED: &[(&str, &str)] = &[
    ("serde", "pdftouch-mcp"),
    ("serde_json", "pdftouch-mcp"),
    ("sha2", "pdftouch-mcp"),
];

/// The folder that holds the workspace `Cargo.toml`.
fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

/// The dependency names a manifest lists, of every kind.
fn dependencies(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in manifest.lines() {
        let line = line.trim();
        if let Some(header) = line.strip_prefix('[') {
            let header = header.trim_end_matches(']');
            inside = header.ends_with("dependencies");
            continue;
        }
        if inside
            && !line.is_empty()
            && !line.starts_with('#')
            && let Some((name, _)) = line.split_once('=')
        {
            names.push(name.trim().to_string());
        }
    }
    names
}

fn level_of(name: &str) -> Option<u8> {
    LAYERS
        .iter()
        .find(|layer| layer.name == name)
        .map(|layer| layer.level)
}

#[test]
fn every_crate_is_in_the_table() {
    let crates = workspace_root().join("crates");
    let mut found = Vec::new();
    for entry in fs::read_dir(&crates).expect("the crates folder is there") {
        let entry = entry.expect("a directory entry");
        if entry.path().join("Cargo.toml").is_file() {
            found.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    for name in &found {
        assert!(
            level_of(name).is_some(),
            "{name} is not in the layer table (AGENTS.md and tests/layers.rs)"
        );
    }
    for layer in LAYERS {
        assert!(
            found.iter().any(|name| name == layer.name),
            "{} is in the layer table but not in crates/",
            layer.name
        );
    }
}

#[test]
fn a_crate_depends_on_lower_layers_only() {
    for layer in LAYERS {
        let path = workspace_root()
            .join("crates")
            .join(layer.name)
            .join("Cargo.toml");
        let manifest = fs::read_to_string(&path).expect("the manifest is readable");
        for dependency in dependencies(&manifest) {
            if let Some(level) = level_of(&dependency) {
                assert!(
                    level < layer.level,
                    "{} (layer {}) depends on {dependency} (layer {level}): only a lower layer is allowed",
                    layer.name,
                    layer.level
                );
            }
        }
    }
}

#[test]
fn outside_crates_stay_in_their_layer() {
    for layer in LAYERS {
        let path = workspace_root()
            .join("crates")
            .join(layer.name)
            .join("Cargo.toml");
        let manifest = fs::read_to_string(&path).expect("the manifest is readable");
        for dependency in dependencies(&manifest) {
            for (confined, level) in CONFINED {
                if dependency == *confined {
                    assert_eq!(
                        layer.level, *level,
                        "{} uses {dependency}, which belongs to layer {level} only",
                        layer.name
                    );
                }
            }
        }
    }
}

#[test]
fn owned_outside_crates_stay_in_their_crate() {
    for layer in LAYERS {
        let path = workspace_root()
            .join("crates")
            .join(layer.name)
            .join("Cargo.toml");
        let manifest = fs::read_to_string(&path).expect("the manifest is readable");
        for dependency in dependencies(&manifest) {
            for (owned, owner) in OWNED {
                if dependency == *owned {
                    assert_eq!(
                        layer.name, *owner,
                        "{} uses {dependency}, which only {owner} may use",
                        layer.name
                    );
                }
            }
        }
    }
}

#[test]
fn the_core_has_no_dependencies() {
    let path = workspace_root()
        .join("crates")
        .join("pdftouch-core")
        .join("Cargo.toml");
    let manifest = fs::read_to_string(&path).expect("the manifest is readable");
    assert_eq!(dependencies(&manifest), Vec::<String>::new());
}
