//! Walks a content stream and builds the list of visible page objects.
//!
//! Each object knows the instructions that draw it and the graphics/text state at that
//! point, so the editor can change exactly those bytes. The object order matches the order
//! PDFium reports (`FPDFPage_GetObject`), which lets the interface use PDFium for rendering
//! and hit testing while edits go through this module. **If that order breaks, the page
//! becomes read-only** (Invariant 1).
//!
//! A malformed instruction is skipped, the way a viewer would: in Python that is a caught
//! `IndexError`/`TypeError`/`ValueError`, here it is an operand that does not have the
//! expected type.

use crate::fonts::FontInfo;
use crate::kinds::Kind;
use crate::lexer::{Dict, InlineImage, Instruction, Object};
use crate::matrix::{IDENTITY, Matrix};

/// How a path's interior is decided when it clips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipRule {
    /// `W`, the nonzero winding number rule.
    NonZero,
    /// `W*`, the even-odd rule.
    EvenOdd,
}

impl ClipRule {
    /// The operator that sets this rule.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NonZero => "W",
            Self::EvenOdd => "W*",
        }
    }
}

/// How a constructed path is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Paint {
    /// `S`, stroke.
    Stroke,
    /// `s`, close and stroke.
    CloseStroke,
    /// `f`, fill with the nonzero rule.
    Fill,
    /// `F`, the obsolete spelling of `f`.
    FillCompat,
    /// `f*`, fill with the even-odd rule.
    FillEvenOdd,
    /// `B`, fill then stroke.
    FillStroke,
    /// `B*`, fill even-odd then stroke.
    FillStrokeEvenOdd,
    /// `b`, close, fill then stroke.
    CloseFillStroke,
    /// `b*`, close, fill even-odd then stroke.
    CloseFillStrokeEvenOdd,
    /// `n`, paint nothing (used to end a clipping path).
    NoOp,
}

impl Paint {
    /// The operator that paints this way.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stroke => "S",
            Self::CloseStroke => "s",
            Self::Fill => "f",
            Self::FillCompat => "F",
            Self::FillEvenOdd => "f*",
            Self::FillStroke => "B",
            Self::FillStrokeEvenOdd => "B*",
            Self::CloseFillStroke => "b",
            Self::CloseFillStrokeEvenOdd => "b*",
            Self::NoOp => "n",
        }
    }
}

/// A content stream operator this program understands.
///
/// Unknown operators are simply absent from this enum, which is what makes the
/// interpreter's main loop an exhaustive `match` instead of a chain of string comparisons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    /// `q`, push the graphics state.
    Save,
    /// `Q`, pop the graphics state.
    Restore,
    /// `cm`, concatenate a matrix to the CTM.
    Concat,
    /// `gs`, apply a named graphics state dictionary.
    SetExtGState,
    /// `w`, line width.
    SetLineWidth,
    /// `d`, dash pattern.
    SetDash,
    /// `J`, line cap.
    SetLineCap,
    /// `j`, line join.
    SetLineJoin,
    /// `M`, miter limit.
    SetMiterLimit,
    /// `ri`, rendering intent.
    SetRenderingIntent,
    /// `i`, flatness tolerance.
    SetFlatness,
    /// `cs`, fill colour space.
    SetFillSpace,
    /// `CS`, stroke colour space.
    SetStrokeSpace,
    /// `g`, fill grey.
    SetFillGray,
    /// `rg`, fill RGB.
    SetFillRgb,
    /// `k`, fill CMYK.
    SetFillCmyk,
    /// `sc`, fill colour in the current space.
    SetFillColor,
    /// `scn`, fill colour in the current space, with a pattern name.
    SetFillColorN,
    /// `G`, stroke grey.
    SetStrokeGray,
    /// `RG`, stroke RGB.
    SetStrokeRgb,
    /// `K`, stroke CMYK.
    SetStrokeCmyk,
    /// `SC`, stroke colour in the current space.
    SetStrokeColor,
    /// `SCN`, stroke colour in the current space, with a pattern name.
    SetStrokeColorN,
    /// `BT`, begin a text object.
    BeginText,
    /// `Tf`, font and size.
    SetFont,
    /// `Tc`, character spacing.
    SetCharSpace,
    /// `Tw`, word spacing.
    SetWordSpace,
    /// `Tz`, horizontal scaling, in percent.
    SetHScale,
    /// `TL`, leading.
    SetLeading,
    /// `Ts`, rise.
    SetRise,
    /// `Tr`, render mode.
    SetRenderMode,
    /// `Td`, move to the next line by an offset.
    NextLine,
    /// `TD`, move to the next line by an offset and set the leading.
    NextLineSetLeading,
    /// `Tm`, set the text matrix.
    SetTextMatrix,
    /// `T*`, move to the next line using the leading.
    NextLineAuto,
    /// `Tj`, show a string.
    Show,
    /// `TJ`, show an array of strings and offsets.
    ShowArray,
    /// `'`, move to the next line and show a string.
    NextLineShow,
    /// `"`, set spacing, move to the next line and show a string.
    NextLineSetSpacingShow,
    /// `m`, begin a subpath.
    MoveTo,
    /// `l`, straight segment.
    LineTo,
    /// `c`, cubic Bézier.
    CurveTo,
    /// `v`, cubic Bézier with the first control point at the current point.
    CurveToV,
    /// `y`, cubic Bézier with the second control point at the end point.
    CurveToY,
    /// `h`, close the subpath.
    ClosePath,
    /// `re`, a rectangle.
    Rect,
    /// `W` or `W*`, use the path as a clip once it is painted.
    Clip(ClipRule),
    /// `S`, `f`, `B`, `n` and the rest: paint the path.
    PaintPath(Paint),
    /// `Do`, draw an XObject.
    XObject,
    /// `BI`, an inline image.
    InlineImage,
    /// `sh`, a shading.
    Shading,
}

