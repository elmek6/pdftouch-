//! Surgical page editor.
//!
//! Every edit replaces only the bytes of the instructions that draw one object. The rest
//! of the content stream, the structure tree, annotations and all other objects stay byte
//! for byte identical. This avoids the collateral damage of regenerating a whole page
//! (PDFium's `FPDFPage_GenerateContent` drops Tc/Tw, marked content and dash settings).
//!
//! Text edits: new state + new show, then restore the old state. If later instructions in
//! the same BT block depend on the text matrix, the line matrix is restored with `Tm` and
//! the old advance is replayed with an empty `TJ` spacer, so the following words do not
//! move. Other edits are wrapped in `q ... Q` so nothing leaks into the following content.
//!
//! Repeating an edit on the same object changes the instruction the last one wrote instead of
//! wrapping the object once more, so nudging an object does not make the page grow.
//!
//! What this module does **not** do is touch the PDF object model: reading the page's
//! content streams, adding an `/ExtGState`, setting the page boxes and writing the bytes
//! back all go through [`PageModel`], which `lopdf` implements in stage B0.

use std::collections::BTreeSet;
use std::ops::Range;

use crate::fonts::{CodeBytes, FontInfo, MissingGlyphs, REPLACEMENT};
use crate::interpreter::{
    GState, Interpreter, ObjectData, Operator, PageObject, Resources, TextObject,
};
use crate::kinds::Kind;
use crate::lexer::{
    ContentError, DELIMITERS, Instruction, Name, Object, PdfString, WHITESPACE, fmt_decimals, op,
    tokenize,
};
use crate::matrix::{IDENTITY, Matrix};
use crate::objinfo;

/// What a newly inserted object was meant to be, for the errors that name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NewObject {
    /// Text added with [`crate::insert::add_text`].
    Text,
    /// An image added with [`crate::insert::add_image`].
    Image,
    /// A line added with [`crate::insert::add_line`].
    Line,
    /// A rectangle added with [`crate::insert::add_rect`].
    Rect,
    /// A clip pasted with [`crate::clipboard::paste_all`].
    Paste,
    /// An object moved to the front or the back with [`crate::clipboard`].
    Restack,
}

impl NewObject {
    /// The word the message uses.
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::Line => "line",
            Self::Rect => "rectangle",
            Self::Paste => "pasted content",
            Self::Restack => "restacked object",
        }
    }
}

/// An edit that cannot be made.
#[derive(Debug, Clone, PartialEq)]
pub enum EditError {
    /// There is no object with this index.
    NoSuchObject(usize),
    /// One batch changed the same instructions twice.
    BatchOverlap,
    /// The object is not text.
    NotText {
        /// Its index.
        index: usize,
        /// What it is instead.
        kind: Kind,
    },
    /// The object is not a path.
    NotPath {
        /// Its index.
        index: usize,
        /// What it is instead.
        kind: Kind,
    },
    /// The path also clips, so restyling or deleting it would change the clip.
    ClippingPath {
        /// Its index.
        index: usize,
    },
    /// The path also clips, so moving it would change the clip.
    ClippingPathMove {
        /// Its index.
        index: usize,
    },
    /// The font could not be loaded.
    FontNotLoaded(String),
    /// A new object was given a size of zero or less.
    NonPositiveSize(NewObject),
    /// A new text object has no text at all.
    NoText,
    /// The content was appended but drew nothing a viewer would show.
    NothingDrawn(NewObject),
    /// Vertical text, which this program cannot edit yet.
    VerticalText,
    /// The text could not be read, so it cannot be moved to another font.
    UnreadableText,
    /// Glyph widths are unknown, so the following text cannot be kept in place.
    UnknownWidths {
        /// The font, when the message names one.
        font: Option<String>,
    },
    /// The font size (times the horizontal scale) is zero, so a spacer cannot be scaled.
    ///
    /// The Python original raises `ZeroDivisionError` here.
    ZeroFontSize,
    /// A matrix that cannot be inverted, so the edit cannot be undone in page space.
    SingularMatrix,
    /// The new text needs glyphs the font does not have.
    Glyphs(MissingGlyphs),
    /// The content stream cannot be tokenized.
    Syntax(ContentError),
}

