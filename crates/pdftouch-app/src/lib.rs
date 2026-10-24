//! The interface of PDF Touch+: an `egui` window over the document layer.
//!
//! The crate is split the way the specification asks for: everything that can be decided
//! without a window lives in its own module and is tested on its own, and the `egui` half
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
//! * [`theme`] — the colours and measures of the window, light and dark (the colour table
//!   needs no window; only `apply` and `paint` know `egui`).
//! * [`view`] — the page view's arithmetic: boxes on screen, hit-tests, handles, resizing.
//! * [`thumbs`] — the page thumbnails' arithmetic; [`panels`] draws them and the property
//!   list, whose rows [`shell`] decides.
//! * [`controller`] — the commands and the windows that wait for an answer, with what each does
//!   to [`shell`]; what only the interface can do comes out as an `Effect`. No window library.
//! * [`app`] — the `egui` half: it draws [`menu`], carries out [`action`] and shows
//!   [`shell`]. With [`theme`], [`pageview`] and [`panels`] it is where `egui` is known.

pub mod action;
pub mod app;
pub mod appicon;
pub mod colour;
pub mod controller;
pub mod dialogform;
pub mod dialogs;
pub mod gesture;
pub mod icons;
mod icons_data;
pub mod keymap;
pub mod keys;
pub mod marks;
pub mod menu;
pub mod pagedialog;
pub mod pageview;
pub mod panels;
pub mod panelstate;
pub mod password;
pub mod printdialog;
pub mod printdialog_ui;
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
