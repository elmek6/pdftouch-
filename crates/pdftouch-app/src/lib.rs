//! The interface of PDF Touch+: a Slint window over the document layer.
//!
//! Window-library-independent commands, menus, and view logic live in `pdftouch-ui`; this
//! crate connects those modules to the document layer and draws them with Slint.
//!
//! * [`shell`] — the open documents, the current page, the status line: the state the
//!   window shows, with the operations that change it.
//! * [`render`] — the renderer the document layer talks to, which is PDFium when
//!   `pdfium.dll` is there and a blind stand-in when it is not.
//! * [`icons`] — the FatCow icon files, compiled in and decoded to pixels.
//! * [`thumbs`] — the page thumbnails' arithmetic; [`panelstate`] keeps them and the property
//!   list, whose rows [`shell`] decides.
//! * [`controller`] — the commands and the windows that wait for an answer, with what each does
//!   to [`shell`]; what only the interface can do comes out as an `Effect`. No window library.
//! * [`slintapp`] — the Slint half (with `ui/main.slint`): it fills the window from
//!   [`controller`] and hands every press back. The only module that knows Slint.

pub mod appicon;
pub mod controller;
pub mod dialogform;
pub mod gesture;
pub mod icons;
mod icons_data;
pub mod live;
pub mod marks;
pub mod pagedialog;
pub mod panelstate;
pub mod password;
pub mod pipe;
pub mod printdialog;
pub mod printform;
pub mod printjob;
pub mod render;
pub mod shell;
pub mod shellreg;
pub mod slintapp;
pub mod slintmenu;
pub mod store;
pub mod strip;
pub mod sysclip;
pub mod thumbs;
pub mod winprint;

pub use pdftouch_ui::{action, colour, keymap, menu, tabs, theme, view};