impl std::fmt::Display for EditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSuchObject(index) => write!(f, "there is no object {index}"),
            Self::NotText { index, kind } => {
                write!(f, "object {index} is {}, not text", kind.label())
            }
            Self::NotPath { index, kind } => {
                write!(f, "object {index} is {}, not a path", kind.label())
            }
            Self::ClippingPath { index } => write!(f, "path {index} is also a clipping path"),
            Self::BatchOverlap => write!(f, "one change touched the same object twice"),
            Self::ClippingPathMove { index } => write!(
                f,
                "path {index} is also a clipping path; moving it would change the clip"
            ),
            Self::NonPositiveSize(what) => write!(f, "the {} has no size", what.label()),
            Self::NoText => f.write_str("no text"),
            Self::NothingDrawn(what) => {
                write!(f, "the {} produced no visible object", what.label())
            }
            Self::FontNotLoaded(name) => write!(f, "font {name} could not be loaded"),
            Self::VerticalText => f.write_str("vertical text is not supported yet"),
            Self::UnreadableText => {
                f.write_str("the text could not be read, so it cannot be moved to another font")
            }
            Self::UnknownWidths { font: Some(name) } => write!(
                f,
                "glyph widths unknown for font {name}: cannot keep the following text in place"
            ),
            Self::UnknownWidths { font: None } => {
                f.write_str("glyph widths unknown: cannot keep the following text in place")
            }
            Self::ZeroFontSize => f.write_str("the font size is zero"),
            Self::SingularMatrix => f.write_str("the matrix cannot be inverted"),
            Self::Glyphs(missing) => missing.fmt(f),
            Self::Syntax(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for EditError {}

impl From<MissingGlyphs> for EditError {
    fn from(error: MissingGlyphs) -> Self {
        Self::Glyphs(error)
    }
}

impl From<ContentError> for EditError {
    fn from(error: ContentError) -> Self {
        Self::Syntax(error)
    }
}

/// Result of an edit.
pub type Result<T> = std::result::Result<T, EditError>;

/// A colour, each component clamped to 0..1 when it is written out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgb {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
}

impl Rgb {
    /// A colour from three components.
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Self { r, g, b }
    }

    pub(crate) fn operands(self) -> [Object; 3] {
        [self.r, self.g, self.b].map(|v| Object::Real(v.clamp(0.0, 1.0)))
    }
}

/// What to change about one text object. Every field left `None` stays as it is.
///
/// This is the type-safe stand-in for the Python method's thirteen keyword arguments.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextEdit {
    /// New text, re-encoded through the font.
    pub text: Option<String>,
    /// Resource name of another font on the page; the text is re-encoded into it.
    pub font: Option<String>,
    /// New font size.
    pub font_size: Option<f64>,
    /// New character spacing, `Tc`.
    pub char_space: Option<f64>,
    /// New word spacing, `Tw`.
    pub word_space: Option<f64>,
    /// New horizontal scaling in percent, `Tz`.
    pub hscale: Option<f64>,
    /// New leading, `TL`.
    pub leading: Option<f64>,
    /// New rise, `Ts`.
    pub rise: Option<f64>,
    /// New render mode, `Tr`.
    pub render_mode: Option<i64>,
    /// New fill colour.
    pub fill_rgb: Option<Rgb>,
    /// New stroke colour.
    pub stroke_rgb: Option<Rgb>,
    /// A page-space matrix applied to the object.
    pub move_by: Option<Matrix>,
}

impl TextEdit {
    /// An edit that changes nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Replace the text.
    #[must_use]
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// Move the object by a page-space matrix.
    #[must_use]
    pub fn with_move(mut self, matrix: Matrix) -> Self {
        self.move_by = Some(matrix);
        self
    }
}

/// What to change about one path object.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PathStyle {
    /// New fill colour.
    pub fill_rgb: Option<Rgb>,
    /// New stroke colour.
    pub stroke_rgb: Option<Rgb>,
    /// New line width.
    pub line_width: Option<f64>,
}

/// One applied replacement, in the order it was applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Splice {
    /// Byte offset the replacement starts at.
    pub start: usize,
    /// Byte offset it ends at, in the content as it was before this splice.
    pub end: usize,
    /// The bytes written in.
    pub new: Vec<u8>,
}

/// A category of the page's resource dictionary that new objects add to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceCategory {
    /// `/Font`.
    Font,
    /// `/XObject`, an image or a form.
    XObject,
    /// `/ExtGState`.
    ExtGState,
    /// `/Shading`.
    Shading,
    /// `/ColorSpace`.
    ColorSpace,
    /// `/Pattern`.
    Pattern,
}

impl ResourceCategory {
    /// Every category this program copies, in the order a clip lists them.
    pub const ALL: [Self; 6] = [
        Self::Font,
        Self::XObject,
        Self::ExtGState,
        Self::Shading,
        Self::ColorSpace,
        Self::Pattern,
    ];

    /// The key in `/Resources`, without the slash. It is an external format, so text.
    pub fn key(self) -> &'static str {
        match self {
            Self::Font => "Font",
            Self::XObject => "XObject",
            Self::ExtGState => "ExtGState",
            Self::Shading => "Shading",
            Self::ColorSpace => "ColorSpace",
            Self::Pattern => "Pattern",
        }
    }

    /// The category a `/Resources` key names.
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|category| category.key() == key)
    }

    /// The prefix a name this program invents gets: `/Fpe1`, `/Impe1`.
    ///
    /// Only the two categories [`crate::insert`] adds to have one; a clip's resources
    /// keep their own names and take a `_c1` suffix when the name is already used.
    pub fn prefix(self) -> Option<&'static str> {
        match self {
            Self::Font => Some("Fpe"),
            Self::XObject => Some("Impe"),
            _ => None,
        }
    }
}

/// What the editor needs from the PDF object model.
///
/// `lopdf` implements this in stage B0; tests supply their own. The content stream itself
/// is read by the caller and handed to [`PageEditor::new`], because joining a page's
/// several `/Contents` streams is also object-model work.
pub trait PageModel: Resources {
    /// How this model names a PDF object it owns.
    ///
    /// The core never looks inside one; it hands the value straight back to
    /// [`PageModel::add_resource`]. `lopdf` will use its object id in stage B0.
    type Resource: Clone;