impl Operator {
    /// Recognize an operator, or `None` for one this program ignores.
    pub fn parse(op: &str) -> Option<Self> {
        Some(match op {
            "q" => Self::Save,
            "Q" => Self::Restore,
            "cm" => Self::Concat,
            "gs" => Self::SetExtGState,
            "w" => Self::SetLineWidth,
            "d" => Self::SetDash,
            "J" => Self::SetLineCap,
            "j" => Self::SetLineJoin,
            "M" => Self::SetMiterLimit,
            "ri" => Self::SetRenderingIntent,
            "i" => Self::SetFlatness,
            "cs" => Self::SetFillSpace,
            "CS" => Self::SetStrokeSpace,
            "g" => Self::SetFillGray,
            "rg" => Self::SetFillRgb,
            "k" => Self::SetFillCmyk,
            "sc" => Self::SetFillColor,
            "scn" => Self::SetFillColorN,
            "G" => Self::SetStrokeGray,
            "RG" => Self::SetStrokeRgb,
            "K" => Self::SetStrokeCmyk,
            "SC" => Self::SetStrokeColor,
            "SCN" => Self::SetStrokeColorN,
            "BT" => Self::BeginText,
            "Tf" => Self::SetFont,
            "Tc" => Self::SetCharSpace,
            "Tw" => Self::SetWordSpace,
            "Tz" => Self::SetHScale,
            "TL" => Self::SetLeading,
            "Ts" => Self::SetRise,
            "Tr" => Self::SetRenderMode,
            "Td" => Self::NextLine,
            "TD" => Self::NextLineSetLeading,
            "Tm" => Self::SetTextMatrix,
            "T*" => Self::NextLineAuto,
            "Tj" => Self::Show,
            "TJ" => Self::ShowArray,
            "'" => Self::NextLineShow,
            "\"" => Self::NextLineSetSpacingShow,
            "m" => Self::MoveTo,
            "l" => Self::LineTo,
            "c" => Self::CurveTo,
            "v" => Self::CurveToV,
            "y" => Self::CurveToY,
            "h" => Self::ClosePath,
            "re" => Self::Rect,
            "W" => Self::Clip(ClipRule::NonZero),
            "W*" => Self::Clip(ClipRule::EvenOdd),
            "S" => Self::PaintPath(Paint::Stroke),
            "s" => Self::PaintPath(Paint::CloseStroke),
            "f" => Self::PaintPath(Paint::Fill),
            "F" => Self::PaintPath(Paint::FillCompat),
            "f*" => Self::PaintPath(Paint::FillEvenOdd),
            "B" => Self::PaintPath(Paint::FillStroke),
            "B*" => Self::PaintPath(Paint::FillStrokeEvenOdd),
            "b" => Self::PaintPath(Paint::CloseFillStroke),
            "b*" => Self::PaintPath(Paint::CloseFillStrokeEvenOdd),
            "n" => Self::PaintPath(Paint::NoOp),
            "Do" => Self::XObject,
            "BI" => Self::InlineImage,
            "sh" => Self::Shading,
            _ => return None,
        })
    }

