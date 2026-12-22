//! Copy and paste of page objects (one or several), within a page, between pages and
//! between files.
//!
//! A copy is a self-contained snippet: `q`, the object's CTM, the graphics state it was
//! drawn with (colours, line width, `/ExtGState`, dash...), for text the text state and
//! the text matrix, the drawing instructions, `Q`. Clipping paths in effect around the
//! object are rebuilt in front of it, each under its own CTM.
//!
//! Pasting appends the snippet at the end of the target page's content (on top of
//! everything), adds the resources under names that do not clash, and cancels whatever
//! CTM and opacity the existing content leaves behind.
//!
//! A [`Clip`] names the resources it uses but does not own them: copying the PDF objects
//! into a holder file, and carrying the clip through the Windows clipboard, is object
//! model work that arrives in stages B0 and B7. Everything that decides *what* is copied
//! and *which name* it ends up under is here.
//!
//! Not carried over, as in the Python original: text clipping (`Tr` 4-7), marked content
//! (tagging) and optional content membership.

use std::ops::Range;

use crate::editor::{
    EditError, NewObject, PageEditor, PageModel, ResourceCategory, Result, matrix_op,
};
use crate::interpreter::{Clip as ClipPath, ObjectData, Operator, PageObject};
use crate::kinds::Kind;
use crate::lexer::{Instruction, Name, Object, op, tokenize};
use crate::matrix::{IDENTITY, Matrix};
use crate::unclip::{Unclipped, has_surplus_restore, unclipped};

/// How close a step matrix must be to the identity before it is left out.
const STEP_EPS: f64 = 1e-12;

/// Colour space names that stand for themselves, so they are no resource to copy.
const DEVICE_SPACES: [&str; 7] = [
    "DeviceGray",
    "DeviceRGB",
    "DeviceCMYK",
    "Pattern",
    "G",
    "RGB",
    "CMYK",
];

/// How far each further paste onto the source page is shifted, in points.
const PASTE_STEP: f64 = 10.0;

/// One resource a clip's body names.
///
/// `R` is the page model's own handle for a PDF object ([`PageModel::Resource`]); the
/// core never looks inside one, it only carries it back so the model can tell whether
/// the target page already holds that very object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipResource<R> {
    /// Which `/Resources` bucket it lives in.
    pub category: ResourceCategory,
    /// Its name in the source page, without the slash.
    pub name: String,
    /// The object itself in the source document, when the model could hand it over.
    pub source: Option<R>,
}

/// One resource that had to change its name as it went onto the target page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rename {
    /// Which bucket it lives in.
    pub category: ResourceCategory,
    /// Its name in the clip.
    pub from: String,
    /// Its name on the target page.
    pub to: String,
}

/// A document, as the page model tells two of them apart.
///
/// The core never looks inside one; it only asks whether a paste is going back where the
/// copy came from, which decides the default offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DocumentId(pub u64);

/// Where a clip was copied from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClipSource {
    /// The document.
    pub document: DocumentId,
    /// The page index in that document.
    pub page: usize,
}

/// One or more page objects, copied so they can be drawn again somewhere else.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip<R> {
    /// The kind of the first object, which is what the interface shows.
    pub kind: Kind,
    /// `q ... Q` for each object, under the resource names of the source page.
    pub body: Vec<u8>,
    /// The page-space box of the source objects, `[left, bottom, right, top]`.
    pub bounds: [f64; 4],
    /// How many objects the body draws.
    pub count: usize,
    /// The resources the body names, in the order it first names them.
    pub resources: Vec<ClipResource<R>>,
    /// Where it came from, when it came from an open document.
    pub source: Option<ClipSource>,
    /// How many times it has been pasted back onto its own page.
    pub pastes: usize,
}

// ------------------------------------------------------------------------- snippet