    /// Name of a resource in the page's dictionary, putting it there under a new name
    /// (`Fpe1`, `Impe1`, ...) when it is not already one of them.
    ///
    /// A font added this way must be readable through [`Resources::font`] straight
    /// after, the way the Python original reloads the page's fonts.
    fn add_resource(&mut self, category: ResourceCategory, resource: Self::Resource) -> Name;

    /// The object a resource name stands for, so the clipboard can copy it.
    ///
    /// `None` when the page has no such resource; a viewer ignores the instruction that
    /// names it, and so does this program.
    fn resource(&self, category: ResourceCategory, name: &str) -> Option<Self::Resource> {
        let _ = (category, name);
        None
    }

    /// Put one of a clip's resources on the page and return the name it ends up under.
    ///
    /// The clip's own name is kept when it is free, or when the bucket already holds
    /// the very same object; otherwise `name_c1`, `name_c2`, ... (see
    /// [`crate::clipboard::free_clip_name`]). The default keeps the name and copies
    /// nothing, which is what a page with no object model behind it can do.
    fn add_clip_resource(
        &mut self,
        resource: &crate::clipboard::ClipResource<Self::Resource>,
    ) -> Name {
        Name::new(resource.name.clone())
    }

    /// Make (or reuse) an `/ExtGState` with these fill and stroke alphas and return its
    /// resource name.
    ///
    /// The Python original names them `/GSa1`, `/GSa2`, ... and reuses one whose keys are
    /// only `/Type`, `/ca` and `/CA` and whose values match.
    fn alpha_state(&mut self, fill: f64, stroke: f64) -> Name;

    /// The fill and stroke alpha in effect for an object, 1.0 when nothing sets it.
    ///
    /// The default reads the page's `/ExtGState` dictionaries, so a model that supplies
    /// [`Resources::ext_gstate`] needs nothing more.
    fn opacity(&self, object: &PageObject) -> (f64, f64) {
        objinfo::opacity(self, object)
    }

    /// Set the page boxes, each `[left, bottom, right, top]`.
    fn set_page_box(&mut self, media: Option<[f64; 4]>, crop: Option<[f64; 4]>) {
        let _ = (media, crop);
    }

    /// Write the edited content back into the page.
    fn write_content(&mut self, data: &[u8]) {
        let _ = data;
    }
}

/// A page whose content stream is edited in place.
pub struct PageEditor<M: PageModel> {
    model: M,
    original: Vec<u8>,
    data: Vec<u8>,
    instructions: Vec<Instruction>,
    objects: Vec<PageObject>,
    end_state: GState,
    history: Vec<Splice>,
    /// Inside [`Self::batch`]: the replacements waiting, as instruction runs and new bytes.
    pending: Option<Vec<Replacement>>,
    /// Objects this editor has wrapped since their indices last changed: what stands right
    /// around them is the editor's own, not the wrapper the file came with.
    wrapped: BTreeSet<usize>,
}

/// First and last instruction of a run, and the bytes that take its place.
type Replacement = (usize, usize, Vec<u8>);

impl<M: PageModel> PageEditor<M> {
    /// Start editing a page's content.
    pub fn new(model: M, content: impl Into<Vec<u8>>) -> Result<Self> {
        let data: Vec<u8> = content.into();
        let mut editor = Self {
            model,
            original: data.clone(),
            data,
            instructions: Vec::new(),
            objects: Vec::new(),
            end_state: GState::default(),
            history: Vec::new(),
            pending: None,
            wrapped: BTreeSet::new(),
        };
        editor.reindex()?;
        Ok(editor)
    }

    // ------------------------------------------------------------------ reading

    /// The visible objects, in PDFium order.
    pub fn objects(&self) -> &[PageObject] {
        &self.objects
    }

    /// One object.
    pub fn object(&self, index: usize) -> Result<&PageObject> {
        self.objects
            .get(index)
            .ok_or(EditError::NoSuchObject(index))
    }

    /// The tokenized content.
    pub fn instructions(&self) -> &[Instruction] {
        &self.instructions
    }

    /// The working content.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The content as it was when the page was last committed.
    pub fn original(&self) -> &[u8] {
        &self.original
    }

    /// The state after the last instruction.
    pub fn end_state(&self) -> &GState {
        &self.end_state
    }

    /// The replacements applied so far.
    pub fn history(&self) -> &[Splice] {
        &self.history
    }

    /// The page model, for the resources a new object needs (see [`crate::insert`]).
    pub fn model_mut(&mut self) -> &mut M {
        &mut self.model
    }

    /// The page's object model.
    pub fn model(&self) -> &M {
        &self.model
    }

    /// Whether the content differs from the committed version.
    pub fn modified(&self) -> bool {
        self.data != self.original
    }

    /// The bytes of a run of instructions.
    pub(crate) fn bytes(&self, first: usize, last: usize) -> Vec<u8> {
        let range = match (self.instructions.get(first), self.instructions.get(last)) {
            (Some(first), Some(last)) => self.data.get(first.start..last.end),
            _ => None,
        };
        range.map(<[u8]>::to_vec).unwrap_or_default()
    }