    /// The operator as it is written in a content stream.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Save => "q",
            Self::Restore => "Q",
            Self::Concat => "cm",
            Self::SetExtGState => "gs",
            Self::SetLineWidth => "w",
            Self::SetDash => "d",
            Self::SetLineCap => "J",
            Self::SetLineJoin => "j",
            Self::SetMiterLimit => "M",
            Self::SetRenderingIntent => "ri",
            Self::SetFlatness => "i",
            Self::SetFillSpace => "cs",
            Self::SetStrokeSpace => "CS",
            Self::SetFillGray => "g",
            Self::SetFillRgb => "rg",
            Self::SetFillCmyk => "k",
            Self::SetFillColor => "sc",
            Self::SetFillColorN => "scn",
            Self::SetStrokeGray => "G",
            Self::SetStrokeRgb => "RG",
            Self::SetStrokeCmyk => "K",
            Self::SetStrokeColor => "SC",
            Self::SetStrokeColorN => "SCN",
            Self::BeginText => "BT",
            Self::SetFont => "Tf",
            Self::SetCharSpace => "Tc",
            Self::SetWordSpace => "Tw",
            Self::SetHScale => "Tz",
            Self::SetLeading => "TL",
            Self::SetRise => "Ts",
            Self::SetRenderMode => "Tr",
            Self::NextLine => "Td",
            Self::NextLineSetLeading => "TD",
            Self::SetTextMatrix => "Tm",
            Self::NextLineAuto => "T*",
            Self::Show => "Tj",
            Self::ShowArray => "TJ",
            Self::NextLineShow => "'",
            Self::NextLineSetSpacingShow => "\"",
            Self::MoveTo => "m",
            Self::LineTo => "l",
            Self::CurveTo => "c",
            Self::CurveToV => "v",
            Self::CurveToY => "y",
            Self::ClosePath => "h",
            Self::Rect => "re",
            Self::Clip(rule) => rule.as_str(),
            Self::PaintPath(paint) => paint.as_str(),
            Self::XObject => "Do",
            Self::InlineImage => "BI",
            Self::Shading => "sh",
        }
    }

    /// Whether this operator only sets graphics state that a copied object must replay.
    pub fn is_state_op(self) -> bool {
        matches!(
            self,
            Self::SetExtGState
                | Self::SetLineWidth
                | Self::SetDash
                | Self::SetLineCap
                | Self::SetLineJoin
                | Self::SetMiterLimit
                | Self::SetRenderingIntent
                | Self::SetFlatness
        )
    }

    /// How many points PDFium counts for this path construction operator.
    fn path_points(self) -> u32 {
        match self {
            Self::MoveTo | Self::LineTo => 1,
            Self::CurveTo | Self::CurveToV | Self::CurveToY => 3,
            Self::Rect => 5,
            _ => 0,
        }
    }

    /// Whether this operator constructs a path.
    pub fn constructs_path(self) -> bool {
        matches!(
            self,
            Self::MoveTo
                | Self::LineTo
                | Self::CurveTo
                | Self::CurveToV
                | Self::CurveToY
                | Self::ClosePath
                | Self::Rect
        )
    }
}

/// A graphics state operator and the bytes that set it, so a copy can replay it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateOp {
    /// The operator.
    pub op: Operator,
    /// Its instruction, byte for byte.
    pub raw: Vec<u8>,
}

/// A clipping path in effect, outermost first.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    /// The CTM the path was built under.
    pub ctm: Matrix,
    /// The path construction instructions, separated by spaces.
    pub path: Vec<u8>,
    /// The winding rule.
    pub rule: ClipRule,
}

