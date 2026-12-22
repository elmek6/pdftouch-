//! The page strip: every page of the document one under the other on a grey ground, with the
//! layout arithmetic of `pdftouch_ui::strip` and a picture cache keyed by the page's version
//! (the fourth invariant). Only the pages near the view get a picture and a canvas.

use std::collections::HashMap;
use std::ops::Range;

use iced::widget::{
    Space, canvas, column, container, image, pick_list, pin, scrollable, stack, text, text_editor,
    text_input,
};
use iced::{Background, Color, Element, Length, Size, widget};
use pdftouch_ui::controller::Controller;
use pdftouch_ui::gesture::{Cursor, Pointer};
use pdftouch_ui::marks::Mark;
use pdftouch_ui::printjob::Raster;
use pdftouch_ui::render::library_error;
use pdftouch_ui::strip::Strip;
use pdftouch_ui::view;

use crate::page_view::{PageCanvas, PageMessage};

/// The room round the page in the page area, in pixels.
const PAGE_MARGIN: f64 = 24.0;
/// What the page area keeps for its scroll bar.
const SCROLL_BAR: f64 = 16.0;
/// The space between two pages of the strip, in pixels.
const PAGE_GAP: f64 = 12.0;

/// The page area's container: live mode finds its place in the window by it.
pub const AREA_ID: widget::Id = widget::Id::new("page-area");

/// The text box laid over a form field being filled in.
pub const FIELD_ID: widget::Id = widget::Id::new("form-field");

/// The form field open for typing, as the strip draws it over its page.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldBox {
    /// The page.
    pub page: usize,
    /// Where, in view pixels of that page.
    pub rect: view::Rect,
    /// A list to choose from (otherwise a text box).
    pub choice: bool,
    /// A text box of several lines.
    pub multiline: bool,
    /// How large the page is drawn.
    pub zoom: f32,
    /// What is typed or chosen so far.
    pub draft: String,
    /// The choices of a list.
    pub options: Vec<String>,
}

/// What the strip lays over its pages besides the pictures.
pub struct Layers<'a, M> {
    /// The marks of the current page.
    pub marks: &'a [Mark],
    /// The marks of the other pages in view (form fields).
    pub others: &'a HashMap<usize, Vec<Mark>>,
    /// The form field open for typing.
    pub field: Option<&'a FieldBox>,
    /// What is typed in it, when it has several lines.
    pub lines: Option<&'a text_editor::Content>,
    /// Something done in a box of several lines.
    pub on_edit: fn(text_editor::Action) -> M,
    /// Escape in a box of several lines.
    pub on_escape: M,
    /// Typing in it.
    pub on_type: fn(String) -> M,
    /// Enter in it.
    pub on_submit: M,
    /// A choice of its list.
    pub on_choose: fn(String) -> M,
}

/// The scroll area's identity, for scrolling it by command.
pub fn scroll_id() -> widget::Id {
    widget::Id::new("pages")
}

/// What a page picture was drawn for: the document, the epoch, the page's own version, the page
/// and the zoom.
type PageKey = (u64, u64, u64, usize, u64);

/// A document's state: its identity, epoch and page count.
type DocState = (u64, u64, usize);

/// How the strip was laid out the last time.
struct Laid {
    /// Document, epoch, page count, continuous: when it changes, the view goes to the current page.
    shape: (u64, u64, usize, bool),
    /// The zoom, as bits.
    zoom: u64,
    /// The page the strip starts with (0 in continuous mode).
    first: usize,
    strip: Strip,
    /// Each page's size on screen.
    dims: Vec<(f64, f64)>,
    /// The strip places that have a picture and a canvas.
    keep: Range<usize>,
    /// The widest page.
    widest: f64,
    /// The current page.
    current: usize,
}

/// The pages' layout and pictures.
pub struct Pages {
    /// The page area.
    area: Size,
    /// How far the strip is scrolled.
    scroll: f64,
    /// How far the strip is scrolled sideways (pages wider than the area).
    scroll_x: f64,
    laid: Option<Laid>,
    images: HashMap<usize, (PageKey, image::Handle)>,
    /// The pages' sizes in points, per document state.
    sizes: Option<(DocState, Vec<(f64, f64)>)>,
    /// The selection alone (for the ghost), and what it was made for.
    ghost: Option<((PageKey, Vec<usize>), image::Handle)>,
    /// The page the view was last sent to.
    pub seen_page: Option<usize>,
    /// Device pixels per logical pixel (1.5 on a 150% monitor): pictures are drawn this much
    /// larger and shown at their logical size, so that they stay sharp.
    pub scale: f64,
}