    // ------------------------------------------------------------------ index

    fn reindex(&mut self) -> Result<()> {
        self.instructions = tokenize(&self.data)?;
        let page = Interpreter::new(&self.data, &self.instructions, &self.model).run();
        if page.objects.len() != self.objects.len() {
            self.wrapped.clear();
        }
        self.objects = page.objects;
        self.end_state = page.end_state;
        Ok(())
    }

    /// Run `change` reading the content as it was, and apply the replacements it makes all at
    /// once at the end: the page is read again once, not once per object, which is what makes
    /// changing hundreds of objects (a barcode) quick. The changes must touch distinct objects;
    /// adding at the start or the end applies what waits first. Nested batches are one batch.
    pub fn batch<T>(&mut self, change: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.pending.is_some() {
            return change(self);
        }
        self.pending = Some(Vec::new());
        let value = change(self);
        let applied = self.apply_pending();
        let value = value?;
        applied?;
        Ok(value)
    }

    /// Apply the replacements a batch collected, last first, and read the page again once.
    fn apply_pending(&mut self) -> Result<()> {
        let Some(mut waiting) = self.pending.take() else {
            return Ok(());
        };
        if waiting.is_empty() {
            return Ok(());
        }
        waiting.sort_by_key(|a| std::cmp::Reverse(a.0));
        self.replace(waiting)?;
        self.reindex()
    }

    /// Inside a batch, apply what waits and go on batching what follows.
    fn flush_pending(&mut self) -> Result<()> {
        let batching = self.pending.is_some();
        self.apply_pending()?;
        if batching {
            self.pending = Some(Vec::new());
        }
        Ok(())
    }

    /// Replace the bytes of instructions `first..=last`.
    pub(crate) fn splice(&mut self, first: usize, last: usize, new: &[u8]) -> Result<()> {
        if let Some(waiting) = self.pending.as_mut() {
            waiting.push((first, last, new.to_vec()));
            return Ok(());
        }
        self.replace(vec![(first, last, new.to_vec())])?;
        self.reindex()
    }

    /// Put the replacements, last first, into the content in one pass, without reading the
    /// page again. Nothing changes when one of them cannot be made.
    fn replace(&mut self, replacements: Vec<Replacement>) -> Result<()> {
        // the new content from its end to its start
        let mut pieces: Vec<&[u8]> = Vec::new();
        let mut splices: Vec<Splice> = Vec::with_capacity(replacements.len());
        let mut kept_from = self.data.len();
        let mut following: Option<u8> = None;
        for (first, last, mut new) in replacements {
            let (Some(first), Some(last)) =
                (self.instructions.get(first), self.instructions.get(last))
            else {
                return Err(EditError::NoSuchObject(first));
            };
            let (start, end) = (first.start, last.end);
            // a run must end before the one after it, already placed, begins
            let (true, Some(kept)) = (start <= end, self.data.get(end..kept_from)) else {
                return Err(EditError::BatchOverlap);
            };
            following = kept.first().copied().or(following);
            // streams may omit spaces next to delimiters ("TD[(a)]TJ"): keep the new tokens apart
            if let Some(&byte) = new.first()
                && let Some(&before) = start.checked_sub(1).and_then(|i| self.data.get(i))
                && glues(before, byte)
            {
                new.insert(0, b' ');
            }
            if let Some(&byte) = new.last()
                && following.is_some_and(|after| glues(byte, after))
            {
                new.push(b' ');
            }
            following = new.first().copied().or(following);
            pieces.push(kept);
            kept_from = start;
            splices.push(Splice { start, end, new });
        }
        let mut data = self.data.get(..kept_from).unwrap_or_default().to_vec();
        for (kept, splice) in pieces.iter().zip(&splices).rev() {
            data.extend_from_slice(&splice.new);
            data.extend_from_slice(kept);
        }
        self.data = data;
        self.history.append(&mut splices);
        Ok(())
    }

    /// Add instructions at the end of the stream (they draw on top of everything).
    pub fn append(&mut self, new: &[u8]) -> Result<()> {
        self.flush_pending()?;
        let glued = self
            .data
            .last()
            .is_some_and(|byte| !WHITESPACE.contains(byte));
        let start = self.data.len();
        let mut added = Vec::with_capacity(new.len() + 1);
        if glued {
            added.push(b'\n');
        }
        added.extend_from_slice(new);
        self.data.extend_from_slice(&added);
        self.history.push(Splice {
            start,
            end: start,
            new: added,
        });
        self.reindex()
    }

    /// Add instructions at the start of the stream (drawn behind everything).
    pub fn prepend(&mut self, new: &[u8]) -> Result<()> {
        self.flush_pending()?;
        let mut added = new.to_vec();
        added.push(b'\n');
        let mut data = Vec::with_capacity(self.data.len() + added.len());
        data.extend_from_slice(&added);
        data.extend_from_slice(&self.data);
        self.data = data;
        self.history.push(Splice {
            start: 0,
            end: 0,
            new: added,
        });
        self.reindex()
    }

