//! The strip of open documents: one tab a document, in a row under the toolbar, as Slint's title
//! bar draws them. A click shows that document, the small cross on a tab closes it, the wheel
//! scrolls the row, and the Window menu lists the same documents below its commands. The
//! arithmetic (which tab or cross a point lies in, how wide the tabs are, how far the row
//! scrolls) is plain code with no window, so it is tested here; the window and its pixels are
//! the rest of this module.

use std::ptr::{null, null_mut};

use pdftouch_ui::menu::{Entry, Menu, Submenu};
use pdftouch_ui::tabs::{self, TabsLayout};
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DEFAULT_GUI_FONT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect,
    GetStockObject, HDC, HGDIOBJ, InvalidateRect, PAINTSTRUCT, SelectObject, SetBkMode,
    SetTextColor, TRANSPARENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateWindowExW, DefWindowProcW, DeleteMenu, GetClientRect, GetMenuItemCount,
    GetParent, GetSubMenu, HMENU, InsertMenuW, MF_BYPOSITION, MF_CHECKED, MF_GRAYED, MF_SEPARATOR,
    MF_STRING, PostMessageW, RegisterClassExW, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    ShowWindow, WM_CLOSE, WM_LBUTTONDOWN, WM_MOUSEWHEEL, WM_PAINT, WNDCLASSEXW, WS_CHILD,
    WS_VISIBLE,
};

use crate::darkmode::pick;
use crate::{AppState, complete_action, scaled, wide, with_state};

/// The window class of the strip.
const CLASS_NAME: &str = "PDFTouchWinTabs";
/// The strip's height in interface pixels (at 96 dpi).
const HEIGHT: u32 = 26;
/// The width of the vertical list in interface pixels (at 96 dpi).
const VERTICAL_WIDTH: u32 = 160;
/// The height of one row of the vertical list in interface pixels (at 96 dpi).
const ROW_HEIGHT: u32 = 26;
/// The thickness of the mark beside the shown row of the vertical list, in interface pixels.
const MARK: u32 = 3;
/// The gap between two tabs, in interface pixels.
const GAP: u32 = 2;
/// The side of the cross that closes a tab, in interface pixels.
const CROSS: u32 = 14;
/// The room between a tab's cross and its right edge, in interface pixels.
const CROSS_MARGIN: u32 = 6;
/// The room the title keeps from a tab's left edge, in interface pixels.
const TEXT_INSET: u32 = 8;
/// The wheel's units for one notch.
const WHEEL_DELTA: i32 = 120;
/// The first identifier of the documents in the Window menu; the rest count up from it.
pub const DOCUMENT_MENU_BASE: u32 = 5_000;
/// Most documents the Window menu lists (the rest are still in the strip).
pub const MAX_MENU_DOCUMENTS: usize = 200;

/// The strip's fill (0x00BBGGRR).
const STRIP_FILL: u32 = 0x00EA_E3DD;
/// The fill of a tab that is not shown.
const TAB_FILL: u32 = 0x00DE_D5CD;
/// The fill of the tab that is shown.
const CURRENT_FILL: u32 = 0x00FF_FFFF;
/// The line over the tab that is shown.
const CURRENT_MARK: u32 = 0x00FF_9933;
/// The edge between tabs.
const EDGE_FILL: u32 = 0x00CD_C2B9;

/// The strip's state: its window and how far the row is scrolled (device pixels).
#[derive(Debug)]
pub struct TabStrip {
    /// The child window; null until it is created.
    pub window: HWND,
    /// How far the row is scrolled to the right, in device pixels.
    pub scroll: i32,
}

impl TabStrip {
    /// A strip with no window, not scrolled.
    pub fn new() -> Self {
        Self {
            window: null_mut(),
            scroll: 0,
        }
    }
}

impl Default for TabStrip {
    fn default() -> Self {
        Self::new()
    }
}

/// What a point in the strip is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// The tab of this document.
    Tab(usize),
    /// The cross of this document's tab.
    Close(usize),
    /// Nothing: the gap between tabs, or the empty space after them.
    Nothing,
}

/// The row's geometry in device pixels: the strip's size, how many tabs, the scroll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    /// The strip's client width.
    pub width: i32,
    /// The strip's client height.
    pub height: i32,
    /// How many tabs there are.
    pub count: usize,
    /// The screen's dpi, as the rest of the window uses it.
    pub dpi: u32,
    /// How far the row is scrolled; kept within the row's limits.
    pub scroll: i32,
    /// Whether the tabs are a list down the strip (one row each) instead of a row across it.
    pub vertical: bool,
}