/// `q ... Q` drawing one object on its own, starting from the default graphics state.
///
/// The clipping paths in effect are rebuilt in front of it, each under the CTM it was
/// built with; a clip whose CTM cannot be inverted ends the chain, because there is no
/// way to express what follows it.
pub fn snippet<M: PageModel>(editor: &PageEditor<M>, index: usize) -> Result<Vec<u8>> {
    snippet_keeping(editor, index, &|_| true)
}

/// [`snippet`], rebuilding only the clipping paths `keep` accepts by their position.
fn snippet_keeping<M: PageModel>(
    editor: &PageEditor<M>,
    index: usize,
    keep: &dyn Fn(usize) -> bool,
) -> Result<Vec<u8>> {
    let object = editor.object(index)?;
    let state = &object.state;
    let mut parts: Vec<Vec<u8>> = vec![b"q".to_vec()];

    let mut current = IDENTITY;
    for (at, clip) in state.clips.iter().enumerate() {
        if !keep(at) {
            continue;
        }
        let Some(inverse) = current.inverse() else {
            break;
        };
        let step = clip.ctm.then(inverse);
        if !step.almost_within(IDENTITY, STEP_EPS) {
            parts.push(matrix_op(step, "cm"));
        }
        let mut path = clip.path.clone();
        path.push(b' ');
        path.extend_from_slice(clip.rule.as_str().as_bytes());
        path.extend_from_slice(b" n");
        parts.push(path);
        current = clip.ctm;
    }

    let inverse = current.inverse().ok_or(EditError::SingularMatrix)?;
    let step = state.ctm.then(inverse);
    if !step.almost_within(IDENTITY, STEP_EPS) {
        parts.push(matrix_op(step, "cm"));
    }
    parts.extend(state.state_ops.iter().map(|state_op| state_op.raw.clone()));
    parts.push(state.fill_restore());
    parts.push(state.stroke_restore());

    match &object.data {
        ObjectData::Text(text) => {
            let font = state
                .font
                .clone()
                .ok_or_else(|| EditError::FontNotLoaded("None".to_owned()))?;
            parts.extend([
                b"BT".to_vec(),
                op(
                    "Tf",
                    &[Object::Name(Name::new(font)), Object::Real(state.font_size)],
                ),
                op("Tc", &[Object::Real(state.char_space)]),
                op("Tw", &[Object::Real(state.word_space)]),
                op("Tz", &[Object::Real(state.hscale)]),
                op("TL", &[Object::Real(state.leading)]),
                op("Ts", &[Object::Real(state.rise)]),
                op("Tr", &[Object::Int(state.render_mode)]),
                matrix_op(text.tm, "Tm"),
            ]);
            parts.push(shown_text(editor, object)?);
            parts.push(b"ET".to_vec());
        }
        ObjectData::Path(_) if object.has_clip() => {
            // copy the visible painting only, not the clipping effect
            let painted = editor
                .instructions()
                .get(object.first..=object.last)
                .ok_or(EditError::UnreadableText)?;
            parts.push(without_clip_operators(
                &editor.bytes(object.first, object.last),
                painted,
            ));
        }
        _ => parts.push(editor.bytes(object.first, object.last)),
    }
    parts.push(b"Q".to_vec());
    Ok(parts.join(&b'\n'))
}

/// The instruction that shows a text object's string, at the text matrix already set.
pub(crate) fn shown_text<M: PageModel>(
    editor: &PageEditor<M>,
    object: &PageObject,
) -> Result<Vec<u8>> {
    let show = editor
        .instructions()
        .get(object.first)
        .ok_or(EditError::UnreadableText)?;
    if show.op == "'" || show.op == "\"" {
        // the line move is already in the text matrix, so only the string is kept
        let string = show
            .operands
            .last()
            .cloned()
            .ok_or(EditError::UnreadableText)?;
        Ok(op("Tj", &[string]))
    } else {
        Ok(editor.bytes(object.first, object.last))
    }
}

