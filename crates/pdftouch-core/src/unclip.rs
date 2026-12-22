//! Drawing one object outside the clipping paths around it, at its own place in the stream.
//!
//! `q clip A x B Q` becomes `q clip A Q  q x Q  q clip B Q`: the graphics states that hold the
//! clip are closed, the object is drawn, and the same states are opened again for what follows.
//! Opening a state again means replaying the instructions that made it, byte for byte, so
//! nothing this program does not understand about a state can get lost.

use std::borrow::Cow;

use crate::clipboard::shown_text;
use crate::editor::{PageEditor, PageModel, Result, matrix_op, restore_text_position};
use crate::interpreter::{ClipRule, ObjectData, Operator, PageObject};
use crate::lexer::{Instruction, Object, op};

/// How an object can be drawn outside a clip.
pub(crate) enum Unclipped {
    /// The bytes that take the place of the object's own instructions.
    InPlace(Vec<u8>),
    /// The clip was set outside every `q`, so no `Q` ends it: the page needs a `q` around it.
    PageLevel,
    /// The states around the object cannot be closed and opened again faithfully.
    Unsafe,
}

/// One instruction that made a graphics state what it is.
enum Step<'a> {
    /// A state setter or `cm`.
    Set(Operator, Cow<'a, [u8]>),
    /// A clipping path, with its position among the clips in effect (as in `GState::clips`).
    Clip(usize, Vec<u8>),
}

/// One open graphics state: the page's own, or one a `q` opened.
#[derive(Default)]
struct Level<'a> {
    steps: Vec<Step<'a>>,
    /// How many clips are in effect, the outer states' included.
    clips: usize,
    render_mode: f64,
    /// Whether text was shown with a render mode that clips (`Tr` 4-7).
    text_clip: bool,
}

/// Whether some `Q` closes a state no `q` opened.
pub(crate) fn has_surplus_restore(instructions: &[Instruction]) -> bool {
    let mut depth = 0usize;
    for instruction in instructions {
        match instruction.op.as_str() {
            "q" => depth += 1,
            "Q" if depth == 0 => return true,
            "Q" => depth -= 1,
            _ => {}
        }
    }
    false
}

/// Draw the object without the clips `dropped` marks (parallel to its `state.clips`), leaving
/// everything after it in the state it was in.
pub(crate) fn unclipped<M: PageModel>(
    editor: &PageEditor<M>,
    object: &PageObject,
    dropped: &[bool],
) -> Result<Unclipped> {
    let Some(levels) = open_levels(editor, object) else {
        return Ok(Unclipped::Unsafe);
    };
    let is_dropped =
        |step: &Step<'_>| matches!(step, Step::Clip(at, _) if dropped.get(*at) == Some(&true));
    let base = match levels
        .iter()
        .position(|level| level.steps.iter().any(is_dropped))
    {
        Some(0) => return Ok(Unclipped::PageLevel),
        Some(base) => base,
        None => return Ok(Unclipped::Unsafe),
    };
    let reopened = levels.get(base..).unwrap_or_default();
    if reopened.iter().any(|level| level.text_clip) {
        return Ok(Unclipped::Unsafe);
    }

    let mut parts: Vec<Vec<u8>> = Vec::new();
    if object.text().is_some() {
        parts.push(b"ET".to_vec());
    }
    parts.extend(reopened.iter().map(|_| b"Q".to_vec()));

    parts.push(b"q".to_vec());
    replay(
        reopened
            .iter()
            .flat_map(|level| &level.steps)
            .filter(|step| !is_dropped(step)),
        &mut parts,
    );
    match object.text() {
        Some(text) => parts.extend([
            b"BT".to_vec(),
            matrix_op(text.tm, "Tm"),
            shown_text(editor, object)?,
            b"ET".to_vec(),
        ]),
        None => parts.push(editor.bytes(object.first, object.last)),
    }
    parts.push(b"Q".to_vec());

    for level in reopened {
        parts.push(b"q".to_vec());
        replay(level.steps.iter(), &mut parts);
    }
    if let Some(text) = object.text() {
        parts.push(b"BT".to_vec());
        if text.followers {
            parts.push(restore_text_position(text, &object.state)?);
        }
    }
    Ok(Unclipped::InPlace(parts.join(&b'\n')))
}

