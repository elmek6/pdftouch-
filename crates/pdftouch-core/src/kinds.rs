//! Kinds of visible page objects, as PDFium reports them.

use std::fmt;

/// A visible page object's kind.
///
/// The discriminants are the `FPDF_PAGEOBJ_*` values, so [`Kind::from_pdfium`] is a plain
/// conversion and the interpreter's "same order as PDFium" invariant has one less thing
/// that can drift.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// A show-text operation.
    Text = 1,
    /// A painted path.
    Path = 2,
    /// An image XObject or an inline image.
    Image = 3,
    /// A shading, `sh`.
    Shading = 4,
    /// A form XObject.
    Form = 5,
    /// A PDFium object type this program does not know.
    Other = 0,
}

impl Kind {
    /// Every kind, in PDFium order, with [`Kind::Other`] last.
    pub const ALL: [Kind; 6] = [
        Kind::Text,
        Kind::Path,
        Kind::Image,
        Kind::Shading,
        Kind::Form,
        Kind::Other,
    ];

    /// The label the interface shows (interface language is English).
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Path => "Path (drawing)",
            Self::Image => "Image",
            Self::Shading => "Shading",
            Self::Form => "Form XObject",
            Self::Other => "Other",
        }
    }

    /// The name a setting stores, which is the variant name in capitals.
    pub fn name(self) -> &'static str {
        match self {
            Self::Text => "TEXT",
            Self::Path => "PATH",
            Self::Image => "IMAGE",
            Self::Shading => "SHADING",
            Self::Form => "FORM",
            Self::Other => "OTHER",
        }
    }

    /// An `FPDF_PAGEOBJ_*` value as a kind.
    pub fn from_pdfium(obj_type: i32) -> Self {
        match obj_type {
            1 => Self::Text,
            2 => Self::Path,
            3 => Self::Image,
            4 => Self::Shading,
            5 => Self::Form,
            _ => Self::Other,
        }
    }

    /// A stored name (`IMAGE`, or `image` as older versions saved it); `None` if unknown.
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name().eq_ignore_ascii_case(text.trim()))
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdfium_object_types_map_to_kinds() {
        assert_eq!(Kind::from_pdfium(1), Kind::Text);
        assert_eq!(Kind::from_pdfium(2), Kind::Path);
        assert_eq!(Kind::from_pdfium(3), Kind::Image);
        assert_eq!(Kind::from_pdfium(4), Kind::Shading);
        assert_eq!(Kind::from_pdfium(5), Kind::Form);
        for unknown in [0, 6, -1, 99] {
            assert_eq!(Kind::from_pdfium(unknown), Kind::Other);
        }
    }

    #[test]
    fn the_discriminant_is_the_pdfium_value() {
        for kind in Kind::ALL {
            if kind != Kind::Other {
                assert_eq!(Kind::from_pdfium(kind as i32), kind);
            }
        }
    }

    #[test]
    fn stored_names_are_read_back_in_either_case() {
        assert_eq!(Kind::parse("IMAGE"), Some(Kind::Image));
        assert_eq!(Kind::parse("image"), Some(Kind::Image));
        assert_eq!(Kind::parse(" Form "), Some(Kind::Form));
        assert_eq!(Kind::parse("sausage"), None);
        assert_eq!(Kind::parse(""), None);
        for kind in Kind::ALL {
            assert_eq!(Kind::parse(kind.name()), Some(kind));
        }
    }
}
