//! Typed keys for persisted PDFTouch settings.
//!
//! This crate defines names only; registry, file storage, and settings migration belong to
//! the application layer. Stored-name parsing is ASCII case-insensitive for old settings.

/// A typed setting key with a stable persisted name.
pub trait SettingKey: Copy + Sized {
    /// The exact key name used by Python PDFTouch.
    fn stored_name(self) -> &'static str;

    /// Resolve a stored key without depending on its letter casing.
    fn from_stored_name(name: &str) -> Option<Self>;
}

/// Main-window setting keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Setting {
    /// Main-window geometry.
    Geometry,
    /// Four-panel splitter state.
    Splitter4,
    /// Hidden object kinds.
    HiddenKinds,
    /// Continuous page scrolling.
    Continuous,
    /// Thumbnail-panel visibility.
    Thumbnails,
    /// Last-used directory.
    LastDir,
    /// Recent files.
    Recent,
    /// Last-used add-text style.
    AddText,
    /// The look of the window (PDF Touch+ only; Python has no theme).
    Theme,
    /// The window's size and whether it was maximized (PDF Touch+ only: Python keeps Qt's
    /// own binary `geometry`, which cannot be read here).
    Window,
    /// Where the strip of open documents sits: along the top or down the left side
    /// (PDF Touch+ only).
    Tabs,
    /// Whether the assistant's HTTP gate listens (PDF Touch+ only).
    AiAccess,
    /// The assistants the person allowed (PDF Touch+ only).
    AiAllowed,
}

impl SettingKey for Setting {
    fn stored_name(self) -> &'static str {
        match self {
            Self::Geometry => "geometry",
            Self::Splitter4 => "splitter4",
            Self::HiddenKinds => "hiddenKinds",
            Self::Continuous => "continuous",
            Self::Thumbnails => "thumbnails",
            Self::LastDir => "lastDir",
            Self::Recent => "recent",
            Self::AddText => "addText",
            Self::Theme => "theme",
            Self::Window => "window",
            Self::Tabs => "tabs",
            Self::AiAccess => "aiAccess",
            Self::AiAllowed => "aiAllowed",
        }
    }

    fn from_stored_name(name: &str) -> Option<Self> {
        [
            Self::Geometry,
            Self::Splitter4,
            Self::HiddenKinds,
            Self::Continuous,
            Self::Thumbnails,
            Self::LastDir,
            Self::Recent,
            Self::AddText,
            Self::Theme,
            Self::Window,
            Self::Tabs,
            Self::AiAccess,
            Self::AiAllowed,
        ]
        .into_iter()
        .find(|key| key.stored_name().eq_ignore_ascii_case(name))
    }
}

/// Print-dialog setting keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PrintSetting {
    /// Last-selected printer.
    Printer,
    /// Page subset.
    Subset,
    /// Pages per sheet.
    Arrange,
    /// Manual rotation.
    Rotate,
    /// Whether to print annotations.
    What,
    /// Page scaling. The obsolete `print/scaling` spelling is intentionally not recognized.
    PageScaling,
    /// Reverse page order.
    Reverse,
    /// Collate copies.
    Collate,
    /// Automatically rotate pages for their target cells.
    AutoRotate,
    /// Center pages in their target cells.
    AutoCenter,
    /// Manual page position on the x axis.
    PositionX,
    /// Manual page position on the y axis.
    PositionY,
}

impl SettingKey for PrintSetting {
    fn stored_name(self) -> &'static str {
        match self {
            Self::Printer => "print/printer",
            Self::Subset => "print/subset",
            Self::Arrange => "print/arrange",
            Self::Rotate => "print/rotate",
            Self::What => "print/what",
            Self::PageScaling => "print/page_scaling",
            Self::Reverse => "print/reverse",
            Self::Collate => "print/collate",
            Self::AutoRotate => "print/auto_rotate",
            Self::AutoCenter => "print/auto_center",
            Self::PositionX => "print/position_x",
            Self::PositionY => "print/position_y",
        }
    }

    fn from_stored_name(name: &str) -> Option<Self> {
        [
            Self::Printer,
            Self::Subset,
            Self::Arrange,
            Self::Rotate,
            Self::What,
            Self::PageScaling,
            Self::Reverse,
            Self::Collate,
            Self::AutoRotate,
            Self::AutoCenter,
            Self::PositionX,
            Self::PositionY,
        ]
        .into_iter()
        .find(|key| key.stored_name().eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::{PrintSetting, Setting, SettingKey};

    #[test]
    fn main_window_names_match_python_stored_names() {
        let expected = [
            (Setting::Geometry, "geometry"),
            (Setting::Splitter4, "splitter4"),
            (Setting::HiddenKinds, "hiddenKinds"),
            (Setting::Continuous, "continuous"),
            (Setting::Thumbnails, "thumbnails"),
            (Setting::LastDir, "lastDir"),
            (Setting::Recent, "recent"),
            (Setting::AddText, "addText"),
            (Setting::Theme, "theme"),
            (Setting::Window, "window"),
            (Setting::Tabs, "tabs"),
        ];
        for (key, name) in expected {
            assert_eq!(key.stored_name(), name);
            assert_eq!(Setting::from_stored_name(name), Some(key));
        }
    }

    #[test]
    fn print_names_match_python_stored_names() {
        let expected = [
            (PrintSetting::Printer, "print/printer"),
            (PrintSetting::Subset, "print/subset"),
            (PrintSetting::Arrange, "print/arrange"),
            (PrintSetting::Rotate, "print/rotate"),
            (PrintSetting::What, "print/what"),
            (PrintSetting::PageScaling, "print/page_scaling"),
            (PrintSetting::Reverse, "print/reverse"),
            (PrintSetting::Collate, "print/collate"),
            (PrintSetting::AutoRotate, "print/auto_rotate"),
            (PrintSetting::AutoCenter, "print/auto_center"),
            (PrintSetting::PositionX, "print/position_x"),
            (PrintSetting::PositionY, "print/position_y"),
        ];
        for (key, name) in expected {
            assert_eq!(key.stored_name(), name);
            assert_eq!(PrintSetting::from_stored_name(name), Some(key));
        }
    }

    #[test]
    fn accepts_legacy_casing_and_ignores_obsolete_scaling_key() {
        assert_eq!(
            Setting::from_stored_name("HIDDENKINDS"),
            Some(Setting::HiddenKinds)
        );
        assert_eq!(
            PrintSetting::from_stored_name("PRINT/AUTO_CENTER"),
            Some(PrintSetting::AutoCenter)
        );
        assert_eq!(PrintSetting::from_stored_name("print/scaling"), None);
        assert_eq!(Setting::from_stored_name("unknown"), None);
    }
}