/// The same bytes with every `W` and `W*` instruction cut out.
fn without_clip_operators(body: &[u8], instructions: &[Instruction]) -> Vec<u8> {
    let base = instructions.first().map_or(0, |first| first.start);
    let mut out = body.to_vec();
    for instruction in instructions.iter().rev() {
        if matches!(Operator::parse(&instruction.op), Some(Operator::Clip(_))) {
            let from = instruction.start.saturating_sub(base);
            let to = instruction.end.saturating_sub(base);
            if from <= to && to <= out.len() {
                out.drain(from..to);
            }
        }
    }
    out
}

// ---------------------------------------------------------------------- references

/// The resource one instruction names, if it names one.
fn reference(instruction: &Instruction) -> Option<(usize, ResourceCategory, &str)> {
    let operands = &instruction.operands;
    let first_name = || operands.first()?.as_name();
    let category = match instruction.op.as_str() {
        "Tf" => ResourceCategory::Font,
        "Do" => ResourceCategory::XObject,
        "gs" => ResourceCategory::ExtGState,
        "sh" => ResourceCategory::Shading,
        "cs" | "CS" => ResourceCategory::ColorSpace,
        // a pattern is the last operand, after the colour components
        "scn" | "SCN" => {
            let last = operands.len().checked_sub(1)?;
            let name = operands.get(last)?.as_name()?;
            return Some((last, ResourceCategory::Pattern, name));
        }
        _ => return None,
    };
    let name = first_name()?;
    if category == ResourceCategory::ColorSpace && DEVICE_SPACES.contains(&name) {
        return None;
    }
    Some((0, category, name))
}

/// Every resource a body names, in the order it first names them.
pub fn references(body: &[u8]) -> Result<Vec<(ResourceCategory, String)>> {
    let mut out: Vec<(ResourceCategory, String)> = Vec::new();
    for instruction in tokenize(body)? {
        let Some((_, category, name)) = reference(&instruction) else {
            continue;
        };
        if !out
            .iter()
            .any(|(known_category, known_name)| *known_category == category && known_name == name)
        {
            out.push((category, name.to_owned()));
        }
    }
    Ok(out)
}

/// One resource's new name, when the page already uses the old one for something else.
///
/// `name`, then `name_c1`, `name_c2`, ... until one is free.
pub fn free_clip_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.to_owned();
    }
    let mut digits = vec![1u8];
    loop {
        let mut suffix = String::with_capacity(digits.len());
        for digit in digits.iter().rev() {
            suffix.push(char::from(b'0' + digit));
        }
        let candidate = format!("{name}_c{suffix}");
        if !taken(&candidate) {
            return candidate;
        }
        let mut carry = true;
        for digit in &mut digits {
            if *digit < 9 {
                *digit += 1;
                carry = false;
                break;
            }
            *digit = 0;
        }
        if carry {
            digits.push(1);
        }
    }
}

/// Rename the resources a body names; an instruction that names none keeps its bytes.
pub fn rewrite(body: &[u8], renames: &[Rename]) -> Result<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for instruction in tokenize(body)? {
        let raw = body
            .get(instruction.start..instruction.end)
            .ok_or(EditError::UnreadableText)?
            .to_vec();
        let renamed = reference(&instruction).and_then(|(at, category, name)| {
            let rename = renames
                .iter()
                .find(|rename| rename.category == category && rename.from == name)?;
            let mut operands = instruction.operands.clone();
            *operands.get_mut(at)? = Object::Name(Name::new(rename.to.clone()));
            Some(op(&instruction.op, &operands))
        });
        out.push(renamed.unwrap_or(raw));
    }
    Ok(out.join(&b'\n'))
}

// -------------------------------------------------------------------------- copying

/// Copy one object.
pub fn copy_object<M: PageModel>(
    editor: &PageEditor<M>,
    index: usize,
    bounds: [f64; 4],
    source: Option<ClipSource>,
) -> Result<Clip<M::Resource>> {
    copy_objects(editor, &[index], bounds, source)
}

