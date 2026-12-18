//! The FatCow icons of the commands as iced images, made once and kept.

use std::cell::RefCell;
use std::collections::HashMap;

use iced::widget::image;
use pdftouch_ui::action::Action;
use pdftouch_ui::icons::{self, IconSize};

/// The icon cache. A theme change (another `lift`) makes the icons again.
#[derive(Default)]
pub struct Icons {
    made: RefCell<HashMap<(Action, IconSize, u8), Option<image::Handle>>>,
}

impl Icons {
    /// The icon of `action` at `size`, moved `lift` percent towards white; `None` when it has none.
    pub fn get(&self, action: Action, size: IconSize, lift: u8) -> Option<image::Handle> {
        self.made
            .borrow_mut()
            .entry((action, size, lift))
            .or_insert_with(|| {
                let pixels = icons::load(action.icon()?, size)?.lifted_dark(lift);
                Some(image::Handle::from_rgba(
                    u32::try_from(pixels.width).ok()?,
                    u32::try_from(pixels.height).ok()?,
                    pixels.rgba,
                ))
            })
            .clone()
    }
}
