//! New page objects: text, image, line, rectangle.
//!
//! Each is appended at the end of the page's content (on top of everything) through
//! [`PageEditor::append_isolated`], which cancels whatever transformation and opacity
//! the existing content leaves behind. Positions are in page space; the `right` and `up`
//! of a [`Placement`] are page-space unit vectors that point right and up on screen, so
//! new objects look upright on rotated pages too.
//!
//! Decoding an image file and building its XObject needs an image library and the PDF
//! object model, so that arrives with stage B0; [`image_dpi`] is the part of it that is
//! a decision rather than a decoding.

use std::ops::Range;

use crate::editor::{
    EditError, NewObject, PageEditor, PageModel, ResourceCategory, Result, Rgb, matrix_op,
};
use crate::lexer::{Object, PdfString, op};
use crate::matrix::Matrix;

/// Line spacing as a multiple of the font size.
pub const LEADING: f64 = 1.2;

/// An image whose file does not say its resolution is placed at this many pixels to the inch.
pub const SCREEN_DPI: f64 = 96.0;

/// Below this many pixels to the inch a file's resolution counts as nonsense.
const MIN_DPI: f64 = 10.0;

/// A point in page space, or a direction when it is used as one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Horizontal.
    pub x: f64,
    /// Vertical.
    pub y: f64,
}

impl Point {
    /// A point from its two coordinates.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// This direction with length 1; a direction of length zero stays as it is.
    fn unit(self) -> Self {
        let length = self.x.hypot(self.y);
        let length = if length == 0.0 { 1.0 } else { length };
        Self::new(self.x / length, self.y / length)
    }
}

/// Where a new object goes: a page-space origin and the directions that look right and
/// up on screen.
///
/// The default is an unrotated page, where page space and screen space agree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// For text the baseline start of the first line, for an image its bottom-left
    /// corner as it looks on screen.
    pub origin: Point,
    /// The page-space direction that points right on screen.
    pub right: Point,
    /// The page-space direction that points up on screen.
    pub up: Point,
}

impl Placement {
    /// A placement on a page the screen shows unrotated.
    pub const fn at(origin: Point) -> Self {
        Self {
            origin,
            right: Point::new(1.0, 0.0),
            up: Point::new(0.0, 1.0),
        }
    }

    /// The same origin, with the directions [`upright`] works out for a rotated page.
    pub fn upright_on(origin: Point, to_device: Matrix) -> Option<Self> {
        let (right, up) = upright(to_device)?;
        Some(Self { origin, right, up })
    }

    /// The text matrix (or, scaled by the size, the image matrix) this placement makes.
    fn matrix(&self, horizontal: f64, vertical: f64) -> Matrix {
        Matrix::new(
            self.right.x * horizontal,
            self.right.y * horizontal,
            self.up.x * vertical,
            self.up.y * vertical,
            self.origin.x,
            self.origin.y,
        )
    }
}

/// Page-space unit vectors that point right and up on screen.
///
/// `None` when the page's transform cannot be inverted, which only a broken page does.
pub fn upright(to_device: Matrix) -> Option<(Point, Point)> {
    let inverse = to_device.inverse()?;
    Some((
        Point::new(inverse.a, inverse.b).unit(),
        Point::new(-inverse.c, -inverse.d).unit(),
    ))
}

/// The resolution to place an image at: what the file says, or the screen's.
///
/// A file that says nothing, says zero, or says something below [`MIN_DPI`] is placed at
/// [`SCREEN_DPI`]; some files carry a resolution that is plainly nonsense.
pub fn image_dpi(declared: Option<(f64, f64)>) -> (f64, f64) {
    let Some((x, y)) = declared else {
        return (SCREEN_DPI, SCREEN_DPI);
    };
    let pick = |value: f64| if value == 0.0 { SCREEN_DPI } else { value };
    let (x, y) = (pick(x), pick(y));
    if x < MIN_DPI || y < MIN_DPI {
        (SCREEN_DPI, SCREEN_DPI)
    } else {
        (x, y)
    }
}

// ------------------------------------------------------------------------------ text

/// How new text is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextMode {
    /// Filled letters (`0 Tr`).
    #[default]
    Visible,
    /// Letters that are not painted but can be selected and searched (`3 Tr`), the text
    /// layer of a scanned page.
    Invisible,
}

impl TextMode {
    /// The `Tr` operand.
    fn operand(self) -> u8 {
        match self {
            Self::Visible => 0,
            Self::Invisible => 3,
        }
    }
}

/// Add lines of text, each line below the one before.
///
/// `font` is a font object the model owns; it is put in the page's `/Font` resources
/// under a name of this program's own if it is not already there. Fails with
/// [`EditError::Glyphs`] when the font has no glyph for one of the characters.
pub fn add_text<M: PageModel>(
    editor: &mut PageEditor<M>,
    font: M::Resource,
    text: &str,
    size: f64,
    color: Rgb,
    at: &Placement,
) -> Result<Range<usize>> {
    add_text_as(editor, font, text, size, color, at, TextMode::Visible)
}