/// The graphics and text state at one point in the content stream.
///
/// Colour instructions are kept as raw bytes, because restoring a colour exactly means
/// writing the same instruction again, whatever colour space it names.
#[derive(Debug, Clone, PartialEq)]
pub struct GState {
    /// The current transformation matrix.
    pub ctm: Matrix,
    /// Line width, `w`.
    pub line_width: f64,
    /// Raw bytes of the last `cs` instruction; empty means device space.
    pub fill_space: Vec<u8>,
    /// Raw bytes of the last fill colour instruction.
    pub fill_color: Vec<u8>,
    /// Raw bytes of the last `CS` instruction.
    pub stroke_space: Vec<u8>,
    /// Raw bytes of the last stroke colour instruction.
    pub stroke_color: Vec<u8>,
    /// Resource name of the current font, without the slash.
    pub font: Option<String>,
    /// Font size.
    pub font_size: f64,
    /// Character spacing, `Tc`.
    pub char_space: f64,
    /// Word spacing, `Tw`.
    pub word_space: f64,
    /// Horizontal scaling in percent, `Tz`.
    pub hscale: f64,
    /// Leading, `TL`.
    pub leading: f64,
    /// Rise, `Ts`.
    pub rise: f64,
    /// Render mode, `Tr`.
    pub render_mode: i64,
    /// State operators in effect, in order; the last of each kind.
    pub state_ops: Vec<StateOp>,
    /// Clipping paths in effect, outermost first.
    pub clips: Vec<Clip>,
}

impl Default for GState {
    fn default() -> Self {
        Self {
            ctm: IDENTITY,
            line_width: 1.0,
            fill_space: Vec::new(),
            fill_color: Vec::new(),
            stroke_space: Vec::new(),
            stroke_color: Vec::new(),
            font: None,
            font_size: 0.0,
            char_space: 0.0,
            word_space: 0.0,
            hscale: 100.0,
            leading: 0.0,
            rise: 0.0,
            render_mode: 0,
            state_ops: Vec::new(),
            clips: Vec::new(),
        }
    }
}

impl GState {
    /// Instructions that set the fill colour back to what it is here.
    pub fn fill_restore(&self) -> Vec<u8> {
        Self::restore(&self.fill_space, &self.fill_color, b"0 g")
    }

    /// Instructions that set the stroke colour back to what it is here.
    pub fn stroke_restore(&self) -> Vec<u8> {
        Self::restore(&self.stroke_space, &self.stroke_color, b"0 G")
    }

    fn restore(space: &[u8], color: &[u8], default: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        if !space.is_empty() {
            out.extend_from_slice(space);
            out.push(b' ');
        }
        out.extend_from_slice(if color.is_empty() { default } else { color });
        out
    }

    /// Whether any `gs` instruction is in effect, so appended content must reset opacity.
    pub fn has_ext_gstate(&self) -> bool {
        self.state_ops
            .iter()
            .any(|s| s.op == Operator::SetExtGState)
    }
}

/// A text object: one show operation.
#[derive(Debug, Clone, PartialEq)]
pub struct TextObject {
    /// Text matrix before the show operator.
    pub tm: Matrix,
    /// Text line matrix.
    pub tlm: Matrix,
    /// Horizontal offset of `tm` from `tlm` in text space; `None` if unknown.
    pub h0: Option<f64>,
    /// Horizontal advance of the show in text space; `None` if the widths are unknown.
    pub advance: Option<f64>,
    /// The text, as far as the font's mapping allows.
    pub text: String,
    /// Whether later operators in the same `BT` depend on the text matrix.
    pub followers: bool,
}

/// A painted path.
#[derive(Debug, Clone, PartialEq)]
pub struct PathObject {
    /// Whether the path also clips, which makes it unsafe to move or restyle.
    pub has_clip: bool,
    /// How it is painted.
    pub paint: Paint,
}

/// A drawn XObject, `Do`.
#[derive(Debug, Clone, PartialEq)]
pub struct XObjectRef {
    /// The resource name, without the slash.
    pub name: String,
    /// [`Kind::Image`] or [`Kind::Form`], from the resource dictionary.
    pub kind: Kind,
}

/// What a page object is, with the data only that kind has.
#[derive(Debug, Clone, PartialEq)]
pub enum ObjectData {
    /// A show operation.
    Text(TextObject),
    /// A painted path.
    Path(PathObject),
    /// An image or form XObject.
    XObject(XObjectRef),
    /// An inline image, `BI ... EI`.
    InlineImage(InlineImage),
    /// A shading, `sh`.
    Shading,
}

