//! The adding tools: Text, Line and Rectangle, and the fonts new text can be set in.
//!
//! The page view tells the shell where the pointer went (in page points); everything that
//! follows — which font, which placement on a rotated page, the one undo step — is decided
//! here, without a window.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use pdftouch_core::editor::Rgb;
use pdftouch_core::insert::{self, Placement, Point, RectStyle, Stroke};
use pdftouch_core::truetype::{self, FaceInfo, TrueTypeFont};

use super::{Outcome, Shell, said};
use crate::action::Action;

/// The pointer's job on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Select, move and resize objects.
    #[default]
    Select,
    /// A click on the page asks for text to put there.
    Text,
    /// Drag to draw a line.
    Line,
    /// Drag to draw a rectangle.
    Rectangle,
}

impl Tool {
    /// The command that switches to the tool.
    pub fn action(self) -> Action {
        match self {
            Self::Select => Action::SelectTool,
            Self::Text => Action::AddText,
            Self::Line => Action::AddLine,
            Self::Rectangle => Action::AddRectangle,
        }
    }

    /// What the status bar says while the tool is in hand.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Select => "Select tool.",
            Self::Text => "Click where the text goes.",
            Self::Line => "Drag to draw a line.",
            Self::Rectangle => "Drag to draw a rectangle.",
        }
    }

    /// What the thing it adds is called in the status bar.
    pub fn noun(self) -> &'static str {
        match self {
            Self::Select => "Nothing",
            Self::Text => "Text",
            Self::Line => "Line",
            Self::Rectangle => "Rectangle",
        }
    }
}

/// Which face of which font file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FaceId {
    /// The font file.
    pub path: PathBuf,
    /// The face inside it; 0 for a plain `.ttf`.
    pub index: usize,
}

impl FaceId {
    /// The face a font list entry describes.
    pub fn of(face: &FaceInfo) -> Self {
        Self {
            path: face.path.clone(),
            index: face.index,
        }
    }
}

/// How new text is set; the dialog starts from what was used last.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    /// The font, or `None` to take the first sensible one.
    pub face: Option<FaceId>,
    /// The size in points.
    pub size: f64,
    /// The colour.
    pub color: Rgb,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            face: None,
            size: 12.0,
            color: Rgb::new(0.0, 0.0, 0.0),
        }
    }
}

/// The smallest and largest size new text may have, in points.
pub const TEXT_SIZES: (f64, f64) = (1.0, 500.0);

/// What the Add Text dialog hands over.
#[derive(Debug, Clone, PartialEq)]
pub struct NewText {
    /// The text, lines separated by newlines.
    pub text: String,
    /// The font and its size and colour.
    pub style: TextStyle,
}

/// The folder Windows keeps its fonts in.
pub fn system_font_folder() -> PathBuf {
    let windows =
        std::env::var_os("WINDIR").map_or_else(|| PathBuf::from("C:\\Windows"), PathBuf::from);
    windows.join("Fonts")
}

/// What the tools keep between clicks.
pub struct Tools {
    /// The tool in hand.
    pub(super) tool: Tool,
    /// Where the fonts are looked for.
    pub(super) folder: PathBuf,
    /// The fonts new text can use, found on first use.
    pub(super) faces: Option<Vec<FaceInfo>>,
    /// Font files read so far, so the dialog can check every letter typed.
    pub(super) loaded: BTreeMap<FaceId, Result<TrueTypeFont, String>>,
    /// The font, size and colour of the text added last.
    pub(super) style: TextStyle,
    /// A click of the Text tool waiting for its dialog: the page point of the corner.
    pub(super) wanted: Option<Point>,
}

impl Tools {
    /// Select tool in hand, the system's font folder, nothing found yet.
    pub(super) fn new() -> Self {
        Self {
            tool: Tool::Select,
            folder: system_font_folder(),
            faces: None,
            loaded: BTreeMap::new(),
            style: TextStyle::default(),
            wanted: None,
        }
    }
}

impl Shell {
    /// The tool in hand.
    pub fn tool(&self) -> Tool {
        self.tools.tool
    }

    /// Take another tool. Anything but Select drops the selection and says what to do.
    pub fn set_tool(&mut self, tool: Tool) {
        self.tools.tool = tool;
        self.tools.wanted = None;
        if tool != Tool::Select {
            self.deselect();
        }
        self.say(tool.hint());
    }

    /// Look for fonts in this folder instead of the system's.
    pub fn set_font_folder(&mut self, folder: impl Into<PathBuf>) {
        self.tools.folder = folder.into();
        self.tools.faces = None;
    }

    /// The TrueType fonts new text can be set in: embeddable ones, listed once per session.
    pub fn font_faces(&mut self) -> &[FaceInfo] {
        let folder = self.tools.folder.clone();
        self.tools.faces.get_or_insert_with(|| {
            let mut faces: Vec<FaceInfo> = truetype::scan_folder(&folder)
                .into_iter()
                .filter(|face| face.truetype && face.embeddable)
                .collect();
            faces.sort_by_key(|face| face.label().to_lowercase());
            faces
        })
    }