    /// Append `body` inside `q`/`Q`, cancelling the CTM and the opacity the content leaves
    /// behind. Returns the indices of the new visible objects.
    pub fn append_isolated(&mut self, body: &[u8]) -> Result<Range<usize>> {
        let mut lead: Vec<Vec<u8>> = vec![b"q".to_vec()];
        if self.end_state.ctm != IDENTITY {
            let inverse = self
                .end_state
                .ctm
                .inverse()
                .ok_or(EditError::SingularMatrix)?;
            lead.push(matrix_op(inverse, "cm"));
        }
        if self.end_state.has_ext_gstate() {
            let name = self.model.alpha_state(1.0, 1.0);
            lead.push(op("gs", &[Object::Name(name)]));
        }
        let before = self.objects.len();
        lead.push(body.to_vec());
        lead.push(b"Q".to_vec());
        self.append(&lead.join(&b'\n'))?;
        Ok(before..self.objects.len())
    }

    /// Replace the working content with an earlier snapshot (undo/redo).
    pub fn restore(&mut self, data: impl Into<Vec<u8>>) -> Result<()> {
        self.data = data.into();
        // the wrappers may be gone again
        self.wrapped.clear();
        self.reindex()
    }

    // ------------------------------------------------------------------ text

    /// Change one text object.
    pub fn edit_text(&mut self, index: usize, edit: &TextEdit) -> Result<()> {
        let object = self.object(index)?.clone();
        let Some(text_object) = object.text() else {
            return Err(EditError::NotText {
                index,
                kind: object.kind(),
            });
        };
        let state = &object.state;
        let Some(instruction) = self.instructions.get(object.first).cloned() else {
            return Err(EditError::NoSuchObject(index));
        };
        let current_font = self.font_of(state)?;
        if current_font.vertical {
            return Err(EditError::VerticalText);
        }

        let mut text = edit.text.clone();
        let mut new_font = current_font;
        let font_name = match edit.font.as_deref() {
            Some(requested) if Some(requested) != state.font.as_deref() => {
                new_font = self
                    .model
                    .font(requested)
                    .ok_or_else(|| EditError::FontNotLoaded(requested.to_owned()))?;
                if new_font.vertical {
                    return Err(EditError::VerticalText);
                }
                if text.is_none() {
                    if text_object.text.contains(REPLACEMENT) {
                        return Err(EditError::UnreadableText);
                    }
                    text = Some(text_object.text.clone());
                }
                Some(requested.to_owned())
            }
            _ => state.font.clone(),
        };
        let new_raw = match &text {
            Some(text) => Some(new_font.encode(text)?),
            None => None,
        };

        let mut pre: Vec<Vec<u8>> = Vec::new();
        let mut post: Vec<Vec<u8>> = Vec::new();

        let size = edit.font_size.unwrap_or(state.font_size);
        let font_changed = (font_name.as_deref(), size) != (state.font.as_deref(), state.font_size);
        if font_changed {
            pre.push(font_op(font_name.as_deref(), size));
            post.push(font_op(state.font.as_deref(), state.font_size));
        }
        // every branch is evaluated, as in the Python `any([...])`
        let mut metrics_changed = font_changed;
        metrics_changed |= change(&mut pre, &mut post, edit.char_space, state.char_space, "Tc");
        metrics_changed |= change(&mut pre, &mut post, edit.word_space, state.word_space, "Tw");
        metrics_changed |= change(&mut pre, &mut post, edit.hscale, state.hscale, "Tz");
        if let Some(mode) = edit.render_mode.filter(|m| *m != state.render_mode) {
            pre.push(op("Tr", &[Object::Int(mode)]));
            post.push(op("Tr", &[Object::Int(state.render_mode)]));
        }
        change(&mut pre, &mut post, edit.rise, state.rise, "Ts");
        if let Some(rgb) = edit.fill_rgb {
            pre.push(op("rg", &rgb.operands()));
            post.push(state.fill_restore());
        }
        if let Some(rgb) = edit.stroke_rgb {
            pre.push(op("RG", &rgb.operands()));
            post.push(state.stroke_restore());
        }

        // quote operators move to the next line before showing: keep that part. Leading
        // only shows on them (T* uses it), so a new TL goes before the T*.
        let quote = instruction.op == "'" || instruction.op == "\"";
        let mut lead: Vec<Vec<u8>> = Vec::new();
        let mut leading_moves = false;
        if let Some(leading) = edit.leading.filter(|l| *l != state.leading) {
            if quote {
                lead.push(op("TL", &[Object::Real(leading)]));
                leading_moves = true;
            } else {
                pre.push(op("TL", &[Object::Real(leading)]));
            }
            post.push(op("TL", &[Object::Real(state.leading)]));
        }
        if instruction.op == "'" {
            lead.push(b"T*".to_vec());
        } else if instruction.op == "\"" {
            // the interpreter only makes an object for `"` when both operands are numbers
            lead.push(op("Tw", &[operand(&instruction, 0)]));
            lead.push(op("Tc", &[operand(&instruction, 1)]));
            lead.push(b"T*".to_vec());
        }

        let mut first = object.first;
        if let Some(move_by) = edit.move_by {
            let ctm = state.ctm;
            let inverse = ctm.inverse().ok_or(EditError::SingularMatrix)?;
            let new_tm = text_object.tm.then(ctm).then(move_by).then(inverse);
            // `Tm` replaces the matrix whole, so one right before the new one does nothing
            if self.is_wrapped_in(&object, &["Tm"]) && new_tm.is_finite() {
                first = object.first.saturating_sub(1);
                pre.push(fine_matrix_op(new_tm, "Tm"));
            } else {
                pre.push(matrix_op(new_tm, "Tm"));
            }
        }

        let show = match &new_raw {
            Some(raw) => op(
                "Tj",
                &[Object::Str(PdfString {
                    data: raw.clone(),
                    hex: new_font.code_bytes == CodeBytes::Two,
                })],
            ),
            None if instruction.op == "TJ" => op("TJ", &[operand(&instruction, 0)]),
            None => op(
                "Tj",
                &[instruction.operands.last().cloned().unwrap_or(Object::Null)],
            ),
        };

        let layout_changed =
            edit.move_by.is_some() || new_raw.is_some() || metrics_changed || leading_moves;
        if text_object.followers && layout_changed {
            post.push(restore_text_position(text_object, state)?);
        }

        let mut parts = lead;
        parts.extend(pre);
        parts.push(show);
        parts.extend(post);
        self.splice(first, object.last, &parts.join(&b' '))?;
        if edit.move_by.is_some() {
            self.wrapped.insert(index);
        }
        Ok(())
    }

