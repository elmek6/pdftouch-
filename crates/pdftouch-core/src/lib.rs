//! Qt-free core of PDFTouch.
//!
//! Surgical editing: a content stream is tokenized into instructions that keep the byte
//! range of every instruction, an interpreter extracts the visible objects in exactly the
//! order PDFium reports them, and an editor rewrites only the bytes of the instructions it
//! touches. Every other byte of the stream stays identical.
//!
//! Modules land here one stage at a time; see `docs/RUST_GECIS.md`.

pub mod clipboard;
pub mod editor;
pub mod encodings;
pub mod fonts;
pub mod imagefile;
pub mod insert;
pub mod interpreter;
pub mod kinds;
pub mod lexer;
pub mod matrix;
pub mod objinfo;
pub mod pagerange;
pub mod truetype;