    /// Add the faces of a font file to the list; how many were usable.
    pub fn add_font_file(&mut self, path: &Path) -> Result<usize, String> {
        let faces =
            truetype::scan_file(path).map_err(|error| format!("{}: {error}", path.display()))?;
        let usable: Vec<FaceInfo> = faces
            .into_iter()
            .filter(|face| face.truetype && face.embeddable)
            .collect();
        if usable.is_empty() {
            return Err(
                "This file has no TrueType font that may be embedded (its licence does not allow it, or it is not TrueType)."
                    .to_owned(),
            );
        }
        let count = usable.len();
        let known = self.font_faces().to_vec();
        let mut all = known;
        for face in usable {
            if !all
                .iter()
                .any(|other| FaceId::of(other) == FaceId::of(&face))
            {
                all.push(face);
            }
        }
        self.tools.faces = Some(all);
        Ok(count)
    }

    /// The font, size and colour new text starts from.
    pub fn text_style(&self) -> &TextStyle {
        &self.tools.style
    }

    /// The face to preselect: the last one used, else Arial, else the first.
    pub fn default_face(&mut self) -> Option<FaceId> {
        let wanted = self.tools.style.face.clone();
        let faces = self.font_faces();
        if let Some(wanted) = wanted
            && faces.iter().any(|face| FaceId::of(face) == wanted)
        {
            return Some(wanted);
        }
        faces
            .iter()
            .find(|face| matches!(face.label().as_str(), "Arial" | "Arial Regular"))
            .or_else(|| faces.first())
            .map(FaceId::of)
    }

    /// The characters of `text` this face has no glyph for, or why the face cannot be read.
    pub fn missing_chars(&mut self, face: &FaceId, text: &str) -> Result<Vec<char>, String> {
        let font = self
            .tools
            .loaded
            .entry(face.clone())
            .or_insert_with(|| {
                TrueTypeFont::from_file(&face.path, face.index).map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let mut missing: Vec<char> = text
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n') && !font.cmap.contains_key(&u32::from(*c)))
            .collect();
        missing.sort_unstable();
        missing.dedup();
        Ok(missing)
    }

    // ------------------------------------------------------------------ the Text tool

    /// The Text tool was clicked at this page point: ask for the text to put there.
    pub fn want_text(&mut self, at: Point) {
        self.tools.wanted = Some(at);
    }

    /// Where a text is waiting to be put, until it is answered.
    pub fn text_wanted(&self) -> Option<Point> {
        self.tools.wanted
    }

    /// The dialog was cancelled.
    pub fn cancel_text(&mut self) {
        self.tools.wanted = None;
        self.tools.tool = Tool::Select;
        self.say("Cancelled.");
    }

    /// Put new text on the current page with its top-left corner at a page point.
    pub fn add_text(&mut self, top_left: Point, new: &NewText) -> Outcome {
        let page = self.require()?;
        if new.text.trim().is_empty() {
            return Err("There is no text to add.".to_owned());
        }
        let face = new
            .style
            .face
            .clone()
            .ok_or_else(|| "No font is selected.".to_owned())?;
        let font =
            TrueTypeFont::from_file(&face.path, face.index).map_err(|error| error.to_string())?;
        let to_device = self.layout().ok_or("No document is open.")?.to_device;
        let (right, up) = insert::upright(to_device).ok_or("This page cannot be placed on.")?;
        let ascent = f64::from(font.ascent) / f64::from(font.units_per_em) * new.style.size;
        let origin = Point::new(top_left.x - up.x * ascent, top_left.y - up.y * ascent);
        let at = Placement { origin, right, up };
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let handle = open.document.file().embed_font(&font).map_err(said)?;
        let (added, _) = open
            .document
            .edit(page, |editor| {
                insert::add_text(
                    editor,
                    handle,
                    &new.text,
                    new.style.size,
                    new.style.color,
                    &at,
                )
            })
            .map_err(said)?;
        self.tools.style = new.style.clone();
        self.keep_text_style();
        self.tools.tool = Tool::Select;
        self.tools.wanted = None;
        self.select(&[added.start]);
        Ok("Text added (Ctrl+Z undoes it).".to_owned())
    }

    // ------------------------------------------------------------------ Line and Rectangle

    /// Draw a line between two page points.
    pub fn add_line(&mut self, from: Point, to: Point) -> Outcome {
        let page = self.require()?;
        if from == to {
            return Err("A line needs two different points.".to_owned());
        }
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let (added, _) = open
            .document
            .edit(page, |editor| {
                insert::add_line(editor, from, to, Stroke::default())
            })
            .map_err(said)?;
        self.tools.tool = Tool::Select;
        self.select(&[added]);
        Ok("Line added (Ctrl+Z undoes it).".to_owned())
    }

    /// Draw a rectangle between two page points.
    pub fn add_rectangle(&mut self, from: Point, to: Point) -> Outcome {
        let page = self.require()?;
        let Some(open) = self.current_mut() else {
            return Err("No document is open.".to_owned());
        };
        let style = RectStyle {
            stroke: Some(Stroke::default()),
            fill: None,
        };
        let (added, _) = open
            .document
            .edit(page, |editor| insert::add_rect(editor, from, to, &style))
            .map_err(said)?;
        self.tools.tool = Tool::Select;
        self.select(&[added]);
        Ok("Rectangle added (Ctrl+Z undoes it).".to_owned())
    }
}