impl Row {
    /// The row of tabs across a strip of this size with `count` tabs, scrolled to `scroll` (clamped).
    #[cfg(test)]
    pub fn new(width: i32, height: i32, count: usize, dpi: u32, scroll: i32) -> Self {
        Self::with_layout(TabsLayout::Horizontal, width, height, count, dpi, scroll)
    }

    /// Like [`Row::new`], for the given layout of the strip.
    pub fn with_layout(
        layout: TabsLayout,
        width: i32,
        height: i32,
        count: usize,
        dpi: u32,
        scroll: i32,
    ) -> Self {
        let mut row = Self {
            width: width.max(0),
            height: height.max(0),
            count,
            dpi,
            scroll: 0,
            vertical: layout == TabsLayout::Vertical,
        };
        row.scroll = scroll.clamp(0, row.max_scroll());
        row
    }

    /// How far one tab reaches along the strip: its width in a row, its height in a list.
    fn extent(&self) -> i32 {
        if self.vertical {
            scaled(ROW_HEIGHT, self.dpi).max(1)
        } else {
            self.tab_width()
        }
    }

    /// The strip's length along the direction the tabs follow.
    fn room(&self) -> i32 {
        if self.vertical {
            self.height
        } else {
            self.width
        }
    }

    /// The width of every tab in device pixels: they share the room, within the limits Slint
    /// uses; a row too long for that scrolls.
    pub fn tab_width(&self) -> i32 {
        let logical_room = f64::from(self.width) * 96.0 / f64::from(self.dpi.max(1));
        let room = if logical_room.is_finite() {
            logical_room as f32
        } else {
            0.0
        };
        let logical = tabs::tab_width(room, self.count).round();
        let logical = if logical.is_finite() && logical >= 1.0 {
            logical as u32
        } else {
            tabs::TAB_MIN as u32
        };
        scaled(logical, self.dpi).max(1)
    }

    /// The most the row can scroll: its length beyond the strip's width.
    pub fn max_scroll(&self) -> i32 {
        let length = self
            .extent()
            .saturating_mul(i32::try_from(self.count).unwrap_or(i32::MAX));
        length.saturating_sub(self.room()).max(0)
    }

    /// The span of a tab along the strip, in client pixels: (left, right) in a row, (top, bottom)
    /// in a list; `None` past the last tab.
    pub fn tab_span(&self, index: usize) -> Option<(i32, i32)> {
        if index >= self.count {
            return None;
        }
        let width = self.extent();
        let slot = i32::try_from(index).ok()?.checked_mul(width)?;
        let left = slot.saturating_sub(self.scroll);
        let right = slot.saturating_add(width).saturating_sub(self.scroll);
        let gap = scaled(GAP, self.dpi);
        Some((left, right.saturating_sub(gap)))
    }

    /// The horizontal span (left, right) of a tab's cross, in the strip's client pixels.
    pub fn cross_span(&self, index: usize) -> Option<(i32, i32)> {
        let right = if self.vertical {
            self.tab_span(index)?;
            self.width
        } else {
            self.tab_span(index)?.1
        };
        let cross_right = right.saturating_sub(scaled(CROSS_MARGIN, self.dpi));
        Some((
            cross_right.saturating_sub(scaled(CROSS, self.dpi)),
            cross_right,
        ))
    }

