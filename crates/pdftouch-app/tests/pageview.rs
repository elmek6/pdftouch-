//! The page view driven without a window: an `egui` context is run frame by frame with the
//! pointer events a person would make, and the shell is asked what happened.
//!
//! These need `pdfium.dll` (the page has to be drawn to be selected); without it they say so
//! and pass.

use eframe::egui::{self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, pos2, vec2};
use pdftouch_app::pageview::PageView;
use pdftouch_app::shell::{Shell, Tool};
use pdftouch_core::pagerange::PageSize;

/// A window for a page view, and the frames it is run in.
struct Stage {
    ctx: egui::Context,
    view: PageView,
    shell: Shell,
    time: f64,
    /// The keys held down during the next frames.
    held: Modifiers,
}

impl Stage {
    /// A new A4 document with two rectangles: blue 100,100 50x50 and red 300,300 80x40,
    /// in page points from the lower left. `None` without the renderer.
    fn new() -> Option<Self> {
        let mut shell = Shell::new();
        shell.new_document(PageSize::A4).expect("a new document");
        shell
            .current_mut()
            .expect("it is shown")
            .document
            .edit(0, |editor| {
                editor.append(b"0 0 1 rg 100 100 50 50 re f 1 0 0 rg 300 300 80 40 re f")
            })
            .expect("the rectangles are drawn");
        if !shell.editable() {
            eprintln!("pdfium.dll yok, bu test atlandi (vendor/pdfium.dll)");
            return None;
        }
        let mut stage = Self {
            ctx: egui::Context::default(),
            view: PageView::new(),
            shell,
            time: 0.0,
            held: Modifiers::NONE,
        };
        stage.frame(Vec::new());
        stage.frame(Vec::new());
        Some(stage)
    }

    /// Run one frame with these events.
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 1200.0))),
            time: Some(self.time),
            modifiers: self.held,
            events,
            ..RawInput::default()
        };
        let view = &mut self.view;
        let shell = &mut self.shell;
        let _ = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| view.show(ui, shell));
        });
    }

    /// Where a point of the page (points from its lower left corner) is on screen.
    fn screen(&self, x: f32, y_up: f32) -> Pos2 {
        let origin = self.view.origin();
        pos2(origin.x + x, origin.y + 841.89 - y_up)
    }

    fn moved(at: Pos2) -> Event {
        Event::PointerMoved(at)
    }

    fn button(at: Pos2, pressed: bool, modifiers: Modifiers) -> Event {
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        }
    }

    /// A click: move there, press, release.
    fn click(&mut self, at: Pos2, modifiers: Modifiers) {
        self.held = modifiers;
        self.frame(vec![Self::moved(at)]);
        self.frame(vec![Self::button(at, true, modifiers)]);
        self.frame(vec![Self::button(at, false, modifiers)]);
        self.held = Modifiers::NONE;
        self.frame(Vec::new());
    }

    /// A drag from one place to another, in a few steps.
    fn drag(&mut self, from: Pos2, to: Pos2, modifiers: Modifiers) {
        self.held = modifiers;
        self.frame(vec![Self::moved(from)]);
        self.frame(vec![Self::button(from, true, modifiers)]);
        for step in 1..=4 {
            let at = from + (to - from) * (step as f32 / 4.0);
            self.frame(vec![Self::moved(at)]);
        }
        self.frame(vec![Self::button(to, false, modifiers)]);
        self.held = Modifiers::NONE;
        self.frame(Vec::new());
    }
}

#[test]
fn the_page_is_drawn_and_laid_out_inside_the_window() {
    let Some(stage) = Stage::new() else { return };
    let origin = stage.view.origin();
    assert!(origin.x >= 24.0, "{origin:?}");
    assert!(origin.y >= 24.0, "{origin:?}");
    // the page is centred in a window that is wider than it
    let left_room = origin.x;
    let right_room = 1000.0 - (origin.x + 595.28);
    assert!(
        (left_room - right_room).abs() < 20.0,
        "{left_room} {right_room}"
    );
}