/// One visible page object.
#[derive(Debug, Clone, PartialEq)]
pub struct PageObject {
    /// Position in the visible object list, which is also the PDFium index (Invariant 1).
    pub index: usize,
    /// First instruction index belonging to the object.
    pub first: usize,
    /// Last instruction index, inclusive.
    pub last: usize,
    /// The state the object is drawn in.
    pub state: GState,
    /// The kind-specific data.
    pub data: ObjectData,
}

impl PageObject {
    /// The object's kind.
    pub fn kind(&self) -> Kind {
        match &self.data {
            ObjectData::Text(_) => Kind::Text,
            ObjectData::Path(_) => Kind::Path,
            ObjectData::XObject(x) => x.kind,
            ObjectData::InlineImage(_) => Kind::Image,
            ObjectData::Shading => Kind::Shading,
        }
    }

    /// The text data, if this is a text object.
    pub fn text(&self) -> Option<&TextObject> {
        match &self.data {
            ObjectData::Text(t) => Some(t),
            _ => None,
        }
    }

    /// The path data, if this is a path object.
    pub fn path(&self) -> Option<&PathObject> {
        match &self.data {
            ObjectData::Path(p) => Some(p),
            _ => None,
        }
    }

    /// Whether this object is a clipping path as well as a painted one.
    pub fn has_clip(&self) -> bool {
        self.path().is_some_and(|p| p.has_clip)
    }

    /// Object placement in page space (text: text matrix then CTM; others: the CTM).
    pub fn page_matrix(&self) -> Matrix {
        match self.text() {
            Some(t) => t.tm.then(self.state.ctm),
            None => self.state.ctm,
        }
    }
}

/// What the interpreter needs from the page's resource dictionary.
///
/// The PDF object model arrives with `lopdf` in stage B0; until then tests supply their
/// own implementation and a page without resources uses [`NoResources`].
pub trait Resources {
    /// The dictionary of an XObject resource: an image's `/Width`, a form's `/BBox`.
    ///
    /// Everything the content stream itself does not say comes from here; see
    /// [`crate::objinfo`].
    fn xobject_dict(&self, name: &str) -> Option<&Dict> {
        let _ = name;
        None
    }

    /// A named `/ExtGState` dictionary, which is where opacity lives.
    fn ext_gstate(&self, name: &str) -> Option<&Dict> {
        let _ = name;
        None
    }

    /// The kind of an XObject by resource name.
    ///
    /// Anything that is not `/Subtype /Image`, including a missing or unreadable entry,
    /// counts as a form, as in the Python original.
    fn xobject_kind(&self, name: &str) -> Kind {
        match self
            .xobject_dict(name)
            .and_then(|dict| dict.get("Subtype"))
            .and_then(Object::as_name)
        {
            Some("Image") => Kind::Image,
            _ => Kind::Form,
        }
    }

    /// The font with this resource name, if it loaded.
    fn font(&self, name: &str) -> Option<&FontInfo> {
        let _ = name;
        None
    }
}

/// A page with no usable resource dictionary.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoResources;

impl Resources for NoResources {}

/// The result of walking a content stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Interpretation {
    /// The visible objects, in PDFium order.
    pub objects: Vec<PageObject>,
    /// The state after the last instruction, for appending content.
    pub end_state: GState,
}

/// Walks a content stream.
pub struct Interpreter<'a, R: Resources + ?Sized> {
    data: &'a [u8],
    instructions: &'a [Instruction],
    resources: &'a R,
}

impl<'a, R: Resources + ?Sized> Interpreter<'a, R> {
    /// Prepare to walk `instructions`, which must be the tokenization of `data`.
    pub fn new(data: &'a [u8], instructions: &'a [Instruction], resources: &'a R) -> Self {
        Self {
            data,
            instructions,
            resources,
        }
    }