    /// The object's font.
    fn font_of(&self, state: &GState) -> Result<&FontInfo> {
        state
            .font
            .as_deref()
            .and_then(|name| self.model.font(name))
            .ok_or_else(|| {
                EditError::FontNotLoaded(state.font.clone().unwrap_or_else(|| "None".to_owned()))
            })
    }

    // ------------------------------------------------------------------ all objects

    /// The instruction `offset` places before (negative) or after the object.
    fn beside(&self, object: &PageObject, offset: isize) -> Option<&Instruction> {
        let from = if offset < 0 {
            object.first
        } else {
            object.last
        };
        self.instructions.get(from.checked_add_signed(offset)?)
    }

    /// Whether this editor has wrapped the object before and exactly the instructions `lead`
    /// stand right before it.
    fn is_wrapped_in(&self, object: &PageObject, lead: &[&str]) -> bool {
        self.wrapped.contains(&object.index)
            && lead
                .iter()
                .rev()
                .zip(1isize..)
                .all(|(name, back)| self.beside(object, -back).is_some_and(|i| i.op == *name))
    }

    /// Whether the object's own instructions leave the graphics state stack and the CTM alone:
    /// a path may hold other instructions between its segments.
    fn is_plain(&self, object: &PageObject) -> bool {
        object.first == object.last
            || self
                .instructions
                .get(object.first..=object.last)
                .is_some_and(|run| {
                    run.iter().all(|i| {
                        Operator::parse(&i.op).is_some_and(|operator| {
                            operator.constructs_path() || matches!(operator, Operator::PaintPath(_))
                        })
                    })
                })
    }

    /// The matrix of the `cm` when `q <matrix> cm object Q` is all there is to the object's
    /// wrapper and this editor made it.
    fn own_matrix(&self, object: &PageObject) -> Option<Matrix> {
        if !self.is_wrapped_in(object, &["q", "cm"])
            || self.beside(object, 1)?.op != "Q"
            || !self.is_plain(object)
        {
            return None;
        }
        let operands = &self.beside(object, -1)?.operands;
        let mut values = [0.0; 6];
        if operands.len() != values.len() {
            return None;
        }
        for (slot, operand) in values.iter_mut().zip(operands) {
            *slot = operand.as_f64()?;
        }
        Some(Matrix::from_values(values))
    }

    /// Apply a page-space matrix to an image, form, shading or path object.
    ///
    /// The first time the object is wrapped in `q <matrix> cm ... Q`; after that the new
    /// matrix is multiplied into that `cm`, which is what one more wrapper inside would do.
    pub fn transform_object(&mut self, index: usize, move_by: Matrix) -> Result<()> {
        let object = self.object(index)?.clone();
        if object.kind() == Kind::Text {
            return self.edit_text(index, &TextEdit::new().with_move(move_by));
        }
        if object.has_clip() {
            return Err(EditError::ClippingPathMove { index });
        }
        let ctm = object.state.ctm;
        let inverse = ctm.inverse().ok_or(EditError::SingularMatrix)?;
        let wrapped = ctm.then(move_by).then(inverse);
        if let Some(own) = self.own_matrix(&object) {
            let folded = wrapped.then(own);
            // a matrix that shrinks to almost nothing would lose digits when written
            let scale = (folded.a * folded.d - folded.b * folded.c).abs();
            if folded.is_finite() && scale >= MIN_FOLDED_SCALE {
                let at = object.first.saturating_sub(1);
                return self.splice(at, at, &fine_matrix_op(folded, "cm"));
            }
        }
        let mut new = b"q ".to_vec();
        new.extend_from_slice(&matrix_op(wrapped, "cm"));
        new.push(b' ');
        new.extend_from_slice(&self.bytes(object.first, object.last));
        new.extend_from_slice(b" Q");
        self.splice(object.first, object.last, &new)?;
        self.wrapped.insert(index);
        Ok(())
    }

