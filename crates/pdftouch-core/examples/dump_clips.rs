//! Dump what copying, pasting and restacking a page object produces, for comparison
//! against the Python implementation during the migration.
//!
//! Usage: `cargo run --example dump_clips -- <directory>`
//!
//! A case file describes the source page (`FONT`, `XOBJ`, `EGS`, `SH`, `CS`, `PAT`,
//! `BODY`), the target page (`TBODY`, plus `T...` resources) and one operation (`DO`).
//! The Python side builds the same two pages out of the same hex. Snippets and the whole
//! resulting content stream are printed as hex: the comparison is byte for byte, and no
//! document content is ever readable (Invariant 7).

#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::{env, fs, path::PathBuf};

use pdftouch_core::clipboard::{
    Clip, ClipResource, ClipSource, DocumentId, PasteTarget, copy_objects, free_clip_name,
    paste_all, snippet, to_back, to_front,
};
use pdftouch_core::editor::{PageEditor, PageModel, ResourceCategory, Result};
use pdftouch_core::fonts::{FontDict, FontInfo};
use pdftouch_core::interpreter::Resources;
use pdftouch_core::lexer::{Dict, Lexer, Name, Object, Token};

/// One resource of a page: which bucket, what name, and the object behind it.
#[derive(Debug, Clone, Default)]
struct Bucket {
    /// Resource name -> the object's id, which is what a model hands out.
    names: BTreeMap<String, usize>,
}

/// A page with the six resource buckets the clipboard copies.
#[derive(Default)]
struct TestModel {
    buckets: BTreeMap<&'static str, Bucket>,
    /// Font dictionaries by object id, so a pasted font can be read again.
    font_dicts: BTreeMap<usize, FontDict>,
    /// XObject dictionaries by object id.
    xobject_dicts: BTreeMap<usize, Dict>,
    loaded: BTreeMap<String, FontInfo>,
    /// The `/GSaN` dictionaries this page has made, in the order it made them.
    alphas: Vec<Alpha>,
}

/// One `/GSaN` dictionary: alpha only, so a later call can reuse it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Alpha {
    /// Its number, so the name is `GSa{number}`.
    number: usize,
    /// `/ca`.
    fill: f64,
    /// `/CA`.
    stroke: f64,
}

impl TestModel {
    fn bucket(&mut self, category: ResourceCategory) -> &mut Bucket {
        self.buckets.entry(category.key()).or_default()
    }

    fn look(&self, category: ResourceCategory, name: &str) -> Option<usize> {
        self.buckets.get(category.key())?.names.get(name).copied()
    }

    fn load_fonts(&mut self) {
        let fonts = self.buckets.get("Font").cloned().unwrap_or_default();
        self.loaded = fonts
            .names
            .iter()
            .filter_map(|(name, id)| {
                let dict = self.font_dicts.get(id)?;
                FontInfo::load(name.clone(), dict)
                    .ok()
                    .map(|info| (name.clone(), info))
            })
            .collect();
    }
}

impl Resources for TestModel {
    fn xobject_dict(&self, name: &str) -> Option<&Dict> {
        self.xobject_dicts
            .get(&self.look(ResourceCategory::XObject, name)?)
    }

    fn font(&self, name: &str) -> Option<&FontInfo> {
        self.loaded.get(name)
    }
}

impl PageModel for TestModel {
    type Resource = usize;

    fn resource(&self, category: ResourceCategory, name: &str) -> Option<usize> {
        self.look(category, name)
    }

    fn add_resource(&mut self, category: ResourceCategory, resource: usize) -> Name {
        let prefix = category.prefix().expect("insert adds fonts and xobjects");
        let bucket = self.bucket(category);
        if let Some((name, _)) = bucket.names.iter().find(|(_, id)| **id == resource) {
            return Name::new(name.clone());
        }
        let name = (1usize..)
            .map(|n| format!("{prefix}{n}"))
            .find(|name| !bucket.names.contains_key(name))
            .expect("there is always a free number");
        bucket.names.insert(name.clone(), resource);
        if category == ResourceCategory::Font {
            self.load_fonts();
        }
        Name::new(name)
    }