impl Pages {
    /// An empty strip in a page area of this size.
    pub fn new(area: Size) -> Self {
        Self {
            area,
            scroll: 0.0,
            scroll_x: 0.0,
            laid: None,
            images: HashMap::new(),
            sizes: None,
            ghost: None,
            seen_page: None,
            scale: 1.0,
        }
    }

    /// The room a fitted page has, in pixels.
    pub fn room(&self) -> (f64, f64) {
        (
            f64::from(self.area.width) - 2.0 * PAGE_MARGIN - SCROLL_BAR,
            f64::from(self.area.height) - 2.0 * PAGE_MARGIN,
        )
    }

    /// The page area got this size (a guess until the strip is scrolled, which measures it).
    pub fn set_area(&mut self, area: Size) {
        self.area = Size::new(area.width.max(1.0), area.height.max(1.0));
    }

    /// The strip was scrolled (the viewport is the page area).
    pub fn scrolled(&mut self, viewport: &scrollable::Viewport) {
        self.scroll = f64::from(viewport.absolute_offset().y);
        self.scroll_x = f64::from(viewport.absolute_offset().x);
        self.area = viewport.bounds().size();
    }

    /// The page under a point of the page area (pixels from its top-left corner) and the point
    /// in that page's view pixels. `only` names the page to answer for, wherever the point is
    /// (the end of a drag).
    pub fn locate(&self, x: f64, y: f64, only: Option<usize>) -> Option<(usize, view::Point)> {
        let laid = self.laid.as_ref()?;
        let width = (laid.widest + 2.0 * PAGE_MARGIN).max(f64::from(self.area.width) - SCROLL_BAR);
        for (index, &(w, h)) in laid.dims.iter().enumerate() {
            let page = laid.first + index;
            let top = PAGE_MARGIN + laid.strip.top(index)? - self.scroll;
            let left = PAGE_MARGIN + (width - 2.0 * PAGE_MARGIN - w) / 2.0 - self.scroll_x;
            let inside = x >= left && x < left + w && y >= top && y < top + h;
            if only.map_or(inside, |wanted| wanted == page) {
                return Some((
                    page,
                    view::Point {
                        x: x - left,
                        y: y - top,
                    },
                ));
            }
        }
        None
    }

    /// The page most in view.
    pub fn most_visible(&self) -> Option<usize> {
        let laid = &self.laid;
        let laid = laid.as_ref()?;
        laid.strip
            .most_visible(
                self.scroll - PAGE_MARGIN,
                f64::from(self.area.height).max(1.0),
            )
            .map(|index| laid.first + index)
    }

