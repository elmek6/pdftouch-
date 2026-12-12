//! The interface of PDF Touch+: a Slint window over the document layer.
//!
//! The crate is split the way the specification asks for: everything that can be decided
//! without a window lives in its own module and is tested on its own, and the Slint half
//! only draws what those modules say.
//!
//! * [`action`] — every command the interface can carry out, with its label, its keyboard
//!   shortcut and the stage its code arrives in. Data, no drawing.
//! * [`menu`] — the menu bar as data: Foxit's menu order, and what hangs under each menu.
//! * [`shell`] — the open documents, the current page, the status line: the state the
//!   window shows, with the operations that change it.
//! * [`render`] — the renderer the document layer talks to, which is PDFium when
//!   `pdfium.dll` is there and a blind stand-in when it is not.
//! * [`icons`] — the FatCow icon files, compiled in and decoded to pixels.
//! * [`theme`] — the colours of the window, light and dark. Plain data.
//! * [`view`] — the page view's arithmetic: boxes on screen, hit-tests, handles, resizing.
//! * [`thumbs`] — the page thumbnails' arithmetic; [`panelstate`] keeps them and the property
//!   list, whose rows [`shell`] decides.
//! * [`controller`] — the commands and the windows that wait for an answer, with what each does
//!   to [`shell`]; what only the interface can do comes out as an `Effect`. No window library.
//! * [`slintapp`] — the Slint half (with `ui/main.slint`): it fills the window from
//!   [`controller`] and hands every press back. The only module that knows Slint.

pub mod action;
pub mod appicon;
pub mod colour;
pub mod controller;
pub mod dialogform;
pub mod gesture;
pub mod icons;
mod icons_data;
pub mod keymap;
pub mod live;
pub mod marks;
pub mod menu;
pub mod newdialog;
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
pub mod tabs;
pub mod theme;
pub mod thumbs;
pub mod view;
pub mod winprint;