    /// Change a path's colours and line width.
    pub fn set_path_style(&mut self, index: usize, style: &PathStyle) -> Result<()> {
        let object = self.object(index)?.clone();
        if object.kind() != Kind::Path {
            return Err(EditError::NotPath {
                index,
                kind: object.kind(),
            });
        }
        if object.has_clip() {
            return Err(EditError::ClippingPath { index });
        }
        let (first, mut parts) = self.own_style(&object, style);
        if let Some(rgb) = style.fill_rgb {
            parts.push(op("rg", &rgb.operands()));
        }
        if let Some(rgb) = style.stroke_rgb {
            parts.push(op("RG", &rgb.operands()));
        }
        if let Some(width) = style.line_width {
            parts.push(op("w", &[Object::Real(width)]));
        }
        parts.push(self.bytes(object.first, object.last));
        let mut new = parts.join(&b' ');
        if first == object.first {
            new.splice(0..0, *b"q ");
            new.extend_from_slice(b" Q");
        }
        self.splice(first, object.last, &new)?;
        self.wrapped.insert(index);
        Ok(())
    }

    /// When the object's wrapper is this editor's own and holds only colours and a line width:
    /// where they start, and the ones `style` does not set again. Otherwise the object itself.
    fn own_style(&self, object: &PageObject, style: &PathStyle) -> (usize, Vec<Vec<u8>>) {
        let outside = (object.first, Vec::new());
        if !self.wrapped.contains(&object.index)
            || !self.is_plain(object)
            || self.beside(object, 1).is_none_or(|i| i.op != "Q")
        {
            return outside;
        }
        let mut first = object.first;
        let mut kept = Vec::new();
        while let Some(at) = first.checked_sub(1)
            && let Some(before) = self.instructions.get(at)
        {
            let set_again = match before.op.as_str() {
                "q" => {
                    kept.reverse();
                    return (first, kept);
                }
                "rg" => style.fill_rgb.is_some(),
                "RG" => style.stroke_rgb.is_some(),
                "w" => style.line_width.is_some(),
                _ => return outside,
            };
            if !set_again {
                kept.push(self.bytes(at, at));
            }
            first = at;
        }
        outside
    }

    /// Fill and stroke opacity (0..1) via a new `/ExtGState`.
    ///
    /// Text cannot be wrapped in `q`/`Q` (it sits inside BT/ET), so the old alpha is set
    /// again right after it with a second `/ExtGState` (Invariant 3).
    pub fn set_opacity(&mut self, index: usize, alpha: f64) -> Result<()> {
        let object = self.object(index)?.clone();
        if object.has_clip() {
            return Err(EditError::ClippingPath { index });
        }
        let alpha = alpha.clamp(0.0, 1.0);
        if self.has_own_opacity(&object) {
            let set_new = op("gs", &[Object::Name(self.model.alpha_state(alpha, alpha))]);
            let at = object.first.saturating_sub(1);
            return self.splice(at, at, &set_new);
        }
        let body = self.bytes(object.first, object.last);
        let new = if object.kind() == Kind::Text {
            let (old_fill, old_stroke) = self.model.opacity(&object);
            let set_new = op("gs", &[Object::Name(self.model.alpha_state(alpha, alpha))]);
            let restore = op(
                "gs",
                &[Object::Name(self.model.alpha_state(old_fill, old_stroke))],
            );
            [set_new, body, restore].join(&b' ')
        } else {
            let set_new = op("gs", &[Object::Name(self.model.alpha_state(alpha, alpha))]);
            let mut new = b"q ".to_vec();
            new.extend_from_slice(&[set_new, body].join(&b' '));
            new.extend_from_slice(b" Q");
            new
        };
        self.splice(object.first, object.last, &new)?;
        self.wrapped.insert(index);
        Ok(())
    }

    /// Whether the `gs` right before the object is this editor's own and sets nothing but
    /// opacity, for this object alone: a `Q`, or for text a `gs` with both alphas, follows.
    fn has_own_opacity(&self, object: &PageObject) -> bool {
        let state = |offset| {
            let name = self.beside(object, offset)?.operands.first()?.as_name()?;
            self.model.ext_gstate(name)
        };
        let only_alpha = || {
            state(-1).is_some_and(|dict| {
                dict.iter()
                    .all(|(key, _)| matches!(key.as_str(), "Type" | "ca" | "CA"))
            })
        };
        let Some(after) = self.beside(object, 1) else {
            return false;
        };
        if object.kind() == Kind::Text {
            let restores_both = || {
                state(1).is_some_and(|dict| {
                    ["ca", "CA"]
                        .iter()
                        .all(|key| dict.get(key).and_then(Object::as_f64).is_some())
                })
            };
            self.is_wrapped_in(object, &["gs"])
                && after.op == "gs"
                && only_alpha()
                && restores_both()
        } else {
            self.is_wrapped_in(object, &["q", "gs"])
                && after.op == "Q"
                && self.is_plain(object)
                && only_alpha()
        }
    }

