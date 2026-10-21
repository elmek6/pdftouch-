//! The strip of open documents, as far as it needs no window.
//!
//! Many open documents do not fit in a row of fixed-size buttons, so the strip is either
//! a row of tabs along the top that shrinks them (and scrolls once they cannot shrink any
//! more) or a list down the left side. Which one is a setting.

/// Where the strip of open documents sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TabsLayout {
    /// A row of tabs under the menu.
    #[default]
    Horizontal,
    /// A list of names down the left side.
    Vertical,
}

impl TabsLayout {
    /// Both layouts, in the order Settings lists them.
    pub const ALL: [TabsLayout; 2] = [TabsLayout::Horizontal, TabsLayout::Vertical];

    /// The text Settings shows, and the value the settings file keeps.
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }

    /// The layout a stored value names; any other text is the default.
    pub fn from_label(text: Option<&str>) -> Self {
        Self::ALL
            .into_iter()
            .find(|layout| Some(layout.label()) == text)
            .unwrap_or_default()
    }
}

/// The narrowest a tab gets before the row scrolls instead.
pub const TAB_MIN: f32 = 96.0;
/// The widest a tab gets, however few there are.
pub const TAB_MAX: f32 = 200.0;

/// The width of each tab of a row of `count` in `room` points: they share the room, within
/// the limits. `room` that cannot give every tab [`TAB_MIN`] leaves them at [`TAB_MIN`], and
/// the row scrolls.
pub fn tab_width(room: f32, count: usize) -> f32 {
    if count == 0 || !room.is_finite() {
        return TAB_MAX;
    }
    (room / count as f32).clamp(TAB_MIN, TAB_MAX)
}

/// A name cut to `most` characters, with `…` where it was cut.
pub fn shortened(name: &str, most: usize) -> String {
    if name.chars().count() <= most {
        return name.to_owned();
    }
    let kept: String = name.chars().take(most.saturating_sub(1)).collect();
    format!("{kept}…")
}