/// One clip holding several objects, in their drawing order.
pub fn copy_objects<M: PageModel>(
    editor: &PageEditor<M>,
    indices: &[usize],
    bounds: [f64; 4],
    source: Option<ClipSource>,
) -> Result<Clip<M::Resource>> {
    let mut indices = indices.to_vec();
    indices.sort_unstable();
    let first = *indices.first().ok_or(EditError::NoSuchObject(0))?;
    let snippets: Vec<Vec<u8>> = indices
        .iter()
        .map(|index| snippet(editor, *index))
        .collect::<Result<_>>()?;
    let body = snippets.join(&b'\n');
    let resources = references(&body)?
        .into_iter()
        .map(|(category, name)| ClipResource {
            source: editor.model().resource(category, &name),
            category,
            name,
        })
        .collect();
    Ok(Clip {
        kind: editor.object(first)?.kind(),
        resources,
        count: indices.len(),
        body,
        bounds,
        source,
        pastes: 0,
    })
}

// -------------------------------------------------------------------------- pasting

/// Where a paste is going, so the offset can tell "back onto its own page" apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PasteTarget {
    /// The document being pasted into.
    pub document: DocumentId,
    /// The page index being pasted into.
    pub page: usize,
}

/// Append a clip to a page; returns the new objects' indices.
///
/// With no `offset`, a paste back onto the page it was copied from is shifted 10 points
/// right and down for each paste, so the copy does not hide the original.
pub fn paste_all<M: PageModel>(
    editor: &mut PageEditor<M>,
    clip: &mut Clip<M::Resource>,
    into: Option<PasteTarget>,
    offset: Option<(f64, f64)>,
) -> Result<Range<usize>> {
    let offset = offset.unwrap_or_else(|| next_offset(clip, into));

    let mut renames: Vec<Rename> = Vec::new();
    for resource in &clip.resources.clone() {
        let new = editor.model_mut().add_clip_resource(resource);
        if new.as_str() != resource.name {
            renames.push(Rename {
                category: resource.category,
                from: resource.name.clone(),
                to: new.as_str().to_owned(),
            });
        }
    }

    let mut body = if renames.is_empty() {
        clip.body.clone()
    } else {
        rewrite(&clip.body, &renames)?
    };
    if offset != (0.0, 0.0) {
        let mut lead = matrix_op(Matrix::new(1.0, 0.0, 0.0, 1.0, offset.0, offset.1), "cm");
        lead.push(b'\n');
        lead.extend_from_slice(&body);
        body = lead;
    }
    let new = editor.append_isolated(&body)?;
    if new.is_empty() {
        return Err(EditError::NothingDrawn(NewObject::Paste));
    }
    Ok(new)
}

/// Append a clip to a page; returns the last new object's index.
pub fn paste<M: PageModel>(
    editor: &mut PageEditor<M>,
    clip: &mut Clip<M::Resource>,
    into: Option<PasteTarget>,
    offset: Option<(f64, f64)>,
) -> Result<usize> {
    Ok(paste_all(editor, clip, into, offset)?.end - 1)
}

/// The shift the next paste gets, and the count that goes with it.
fn next_offset<R>(clip: &mut Clip<R>, into: Option<PasteTarget>) -> (f64, f64) {
    let same_place = match (clip.source, into) {
        (Some(source), Some(target)) => {
            source.document == target.document && source.page == target.page
        }
        _ => false,
    };
    if !same_place {
        return (0.0, 0.0);
    }
    clip.pastes += 1;
    let step = PASTE_STEP * clip.pastes as f64;
    (step, -step)
}

// ------------------------------------------------------------------ stacking order

/// Draw the object last, on top of everything; returns its new index.
pub fn to_front<M: PageModel>(editor: &mut PageEditor<M>, index: usize) -> Result<usize> {
    let body = snippet(editor, index)?;
    editor.delete_object(index)?;
    let new = editor.append_isolated(&body)?;
    if new.is_empty() {
        return Err(EditError::NothingDrawn(NewObject::Restack));
    }
    Ok(new.end - 1)
}

