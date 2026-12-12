//! Cut, copy and paste of objects through the system clipboard.
//!
//! Copying makes a clip of the selected objects, keeps it in the program (so pasting it
//! again needs no reading, and repeated pastes on the source page step aside) and puts it
//! on the clipboard as a small PDF with a token. Pasting prefers the objects on the
//! clipboard — ours, or another PDF Touch+'s — and falls back to text, which the window
//! shows in the Add Text window.

use pdftouch_core::clipboard::Clip;
use pdftouch_core::interpreter::ObjectData;
use pdftouch_core::kinds::Kind;
use pdftouch_pdf::{ResourceHandle, clip_from_bytes, clip_to_bytes};

use super::{Outcome, Shell, noun, said};
use crate::sysclip::SystemClipboard;

/// The last clip this program made or read, and which copy it is.
pub struct Held {
    /// The token the copy was put on the clipboard with.
    token: String,
    /// The clip itself.
    clip: Clip<ResourceHandle>,
}

/// What a paste did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pasted {
    /// Objects were put on the page; what to say.
    Objects(String),
    /// There were no objects but there was text: the window asks where and how to set it.
    Text(String),
}

impl Shell {
    /// Use another clipboard than the system's (a test's own).
    pub fn set_clipboard(&mut self, clipboard: Box<dyn SystemClipboard>) {
        self.clipboard = clipboard;
    }

    /// Whether a paste would find something to paste.
    pub fn can_paste(&mut self) -> bool {
        self.clipboard.can_paste()
    }

    /// Copy the selected objects.
    pub fn copy(&mut self) -> Outcome {
        let page = self.require()?;
        let selection = self.selection().to_vec();
        if selection.is_empty() {
            // a picture document with nothing selected: the whole picture
            if self.current().is_some_and(|open| open.image.is_some()) {
                return self.copy_picture();
            }
            return Err("Nothing is selected.".to_owned());
        }
        let layout = self.layout().ok_or("No document is open.")?;
        let bounds = selection
            .iter()
            .filter_map(|&index| layout.bounds.get(index))
            .fold(None, |sofar: Option<[f64; 4]>, next| {
                Some(match sofar {
                    None => *next,
                    Some(all) => [
                        all[0].min(next[0]),
                        all[1].min(next[1]),
                        all[2].max(next[2]),
                        all[3].max(next[3]),
                    ],
                })
            })
            .ok_or("The selected objects are not on the page.")?;

        let open = self.current_mut().ok_or("No document is open.")?;
        // one image object also goes as its bare pixels, for Paint and the like
        let picture = match selection.as_slice() {
            [index] if layout.kinds.get(*index) == Some(&Kind::Image) => {
                let (viewer, _) = open.document.viewer_and_file();
                viewer
                    .pdfium()
                    .and_then(|viewer| viewer.object_pixels(page, *index))
                    .and_then(|pixels| {
                        let rgb = crate::sysclip::flatten_over_white(&pixels.rgba);
                        crate::sysclip::dib_of_rgb(pixels.width, pixels.height, &rgb)
                    })
            }
            _ => None,
        };
        let text = {
            let editor = open.document.editor(page).map_err(said)?;
            let lines: Vec<String> = selection
                .iter()
                .filter_map(|&index| editor.object(index).ok())
                .filter(|object| object.kind() == Kind::Text)
                .filter_map(|object| match &object.data {
                    ObjectData::Text(text) if !text.text.is_empty() => Some(text.text.clone()),
                    _ => None,
                })
                .collect();
            (!lines.is_empty()).then(|| lines.join("\n"))
        };
        let clip = open
            .document
            .copy_objects(page, &selection, bounds)
            .map_err(said)?;
        let bytes = clip_to_bytes(&self.workspace, &clip).map_err(said)?;

        self.serial += 1;
        let token = format!("{}-{}", std::process::id(), self.serial);
        self.clipboard
            .put_objects(&bytes, &token, text.as_deref(), picture.as_deref())?;
        let said = if clip.count > 1 {
            format!("{} copied.", noun(clip.count))
        } else {
            format!("{} copied.", clip.kind.label())
        };
        self.held = Some(Held { token, clip });
        Ok(said)
    }

    /// Copy the selected objects and delete them.
    pub fn cut(&mut self) -> Outcome {
        let copied = self.copy()?;
        let count = self.selection().len();
        self.delete_selection()
            .map(|_| {
                format!(
                    "{} cut; Ctrl+V pastes {}.",
                    noun(count),
                    if count == 1 { "it" } else { "them" }
                )
            })
            .map_err(|error| format!("{copied} {error}"))
    }

    /// Paste what is on the clipboard: the objects of a copy, else a picture, else text.
    pub fn paste(&mut self) -> Result<Pasted, String> {
        let page = self.require()?;
        if let Some((bytes, token)) = self.clipboard.objects() {
            let known = self.held.as_ref().is_some_and(|held| held.token == token);
            if !known || token.is_empty() {
                match clip_from_bytes(&self.workspace, &bytes) {
                    Ok(clip) => self.held = Some(Held { token, clip }),
                    Err(error) => {
                        // not ours after all: text may still be there
                        return self.paste_text().ok_or_else(|| said(error));
                    }
                }
            }
            let mut held = self.held.take().ok_or("There is nothing to paste.")?;
            let open = self.current_mut().ok_or("No document is open.")?;
            let pasted = open.document.paste_objects(page, &mut held.clip);
            self.held = Some(held);
            let range = pasted.map_err(said)?;
            let added: Vec<usize> = range.collect();
            self.select(&added);
            return Ok(Pasted::Objects("Pasted (Ctrl+Z undoes it).".to_owned()));
        }
        // then a picture, then text
        if let Some(image) = self.clipboard.image() {
            let said = self.add_clip_image(image)?;
            return Ok(Pasted::Objects(said));
        }
        self.paste_text()
            .ok_or_else(|| "There is nothing to paste.".to_owned())
    }

    /// The text on the clipboard, as a paste result.
    fn paste_text(&mut self) -> Option<Pasted> {
        self.clipboard.text().map(Pasted::Text)
    }
}