    /// What the point (`x`, `y`) of the strip's client area is on.
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        if self.count == 0 || x < 0 || y < 0 || x >= self.width || y >= self.height {
            return Hit::Nothing;
        }
        let along = if self.vertical { y } else { x };
        let Ok(index) = usize::try_from(along.saturating_add(self.scroll) / self.extent()) else {
            return Hit::Nothing;
        };
        let Some((start, end)) = self.tab_span(index) else {
            return Hit::Nothing;
        };
        if along < start || along >= end {
            return Hit::Nothing;
        }
        match self.cross_span(index) {
            Some((cross_left, cross_right)) if x >= cross_left && x < cross_right => {
                Hit::Close(index)
            }
            _ => Hit::Tab(index),
        }
    }

    /// The scroll that brings a tab into view, leaving the scroll alone when it is in view.
    pub fn scrolled_to_show(&self, index: usize) -> i32 {
        let Ok(index) = i32::try_from(index) else {
            return self.scroll;
        };
        let width = self.extent();
        let left = index.saturating_mul(width);
        let right = left.saturating_add(width);
        let scroll = if left < self.scroll {
            left
        } else if right > self.scroll.saturating_add(self.room()) {
            right.saturating_sub(self.room())
        } else {
            self.scroll
        };
        scroll.clamp(0, self.max_scroll())
    }

    /// The scroll after the wheel moved `notches` (positive: away from the user), one tab a notch.
    pub fn wheeled(&self, notches: i32) -> i32 {
        let step = self.extent().saturating_mul(notches);
        self.scroll.saturating_sub(step).clamp(0, self.max_scroll())
    }

    /// The rectangle a tab is drawn in, in the strip's client pixels.
    pub fn tab_rect(&self, index: usize) -> Option<RECT> {
        let (start, end) = self.tab_span(index)?;
        Some(if self.vertical {
            RECT {
                left: 0,
                top: start,
                right: self.width,
                bottom: end,
            }
        } else {
            RECT {
                left: start,
                top: scaled(2, self.dpi),
                right: end,
                bottom: self.height,
            }
        })
    }
}

/// The document a command of the Window menu shows, if the command is one of those.
pub fn document_of_command(command: u32) -> Option<usize> {
    let index = command.checked_sub(DOCUMENT_MENU_BASE)?;
    let index = usize::try_from(index).ok()?;
    (index < MAX_MENU_DOCUMENTS).then_some(index)
}

/// The height of the row of tabs in device pixels.
pub fn height(dpi: u32) -> i32 {
    scaled(HEIGHT, dpi)
}

/// How much room the strip takes from the top of the window: its height as a row, nothing as a
/// list down the left side.
pub fn top_height(layout: TabsLayout, dpi: u32) -> i32 {
    match layout {
        TabsLayout::Horizontal => height(dpi),
        TabsLayout::Vertical => 0,
    }
}

/// How much room the strip takes from the left of the window: the list's width, nothing as a row.
pub fn side_width(layout: TabsLayout, dpi: u32) -> i32 {
    match layout {
        TabsLayout::Horizontal => 0,
        TabsLayout::Vertical => scaled(VERTICAL_WIDTH, dpi),
    }
}

/// The size (width, height) of the strip when `width` x `height` is free below its top-left corner.
pub fn size_in(layout: TabsLayout, width: i32, height_free: i32, dpi: u32) -> (i32, i32) {
    match layout {
        TabsLayout::Horizontal => (width.max(0), height(dpi)),
        TabsLayout::Vertical => (
            side_width(layout, dpi).min(width).max(0),
            height_free.max(0),
        ),
    }
}