    fn add_clip_resource(&mut self, resource: &ClipResource<usize>) -> Name {
        let category = resource.category;
        let bucket = self.bucket(category);
        // the very same object already under that name: reuse it, as the Python does
        if let (Some(existing), Some(source)) = (bucket.names.get(&resource.name), resource.source)
            && *existing == source
        {
            return Name::new(resource.name.clone());
        }
        let taken: Vec<String> = bucket.names.keys().cloned().collect();
        let name = free_clip_name(&resource.name, |candidate| {
            taken.iter().any(|known| known == candidate)
        });
        // the copy is a new object of the target document, but it holds the same
        // dictionary, so the id of the source object names it well enough here
        let id = resource.source.unwrap_or_default();
        self.bucket(category).names.insert(name.clone(), id);
        if category == ResourceCategory::Font {
            self.load_fonts();
        }
        Name::new(name)
    }

    fn alpha_state(&mut self, fill: f64, stroke: f64) -> Name {
        // the Python original walks /GSa1, /GSa2, ... reusing the first alpha-only one
        // whose values match and stopping at the first free number
        for number in 1usize.. {
            let name = format!("GSa{number}");
            if let Some(alpha) = self.alphas.iter().find(|alpha| alpha.number == number) {
                if alpha.fill == fill && alpha.stroke == stroke {
                    return Name::new(name);
                }
                continue;
            }
            if self.look(ResourceCategory::ExtGState, &name).is_some() {
                continue; // a dictionary of the page's own, not one of ours
            }
            self.alphas.push(Alpha {
                number,
                fill,
                stroke,
            });
            self.bucket(ResourceCategory::ExtGState)
                .names
                .insert(name.clone(), 9000 + number);
            return Name::new(name);
        }
        unreachable!("the loop always returns")
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex is ASCII"), 16)
                .expect("the case file must be hex")
        })
        .collect()
}

fn parse_dict(data: &[u8]) -> Dict {
    match Lexer::new(data).read_object() {
        Ok(Token::Object(Object::Dict(dict))) => dict,
        other => panic!("the case file must hold a dictionary, not {other:?}"),
    }
}

/// What one case asks for.
enum Operation {
    /// Copy these objects and paste them into the target page.
    Paste {
        indices: Vec<usize>,
        /// Whether the target page is the page the copy came from.
        same_page: bool,
        /// How many times in a row to paste, to see the offset grow.
        times: usize,
    },
    /// Move one object to the front.
    ToFront(usize),
    /// Move one object to the back.
    ToBack(usize),
}

/// One page built out of the case file's lines.
#[derive(Default)]
struct Page {
    model: TestModel,
    body: Vec<u8>,
}

impl Page {
    /// Add one resource with a fresh object id.
    fn add(&mut self, category: ResourceCategory, name: &str, dict: Option<&[u8]>, id: usize) {
        self.model
            .bucket(category)
            .names
            .insert(name.to_owned(), id);
        match category {
            ResourceCategory::Font => {
                if let Some(data) = dict {
                    self.model.font_dicts.insert(
                        id,
                        FontDict {
                            entries: parse_dict(data),
                            ..FontDict::default()
                        },
                    );
                }
            }
            ResourceCategory::XObject => {
                if let Some(data) = dict {
                    self.model.xobject_dicts.insert(id, parse_dict(data));
                }
            }
            _ => {}
        }
    }
}

/// The category a case-file keyword names.
fn category_of(keyword: &str) -> Option<ResourceCategory> {
    Some(match keyword {
        "FONT" => ResourceCategory::Font,
        "XOBJ" => ResourceCategory::XObject,
        "EGS" => ResourceCategory::ExtGState,
        "SH" => ResourceCategory::Shading,
        "CS" => ResourceCategory::ColorSpace,
        "PAT" => ResourceCategory::Pattern,
        _ => return None,
    })
}

