//! The Slint half of the program: the window of `ui/main.slint` over [`Controller`].
//!
//! Like [`crate::app`] for `egui`, this is the only module that knows the window library. It
//! fills the window's models from what the controller says (menu lines, toolbars, the page, the
//! status bar), turns the window's callbacks into commands, and carries out the [`Effect`]s the
//! commands leave for it. The window's own state is kept nowhere else: after every callback
//! [`sync`] writes it all again.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use slint::{
    CloseRequestResponse, ComponentHandle, Image, ModelRc, Rgb8Pixel, Rgba8Pixel,
    SharedPixelBuffer, SharedString, VecModel,
};

use crate::action::Action;
use crate::controller::{
    Answer, Controller, Dialog, Effect, ICON_LICENSE, SHORTCUT_NOTES, WINDOW_TITLE, ZOOM_STEPS,
};
use crate::icons::{self, IconSize};
use crate::keymap;
use crate::menu::{EDIT_BAR, Entry, STANDARD_BAR, VIEW_BAR};
use crate::printjob::Raster;
use crate::render::library_error;
use crate::shell::Mode;
use crate::slintmenu;
use crate::store::Store;
use crate::theme::{Palette, Rgb};
use crate::view::{self, Fit};

#[allow(
    missing_docs,
    clippy::all,
    clippy::todo,
    clippy::print_stdout,
    clippy::dbg_macro,
    unused,
    dead_code
)]
mod ui {
    slint::include_modules!();
}

use ui::{Colors, ListItem, MainWindow, MenuSlot, ToolItem, ToolKind, UnsavedAnswer};

/// The room round the page in the page area, in pixels (see `ui/main.slint`).
const PAGE_MARGIN: f64 = 24.0;
/// What the page area keeps for its scroll bar.
const SCROLL_BAR: f64 = 16.0;

/// What a page picture was drawn for: the document, the page's version, the page, the zoom and
/// the screen's scale (the fourth invariant's key, as the `egui` view keeps it).
type PageKey = (u64, pdftouch_doc::PageVersion, usize, u64, u32);

/// What the window keeps between callbacks.
struct State {
    ctl: Controller,
    /// The command of each slot of the menu bar.
    slots: Vec<Action>,
    /// The commands of the two toolbar rows, in the order of their buttons.
    tools: [Vec<Action>; 2],
    /// The icons made so far, for the colours of the look they were made in.
    icons: HashMap<(Action, IconSize), Option<Image>>,
    /// The page picture and what it was drawn for.
    page: Option<(PageKey, Image)>,
    /// A Fit command waiting for the page area's size.
    fit: Option<Fit>,
}

/// Open the window and run until it is closed. `files` are opened first ("Open with" and a file
/// dragged on the program's icon hand them over as arguments).
pub fn run(files: Vec<PathBuf>) -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    let mut ctl = Controller::new(Store::open());
    ctl.open_files(files);
    if let Some(saved) = ctl.shell.store().window() {
        window
            .window()
            .set_size(slint::LogicalSize::new(saved.width, saved.height));
        window.window().set_maximized(saved.maximized);
    }
    let state = Rc::new(RefCell::new(State {
        ctl,
        slots: slintmenu::slots(),
        tools: [Vec::new(), Vec::new()],
        icons: HashMap::new(),
        page: None,
        fit: None,
    }));
    wire(&window, &state);
    if let Ok(mut state) = state.try_borrow_mut() {
        sync(&window, &mut state);
    }
    window.run()
}