/// The graphics states open right after the object, outermost first. `None` when the object
/// sits in a structure that must not be cut in two there.
fn open_levels<'a, M: PageModel>(
    editor: &'a PageEditor<M>,
    object: &PageObject,
) -> Option<Vec<Level<'a>>> {
    let is_text = object.text().is_some();
    let is_path = matches!(object.data, ObjectData::Path(_));
    if object.has_clip() {
        return None;
    }
    let mut outer: Vec<Level<'a>> = Vec::new();
    let mut level = Level::default();
    // inside BT..ET: whether no q or Q came since the BT
    let mut text: Option<bool> = None;
    let mut path: Vec<&[u8]> = Vec::new();
    let mut rule: Option<ClipRule> = None;

    let instructions = editor.instructions().get(..=object.last)?;
    for (i, instruction) in instructions.iter().enumerate() {
        if i == object.first && (!path.is_empty() || text != is_text.then_some(true)) {
            return None;
        }
        if instruction.op == "ET" {
            text = None;
            continue;
        }
        let Some(operator) = Operator::parse(&instruction.op) else {
            continue;
        };
        let raw = editor.data().get(instruction.start..instruction.end)?;
        let operands = &instruction.operands;
        let in_path = is_path && i >= object.first;
        match operator {
            // a path with any of these between its segments is drawn as one run of bytes
            Operator::Save
            | Operator::Restore
            | Operator::Concat
            | Operator::BeginText
            | Operator::Show
            | Operator::ShowArray
            | Operator::NextLineShow
            | Operator::NextLineSetSpacingShow
            | Operator::XObject
            | Operator::InlineImage
            | Operator::Shading
                if in_path =>
            {
                return None;
            }
            Operator::Save => {
                let inner = Level {
                    clips: level.clips,
                    render_mode: level.render_mode,
                    ..Level::default()
                };
                outer.push(std::mem::replace(&mut level, inner));
                text = text.map(|_| false);
            }
            Operator::Restore => {
                if let Some(previous) = outer.pop() {
                    level = previous;
                }
                text = text.map(|_| false);
            }
            Operator::BeginText => text = Some(true),
            Operator::Show
            | Operator::ShowArray
            | Operator::NextLineShow
            | Operator::NextLineSetSpacingShow => {
                if operator == Operator::NextLineSetSpacingShow
                    && let [
                        word @ (Object::Int(_) | Object::Real(_)),
                        char_ @ (Object::Int(_) | Object::Real(_)),
                        ..,
                    ] = &operands[..]
                {
                    for (setter, value) in [
                        (Operator::SetWordSpace, word),
                        (Operator::SetCharSpace, char_),
                    ] {
                        let bytes = op(setter.as_str(), std::slice::from_ref(value));
                        level.steps.push(Step::Set(setter, bytes.into()));
                    }
                }
                level.text_clip |= level.render_mode >= 4.0;
            }
            Operator::NextLineSetLeading => {
                let leading = match operands.get(1) {
                    Some(Object::Int(ty)) => -(*ty as f64),
                    Some(Object::Real(ty)) => -ty,
                    _ => continue,
                };
                let bytes = op("TL", &[Object::Real(leading)]);
                level
                    .steps
                    .push(Step::Set(Operator::SetLeading, bytes.into()));
            }
            Operator::NextLine | Operator::SetTextMatrix | Operator::NextLineAuto => {}
            Operator::XObject | Operator::InlineImage | Operator::Shading => {}
            Operator::Clip(wanted) => rule = Some(wanted),
            Operator::PaintPath(_) => {
                if let Some(rule) = rule.take().filter(|_| !path.is_empty()) {
                    let mut bytes = path.join(&b' ');
                    bytes.push(b' ');
                    bytes.extend_from_slice(rule.as_str().as_bytes());
                    bytes.extend_from_slice(b" n");
                    level.steps.push(Step::Clip(level.clips, bytes));
                    level.clips += 1;
                }
                path.clear();
            }
            _ if operator.constructs_path() => {
                if path.is_empty() {
                    rule = None;
                }
                path.push(raw);
            }
            _ => {
                if operator == Operator::SetRenderMode {
                    match operands.first() {
                        Some(Object::Int(mode)) => level.render_mode = *mode as f64,
                        Some(Object::Real(mode)) => level.render_mode = *mode,
                        _ => {}
                    }
                }
                level.steps.push(Step::Set(operator, raw.into()));
            }
        }
    }
    outer.push(level);
    Some(outer)
}

/// Write the steps again, without the setters a later one makes pointless.
fn replay<'s, 'a: 's>(
    steps: impl DoubleEndedIterator<Item = &'s Step<'a>>,
    out: &mut Vec<Vec<u8>>,
) {
    let mut later: Vec<Operator> = Vec::new();
    let mut later_states: Vec<&[u8]> = Vec::new();
    let mut kept: Vec<Vec<u8>> = Vec::new();
    for step in steps.rev() {
        let (operator, raw): (Operator, &[u8]) = match step {
            Step::Clip(_, bytes) => {
                kept.push(bytes.clone());
                continue;
            }
            Step::Set(operator, raw) => (*operator, raw),
        };
        match operator {
            Operator::Concat => {}
            // dictionaries set different keys: only the very same one again is pointless
            Operator::SetExtGState => {
                if later_states.contains(&raw) {
                    continue;
                }
                later_states.push(raw);
            }
            _ => {
                let (slot, whole) = slot_of(operator);
                if later.contains(&slot) || later.contains(&whole) {
                    continue;
                }
                // one without its operand may set nothing
                if raw != operator.as_str().as_bytes() {
                    later.push(slot);
                }
            }
        }
        kept.push(raw.to_vec());
    }
    out.extend(kept.into_iter().rev());
}

/// What a setter sets, and what else makes it pointless when set later: a colour in the
/// current space (`sc`) does not replace the space, but a new space replaces the colour.
fn slot_of(operator: Operator) -> (Operator, Operator) {
    match operator {
        Operator::SetFillSpace
        | Operator::SetFillGray
        | Operator::SetFillRgb
        | Operator::SetFillCmyk => (Operator::SetFillSpace, Operator::SetFillSpace),
        Operator::SetFillColor | Operator::SetFillColorN => {
            (Operator::SetFillColor, Operator::SetFillSpace)
        }
        Operator::SetStrokeSpace
        | Operator::SetStrokeGray
        | Operator::SetStrokeRgb
        | Operator::SetStrokeCmyk => (Operator::SetStrokeSpace, Operator::SetStrokeSpace),
        Operator::SetStrokeColor | Operator::SetStrokeColorN => {
            (Operator::SetStrokeColor, Operator::SetStrokeSpace)
        }
        other => (other, other),
    }
}
