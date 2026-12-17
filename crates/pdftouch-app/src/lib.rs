//! The Slint front end of PDF Touch+: a window over the interface logic of `pdftouch-ui`.
//!
//! * [`slintapp`] — the Slint half (with `ui/main.slint`): it fills the window from
//!   `pdftouch_ui::controller` and hands every press back. The only module that knows Slint.
//! * [`slintmenu`] — the Slint text of the menus, written from `pdftouch_ui::menu`.
//! * [`appicon`] — the window icon and the system menu, through Win32.

pub mod appicon;
pub mod filedialog;
pub mod slintapp;
pub mod slintmenu;