/// Hand every callback of the window to the controller.
fn wire(window: &MainWindow, state: &Rc<RefCell<State>>) {
    let slot = |window: &MainWindow| {
        let (state, weak) = (Rc::clone(state), window.as_weak());
        move |slot: i32| {
            let (Some(window), Ok(mut state)) = (weak.upgrade(), state.try_borrow_mut()) else {
                return;
            };
            let action = usize::try_from(slot)
                .ok()
                .and_then(|slot| state.slots.get(slot).copied());
            if let Some(action) = action {
                state.ctl.perform(action);
            }
            sync(&window, &mut state);
        }
    };
    window.on_command(slot(window));

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_open_recent(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            state.ctl.perform(Action::OpenRecent(index));
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_switch_document(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Ok(index) = usize::try_from(index) {
            state.ctl.shell.switch_to(index);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_tool(move |row, index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        let action = usize::try_from(row)
            .ok()
            .zip(usize::try_from(index).ok())
            .and_then(|(row, index)| state.tools.get(row)?.get(index).copied());
        if let Some(action) = action {
            state.ctl.perform(action);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_find_submit(move |backwards| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.find_text = window.get_find_text().to_string();
        state.ctl.find_regex = window.get_find_regex();
        state.ctl.submit_find(backwards);
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_find_step(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.find_text = window.get_find_text().to_string();
        state.ctl.find_regex = window.get_find_regex();
        let action = [Action::FindPrevious, Action::FindNext]
            .get(usize::try_from(index).unwrap_or(usize::MAX))
            .copied();
        if let Some(action) = action {
            state.ctl.perform(action);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_page_submit(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.page_box = window.get_page_box().to_string();
        state.ctl.submit_page_box();
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_page_step(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        let action = [
            Action::FirstPage,
            Action::PreviousPage,
            Action::NextPage,
            Action::LastPage,
        ]
        .get(usize::try_from(index).unwrap_or(usize::MAX))
        .copied();
        if let Some(action) = action {
            state.ctl.perform(action);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_zoom_picked(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Some(percent) = usize::try_from(index)
            .ok()
            .and_then(|index| ZOOM_STEPS.get(index).copied())
        {
            state.ctl.zoom_percent(percent);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_fit_picked(move |index| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        match index {
            0 => state.fit = Some(Fit::Width),
            1 => state.fit = Some(Fit::Page),
            _ => {}
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_unsaved_answered(move |answer| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        if let Some(Dialog::Unsaved(target)) = state.ctl.dialog.take() {
            let answer = match answer {
                UnsavedAnswer::Save => Answer::Save,
                UnsavedAnswer::Discard => Answer::Discard,
                UnsavedAnswer::Cancel => Answer::Cancel,
            };
            state.ctl.answer_unsaved(target, answer);
        }
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_notice_closed(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return;
        };
        state.ctl.dialog = None;
        sync(&window, &mut state);
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.on_key(move |text, ctrl, shift, alt, typing| {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return false;
        };
        let Some(press) = keymap::pressed(&text, ctrl, shift, alt) else {
            return false;
        };
        let handled = keymap::actions_for(press).into_iter().find(|action| {
            // a text box keeps the clipboard keys and the selection keys for itself
            let clipboard = matches!(action, Action::Cut | Action::Copy | Action::Paste);
            !(typing && clipboard) && state.ctl.shortcut_wanted(*action, typing)
        });
        let Some(action) = handled else {
            return false;
        };
        state.ctl.perform(action);
        sync(&window, &mut state);
        true
    });

    let (state_for, weak) = (Rc::clone(state), window.as_weak());
    window.window().on_close_requested(move || {
        let (Some(window), Ok(mut state)) = (weak.upgrade(), state_for.try_borrow_mut()) else {
            return CloseRequestResponse::HideWindow;
        };
        keep_window(&window, &mut state);
        let stay = state.ctl.close_requested();
        sync(&window, &mut state);
        if stay {
            CloseRequestResponse::KeepWindowShown
        } else {
            CloseRequestResponse::HideWindow
        }
    });
}

/// Write the window's size down, for the next run.
fn keep_window(window: &MainWindow, state: &mut State) {
    let size = window
        .window()
        .size()
        .to_logical(window.window().scale_factor());
    state
        .ctl
        .keep_window((size.width, size.height), window.window().is_maximized());
}

/// What the commands asked of the window itself.
fn carry_out(window: &MainWindow, state: &mut State) {
    for effect in state.ctl.take_effects() {
        match effect {
            Effect::Fit(fit) => state.fit = Some(fit),
            Effect::CancelPointer => {}
            Effect::ToggleFullScreen => {
                let full = window.window().is_fullscreen();
                window.window().set_fullscreen(!full);
            }
            Effect::CloseWindow => {
                let _ = window.hide();
            }
            Effect::ThemeChanged => state.icons.clear(),
        }
    }
}

/// Write the whole window again from what the controller says now.
fn sync(window: &MainWindow, state: &mut State) {
    carry_out(window, state);
    fit_page(window, state);
    dialogs(window, state);
    if let Some(title) = state.ctl.new_title() {
        window.set_window_title(title.into());
    }
    colors(window, state);
    menu_bar(window, state);
    toolbars(window, state);
    status_bar(window, state);
    page(window, state);
    carry_out(window, state);
}

/// A Fit command waits for the size of the page area, which is in the window.
fn fit_page(window: &MainWindow, state: &mut State) {
    let Some(fit) = state.fit.take() else { return };
    let Some(facts) = state.ctl.shell.facts() else {
        return;
    };
    let room = (
        f64::from(window.get_area_width()) - 2.0 * PAGE_MARGIN - SCROLL_BAR,
        f64::from(window.get_area_height()) - 2.0 * PAGE_MARGIN,
    );
    if let Some(zoom) = view::zoom_fitting(facts.size, room, fit == Fit::Width) {
        state.ctl.shell.set_zoom(zoom);
    }
}

/// The question or message that is waiting, if any. Windows this interface has no form for yet
/// say so and are dropped, so that no command leaves the window waiting for nothing.
fn dialogs(window: &MainWindow, state: &mut State) {
    window.set_unsaved_open(false);
    window.set_notice_open(false);
    let notice = |window: &MainWindow, title: &str, text: String| {
        window.set_notice_title(title.into());
        window.set_notice_text(text.into());
        window.set_notice_open(true);
    };
    match &state.ctl.dialog {
        None => {}
        Some(Dialog::Unsaved(target)) => {
            let names = state.ctl.unsaved_names(*target);
            let list: Vec<String> = names.iter().map(|name| format!("• {name}")).collect();
            window.set_unsaved_text(list.join("\n").into());
            window.set_unsaved_open(true);
        }
        Some(Dialog::About) => {
            let mut text = format!(
                "PDF object editor.\nVersion {}\n\n{}\n\nPages are drawn with PDFium \
                 (pdfium.dll, BSD-3-Clause).",
                env!("CARGO_PKG_VERSION"),
                ICON_LICENSE.trim()
            );
            if let Some(trouble) = library_error() {
                text.push_str(&format!("\n\n{trouble}"));
            }
            notice(window, WINDOW_TITLE, text);
        }
        Some(Dialog::Shortcuts) => {
            let lines: Vec<String> = SHORTCUT_NOTES
                .iter()
                .map(|(keys, what)| format!("{keys}\t{what}"))
                .collect();
            notice(window, "Shortcuts", lines.join("\n"));
        }
        Some(_) => {
            state.ctl.dialog = None;
            state
                .ctl
                .shell
                .say("This window is not in the Slint interface yet.");
        }
    }
}

fn color(rgb: Rgb) -> slint::Color {
    slint::Color::from_rgb_u8(rgb.r, rgb.g, rgb.b)
}

/// The colours of the look.
fn colors(window: &MainWindow, state: &State) {
    let (palette, kind): (Palette, _) = (state.ctl.theme.colors, state.ctl.theme.kind);
    let colors = window.global::<Colors>();
    colors.set_dark(kind == crate::theme::ThemeKind::Dark);
    colors.set_window(color(palette.window));
    colors.set_page_area(color(palette.page_area));
    colors.set_menu(color(palette.menu));
    colors.set_input(color(palette.input));
    colors.set_separator(color(palette.separator));
    colors.set_bar_line(color(palette.bar_line));
    colors.set_button(color(palette.button));
    colors.set_button_edge(color(palette.button_edge));
    colors.set_selected(color(palette.selected));
    colors.set_hover(color(palette.hover));
    colors.set_hover_edge(color(palette.hover_edge));
    colors.set_pressed(color(palette.pressed));
    colors.set_text(color(palette.text));
    colors.set_text_weak(color(palette.text_weak));
    colors.set_text_disabled(color(palette.text_disabled));
    colors.set_accent(color(palette.accent));
    colors.set_error(color(palette.error));
    let scheme = if kind == crate::theme::ThemeKind::Dark {
        slint::language::ColorScheme::Dark
    } else {
        slint::language::ColorScheme::Light
    };
    window.global::<ui::Palette>().set_color_scheme(scheme);
}

/// A command's icon at a size, made for the colours of the look and kept.
fn icon(state: &mut State, action: Action, size: IconSize) -> Image {
    let lift = state.ctl.theme.colors.icon_lift;
    state
        .icons
        .entry((action, size))
        .or_insert_with(|| {
            let pixels = icons::load(action.icon()?, size)?.lifted(lift);
            let buffer = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                &pixels.rgba,
                u32::try_from(pixels.width).ok()?,
                u32::try_from(pixels.height).ok()?,
            );
            Some(Image::from_rgba8(buffer))
        })
        .clone()
        .unwrap_or_default()
}

/// The text of a menu line: the name, a tick for a switch that is on, the keys after a tab
/// (which Windows sets in a column of its own).
fn menu_title(state: &State, action: Action) -> String {
    let mut title = match state.ctl.checked(action) {
        Some(true) => format!("✔ {}", action.label()),
        Some(false) => format!("    {}", action.label()),
        None => action.label(),
    };
    if let Some(chord) = action.shortcuts().first() {
        title.push('\t');
        title.push_str(&chord.label());
    }
    title
}

fn list_item(title: impl Into<SharedString>, enabled: bool) -> ListItem {
    ListItem {
        title: title.into(),
        enabled,
    }
}

/// The lines of the menu bar: every slot, the recent files and the open documents.
fn menu_bar(window: &MainWindow, state: &mut State) {
    let slots = state.slots.clone();
    let items: Vec<MenuSlot> = slots
        .into_iter()
        .map(|action| MenuSlot {
            title: menu_title(state, action).into(),
            enabled: state.ctl.enabled(action),
            icon: icon(state, action, IconSize::Menu),
        })
        .collect();
    window.set_items(ModelRc::new(VecModel::from(items)));

    let recent = state.ctl.shell.recent();
    let recent: Vec<ListItem> = if recent.is_empty() {
        vec![list_item("(empty)", false)]
    } else {
        recent
            .iter()
            .enumerate()
            .map(|(slot, path)| {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                list_item(format!("{} {name}", slot + 1), true)
            })
            .collect()
    };
    window.set_recent(ModelRc::new(VecModel::from(recent)));

    let current = state.ctl.shell.current_index();
    let documents: Vec<ListItem> = if state.ctl.shell.docs().is_empty() {
        vec![list_item("(no document)", false)]
    } else {
        state
            .ctl
            .shell
            .labels()
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let mark = if current == Some(index) {
                    "✔ "
                } else {
                    "    "
                };
                list_item(format!("{mark}{} {name}", index + 1), true)
            })
            .collect()
    };
    window.set_documents(ModelRc::new(VecModel::from(documents)));
}

/// One row of the toolbar from its entries.
fn tool_row(state: &mut State, entries: &[Entry]) -> (Vec<ToolItem>, Vec<Action>) {
    let (mut items, mut actions) = (Vec::new(), Vec::new());
    for entry in entries {
        match entry {
            Entry::Separator => {
                items.push(ToolItem {
                    kind: ToolKind::Separator,
                    ..ToolItem::default()
                });
                actions.push(Action::About);
            }
            Entry::Submenu(_) => {}
            Entry::Command(action) => {
                let action = *action;
                let icon = icon(state, action, IconSize::Tool);
                let has_icon = action.icon().is_some() && icon.size().width > 0;
                items.push(ToolItem {
                    kind: ToolKind::Button,
                    label: if has_icon {
                        SharedString::default()
                    } else {
                        action.short_label().into()
                    },
                    tip: action.hover_tip().into(),
                    enabled: state.ctl.enabled(action),
                    on: state.ctl.tool_on(action)
                        || (action == Action::EditMode && state.ctl.shell.mode() == Mode::Edit),
                    icon,
                });
                actions.push(action);
            }
        }
    }
    (items, actions)
}

/// The toolbar rows and the search box.
fn toolbars(window: &MainWindow, state: &mut State) {
    let edit = state.ctl.shell.mode() == Mode::Edit;
    let (top, top_actions) = tool_row(state, if edit { STANDARD_BAR } else { VIEW_BAR });
    let (bottom, bottom_actions) = if edit {
        tool_row(state, EDIT_BAR)
    } else {
        (Vec::new(), Vec::new())
    };
    state.tools = [top_actions, bottom_actions];
    window.set_tools_top(ModelRc::new(VecModel::from(top)));
    window.set_tools_edit(ModelRc::new(VecModel::from(bottom)));
    window.set_show_edit_tools(edit);

    window.set_has_document(state.ctl.shell.current().is_some());
    let steps: Vec<ToolItem> = [(Action::FindPrevious, "<"), (Action::FindNext, ">")]
        .into_iter()
        .map(|(action, glyph)| ToolItem {
            kind: ToolKind::Button,
            label: glyph.into(),
            tip: action.hover_tip().into(),
            enabled: state.ctl.enabled(action),
            ..ToolItem::default()
        })
        .collect();
    window.set_find_steps(ModelRc::new(VecModel::from(steps)));
    window.set_find_progress(
        state
            .ctl
            .shell
            .find_progress()
            .map_or_else(String::new, |(at, total)| format!("{at} / {total}"))
            .into(),
    );
    if state.ctl.focus_find {
        state.ctl.focus_find = false;
    }
}

/// The status bar: what was last said, the page box, the zoom.
fn status_bar(window: &MainWindow, state: &mut State) {
    window.set_status(state.ctl.shell.status().into());
    let count = state.ctl.shell.page_count();
    // the box shows the page we are on, except while it is being typed in
    if !window.get_typing() {
        state.ctl.sync_page_box();
        window.set_page_box(state.ctl.page_box.clone().into());
    }
    window.set_page_count(format!("/ {count}").into());
    let steps: Vec<ToolItem> = [
        Action::FirstPage,
        Action::PreviousPage,
        Action::NextPage,
        Action::LastPage,
    ]
    .into_iter()
    .map(|action| ToolItem {
        kind: ToolKind::Button,
        label: action.arrow().into(),
        tip: action.hover_tip().into(),
        enabled: state.ctl.enabled(action),
        ..ToolItem::default()
    })
    .collect();
    window.set_page_steps(ModelRc::new(VecModel::from(steps)));
    window.set_zoom_label(state.ctl.zoom_label().into());
    let percents: Vec<SharedString> = ZOOM_STEPS
        .iter()
        .map(|percent| SharedString::from(format!("{percent}%")))
        .collect();
    window.set_zoom_steps(ModelRc::new(VecModel::from(percents)));
    let fits: Vec<ToolItem> = ["Fit width", "Fit page"]
        .into_iter()
        .map(|label| ToolItem {
            label: label.into(),
            ..ToolItem::default()
        })
        .collect();
    window.set_zoom_fits(ModelRc::new(VecModel::from(fits)));
}

/// The page: its picture, drawn again only when what it was drawn from changed.
fn page(window: &MainWindow, state: &mut State) {
    let welcome = format!(
        "{WINDOW_TITLE}\nPDF object editor.\n\nNo document is open. File > Open (Ctrl+O), or \
         File > New (Ctrl+N).{}",
        library_error().map_or_else(String::new, |trouble| format!("\n\n{trouble}"))
    );
    window.set_welcome(welcome.into());
    let Some(facts) = state.ctl.shell.facts() else {
        window.set_page_width(0.0);
        window.set_page_height(0.0);
        window.set_page_error(SharedString::default());
        return;
    };
    let zoom = state.ctl.shell.zoom();
    let scale = window.window().scale_factor();
    window.set_page_width((facts.size.0 * zoom).ceil() as f32);
    window.set_page_height((facts.size.1 * zoom).ceil() as f32);
    window.set_page_error(
        facts
            .error
            .as_ref()
            .map_or_else(String::new, |trouble| {
                format!("This page cannot be shown ({trouble}).")
            })
            .into(),
    );
    let key = state.ctl.shell.current().map(|open| {
        (
            open.document.id().0,
            open.document.page_version(facts.index),
            facts.index,
            zoom.to_bits(),
            scale.to_bits(),
        )
    });
    let Some(key) = key else { return };
    if state.page.as_ref().map(|(drawn, _)| *drawn) != Some(key)
        && let Some(bitmap) = state.ctl.shell.render(zoom * f64::from(scale))
    {
        let raster = Raster::of(&bitmap);
        let buffer = SharedPixelBuffer::<Rgb8Pixel>::clone_from_slice(
            &raster.rgb,
            u32::try_from(raster.width).unwrap_or(1),
            u32::try_from(raster.height).unwrap_or(1),
        );
        state.page = Some((key, Image::from_rgb8(buffer)));
    }
    if let Some((_, image)) = &state.page {
        window.set_page_image(image.clone());
    }
}