    /// Lay the strip out and draw the pictures that are missing. Gives the place to scroll to
    /// when the view must move (a zoom, another page, a new document).
    pub fn lay_out(&mut self, ctl: &mut Controller, pointer: &mut Pointer) -> Option<f32> {
        let Some(facts) = ctl.shell.facts() else {
            self.laid = None;
            self.images.clear();
            self.sizes = None;
            self.ghost = None;
            self.seen_page = None;
            pointer.cancel();
            pointer.leave();
            return None;
        };
        let (doc, epoch, count) = ctl.shell.current().map(|open| {
            (
                open.document.id().0,
                open.document.epoch(),
                open.document.page_count(),
            )
        })?;
        let current = facts.index;
        let zoom = ctl.shell.zoom();

        // the pages' sizes: read once per document state, the current page's own size being exact
        let sizes_key = (doc, epoch, count);
        if self.sizes.as_ref().map(|(key, _)| *key) != Some(sizes_key) {
            self.sizes = Some((sizes_key, ctl.shell.page_sizes()));
        }
        let continuous = ctl.continuous;
        let (first, end) = if continuous {
            (0, count)
        } else {
            (current, current + 1)
        };
        let dims: Vec<(f64, f64)> = (first..end)
            .map(|page| {
                let points = self
                    .sizes
                    .as_ref()
                    .filter(|_| page != current)
                    .and_then(|(_, sizes)| sizes.get(page).copied())
                    .unwrap_or(facts.size);
                ((points.0 * zoom).ceil(), (points.1 * zoom).ceil())
            })
            .collect();
        let heights: Vec<f64> = dims.iter().map(|dim| dim.1).collect();
        let strip = Strip::new(&heights, PAGE_GAP);
        let widest = dims.iter().fold(0.0_f64, |most, dim| most.max(dim.0));
        let strip_height = strip.total() + 2.0 * PAGE_MARGIN;

        // where the view is: kept across a zoom, sent to the current page when a command went there
        let view = f64::from(self.area.height).max(1.0);
        let mut scroll = self.scroll;
        let shape = (doc, epoch, count, continuous);
        let to_current = || strip.top(current - first).unwrap_or(0.0);
        let goto = match &self.laid {
            Some(old) if old.shape == shape && old.zoom != zoom.to_bits() => old
                .strip
                .place(scroll - PAGE_MARGIN)
                .map(|place| strip.scroll_for(place, view) + PAGE_MARGIN),
            Some(old) if old.shape == shape && self.seen_page == Some(current) => None,
            _ => Some(to_current()),
        };
        let mut target = None;
        if let Some(goto) = goto {
            scroll = goto.clamp(0.0, (strip_height - view).max(0.0));
            self.scroll = scroll;
            target = Some(scroll as f32);
        }
        self.seen_page = Some(current);

        // pictures: drawn for the pages in view, kept for those near it, let go of the rest
        let place = scroll - PAGE_MARGIN;
        let keep = strip.keep(place, view);
        let in_view: Vec<usize> = strip
            .visible(place, view)
            .iter()
            .map(|seen| first + seen.page)
            .collect();
        // the pictures are drawn at the monitor's scale, so that they are sharp on it
        let sharp = zoom * self.scale;
        let wanted = |ctl: &Controller, page: usize| -> Option<PageKey> {
            ctl.shell.current().map(|open| {
                let version = open.document.page_version(page);
                (doc, version.epoch, version.page, page, sharp.to_bits())
            })
        };
        for &page in &in_view {
            let Some(key) = wanted(ctl, page) else {
                continue;
            };
            if self.images.get(&page).map(|(drawn, _)| *drawn) == Some(key) {
                continue;
            }
            if let Some(bitmap) = ctl.shell.render_page(page, sharp, true) {
                let raster = Raster::of(&bitmap);
                let mut rgba = Vec::with_capacity(raster.rgb.len() / 3 * 4);
                for pixel in raster.rgb.as_chunks::<3>().0 {
                    rgba.extend_from_slice(pixel);
                    rgba.push(255);
                }
                let width = u32::try_from(raster.width).unwrap_or(1);
                let height = u32::try_from(raster.height).unwrap_or(1);
                self.images
                    .insert(page, (key, image::Handle::from_rgba(width, height, rgba)));
            }
        }
        let kept = first + keep.start..first + keep.end;
        let stale: Vec<usize> = self
            .images
            .iter()
            .filter(|(page, (drawn, _))| {
                !kept.contains(page) || wanted(ctl, **page) != Some(*drawn)
            })
            .map(|(page, _)| *page)
            .collect();
        for page in stale {
            self.images.remove(&page);
        }

        self.laid = Some(Laid {
            shape,
            zoom: zoom.to_bits(),
            first,
            strip,
            dims,
            keep,
            widest,
            current,
        });
        target
    }

    /// Draw the selection alone at the page picture's scale, for the ghost; let it go when no
    /// ghost is wanted.
    pub fn keep_ghost(&mut self, ctl: &mut Controller, wanted: bool) {
        let Some(laid) = self.laid.as_ref().filter(|_| wanted) else {
            self.ghost = None;
            return;
        };
        let Some((drawn, _)) = self.images.get(&laid.current) else {
            self.ghost = None;
            return;
        };
        let key = (*drawn, ctl.shell.selection().to_vec());
        if self.ghost.as_ref().is_some_and(|(made, _)| *made == key) {
            return;
        }
        let zoom = ctl.shell.zoom() * self.scale;
        self.ghost = ctl.shell.render_selection(zoom).and_then(|pixels| {
            Some((
                key,
                image::Handle::from_rgba(
                    u32::try_from(pixels.width).ok()?,
                    u32::try_from(pixels.height).ok()?,
                    pixels.rgba,
                ),
            ))
        });
    }

    /// The pages that have a picture and a canvas now.
    pub fn shown(&self) -> Vec<usize> {
        self.laid
            .as_ref()
            .map(|laid| laid.keep.clone().map(|index| laid.first + index).collect())
            .unwrap_or_default()
    }