/// The page-space box `[left, bottom, right, top]` around a clipping path, or `None` when
/// its instructions hold no point (or a number that is not finite).
pub fn clip_bounds(clip: &ClipPath) -> Option<[f64; 4]> {
    let instructions = tokenize(&clip.path).ok()?;
    let mut points: Vec<(f64, f64)> = Vec::new();
    for instruction in &instructions {
        let numbers: Vec<f64> = instruction
            .operands
            .iter()
            .filter_map(|operand| match operand {
                Object::Int(value) => Some(*value as f64),
                Object::Real(value) => Some(*value),
                _ => None,
            })
            .collect();
        if instruction.op == "re" {
            if let [x, y, w, h] = numbers[..] {
                points.extend([(x, y), (x + w, y), (x, y + h), (x + w, y + h)]);
            }
        } else {
            points.extend(numbers.as_chunks::<2>().0.iter().map(|&[x, y]| (x, y)));
        }
    }
    let mut bounds: Option<[f64; 4]> = None;
    for (x, y) in points {
        let (x, y) = clip.ctm.apply(x, y);
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        bounds = Some(match bounds {
            None => [x, y, x, y],
            Some([l, b, r, t]) => [l.min(x), b.min(y), r.max(x), t.max(y)],
        });
    }
    bounds
}

/// Whether box `outer` holds box `inner`, give or take `CLIP_SLACK` points.
fn holds(outer: [f64; 4], inner: [f64; 4]) -> bool {
    const CLIP_SLACK: f64 = 0.5;
    inner[0] >= outer[0] - CLIP_SLACK
        && inner[1] >= outer[1] - CLIP_SLACK
        && inner[2] <= outer[2] + CLIP_SLACK
        && inner[3] <= outer[3] + CLIP_SLACK
}

/// One object that was moved: where it is in the list, and its page-space box
/// `[left, bottom, right, top]` before and after the move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moved {
    /// Its index.
    pub index: usize,
    /// Its box where it was.
    pub was: [f64; 4],
    /// Its box where it is now.
    pub now: [f64; 4],
}

/// After a move: an object that leaves a clipping path which held it whole where it was is
/// no longer framed by that clip but cut off by it. Such clips are dropped for that object
/// alone, and it keeps its place in the stacking order; clips that already cut it stay.
///
/// Where the content cannot be cut in two around the object (see [`crate::unclip`]) it is
/// drawn again on top of everything instead.
///
/// Returns every object's index afterwards, in the order given.
pub fn free_from_clips<M: PageModel>(
    editor: &mut PageEditor<M>,
    moved: &[Moved],
) -> Result<Vec<usize>> {
    // each object that is cut now, and which of its clips framed it
    let mut cut: Vec<(usize, Vec<bool>)> = Vec::new();
    for item in moved {
        let mut cuts_now = false;
        let mut framing = Vec::new();
        for clip in &editor.object(item.index)?.state.clips {
            let bounds = clip_bounds(clip);
            let framed = bounds.is_some_and(|bounds| holds(bounds, item.was));
            cuts_now |= framed && bounds.is_some_and(|bounds| !holds(bounds, item.now));
            framing.push(framed);
        }
        if cuts_now {
            cut.push((item.index, framing));
        }
    }
    if cut.is_empty() {
        return Ok(moved.iter().map(|item| item.index).collect());
    }
    cut.sort_by_key(|(index, _)| *index);

    let mut places = unclip_all(editor, &cut)?;
    if places
        .iter()
        .any(|place| matches!(place, Unclipped::PageLevel))
        && !has_surplus_restore(editor.instructions())
    {
        // give the page's own state a q, so that a Q can end its clips too
        editor.prepend(b"q")?;
        editor.append(b"Q")?;
        places = unclip_all(editor, &cut)?;
    }

    let count = editor.objects().len();
    let mut gone: Vec<usize> = Vec::new();
    let mut bodies: Vec<Vec<u8>> = Vec::new();
    editor.batch(|editor| {
        for ((index, framing), place) in cut.iter().zip(places) {
            if let Unclipped::InPlace(body) = place {
                let object = editor.object(*index)?;
                let (first, last) = (object.first, object.last);
                editor.splice(first, last, &body)?;
            } else {
                bodies.push(snippet_keeping(editor, *index, &|at| {
                    framing.get(at) != Some(&true)
                })?);
                editor.delete_object(*index)?;
                gone.push(*index);
            }
        }
        Ok(())
    })?;
    if !gone.is_empty() {
        editor.append_isolated(&bodies.join(&b'\n'))?;
    }
    if editor.objects().len() != count {
        return Err(EditError::NothingDrawn(NewObject::Restack));
    }
    let on_top = count - gone.len();
    Ok(moved
        .iter()
        .map(|item| match gone.binary_search(&item.index) {
            Ok(rank) => on_top + rank,
            Err(before) => item.index - before,
        })
        .collect())
}