    /// Remove one object, keeping everything else where it is.
    pub fn delete_object(&mut self, index: usize) -> Result<()> {
        let object = self.object(index)?.clone();
        match &object.data {
            ObjectData::Text(text) => {
                let Some(instruction) = self.instructions.get(object.first).cloned() else {
                    return Err(EditError::NoSuchObject(index));
                };
                let mut parts: Vec<Vec<u8>> = Vec::new();
                if instruction.op == "'" {
                    parts.push(b"T*".to_vec());
                } else if instruction.op == "\"" {
                    parts.push(op("Tw", &[operand(&instruction, 0)]));
                    parts.push(op("Tc", &[operand(&instruction, 1)]));
                    parts.push(b"T*".to_vec());
                }
                if text.followers {
                    let advance = text
                        .advance
                        .ok_or(EditError::UnknownWidths { font: None })?;
                    let scale = object.state.font_size * object.state.hscale / 100.0;
                    if scale == 0.0 {
                        return Err(EditError::ZeroFontSize);
                    }
                    parts.push(op(
                        "TJ",
                        &[Object::Array(vec![Object::Real(-advance * 1000.0 / scale)])],
                    ));
                }
                self.splice(object.first, object.last, &parts.join(&b' '))
            }
            _ if object.has_clip() => {
                // keep the clip, drop the visible painting
                let (Some(paint), Some(body_first)) = (
                    self.instructions.get(object.last),
                    self.instructions.get(object.first),
                ) else {
                    return Err(EditError::NoSuchObject(index));
                };
                let Some(kept) = self.data.get(body_first.start..paint.start) else {
                    return Err(EditError::NoSuchObject(index));
                };
                let mut body = kept.to_vec();
                body.push(b'n');
                self.splice(object.first, object.last, &body)
            }
            _ => self.splice(object.first, object.last, b""),
        }
    }

    // ------------------------------------------------------------------ page

    /// Set the page boxes, each `[left, bottom, right, top]`.
    pub fn set_page_box(&mut self, media: Option<[f64; 4]>, crop: Option<[f64; 4]>) {
        self.model.set_page_box(media, crop);
    }

    // ------------------------------------------------------------------ save

    /// Write the edited content back into the page (only if it changed).
    pub fn commit(&mut self) {
        if !self.modified() {
            return;
        }
        self.model.write_content(&self.data);
        self.original = self.data.clone();
    }
}

/// Would bytes `a` and `b` run together into one token?
fn glues(a: u8, b: u8) -> bool {
    !(WHITESPACE.contains(&a)
        || WHITESPACE.contains(&b)
        || DELIMITERS.contains(&a)
        || DELIMITERS.contains(&b))
}

/// A matrix as the operands of `cm` or `Tm`.
pub(crate) fn matrix_op(m: Matrix, name: &str) -> Vec<u8> {
    let operands = m.values().map(Object::Real);
    op(name, &operands)
}

/// Below this change of area a matrix is not multiplied into the one already there.
const MIN_FOLDED_SCALE: f64 = 1e-6;

/// [`matrix_op`] with more decimals, for a matrix that is read back and changed again and
/// again: rounded to six, hundreds of nudges of a large image would add up to a visible drift.
fn fine_matrix_op(m: Matrix, name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for value in m.values() {
        out.extend_from_slice(&fmt_decimals(value, 10));
        out.push(b' ');
    }
    out.extend_from_slice(name.as_bytes());
    out
}

/// `Tf` with a resource name that the caller has already checked.
fn font_op(name: Option<&str>, size: f64) -> Vec<u8> {
    op(
        "Tf",
        &[
            Object::Name(Name::new(name.unwrap_or("None"))),
            Object::Real(size),
        ],
    )
}

/// One operand of an instruction, or `null` if it is not there.
fn operand(instruction: &Instruction, index: usize) -> Object {
    instruction
        .operands
        .get(index)
        .cloned()
        .unwrap_or(Object::Null)
}

/// Record a changed numeric state value and the instruction that restores it.
fn change(
    pre: &mut Vec<Vec<u8>>,
    post: &mut Vec<Vec<u8>>,
    value: Option<f64>,
    current: f64,
    name: &str,
) -> bool {
    match value {
        Some(value) if value != current => {
            pre.push(op(name, &[Object::Real(value)]));
            post.push(op(name, &[Object::Real(current)]));
            true
        }
        _ => false,
    }
}

/// Instructions that put the text position back where the following text expects it.
pub(crate) fn restore_text_position(text: &TextObject, state: &GState) -> Result<Vec<u8>> {
    let (Some(h0), Some(advance)) = (text.h0, text.advance) else {
        return Err(EditError::UnknownWidths {
            font: Some(state.font.clone().unwrap_or_else(|| "None".to_owned())),
        });
    };
    let mut parts = vec![matrix_op(text.tlm, "Tm")];
    let offset = h0 + advance;
    if offset.abs() > 1e-9 {
        let scale = state.font_size * state.hscale / 100.0;
        if scale == 0.0 {
            return Err(EditError::ZeroFontSize);
        }
        parts.push(op(
            "TJ",
            &[Object::Array(vec![Object::Real(-offset * 1000.0 / scale)])],
        ));
    }
    Ok(parts.join(&b' '))
}