#[test]
fn a_click_selects_the_rectangle_under_it_and_an_empty_click_clears_it() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let blue = stage.screen(125.0, 125.0);
    let red = stage.screen(340.0, 320.0);
    let nothing = stage.screen(500.0, 600.0);

    stage.click(blue, Modifiers::NONE);
    assert_eq!(stage.shell.selection(), &[0]);
    stage.click(red, Modifiers::NONE);
    assert_eq!(stage.shell.selection(), &[1]);
    stage.click(blue, Modifiers::SHIFT);
    assert_eq!(stage.shell.selection(), &[0, 1], "Shift adds");
    stage.click(blue, Modifiers::SHIFT);
    assert_eq!(stage.shell.selection(), &[1], "and takes out again");
    stage.click(nothing, Modifiers::NONE);
    assert!(stage.shell.selection().is_empty());
}

#[test]
fn dragging_an_object_moves_it_by_what_the_pointer_travelled() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let before = stage.shell.layout().expect("a page").bounds;
    let from = stage.screen(125.0, 125.0);
    stage.drag(from, from + vec2(40.0, -30.0), Modifiers::NONE);

    assert_eq!(stage.shell.selection(), &[0], "the press selected it");
    let after = stage.shell.layout().expect("a page").bounds;
    assert!((after[0][0] - before[0][0] - 40.0).abs() < 0.5, "{after:?}");
    // screen y grows downward, page y upward: up 30 on screen is +30 on the page
    assert!((after[0][1] - before[0][1] - 30.0).abs() < 0.5, "{after:?}");
    assert_eq!(after[1], before[1]);
    assert!(stage.shell.current().expect("open").document.can_undo());
}

#[test]
fn dragging_a_handle_resizes_the_selected_object() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let blue = stage.screen(125.0, 125.0);
    stage.click(blue, Modifiers::NONE);
    let before = stage.shell.layout().expect("a page").bounds[0];

    // the south-east handle sits at the selection box's lower right corner, 2 px outside
    let handle = stage.screen(before[2] as f32 + 2.0, before[1] as f32 - 2.0);
    stage.drag(handle, handle + vec2(50.0, 0.0), Modifiers::NONE);

    let after = stage.shell.layout().expect("a page").bounds[0];
    assert!(
        (after[0] - before[0]).abs() < 0.5,
        "the left edge stays: {after:?}"
    );
    assert!(
        (after[2] - before[2] - 50.0).abs() < 1.0,
        "the right edge follows the pointer: {before:?} -> {after:?}"
    );
    assert!(
        (after[3] - after[1] - (before[3] - before[1])).abs() < 1.0,
        "the height is unchanged"
    );
}

#[test]
fn a_rubber_band_selects_what_it_encloses() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let from = stage.screen(50.0, 50.0);
    let to = stage.screen(200.0, 200.0);
    stage.drag(from, to, Modifiers::NONE);
    assert_eq!(
        stage.shell.selection(),
        &[0],
        "only the blue one lies inside"
    );

    let from = stage.screen(10.0, 500.0);
    let to = stage.screen(500.0, 20.0);
    stage.drag(from, to, Modifiers::NONE);
    assert_eq!(stage.shell.selection(), &[0, 1]);
}

#[test]
fn arrow_keys_nudge_the_selection() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    stage.click(stage.screen(125.0, 125.0), Modifiers::NONE);
    let before = stage.shell.layout().expect("a page").bounds[0];
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers,
    };
    stage.frame(vec![key(egui::Key::ArrowRight, Modifiers::NONE)]);
    stage.held = Modifiers::SHIFT;
    stage.frame(vec![key(egui::Key::ArrowUp, Modifiers::SHIFT)]);
    let after = stage.shell.layout().expect("a page").bounds[0];
    assert!((after[0] - before[0] - 1.0).abs() < 0.1, "{after:?}");
    assert!((after[1] - before[1] - 10.0).abs() < 0.1, "{after:?}");
}