/// Apply a page-space matrix to the objects, then take each out of the clipping paths that
/// framed it where it was (its box in `bounds`) and would cut it where it is now. Every way
/// of moving an object goes through here. Returns their indices afterwards.
pub fn transform_out_of_clips<M: PageModel>(
    editor: &mut PageEditor<M>,
    objects: &[usize],
    bounds: &[[f64; 4]],
    matrix: Matrix,
) -> Result<Vec<usize>> {
    editor.batch(|editor| {
        for &index in objects {
            editor.transform_object(index, matrix)?;
        }
        Ok(())
    })?;
    let moved: Vec<Moved> = objects
        .iter()
        .filter_map(|&index| {
            let was = *bounds.get(index)?;
            let corners = [
                matrix.apply(was[0], was[1]),
                matrix.apply(was[2], was[1]),
                matrix.apply(was[2], was[3]),
                matrix.apply(was[0], was[3]),
            ];
            let xs = corners.map(|corner| corner.0);
            let ys = corners.map(|corner| corner.1);
            let low = |values: [f64; 4]| values.into_iter().fold(f64::INFINITY, f64::min);
            let high = |values: [f64; 4]| values.into_iter().fold(f64::NEG_INFINITY, f64::max);
            Some(Moved {
                index,
                was,
                now: [low(xs), low(ys), high(xs), high(ys)],
            })
        })
        .collect();
    if moved.len() != objects.len() {
        // no box to go by (PDFium could not read the page): nothing can be told about clips
        return Ok(objects.to_vec());
    }
    free_from_clips(editor, &moved)
}

/// How each object can be drawn outside the clips marked for it.
fn unclip_all<M: PageModel>(
    editor: &PageEditor<M>,
    cut: &[(usize, Vec<bool>)],
) -> Result<Vec<Unclipped>> {
    cut.iter()
        .map(|(index, framing)| unclipped(editor, editor.object(*index)?, framing))
        .collect()
}

/// Draw the objects last (`front`) or first, keeping their order among themselves, in one
/// step; returns their new indices.
pub fn restack<M: PageModel>(
    editor: &mut PageEditor<M>,
    indices: &[usize],
    front: bool,
) -> Result<Range<usize>> {
    let mut chosen = indices.to_vec();
    chosen.sort_unstable();
    chosen.dedup();
    let bodies = chosen
        .iter()
        .map(|&index| snippet(editor, index))
        .collect::<Result<Vec<_>>>()?;
    editor.batch(|editor| {
        for &index in &chosen {
            editor.delete_object(index)?;
        }
        Ok(())
    })?;
    let body = bodies.join(&b'\n');
    let new = if front {
        editor.append_isolated(&body)?
    } else {
        let before = editor.objects().len();
        editor.prepend(&body)?;
        0..editor.objects().len().saturating_sub(before)
    };
    if new.len() != chosen.len() {
        return Err(EditError::NothingDrawn(NewObject::Restack));
    }
    Ok(new)
}

/// Draw the object first, behind everything; returns its new index, which is 0.
pub fn to_back<M: PageModel>(editor: &mut PageEditor<M>, index: usize) -> Result<usize> {
    let body = snippet(editor, index)?;
    editor.delete_object(index)?;
    editor.prepend(&body)?;
    Ok(0)
}
