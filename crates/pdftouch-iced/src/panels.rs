//! The two side panels: the page thumbnails (right) and the object / page properties (left, in
//! Edit mode). The bookkeeping is `pdftouch_ui::panelstate`; this draws it.

use iced::widget::text::Wrapping;
use iced::widget::{
    Space, button, column, container, image, mouse_area, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length, widget};
use pdftouch_ui::action::Action;
use pdftouch_ui::controller::Controller;
use pdftouch_ui::panelstate::{self, Choice, Line, LineKind, PER_FRAME, PropertyState, StripState};
use pdftouch_ui::printjob::Raster;
use pdftouch_ui::shell::{Edit, Mode, Prop};
use pdftouch_ui::theme::Palette;
use pdftouch_ui::thumbs;

use crate::look::{self, TEXT};
use crate::{Message, PROP_EDIT_ID};

/// The width of the property panel.
pub const PROPS_WIDTH: f32 = 280.0;
/// The width of the thumbnail panel.
pub const THUMBS_WIDTH: f32 = 124.0;
/// The height of a property line.
const LINE: f32 = 24.0;

/// The thumbnails' scroll area.
pub fn thumbs_id() -> widget::Id {
    widget::Id::new("thumbs")
}

/// What the panels keep between changes.
pub struct Panels {
    strip: StripState<image::Handle>,
    /// How far the thumbnail strip is scrolled, and how tall its view is.
    offset: f32,
    height: f32,
    count: usize,
    current: usize,
    /// Some thumbnails are still to be drawn: ask again soon.
    pub owed: bool,
    props: PropertyState,
    lines: Vec<Line>,
    /// What is typed in the property row being edited.
    pub edit_text: String,
    /// The drop-down open under a property line.
    choice: Option<(usize, Prop, Vec<Choice>)>,
}

impl Panels {
    /// Nothing drawn yet; the thumbnail view is taken to be `height` tall until it says.
    pub fn new(height: f32) -> Self {
        Self {
            strip: StripState::new(),
            offset: 0.0,
            height,
            count: 0,
            current: 0,
            owed: false,
            props: PropertyState::new(),
            lines: Vec::new(),
            edit_text: String::new(),
            choice: None,
        }
    }

    /// Whether a property row is being typed in.
    pub fn editing(&self) -> bool {
        self.props.editing.is_some()
    }

    /// The screen's scale: thumbnails are drawn with that many pixels to each of theirs.
    pub fn set_density(&mut self, density: f64) {
        self.strip.set_density(density);
    }

    /// The size a thumbnail is shown at and its picture's pixels, for the window tests.
    #[cfg(test)]
    pub fn thumb(&self, page: usize) -> Option<((usize, usize), (u32, u32))> {
        let thumb = self.strip.get(page)?;
        match &thumb.image {
            image::Handle::Rgba { width, height, .. } => Some((thumb.size, (*width, *height))),
            _ => None,
        }
    }

    /// The thumbnail view's height, as far as the window says.
    pub fn set_height(&mut self, height: f32) {
        self.height = height.max(1.0);
    }

    /// The thumbnail strip was scrolled.
    pub fn scrolled(&mut self, viewport: &scrollable::Viewport) {
        self.offset = viewport.absolute_offset().y;
        self.height = viewport.bounds().height;
    }

    /// Draw the thumbnails in or near view that are missing (a few per call). Gives the place to
    /// scroll the strip to when the current page changed.
    pub fn thumbnails(&mut self, ctl: &mut Controller) -> Option<f32> {
        let begun = if ctl.show_thumbs {
            self.strip.begin(&ctl.shell)
        } else {
            None
        };
        let Some((count, current)) = begun else {
            self.owed = false;
            self.count = 0;
            return None;
        };
        self.count = count;
        self.current = current;
        let row = thumbs::row_height();
        let mut goto = None;
        if self.height > 0.0
            && self.strip.arrived(current, row, self.offset, self.height)
            && let Some(to) = self.strip.take_scroll()
        {
            self.offset = to;
            goto = Some(to);
        }
        let seen = thumbs::visible_rows(count, row, self.offset, self.height);
        let near = seen.start.saturating_sub(1)..(seen.end + 1).min(count);
        // the pages in view first, then the one either side
        let mut order: Vec<usize> = seen.clone().collect();
        order.extend(near.clone().filter(|page| !seen.contains(page)));
        let mut budget = PER_FRAME;
        for page in order {
            self.strip
                .refresh(&mut ctl.shell, page, &mut budget, |raster: &Raster| {
                    let mut rgba = Vec::with_capacity(raster.rgb.len() / 3 * 4);
                    for pixel in raster.rgb.as_chunks::<3>().0 {
                        rgba.extend_from_slice(pixel);
                        rgba.push(255);
                    }
                    image::Handle::from_rgba(
                        u32::try_from(raster.width).unwrap_or(1),
                        u32::try_from(raster.height).unwrap_or(1),
                        rgba,
                    )
                });
        }
        self.owed = near
            .clone()
            .any(|page| !self.strip.is_fresh(&ctl.shell, page));
        goto
    }