    /// The strip as a widget.
    pub fn view<'a, M: Clone + 'a>(
        &'a self,
        layers: Layers<'a, M>,
        cursor: Option<Cursor>,
        ctrl: bool,
        dark: bool,
        on_scroll: fn(scrollable::Viewport) -> M,
        on_page: fn(PageMessage) -> M,
    ) -> Element<'a, M> {
        let ground = if dark { 0.16 } else { 0.62 };
        let grey = move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(ground, ground, ground))),
            ..container::Style::default()
        };
        let Some(laid) = &self.laid else {
            let welcome = format!(
                "PDF Touch+ {}\nPDF object editor.\n\nNo document is open. File > Open, or drop a file here.{}",
                env!("CARGO_PKG_VERSION"),
                library_error().map_or_else(String::new, |trouble| format!("\n\n{trouble}"))
            );
            return container(text(welcome))
                .center(Length::Fill)
                .style(grey)
                .into();
        };
        let width = (laid.widest + 2.0 * PAGE_MARGIN).max(f64::from(self.area.width) - SCROLL_BAR);
        let mut pages = column![]
            .spacing(PAGE_GAP as f32)
            .padding(PAGE_MARGIN as f32);
        for (index, &(w, h)) in laid.dims.iter().enumerate() {
            let page = laid.first + index;
            let (w, h) = (w as f32, h as f32);
            let paper = |_: &iced::Theme| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                ..container::Style::default()
            };
            let slot: Element<'a, M> = if laid.keep.contains(&index) {
                let is_current = page == laid.current;
                let base: Element<'a, M> = match self.images.get(&page) {
                    Some((_, handle)) => image(handle.clone())
                        .width(Length::Fixed(w))
                        .height(Length::Fixed(h))
                        .into(),
                    None => container(Space::new())
                        .width(Length::Fixed(w))
                        .height(Length::Fixed(h))
                        .style(paper)
                        .into(),
                };
                let program = PageCanvas {
                    page,
                    size: Size::new(w, h),
                    marks: if is_current {
                        layers.marks
                    } else {
                        layers.others.get(&page).map_or(&[], Vec::as_slice)
                    },
                    ghost: self.ghost.as_ref().filter(|_| is_current).map(|(_, h)| h),
                    cursor: cursor.filter(|_| is_current),
                    ctrl,
                };
                let over: Element<'a, PageMessage> = canvas(program)
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h))
                    .into();
                let over = over.map(on_page);
                let mut layered = stack![base, over];
                if let Some(field) = layers.field.filter(|field| field.page == page) {
                    layered = layered.push(field_widget(field, &layers));
                }
                layered
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h))
                    .into()
            } else {
                container(Space::new())
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h))
                    .style(paper)
                    .into()
            };
            pages = pages.push(
                container(slot).center_x(Length::Fixed(width as f32 - 2.0 * PAGE_MARGIN as f32)),
            );
        }
        let strip = scrollable(pages)
            .id(scroll_id())
            .direction(scrollable::Direction::Both {
                vertical: scrollable::Scrollbar::default(),
                horizontal: scrollable::Scrollbar::default(),
            })
            .on_scroll(on_scroll)
            .width(Length::Fill)
            .height(Length::Fill);
        container(strip)
            .id(AREA_ID)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(grey)
            .into()
    }
}

/// The text box or list laid over a form field being filled in.
fn field_widget<'a, M: Clone + 'a>(field: &'a FieldBox, layers: &Layers<'a, M>) -> Element<'a, M> {
    let width = field.rect.width().max(24.0) as f32;
    let height = field.rect.height().max(14.0) as f32;
    let size = (height * 0.62).clamp(9.0, 20.0);
    let inner: Element<'a, M> = if field.choice {
        let on_choose = layers.on_choose;
        pick_list(
            field.options.clone(),
            Some(field.draft.clone()).filter(|draft| !draft.is_empty()),
            on_choose,
        )
        .text_size(size)
        .menu_style(crate::look::list_menu)
        .padding(1)
        .width(Length::Fixed(width))
        .into()
    } else if let Some(lines) = layers.lines.filter(|_| field.multiline) {
        let (submit, escape) = (layers.on_submit.clone(), layers.on_escape.clone());
        text_editor(lines)
            .id(FIELD_ID)
            .on_action(layers.on_edit)
            .key_binding(move |press| {
                use iced::keyboard::{Key, key::Named};
                let focused = matches!(press.status, text_editor::Status::Focused { .. });
                match press.key.as_ref() {
                    // Enter starts a new line here, so Ctrl+Enter writes the answer
                    Key::Named(Named::Enter) if focused && press.modifiers.control() => {
                        Some(text_editor::Binding::Custom(submit.clone()))
                    }
                    Key::Named(Named::Escape) if focused => {
                        Some(text_editor::Binding::Custom(escape.clone()))
                    }
                    _ => text_editor::Binding::from_key_press(press),
                }
            })
            .size((11.0 * field.zoom).clamp(9.0, 24.0))
            .padding(2)
            .width(width)
            .height(Length::Fixed(height))
            .into()
    } else {
        text_input("", &field.draft)
            .id(FIELD_ID)
            .on_input(layers.on_type)
            .on_submit(layers.on_submit.clone())
            .size(size)
            .padding(1)
            .width(Length::Fixed(width))
            .into()
    };
    pin(container(inner)
        .height(Length::Fixed(height))
        .center_y(Length::Fixed(height)))
    .x(field.rect.left as f32)
    .y(field.rect.top as f32)
    .into()
}