/// The resource names a page holds, bucket by bucket.
fn resource_names(model: &TestModel) -> String {
    ResourceCategory::ALL
        .into_iter()
        .filter_map(|category| {
            let bucket = model.buckets.get(category.key())?;
            if bucket.names.is_empty() {
                return None;
            }
            let names: Vec<&str> = bucket.names.keys().map(String::as_str).collect();
            Some(format!("{}:{}", category.key(), names.join("+")))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Print every snippet the source page can produce, plus the clip the operation copies.
fn dump_source(editor: &PageEditor<TestModel>) {
    for index in 0..editor.objects().len() {
        match snippet(editor, index) {
            Ok(body) => println!("SNIP {index} {}", hex(&body)),
            Err(_) => println!("SNIP {index} ERR"),
        }
    }
}

fn dump_clip(clip: &Clip<usize>) {
    println!(
        "CLIP {} {} {} {}",
        clip.kind.name(),
        clip.count,
        hex(&clip.body),
        clip.resources
            .iter()
            .map(|resource| format!("{}/{}", resource.category.key(), resource.name))
            .collect::<Vec<_>>()
            .join(",")
    );
}

fn run(case: &str) -> Result<()> {
    let mut source = Page::default();
    let mut target = Page::default();
    let mut operation = None;
    let mut next_id = 1;
    for line in case.lines() {
        let mut words = line.splitn(3, ' ');
        let (keyword, second, third) = (words.next(), words.next(), words.next());
        let (page, keyword) = match keyword {
            Some(word) if word.starts_with('T') && word != "TEXT" => {
                (&mut target, word.trim_start_matches('T'))
            }
            Some(word) => (&mut source, word),
            None => continue,
        };
        if let Some(category) = category_of(keyword) {
            let name = second.expect("a resource line names the resource");
            page.add(category, name, third.map(unhex).as_deref(), next_id);
            next_id += 1;
            continue;
        }
        match (keyword, second, third) {
            ("BODY", content, None) => page.body = content.map(unhex).unwrap_or_default(),
            ("ID", Some(id), None) => {
                // the target page holds a copy of the source resource under the same
                // name: a different object, so the paste has to rename
                let (category, name) = id.split_once('/').expect("category/name");
                let category = ResourceCategory::parse(category).expect("a known category");
                target.add(category, name, None, next_id);
                next_id += 1;
            }
            ("DO", Some(what), rest) => {
                let numbers: Vec<usize> = rest
                    .unwrap_or_default()
                    .split(' ')
                    .filter(|word| !word.is_empty())
                    .map(|word| word.parse().expect("a number"))
                    .collect();
                operation = Some(match what {
                    "FRONT" => Operation::ToFront(numbers[0]),
                    "BACK" => Operation::ToBack(numbers[0]),
                    _ => Operation::Paste {
                        same_page: numbers[0] != 0,
                        times: numbers[1],
                        indices: numbers[2..].to_vec(),
                    },
                });
            }
            _ => panic!("unknown case line {line:?}"),
        }
    }
    // the two pages are two pages of one document: every object is known to both
    let fonts = source.model.font_dicts.clone();
    let xobjects = source.model.xobject_dicts.clone();
    source
        .model
        .font_dicts
        .extend(target.model.font_dicts.clone());
    source
        .model
        .xobject_dicts
        .extend(target.model.xobject_dicts.clone());
    target.model.font_dicts.extend(fonts);
    target.model.xobject_dicts.extend(xobjects);
    source.model.load_fonts();
    target.model.load_fonts();

    let mut editor = PageEditor::new(source.model, source.body)?;
    dump_source(&editor);

    match operation.expect("every case has a DO line") {
        Operation::ToFront(index) => {
            let moved = to_front(&mut editor, index)?;
            println!("MOVED {moved}");
            println!("DATA {}", hex(editor.data()));
        }
        Operation::ToBack(index) => {
            let moved = to_back(&mut editor, index)?;
            println!("MOVED {moved}");
            println!("DATA {}", hex(editor.data()));
        }
        Operation::Paste {
            indices,
            same_page,
            times,
        } => {
            let from = ClipSource {
                document: DocumentId(1),
                page: 0,
            };
            let mut clip = copy_objects(&editor, &indices, [1.0, 2.0, 3.0, 4.0], Some(from))?;
            dump_clip(&clip);
            let into = PasteTarget {
                document: DocumentId(if same_page { 1 } else { 2 }),
                page: 0,
            };
            // pasting onto the source page uses the source editor itself
            let mut into_editor = if same_page {
                editor
            } else {
                PageEditor::new(target.model, target.body)?
            };
            for round in 0..times {
                let new = paste_all(&mut into_editor, &mut clip, Some(into), None)?;
                println!("PASTE {round} {} {}", new.start, new.end);
            }
            println!("DATA {}", hex(into_editor.data()));
            println!("NAMES {}", resource_names(into_editor.model()));
            println!(
                "KINDS {}",
                into_editor
                    .objects()
                    .iter()
                    .map(|object| object.kind().name())
                    .collect::<Vec<_>>()
                    .join(",")
            );
        }
    }
    Ok(())
}

fn main() {
    let dir = env::args().nth(1).expect("usage: dump_clips <directory>");
    let mut paths: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("directory must be readable")
        .map(|entry| entry.expect("entry must be readable").path())
        .collect();
    paths.sort();

    for path in paths {
        println!(
            "# {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let case = fs::read_to_string(&path).expect("file must be readable");
        // the two sides name their reasons differently, so only the failure compares
        if run(&case).is_err() {
            println!("ERR");
        }
    }
}