    /// The thumbnail strip.
    pub fn thumbs_view<'a>(&'a self, p: Palette) -> Element<'a, Message> {
        let cells = (0..self.count).map(|page| {
            let (w, h) = self.strip.size_of(page);
            let picture: Element<'a, Message> = match self.strip.get(page) {
                Some(thumb) => image(thumb.image.clone())
                    .width(w as f32)
                    .height(h as f32)
                    .into(),
                None => container(Space::new())
                    .width(w as f32)
                    .height(h as f32)
                    .style(look::framed(p, p.input))
                    .into(),
            };
            let current = page == self.current;
            let cell = container(
                column![picture, text(page + 1).size(TEXT)]
                    .align_x(Alignment::Center)
                    .spacing(2),
            )
            .center_x(Length::Fill)
            .padding([thumbs::CELL_PAD / 2.0, 0.0])
            .height(thumbs::row_height())
            .style(move |theme| {
                let mut style = look::panel(p, current.then_some(p.selected))(theme);
                if !current {
                    style.background = None;
                }
                style
            });
            mouse_area(cell).on_press(Message::ThumbPicked(page)).into()
        });
        container(
            scrollable(column(cells))
                .id(thumbs_id())
                .on_scroll(Message::ThumbScrolled)
                .height(Length::Fill),
        )
        .width(THUMBS_WIDTH)
        .height(Length::Fill)
        .style(look::panel(p, Some(p.window)))
        .into()
    }

    // ------------------------------------------------------------------ properties

    /// The line of the property `label`, for the window tests.
    #[cfg(test)]
    pub fn line_named(&self, label: &str) -> Option<usize> {
        self.lines.iter().position(|line| line.label == label)
    }

    /// What the line of `label` shows, for the window tests.
    #[cfg(test)]
    pub fn value_of(&self, label: &str) -> Option<&str> {
        let line = self.lines.iter().find(|line| line.label == label)?;
        Some(&line.shown)
    }

    /// Write the property list again from what the controller says now.
    pub fn properties(&mut self, ctl: &mut Controller) {
        let on = ctl.show_props && ctl.shell.current().is_some() && ctl.shell.mode() == Mode::Edit;
        if !on {
            self.props.editing = None;
            self.lines.clear();
            self.choice = None;
            return;
        }
        if self.props.begin(&ctl.shell) {
            // an open drop-down belongs to what was shown before
            self.choice = None;
        }
        let groups = ctl.shell.properties();
        self.lines = self.props.lines(&groups);
    }

    /// A click on line `line`: a heading folds, a drop-down row opens its choices, a text or
    /// number row is typed in (gives true: focus the box), a colour row asks for the colour
    /// window.
    pub fn prop_clicked(&mut self, ctl: &mut Controller, line: usize) -> bool {
        self.choice = None;
        let groups = ctl.shell.properties();
        if self.props.toggle(&groups, line) {
            self.properties(ctl);
            return false;
        }
        let offered = self.props.row_at(&groups, line).and_then(|row| {
            let (prop, edit) = (row.prop?, row.edit.as_ref()?);
            let choices = panelstate::choices(row, edit);
            (!choices.is_empty()).then_some((line, prop, choices))
        });
        if offered.is_some() {
            self.choice = offered;
            return false;
        }
        self.prop_edit(ctl, line)
    }

    /// Start editing line `line`: a text or number row is typed in (gives true: focus the
    /// box), a colour row asks for the colour window.
    fn prop_edit(&mut self, ctl: &mut Controller, line: usize) -> bool {
        self.choice = None;
        let groups = ctl.shell.properties();
        let Some(row) = self.props.row_at(&groups, line) else {
            return false;
        };
        match (row.prop, &row.edit) {
            (Some(prop), Some(Edit::Text | Edit::Number)) => {
                self.props.begin_edit(prop, row);
                if let Some(editing) = &self.props.editing {
                    self.edit_text = editing.text.clone();
                }
                self.properties(ctl);
                true
            }
            (Some(Prop::Fill), Some(Edit::Color)) => {
                ctl.perform(Action::FillColor);
                false
            }
            (Some(Prop::Stroke), Some(Edit::Color)) => {
                ctl.perform(Action::StrokeColor);
                false
            }
            _ => false,
        }
    }

    /// A choice of the open drop-down was picked.
    pub fn prop_choice(&mut self, ctl: &mut Controller, at: usize) {
        let chosen = self.choice.take().and_then(|(_, prop, choices)| {
            let choice = choices.into_iter().nth(at)?;
            Some((prop, choice.value))
        });
        if let Some(chosen) = chosen {
            panelstate::apply(&mut ctl.shell, vec![chosen]);
        }
    }

    /// The box was left: Enter applies what was typed, Escape drops it.
    pub fn prop_finished(&mut self, ctl: &mut Controller, escape: bool) {
        if let Some(editing) = self.props.editing.as_mut() {
            editing.text = self.edit_text.clone();
        }
        let numeric = self.lines.iter().any(|line| line.editing && line.numeric);
        let applied = self.props.settle(escape, true, numeric);
        panelstate::apply(&mut ctl.shell, applied.into_iter().collect());
    }

    /// The property list, under its Property / Value header.
    pub fn props_view<'a>(&'a self, p: Palette) -> Element<'a, Message> {
        let header = row![
            text("Property").size(TEXT).width(Length::FillPortion(2)),
            text("Value").size(TEXT).width(Length::FillPortion(3)),
        ]
        .padding([4, 8]);
        let mut list = column![];
        for (index, line) in self.lines.iter().enumerate() {
            list = list.push(self.line_view(index, line, p));
            if let Some((at, _, choices)) = &self.choice
                && *at == index
            {
                for (slot, choice) in choices.iter().enumerate() {
                    let mark = if choice.on { "✔ " } else { "    " };
                    list = list.push(
                        button(text(format!("{mark}{}", choice.label)).size(TEXT))
                            .padding([2, 24])
                            .width(Length::Fill)
                            .style(look::flat(p, false))
                            .on_press(Message::PropChoice(slot)),
                    );
                }
            }
        }
        container(column![
            container(header)
                .width(Length::Fill)
                .style(look::panel(p, Some(p.button))),
            scrollable(list).height(Length::Fill),
        ])
        .width(PROPS_WIDTH)
        .height(Length::Fill)
        .style(look::framed(p, p.input))
        .into()
    }

    fn line_view<'a>(&'a self, index: usize, line: &'a Line, p: Palette) -> Element<'a, Message> {
        let weak = look::color(p.text_weak);
        let content: Element<'a, Message> = match line.kind {
            LineKind::Header => row![
                text(if line.folded { "▸" } else { "▾" }).size(TEXT),
                text(line.label.clone()).size(TEXT).font(iced::Font {
                    weight: iced::font::Weight::Bold,
                    ..crate::FONT
                }),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into(),
            _ => {
                let value: Element<'a, Message> = if line.editing {
                    text_input("", &self.edit_text)
                        .id(PROP_EDIT_ID)
                        .on_input(Message::PropText)
                        .on_submit(Message::PropFinished)
                        .size(TEXT)
                        .padding(1)
                        .into()
                } else {
                    let mut cell = row![].spacing(4).align_y(Alignment::Center);
                    if let Some(colour) = line.swatch {
                        let byte = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                        let swatch =
                            iced::Color::from_rgb8(byte(colour.r), byte(colour.g), byte(colour.b));
                        cell = cell.push(container(Space::new()).width(14).height(14).style(
                            move |_| container::Style {
                                background: Some(iced::Background::Color(swatch)),
                                ..container::Style::default()
                            },
                        ));
                    }
                    let arrow = if line.kind == LineKind::Choice {
                        " ▾"
                    } else {
                        ""
                    };
                    cell.push(
                        text(format!("{}{arrow}", line.shown))
                            .size(TEXT)
                            .color(weak)
                            .wrapping(Wrapping::None),
                    )
                    .into()
                };
                // the label of a row that cannot be changed is grey
                let label = text(line.label.clone()).size(TEXT).wrapping(Wrapping::None);
                let label = if line.kind == LineKind::Info {
                    label.color(weak)
                } else {
                    label
                };
                row![
                    // a long label is cut at its column, not drawn over the value
                    container(label).width(Length::FillPortion(2)).clip(true),
                    container(value).width(Length::FillPortion(3)).clip(true),
                ]
                .padding(iced::Padding::default().left(16))
                .align_y(Alignment::Center)
                .into()
            }
        };
        let striped = index % 2 == 1;
        let cell = container(content)
            .padding([0, 8])
            .width(Length::Fill)
            .height(LINE)
            .center_y(LINE)
            .style(move |theme| {
                let mut style = look::panel(p, Some(p.window))(theme);
                if !striped {
                    style.background = None;
                }
                style
            });
        mouse_area(cell)
            .on_press(Message::PropClicked(index))
            .into()
    }
}