#[test]
fn the_page_view_survives_every_zoom_and_a_page_without_objects() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    for zoom in [0.1, 0.5, 1.0, 2.5, 4.0] {
        stage.shell.set_zoom(zoom);
        stage.frame(Vec::new());
        stage.frame(Vec::new());
    }
    stage.shell.insert_page().expect("an empty page");
    stage.frame(Vec::new());
    stage.frame(Vec::new());
    stage.shell.close_all();
    stage.frame(Vec::new());
}

#[test]
fn dragging_with_the_line_tool_draws_a_line_and_the_tool_is_used_up() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let before = stage.shell.facts().expect("a page").objects;
    stage.shell.set_tool(Tool::Line);
    let from = stage.screen(100.0, 500.0);
    stage.drag(from, from + vec2(120.0, 0.0), Modifiers::NONE);

    assert_eq!(stage.shell.facts().expect("a page").objects, before + 1);
    assert_eq!(stage.shell.tool(), Tool::Select);
    assert_eq!(
        stage.shell.selection(),
        &[before],
        "the new line is selected"
    );
}

#[test]
fn dragging_with_the_rectangle_tool_draws_a_rectangle_between_the_corners() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    stage.shell.set_tool(Tool::Rectangle);
    // drawn from the lower right to the upper left, which must not matter
    let from = stage.screen(300.0, 500.0);
    stage.drag(from, stage.screen(200.0, 600.0), Modifiers::NONE);

    let bounds = stage.shell.layout().expect("a page").bounds;
    let drawn = bounds.last().expect("the rectangle");
    assert!((drawn[0] - 200.0).abs() < 1.5, "{drawn:?}");
    assert!((drawn[2] - 300.0).abs() < 1.5, "{drawn:?}");
    assert!((drawn[1] - 500.0).abs() < 1.5, "{drawn:?}");
    assert!((drawn[3] - 600.0).abs() < 1.5, "{drawn:?}");
}

#[test]
fn a_tiny_drag_draws_nothing_and_a_click_with_the_text_tool_asks_for_text() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let before = stage.shell.facts().expect("a page").objects;
    stage.shell.set_tool(Tool::Line);
    let at = stage.screen(100.0, 500.0);
    stage.drag(at, at + vec2(1.0, 1.0), Modifiers::NONE);
    assert_eq!(stage.shell.facts().expect("a page").objects, before);
    assert_eq!(
        stage.shell.tool(),
        Tool::Line,
        "an unused tool stays in hand"
    );

    stage.shell.set_tool(Tool::Text);
    stage.click(stage.screen(150.0, 400.0), Modifiers::NONE);
    let asked = stage.shell.text_wanted().expect("the click asks for text");
    assert!(
        (asked.x - 150.0).abs() < 1.0 && (asked.y - 400.0).abs() < 1.0,
        "{asked:?}"
    );
    assert_eq!(
        stage.shell.facts().expect("a page").objects,
        before,
        "nothing is added until the dialog answers"
    );
}

#[test]
fn a_double_click_on_an_object_asks_for_the_edit_window() {
    let Some(mut stage) = Stage::new() else {
        return;
    };
    let blue = stage.screen(125.0, 125.0);
    stage.click(blue, Modifiers::NONE);
    assert!(!stage.shell.object_edit_wanted(), "one click only selects");

    stage.held = Modifiers::NONE;
    stage.frame(vec![Stage::moved(blue)]);
    stage.frame(vec![Stage::button(blue, true, Modifiers::NONE)]);
    stage.frame(vec![Stage::button(blue, false, Modifiers::NONE)]);
    stage.frame(vec![Stage::button(blue, true, Modifiers::NONE)]);
    stage.frame(vec![Stage::button(blue, false, Modifiers::NONE)]);
    assert!(stage.shell.object_edit_wanted());
    assert_eq!(stage.shell.selection(), &[0]);
}