    /// The bytes of one instruction.
    fn raw(&self, i: usize) -> &'a [u8] {
        self.instructions
            .get(i)
            .and_then(|ins| self.data.get(ins.start..ins.end))
            .unwrap_or_default()
    }

    /// Walk the stream and collect the visible objects.
    pub fn run(&self) -> Interpretation {
        let mut objects: Vec<PageObject> = Vec::new();
        let mut gs = GState::default();
        let mut stack: Vec<GState> = Vec::new();
        let (mut tm, mut tlm) = (IDENTITY, IDENTITY);
        let mut h0: Option<f64> = Some(0.0);
        let mut text_objs: Vec<usize> = Vec::new();
        let mut path_start: Option<usize> = None;
        let mut clip: Option<ClipRule> = None;
        let mut points: u32 = 0;
        let mut path_ops: Vec<Vec<u8>> = Vec::new();

        for (i, ins) in self.instructions.iter().enumerate() {
            let Some(op) = Operator::parse(&ins.op) else {
                continue;
            };
            let a = &ins.operands;
            match op {
                Operator::Save => stack.push(gs.clone()),
                Operator::Restore => {
                    if let Some(previous) = stack.pop() {
                        gs = previous;
                    }
                }
                Operator::Concat => {
                    let Some(m) = matrix_operands(a) else {
                        continue;
                    };
                    gs.ctm = m.then(gs.ctm);
                }
                Operator::SetExtGState
                | Operator::SetLineWidth
                | Operator::SetDash
                | Operator::SetLineCap
                | Operator::SetLineJoin
                | Operator::SetMiterLimit
                | Operator::SetRenderingIntent
                | Operator::SetFlatness => {
                    if op == Operator::SetLineWidth {
                        let Some(width) = number(a, 0) else { continue };
                        gs.line_width = width;
                    }
                    // ExtGStates set different keys, so keep several; other ops: only the last
                    let mut kept: Vec<StateOp> = if op == Operator::SetExtGState {
                        let from = gs.state_ops.len().saturating_sub(7);
                        gs.state_ops.get(from..).unwrap_or_default().to_vec()
                    } else {
                        gs.state_ops
                            .iter()
                            .filter(|s| s.op != op)
                            .cloned()
                            .collect()
                    };
                    kept.push(StateOp {
                        op,
                        raw: self.raw(i).to_vec(),
                    });
                    gs.state_ops = kept;
                }
                Operator::SetFillSpace => {
                    gs.fill_space = self.raw(i).to_vec();
                    gs.fill_color.clear();
                }
                Operator::SetStrokeSpace => {
                    gs.stroke_space = self.raw(i).to_vec();
                    gs.stroke_color.clear();
                }
                Operator::SetFillGray
                | Operator::SetFillRgb
                | Operator::SetFillCmyk
                | Operator::SetFillColor
                | Operator::SetFillColorN => {
                    gs.fill_color = self.raw(i).to_vec();
                    if !matches!(op, Operator::SetFillColor | Operator::SetFillColorN) {
                        gs.fill_space.clear();
                    }
                }
                Operator::SetStrokeGray
                | Operator::SetStrokeRgb
                | Operator::SetStrokeCmyk
                | Operator::SetStrokeColor
                | Operator::SetStrokeColorN => {
                    gs.stroke_color = self.raw(i).to_vec();
                    if !matches!(op, Operator::SetStrokeColor | Operator::SetStrokeColorN) {
                        gs.stroke_space.clear();
                    }
                }
                Operator::BeginText => {
                    text_objs.clear();
                    tm = IDENTITY;
                    tlm = IDENTITY;
                    h0 = Some(0.0);
                }
                Operator::SetFont => {
                    let (Some(name), Some(size)) = (a.first().map(name_text), number(a, 1)) else {
                        continue;
                    };
                    gs.font = Some(name);
                    gs.font_size = size;
                }
                Operator::SetCharSpace => {
                    let Some(v) = number(a, 0) else { continue };
                    gs.char_space = v;
                }
                Operator::SetWordSpace => {
                    let Some(v) = number(a, 0) else { continue };
                    gs.word_space = v;
                }
                Operator::SetHScale => {
                    let Some(v) = number(a, 0) else { continue };
                    gs.hscale = v;
                }
                Operator::SetLeading => {
                    let Some(v) = number(a, 0) else { continue };
                    gs.leading = v;
                }
                Operator::SetRise => {
                    let Some(v) = number(a, 0) else { continue };
                    gs.rise = v;
                }
                Operator::SetRenderMode => {
                    let Some(v) = integer(a, 0) else { continue };
                    gs.render_mode = v;
                }
                Operator::NextLine | Operator::NextLineSetLeading => {
                    let (Some(tx), Some(ty)) = (number(a, 0), number(a, 1)) else {
                        continue;
                    };
                    if op == Operator::NextLineSetLeading {
                        gs.leading = -ty;
                    }
                    tlm = Matrix::translate(tx, ty).then(tlm);
                    tm = tlm;
                    h0 = Some(0.0);
                    mark_followers(&mut objects, &mut text_objs);
                }
                Operator::SetTextMatrix => {
                    let Some(m) = matrix_operands(a) else {
                        continue;
                    };
                    tm = m;
                    tlm = m;
                    h0 = Some(0.0);
                    // absolute reset: earlier objects have no dependants past here
                    text_objs.clear();
                }
                Operator::NextLineAuto => {
                    tlm = Matrix::translate(0.0, -gs.leading).then(tlm);
                    tm = tlm;
                    h0 = Some(0.0);
                    mark_followers(&mut objects, &mut text_objs);
                }
                Operator::Show
                | Operator::ShowArray
                | Operator::NextLineShow
                | Operator::NextLineSetSpacingShow => {
                    if op == Operator::NextLineSetSpacingShow {
                        let (Some(word), Some(char_)) = (number(a, 0), number(a, 1)) else {
                            continue;
                        };
                        gs.word_space = word;
                        gs.char_space = char_;
                    }
                    if matches!(
                        op,
                        Operator::NextLineShow | Operator::NextLineSetSpacingShow
                    ) {
                        tlm = Matrix::translate(0.0, -gs.leading).then(tlm);
                        tm = tlm;
                        h0 = Some(0.0);
                    }
                    let font = gs
                        .font
                        .as_deref()
                        .and_then(|name| self.resources.font(name));
                    let items: &[Object] = if op == Operator::ShowArray {
                        match a.first() {
                            Some(Object::Array(items)) => items,
                            _ => continue,
                        }
                    } else {
                        match a.last() {
                            Some(last) => std::slice::from_ref(last),
                            None => continue,
                        }
                    };
                    let mut raw = Vec::new();
                    for item in items {
                        if let Object::Str(s) = item {
                            raw.extend_from_slice(&s.data);
                        }
                    }
                    let advance = text_advance(items, &gs, font);
                    if !raw.is_empty() {
                        // PDFium creates no object for shows without glyphs, e.g. "()Tj"
                        mark_followers(&mut objects, &mut text_objs);
                        text_objs.push(objects.len());
                        objects.push(PageObject {
                            index: objects.len(),
                            first: i,
                            last: i,
                            state: gs.clone(),
                            data: ObjectData::Text(TextObject {
                                tm,
                                tlm,
                                h0,
                                advance,
                                text: font.map(|f| f.decode(&raw)).unwrap_or_default(),
                                followers: false,
                            }),
                        });
                    }
                    match advance {
                        None => h0 = None,
                        Some(adv) => {
                            tm = Matrix::translate(adv, 0.0).then(tm);
                            h0 = h0.map(|v| v + adv);
                        }
                    }
                }
                Operator::MoveTo
                | Operator::LineTo
                | Operator::CurveTo
                | Operator::CurveToV
                | Operator::CurveToY
                | Operator::ClosePath
                | Operator::Rect => {
                    if path_start.is_none() {
                        path_start = Some(i);
                        clip = None;
                        points = 0;
                        path_ops.clear();
                    }
                    points += op.path_points();
                    path_ops.push(self.raw(i).to_vec());
                }
                Operator::Clip(rule) => clip = Some(rule),
                Operator::PaintPath(paint) => {
                    // like PDFium: a lone moveto ("x y m S") paints nothing and gets no
                    // object (Invariant 2)
                    if let Some(first) = path_start
                        && paint != Paint::NoOp
                        && points > 1
                    {
                        objects.push(PageObject {
                            index: objects.len(),
                            first,
                            last: i,
                            state: gs.clone(),
                            data: ObjectData::Path(PathObject {
                                has_clip: clip.is_some(),
                                paint,
                            }),
                        });
                    }
                    // the clip takes effect after the painting operator
                    if let Some(rule) = clip.filter(|_| !path_ops.is_empty()) {
                        gs.clips.push(Clip {
                            ctm: gs.ctm,
                            path: path_ops.join(&b' '),
                            rule,
                        });
                    }
                    path_start = None;
                    clip = None;
                    points = 0;
                    path_ops.clear();
                }
                Operator::XObject => {
                    let Some(name) = a.first().map(name_text) else {
                        continue;
                    };
                    let kind = self.resources.xobject_kind(&name);
                    objects.push(PageObject {
                        index: objects.len(),
                        first: i,
                        last: i,
                        state: gs.clone(),
                        data: ObjectData::XObject(XObjectRef { name, kind }),
                    });
                }
                Operator::InlineImage => {
                    // the lexer always attaches the image to a BI instruction
                    let image = ins.inline.clone().unwrap_or(InlineImage {
                        params: Dict::new(),
                        data: Vec::new(),
                    });
                    objects.push(PageObject {
                        index: objects.len(),
                        first: i,
                        last: i,
                        state: gs.clone(),
                        data: ObjectData::InlineImage(image),
                    });
                }
                Operator::Shading => objects.push(PageObject {
                    index: objects.len(),
                    first: i,
                    last: i,
                    state: gs.clone(),
                    data: ObjectData::Shading,
                }),
            }
        }
        Interpretation {
            objects,
            end_state: gs,
        }
    }
}