/// [`add_text`] with the way the letters are painted.
pub fn add_text_as<M: PageModel>(
    editor: &mut PageEditor<M>,
    font: M::Resource,
    text: &str,
    size: f64,
    color: Rgb,
    at: &Placement,
    mode: TextMode,
) -> Result<Range<usize>> {
    if size <= 0.0 {
        return Err(EditError::NonPositiveSize(NewObject::Text));
    }
    let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    if lines.iter().all(|line| line.is_empty()) {
        return Err(EditError::NoText);
    }

    let name = editor
        .model_mut()
        .add_resource(ResourceCategory::Font, font);
    let info = editor
        .model()
        .font(name.as_str())
        .cloned()
        .ok_or_else(|| EditError::FontNotLoaded(name.as_str().to_owned()))?;
    let encoded: Vec<Vec<u8>> = lines
        .iter()
        .map(|line| {
            if line.is_empty() {
                Ok(Vec::new())
            } else {
                info.encode(line)
            }
        })
        .collect::<std::result::Result<_, _>>()?;

    let mut parts: Vec<Vec<u8>> = vec![
        b"BT".to_vec(),
        op("Tf", &[Object::Name(name), Object::Real(size)]),
        format!("0 Tc 0 Tw 100 Tz 0 TL 0 Ts {} Tr", mode.operand()).into_bytes(),
        op("rg", &color.operands()),
        matrix_op(at.matrix(1.0, 1.0), "Tm"),
    ];
    for (line, raw) in encoded.iter().enumerate() {
        if line > 0 {
            parts.push(op("Td", &[Object::Int(0), Object::Real(-size * LEADING)]));
        }
        if !raw.is_empty() {
            parts.push(op(
                "Tj",
                &[Object::Str(if info.code_bytes.bytes() == 2 {
                    PdfString::hex(raw.clone())
                } else {
                    PdfString::literal(raw.clone())
                })],
            ));
        }
    }
    parts.push(b"ET".to_vec());
    editor.append_isolated(&parts.join(&b' '))
}

// ----------------------------------------------------------------------------- image

/// Place an image XObject with its bottom-left corner (on screen) at the origin.
///
/// `xobject` is an image object the model owns, put in the page's `/XObject` resources
/// the way [`add_text`] puts a font there. Returns the new object's index.
pub fn add_image<M: PageModel>(
    editor: &mut PageEditor<M>,
    xobject: M::Resource,
    at: &Placement,
    width: f64,
    height: f64,
) -> Result<usize> {
    if width <= 0.0 || height <= 0.0 {
        return Err(EditError::NonPositiveSize(NewObject::Image));
    }
    let name = editor
        .model_mut()
        .add_resource(ResourceCategory::XObject, xobject);
    let mut body = matrix_op(at.matrix(width, height), "cm");
    body.push(b' ');
    body.extend_from_slice(&op("Do", &[Object::Name(name)]));
    first_of(editor.append_isolated(&body)?, NewObject::Image)
}

// ---------------------------------------------------------------------------- shapes

/// The stroke a new line or rectangle is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    /// Its colour.
    pub color: Rgb,
    /// Its width in points; a negative width is drawn as zero, the thinnest line.
    pub width: f64,
}

impl Default for Stroke {
    fn default() -> Self {
        Self {
            color: Rgb::new(0.0, 0.0, 0.0),
            width: 1.0,
        }
    }
}

impl Stroke {
    /// The instructions that set this stroke, with a plain solid pattern.
    fn instructions(self) -> Vec<Vec<u8>> {
        vec![
            op("w", &[Object::Real(self.width.max(0.0))]),
            b"[] 0 d 0 J 0 j".to_vec(),
            op("RG", &self.color.operands()),
        ]
    }
}

/// Add a straight line between two page-space points.
pub fn add_line<M: PageModel>(
    editor: &mut PageEditor<M>,
    from: Point,
    to: Point,
    stroke: Stroke,
) -> Result<usize> {
    let mut body = stroke.instructions();
    body.push(op("m", &[Object::Real(from.x), Object::Real(from.y)]));
    body.push(op("l", &[Object::Real(to.x), Object::Real(to.y)]));
    body.push(b"S".to_vec());
    // a line of no length is one moveto and one lineto, which PDFium draws as nothing
    first_of(editor.append_isolated(&body.join(&b' '))?, NewObject::Line)
}

/// How a new rectangle is painted; leaving both colours out draws it in whatever colour
/// the page ends in, the way the Python original does.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectStyle {
    /// The outline, or `None` for no outline.
    pub stroke: Option<Stroke>,
    /// The interior, or `None` for no fill.
    pub fill: Option<Rgb>,
}

/// Add a rectangle between two page-space corners.
pub fn add_rect<M: PageModel>(
    editor: &mut PageEditor<M>,
    from: Point,
    to: Point,
    style: &RectStyle,
) -> Result<usize> {
    let x = from.x.min(to.x);
    let y = from.y.min(to.y);
    let width = (to.x - from.x).abs();
    let height = (to.y - from.y).abs();
    if width <= 0.0 && height <= 0.0 {
        return Err(EditError::NonPositiveSize(NewObject::Rect));
    }
    let mut body: Vec<Vec<u8>> = Vec::new();
    if let Some(stroke) = style.stroke {
        body.extend(stroke.instructions());
    }
    if let Some(fill) = style.fill {
        body.push(op("rg", &fill.operands()));
    }
    let paint: &[u8] = match (style.stroke.is_some(), style.fill.is_some()) {
        (true, true) => b"B",
        (false, true) => b"f",
        _ => b"S",
    };
    body.push(op(
        "re",
        &[
            Object::Real(x),
            Object::Real(y),
            Object::Real(width),
            Object::Real(height),
        ],
    ));
    body.push(paint.to_vec());
    first_of(editor.append_isolated(&body.join(&b' '))?, NewObject::Rect)
}

/// The first of the objects an append produced, or the error that it produced none.
fn first_of(new: Range<usize>, what: NewObject) -> Result<usize> {
    new.start
        .lt(&new.end)
        .then_some(new.start)
        .ok_or(EditError::NothingDrawn(what))
}