/// Put the strip at (`left`, `top`) in the room of `width` x `height_free`, as the layout wants.
pub fn place(
    strip: HWND,
    layout: TabsLayout,
    (left, top): (i32, i32),
    (width, height_free): (i32, i32),
    dpi: u32,
) -> Result<(), String> {
    if strip.is_null() {
        return Ok(());
    }
    let (width, strip_height) = size_in(layout, width, height_free, dpi);
    // SAFETY: strip is a live child of the main window; a zero flag set moves and sizes it.
    if unsafe {
        SetWindowPos(
            strip,
            null_mut(),
            left,
            top,
            width,
            strip_height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    } == 0
    {
        return Err("SetWindowPos failed for the tab strip.".to_owned());
    }
    // SAFETY: strip is a live child; showing it is harmless if it already shows.
    unsafe { ShowWindow(strip, SW_SHOW) };
    Ok(())
}

/// Repaint the strip after its documents or its scroll changed.
pub fn invalidate(strip: HWND) {
    if strip.is_null() {
        return;
    }
    // SAFETY: strip is a live window; a null rectangle repaints all of it.
    unsafe { InvalidateRect(strip, null(), 0) };
}

/// The menu text of a document: its number, its name, and `&` doubled so that the menu does not
/// read it as a shortcut key.
pub fn menu_text(number: usize, label: &str) -> String {
    format!("{} {}", number + 1, label).replace('&', "&&")
}

/// Rewrite the document part of the Window menu: the documents follow its commands, the open
/// ones with a tick on the shown one. The commands before them are left alone.
pub fn refresh_window_menu(
    root: HMENU,
    labels: &[String],
    current: Option<usize>,
) -> Result<(), String> {
    let Some(position) = Menu::ALL.iter().position(|menu| *menu == Menu::Window) else {
        return Err("The Window menu is missing.".to_owned());
    };
    let position = u32::try_from(position).map_err(|_| "The menu bar is too long.".to_owned())?;
    // SAFETY: root is the live menu bar of this window; GetSubMenu only reads it.
    let popup = unsafe { GetSubMenu(root, position as i32) };
    if popup.is_null() {
        return Err("The Window menu has no list.".to_owned());
    }
    let fixed = u32::try_from(Menu::Window.entries().len())
        .map_err(|_| "The Window menu is too long.".to_owned())?;
    // SAFETY: popup is a live submenu of the menu bar.
    let count = u32::try_from(unsafe { GetMenuItemCount(popup) })
        .map_err(|_| "GetMenuItemCount failed for the Window menu.".to_owned())?;
    for item in (fixed..count).rev() {
        // SAFETY: item is a position inside popup, counted just above.
        unsafe { DeleteMenu(popup, item, MF_BYPOSITION) };
    }
    if labels.is_empty() {
        let text = wide("(no document)");
        // SAFETY: popup is live and AppendMenuW copies the text.
        if unsafe {
            AppendMenuW(
                popup,
                MF_STRING | MF_GRAYED,
                DOCUMENT_MENU_BASE as usize,
                text.as_ptr(),
            )
        } == 0
        {
            return Err("AppendMenuW failed for the Window menu.".to_owned());
        }
        return Ok(());
    }
    for (index, label) in labels.iter().enumerate().take(MAX_MENU_DOCUMENTS) {
        let Ok(offset) = u32::try_from(index) else {
            break;
        };
        let flags = MF_STRING
            | if current == Some(index) {
                MF_CHECKED
            } else {
                0
            };
        let text = wide(&menu_text(index, label));
        // SAFETY: popup is live and AppendMenuW copies the text.
        if unsafe {
            AppendMenuW(
                popup,
                flags,
                (DOCUMENT_MENU_BASE + offset) as usize,
                text.as_ptr(),
            )
        } == 0
        {
            return Err("AppendMenuW failed for a document in the Window menu.".to_owned());
        }
    }
    Ok(())
}

/// The first command id of the File > Recent Files entries (below `DOCUMENT_MENU_BASE`'s range).
pub const RECENT_MENU_BASE: u32 = 6_000;

/// Which recent file (counted from the newest) a menu command id stands for.
pub fn recent_of_command(command: u32) -> Option<usize> {
    let index = usize::try_from(command.checked_sub(RECENT_MENU_BASE)?).ok()?;
    (index < pdftouch_ui::shell::MAX_RECENT).then_some(index)
}

/// Rewrite File > Recent Files: the files, newest first, above the fixed "Clear Recent Files".
pub fn refresh_recent_menu(root: HMENU, files: &[String]) -> Result<(), String> {
    let Some(file) = Menu::ALL.iter().position(|menu| *menu == Menu::File) else {
        return Err("The File menu is missing.".to_owned());
    };
    let Some(recent) = Menu::File
        .entries()
        .iter()
        .position(|entry| matches!(entry, Entry::Submenu(Submenu::Recent)))
    else {
        return Err("The Recent Files menu is missing.".to_owned());
    };
    // SAFETY: root is the live menu bar of this window; GetSubMenu only reads it.
    let file_popup = unsafe { GetSubMenu(root, file as i32) };
    // SAFETY: file_popup is a live submenu (or null, which the call reports by returning null).
    let popup = unsafe { GetSubMenu(file_popup, recent as i32) };
    if popup.is_null() {
        return Err("The Recent Files menu has no list.".to_owned());
    }
    // everything before the fixed last item ("Clear Recent Files") is the list
    // SAFETY: popup is a live submenu; position 0 is deleted while an item is left after it.
    unsafe {
        while GetMenuItemCount(popup) > 1 {
            DeleteMenu(popup, 0, MF_BYPOSITION);
        }
    }
    for (index, file) in files
        .iter()
        .enumerate()
        .take(pdftouch_ui::shell::MAX_RECENT)
    {
        let (Ok(offset), Ok(position)) = (u32::try_from(index), u32::try_from(index)) else {
            break;
        };
        let text = wide(&menu_text(index, file));
        // SAFETY: popup is live and InsertMenuW copies the text.
        if unsafe {
            InsertMenuW(
                popup,
                position,
                MF_BYPOSITION | MF_STRING,
                (RECENT_MENU_BASE + offset) as usize,
                text.as_ptr(),
            )
        } == 0
        {
            return Err("InsertMenuW failed for a recent file.".to_owned());
        }
    }
    if !files.is_empty() {
        let count = files.len().min(pdftouch_ui::shell::MAX_RECENT);
        // SAFETY: popup is live; a separator takes no text.
        unsafe { InsertMenuW(popup, count as u32, MF_BYPOSITION | MF_SEPARATOR, 0, null()) };
    }
    Ok(())
}

/// Show the document `index` from the strip or the Window menu: the page area moves to it and
/// the tab row scrolls it into view. Returns whether the window must close (as `complete_action`).
pub fn show_document(window: HWND, state: &mut AppState, index: usize) -> bool {
    let before = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    state.controller.shell.switch_to(index);
    if let Ok((width, height)) = client_size(state.tabs.window) {
        let row = row_of(state, width, height);
        state.tabs.scroll = row.scrolled_to_show(index);
    }
    complete_action(window, state, None, before, Vec::new())
}

/// Close the document `index` from its tab, asking first when it has unsaved changes (the
/// controller decides). Returns whether the window must close.
fn close_document(window: HWND, state: &mut AppState, index: usize) -> bool {
    let before = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    state.controller.close_tab(index);
    let effects = state.controller.take_effects();
    complete_action(window, state, None, before, effects)
}

/// The client size of a window, in device pixels.
fn client_size(window: HWND) -> Result<(i32, i32), String> {
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if window.is_null() {
        return Err("The tab strip is not there.".to_owned());
    }
    // SAFETY: client is a valid out parameter and window is a live child.
    if unsafe { GetClientRect(window, &mut client) } == 0 {
        return Err("GetClientRect failed for the tab strip.".to_owned());
    }
    Ok((
        client.right.saturating_sub(client.left).max(0),
        client.bottom.saturating_sub(client.top).max(0),
    ))
}

/// The row of the strip for the window's state: its layout, documents and scroll.
fn row_of(state: &AppState, width: i32, height: i32) -> Row {
    Row::with_layout(
        state.controller.tabs_layout,
        width,
        height,
        state.controller.shell.docs().len(),
        state.dpi,
        state.tabs.scroll,
    )
}

/// Register the strip's window class.
pub fn register(instance: HINSTANCE) -> Result<(), String> {
    let class_name = wide(CLASS_NAME);
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(strip_proc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: instance,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class_name.as_ptr(),
        hIconSm: null_mut(),
    };
    // SAFETY: the class descriptor and its UTF-16 name remain alive through this call.
    if unsafe { RegisterClassExW(&class) } == 0 {
        return Err("RegisterClassExW failed for the tab strip.".to_owned());
    }
    Ok(())
}

/// Create the strip as a child of `parent`; the layout places it.
pub fn create(parent: HWND, instance: HINSTANCE) -> Result<HWND, String> {
    let class_name = wide(CLASS_NAME);
    // SAFETY: parent is live while its controls are created and the class is registered above.
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            null(),
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            0,
            0,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err("Could not create the tab strip.".to_owned());
    }
    Ok(window)
}