/// Mark every text object collected so far as having dependants. A mark stays, so the list
/// starts over: a long BT..ET would otherwise mark the same objects at every word.
fn mark_followers(objects: &mut [PageObject], text_objs: &mut Vec<usize>) {
    for index in text_objs.drain(..) {
        if let Some(ObjectData::Text(text)) = objects.get_mut(index).map(|o| &mut o.data) {
            text.followers = true;
        }
    }
}

/// An operand as a number. Booleans count, as they do in Python.
fn as_number(value: &Object) -> Option<f64> {
    match *value {
        Object::Int(i) => Some(i as f64),
        Object::Real(r) => Some(r),
        Object::Bool(b) => Some(if b { 1.0 } else { 0.0 }),
        _ => None,
    }
}

fn number(operands: &[Object], i: usize) -> Option<f64> {
    operands.get(i).and_then(as_number)
}

/// An operand as an integer, truncated toward zero like Python's `int()`.
fn integer(operands: &[Object], i: usize) -> Option<i64> {
    as_number(operands.get(i)?).map(|v| v as i64)
}

/// A resource name operand as text.
///
/// Anything that is not a name is written out as it appeared, so that a malformed `Do`
/// still produces an object and the indices stay aligned with PDFium (Invariant 1).
fn name_text(value: &Object) -> String {
    match value {
        Object::Name(name) => name.as_str().to_owned(),
        other => String::from_utf8_lossy(&crate::lexer::serialize(other)).into_owned(),
    }
}