/// The window that owns the strip (the main window).
fn parent_of(strip: HWND) -> HWND {
    // SAFETY: strip is a live child window; GetParent only reads its owner.
    unsafe { GetParent(strip) }
}

/// Paint every tab: its fill, its name (with the `*` of unsaved changes) and its cross.
fn paint(strip: HWND) -> Result<(), String> {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: paint is a valid out parameter and strip is in its paint cycle.
    let hdc = unsafe { BeginPaint(strip, &mut paint) };
    if hdc.is_null() {
        return Ok(());
    }
    let result = draw(strip, hdc);
    // SAFETY: BeginPaint succeeded for this window and paint descriptor.
    unsafe { EndPaint(strip, &paint) };
    result
}

fn draw(strip: HWND, hdc: HDC) -> Result<(), String> {
    let parent = parent_of(strip);
    let (width, height) = client_size(strip)?;
    let (labels, current, dpi, row) = with_state(parent, |state| {
        (
            state.controller.shell.labels(),
            state.controller.shell.current_index(),
            state.dpi,
            row_of(state, width, height),
        )
    })
    .ok_or_else(|| "The window state is unavailable for the tab strip.".to_owned())?;
    fill(
        hdc,
        pick(STRIP_FILL, |p| p.window),
        RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        },
    )?;
    // SAFETY: hdc is the device context of the paint cycle; the stock font lives for the process.
    let previous_font = unsafe { SelectObject(hdc, GetStockObject(DEFAULT_GUI_FONT)) };
    // SAFETY: hdc is valid during the paint cycle.
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
    }
    for (index, label) in labels.iter().enumerate() {
        let (Some(tab), Some((cross_left, cross_right))) =
            (row.tab_rect(index), row.cross_span(index))
        else {
            continue;
        };
        if tab.right <= 0 || tab.left >= width || tab.bottom <= 0 || tab.top >= height {
            continue;
        }
        let shown = current == Some(index);
        let tab_fill = if shown {
            pick(CURRENT_FILL, |p| p.selected)
        } else {
            pick(TAB_FILL, |p| p.button)
        };
        fill(hdc, tab_fill, tab)?;
        // the edge towards the next tab, and the mark on the shown one
        let (edge, mark) = if row.vertical {
            (
                RECT {
                    top: tab.bottom.saturating_sub(1),
                    ..tab
                },
                RECT {
                    right: tab.left.saturating_add(scaled(MARK, dpi)),
                    ..tab
                },
            )
        } else {
            (
                RECT {
                    left: tab.right.saturating_sub(1),
                    ..tab
                },
                RECT {
                    top: 0,
                    bottom: scaled(2, dpi),
                    ..tab
                },
            )
        };
        fill(hdc, pick(EDGE_FILL, |p| p.separator), edge)?;
        if shown {
            fill(hdc, CURRENT_MARK, mark)?;
        }
        let text = wide(label);
        let text_length = i32::try_from(text.len().saturating_sub(1)).unwrap_or(i32::MAX);
        let mut text_box = RECT {
            left: tab.left.saturating_add(scaled(TEXT_INSET, dpi)),
            right: cross_left.saturating_sub(scaled(4, dpi)),
            ..tab
        };
        // SAFETY: hdc is valid; text holds text_length units and a terminator; text_box is live.
        unsafe {
            SetTextColor(hdc, pick(0x0020_2020, |p| p.text));
            DrawTextW(
                hdc,
                text.as_ptr(),
                text_length,
                &mut text_box,
                DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }
        let cross = wide("\u{d7}");
        let mut cross_box = RECT {
            left: cross_left,
            right: cross_right,
            ..tab
        };
        // SAFETY: hdc is valid; cross is one character and a terminator; cross_box is live.
        unsafe {
            DrawTextW(
                hdc,
                cross.as_ptr(),
                1,
                &mut cross_box,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
    }
    // SAFETY: previous_font was returned by SelectObject on this device context.
    unsafe { SelectObject(hdc, previous_font as HGDIOBJ) };
    Ok(())
}

/// Fill a rectangle of the strip with a colour (0x00BBGGRR).
fn fill(hdc: HDC, colour: u32, rect: RECT) -> Result<(), String> {
    // SAFETY: CreateSolidBrush returns a brush this function deletes below.
    let brush = unsafe { CreateSolidBrush(colour) };
    if brush.is_null() {
        return Err("CreateSolidBrush failed for the tab strip.".to_owned());
    }
    // SAFETY: hdc and brush are valid; rect is a live rectangle.
    unsafe {
        FillRect(hdc, &rect, brush);
        DeleteObject(brush as HGDIOBJ);
    }
    Ok(())
}

/// The strip's click: a tab shows its document, a cross closes it.
fn click(strip: HWND, lparam: LPARAM) {
    let x = i32::from(lparam as u16 as i16);
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    let parent = parent_of(strip);
    let Ok((width, height)) = client_size(strip) else {
        return;
    };
    let closing = with_state(parent, |state| {
        let row = row_of(state, width, height);
        match row.hit(x, y) {
            Hit::Nothing => false,
            Hit::Tab(index) => show_document(parent, state, index),
            Hit::Close(index) => close_document(parent, state, index),
        }
    })
    .unwrap_or(false);
    if closing {
        // SAFETY: queue a close after the state borrow has ended.
        unsafe { PostMessageW(parent, WM_CLOSE, 0, 0) };
    }
}

/// The wheel scrolls the row.
fn wheel(strip: HWND, wparam: WPARAM) {
    let delta = i32::from(((wparam >> 16) & 0xFFFF) as u16 as i16);
    let notches = delta / WHEEL_DELTA;
    let Ok((width, height)) = client_size(strip) else {
        return;
    };
    with_state(parent_of(strip), |state| {
        let row = row_of(state, width, height);
        state.tabs.scroll = row.wheeled(notches);
    });
    invalidate(strip);
}

/// The strip's window procedure.
unsafe extern "system" fn strip_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_PAINT => {
            if let Err(error) = paint(window) {
                eprintln!("PDF Touch+ Win32: {error}");
            }
            0
        }
        WM_LBUTTONDOWN => {
            click(window, lparam);
            0
        }
        WM_MOUSEWHEEL => {
            wheel(window, wparam);
            0
        }
        _ => {
            // SAFETY: all unhandled messages are delegated to the standard window procedure.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(width: i32, count: usize, scroll: i32) -> Row {
        Row::new(width, 26, count, 96, scroll)
    }

    #[test]
    fn tabs_share_the_room_within_the_limits() {
        // three tabs in 600 px: each gets the Slint maximum of 200 points
        assert_eq!(row(600, 3, 0).tab_width(), 200);
        // 300 px for three tabs: 100 each, inside [96, 200]
        assert_eq!(row(300, 3, 0).tab_width(), 100);
        // 120 px for three tabs: they stop at the minimum, and the row scrolls
        assert_eq!(row(120, 3, 0).tab_width(), 96);
        assert_eq!(row(120, 3, 0).max_scroll(), 3 * 96 - 120);
    }

    #[test]
    fn a_point_on_a_tab_is_that_tab_and_a_gap_is_nothing() {
        let row = row(600, 3, 0);
        // the first tab is 200 px wide with a 2 px gap after it
        assert_eq!(row.hit(10, 10), Hit::Tab(0));
        assert_eq!(row.hit(197, 10), Hit::Tab(0));
        assert_eq!(row.hit(198, 10), Hit::Nothing);
        assert_eq!(row.hit(200, 10), Hit::Tab(1));
        assert_eq!(row.hit(570, 10), Hit::Tab(2));
        assert_eq!(row.hit(590, 10), Hit::Close(2));
        // below the strip, off its left edge, and past the last tab of a short row
        assert_eq!(row.hit(10, 26), Hit::Nothing);
        assert_eq!(row.hit(-1, 10), Hit::Nothing);
        assert_eq!(Row::new(600, 26, 2, 96, 0).hit(450, 10), Hit::Nothing);
    }

    #[test]
    fn the_cross_closes_its_tab_only_inside_the_cross() {
        let row = row(600, 2, 0);
        let (cross_left, cross_right) = row.cross_span(0).unwrap_or((0, 0));
        assert_eq!(row.hit(cross_left, 10), Hit::Close(0));
        assert_eq!(row.hit(cross_right - 1, 10), Hit::Close(0));
        assert_eq!(row.hit(cross_left - 1, 10), Hit::Tab(0));
        assert_eq!(row.hit(cross_right, 10), Hit::Tab(0));
        assert!(row.cross_span(2).is_none());
    }

    #[test]
    fn scrolling_moves_the_tabs_under_the_point() {
        // five tabs of 96 px in 200 px: the row can scroll 280 px
        let scrolled = row(200, 5, 96);
        assert_eq!(scrolled.hit(0, 10), Hit::Tab(1));
        assert_eq!(scrolled.scroll, 96);
        // scrolling past the end stops at the end
        assert_eq!(row(200, 5, 10_000).scroll, 280);
        // a negative scroll is not a scroll
        assert_eq!(row(200, 5, -50).scroll, 0);
    }

    #[test]
    fn the_shown_tab_is_brought_into_view() {
        let r = row(200, 5, 0);
        // the last tab is past the right edge: the row scrolls just far enough
        assert_eq!(r.scrolled_to_show(4), 5 * 96 - 200);
        // a tab already in view does not move the row
        assert_eq!(r.scrolled_to_show(1), 0);
        // a tab left of the view brings the row back to it
        assert_eq!(row(200, 5, 280).scrolled_to_show(0), 0);
    }

    #[test]
    fn the_wheel_moves_one_tab_a_notch_within_the_limits() {
        let r = row(200, 5, 0);
        assert_eq!(r.wheeled(1), 0);
        assert_eq!(r.wheeled(-1), 96);
        assert_eq!(r.wheeled(-10), 280);
        assert_eq!(row(200, 5, 280).wheeled(3), 0);
    }

    #[test]
    fn an_empty_strip_has_no_tabs_to_hit() {
        assert_eq!(row(600, 0, 0).hit(10, 10), Hit::Nothing);
        assert_eq!(row(600, 0, 0).max_scroll(), 0);
    }

    fn list(height: i32, count: usize, scroll: i32) -> Row {
        Row::with_layout(TabsLayout::Vertical, 160, height, count, 96, scroll)
    }

    #[test]
    fn a_list_gives_each_tab_a_row_of_the_strips_full_width() {
        let r = list(200, 3, 0);
        // rows are 26 px high with a 2 px gap after each
        assert_eq!(r.tab_span(0), Some((0, 24)));
        assert_eq!(r.tab_span(1), Some((26, 50)));
        assert_eq!(r.hit(10, 10), Hit::Tab(0));
        assert_eq!(r.hit(10, 24), Hit::Nothing);
        assert_eq!(r.hit(159, 30), Hit::Tab(1));
        assert_eq!(r.hit(10, 60), Hit::Tab(2));
        // past the last row, and outside the strip
        assert_eq!(r.hit(10, 90), Hit::Nothing);
        assert_eq!(r.hit(160, 10), Hit::Nothing);
        assert_eq!(r.hit(-1, 10), Hit::Nothing);
    }

    #[test]
    fn the_cross_of_a_list_row_is_at_its_right_end() {
        let r = list(200, 2, 0);
        let (cross_left, cross_right) = r.cross_span(1).unwrap_or((0, 0));
        assert_eq!((cross_left, cross_right), (140, 154));
        assert_eq!(r.hit(cross_left, 30), Hit::Close(1));
        assert_eq!(r.hit(cross_left - 1, 30), Hit::Tab(1));
        assert_eq!(r.hit(cross_right, 30), Hit::Tab(1));
        assert!(r.cross_span(2).is_none());
    }

    #[test]
    fn a_long_list_scrolls_down_and_shows_the_chosen_row() {
        // ten rows of 26 px in 100 px: 160 px of scroll
        let r = list(100, 10, 0);
        assert_eq!(r.max_scroll(), 160);
        assert_eq!(r.scrolled_to_show(9), 10 * 26 - 100);
        assert_eq!(r.scrolled_to_show(1), 0);
        assert_eq!(r.wheeled(-2), 52);
        assert_eq!(r.wheeled(-100), 160);
        let scrolled = list(100, 10, 52);
        assert_eq!(scrolled.hit(10, 0), Hit::Tab(2));
        assert_eq!(list(100, 10, 10_000).scroll, 160);
    }

    #[test]
    fn the_layout_decides_the_room_the_strip_takes() {
        assert_eq!(top_height(TabsLayout::Horizontal, 96), 26);
        assert_eq!(top_height(TabsLayout::Vertical, 96), 0);
        assert_eq!(side_width(TabsLayout::Horizontal, 96), 0);
        assert_eq!(side_width(TabsLayout::Vertical, 192), 320);
        assert_eq!(size_in(TabsLayout::Horizontal, 800, 500, 96), (800, 26));
        assert_eq!(size_in(TabsLayout::Vertical, 800, 500, 96), (160, 500));
        // a window narrower than the list does not push the list out
        assert_eq!(size_in(TabsLayout::Vertical, 100, 500, 96), (100, 500));
    }

    #[test]
    fn document_commands_map_to_their_index_and_nothing_else() {
        assert_eq!(document_of_command(DOCUMENT_MENU_BASE), Some(0));
        assert_eq!(document_of_command(DOCUMENT_MENU_BASE + 3), Some(3));
        assert_eq!(document_of_command(DOCUMENT_MENU_BASE - 1), None);
        assert_eq!(
            document_of_command(DOCUMENT_MENU_BASE + MAX_MENU_DOCUMENTS as u32),
            None
        );
    }

    #[test]
    fn recent_commands_map_to_slots() {
        assert_eq!(recent_of_command(RECENT_MENU_BASE), Some(0));
        assert_eq!(recent_of_command(RECENT_MENU_BASE - 1), None);
        let past = RECENT_MENU_BASE + pdftouch_ui::shell::MAX_RECENT as u32;
        assert_eq!(recent_of_command(past), None);
    }

    #[test]
    fn menu_text_numbers_the_document_and_doubles_ampersands() {
        assert_eq!(menu_text(0, "report.pdf *"), "1 report.pdf *");
        assert_eq!(menu_text(1, "R&D.pdf"), "2 R&&D.pdf");
    }
}