/// The six operands of `cm` or `Tm`.
///
/// Missing values keep their identity-matrix default and more than six is an error, which
/// is exactly what constructing the Python dataclass does.
fn matrix_operands(operands: &[Object]) -> Option<Matrix> {
    if operands.len() > 6 {
        return None;
    }
    let mut values = IDENTITY.values();
    for (slot, operand) in values.iter_mut().zip(operands) {
        *slot = as_number(operand)?;
    }
    Some(Matrix::from_values(values))
}

/// Horizontal displacement of a show operation in text space (PDF 32000 9.4.4).
///
/// `None` means the widths are unknown, so the following text cannot be kept in place.
fn text_advance(items: &[Object], gs: &GState, font: Option<&FontInfo>) -> Option<f64> {
    let th = gs.hscale / 100.0;
    let mut total = 0.0;
    for item in items {
        match item {
            Object::Str(s) => {
                let font = font?;
                if !font.has_widths || font.vertical {
                    return None;
                }
                for code in font.codes(&s.data) {
                    let w0 = font.width(code) / 1000.0;
                    let ws = if font.code_bytes == crate::fonts::CodeBytes::One && code == 32 {
                        gs.word_space
                    } else {
                        0.0
                    };
                    total += (w0 * gs.font_size + gs.char_space + ws) * th;
                }
            }
            other => {
                if let Some(value) = as_number(other) {
                    total -= value / 1000.0 * gs.font_size * th;
                }
            }
        }
    }
    Some(total)
}
