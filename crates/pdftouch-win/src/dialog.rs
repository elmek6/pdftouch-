//! Win32 form dialog producer.

use std::ptr::{null, null_mut};

use crate::darkmode;
use pdftouch_ui::controller::{Answer, Controller, Dialog, Effect, WINDOW_TITLE};
use pdftouch_ui::dialogform::{self, Event as FormEvent, Field, Form, Kind as FormKind, Previews};
#[path = "dialogkinds.rs"]
mod dialogkinds;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateFontW, DIB_RGB_COLORS, DeleteDC, DeleteObject, FW_NORMAL, HDC, HFONT, RGBQUAD, SRCCOPY,
    SelectObject, StretchDIBits,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST, CreateWindowExW,
    DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, ES_PASSWORD, GWLP_USERDATA, GetMessageW, IDNO, IDYES,
    IsDialogMessageW, MB_ICONQUESTION, MB_YESNOCANCEL, MSG, MessageBoxW, PostMessageW, SW_SHOW,
    SendMessageW, SetTimer, SetWindowLongPtrW, ShowWindow, WM_CLOSE, WM_COMMAND, WM_CTLCOLORBTN,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_ERASEBKGND, WM_SETFONT,
    WM_TIMER, WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

const DIALOG_CLASS_NAME: &str = "PDFTouchDialog";
/// The timer that moves a printing job on one sheet at a time, while the progress window waits.
const PRINT_TIMER: usize = 0x5052;
/// Milliseconds between two sheets when the window has nothing else to do.
const PRINT_TICK_MS: u32 = 10;
/// The progress bar's position message (`PBM_SETPOS`).
const PBM_SETPOS: u32 = 0x0402;

pub fn register(instance: windows_sys::Win32::Foundation::HINSTANCE) -> Result<(), String> {
    let class_name = wide(DIALOG_CLASS_NAME);
    let class = windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW {
        cbSize: std::mem::size_of::<windows_sys::Win32::UI::WindowsAndMessaging::WNDCLASSEXW>()
            as u32,
        style: 0,
        lpfnWndProc: Some(dialog_proc),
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
    // SAFETY: class descriptor and name stay alive through registration.
    if unsafe { windows_sys::Win32::UI::WindowsAndMessaging::RegisterClassExW(&class) } == 0 {
        return Err("Could not register the Win32 dialog window class.".to_owned());
    }
    Ok(())
}

const DIALOG_MARGIN: i32 = 18;
const DIALOG_GAP: i32 = 8;
const DIALOG_CONTROL_HEIGHT: i32 = 22;
const DIALOG_BUTTON_HEIGHT: i32 = 26;
const DIALOG_BUTTON_WIDTH: i32 = 82;
const NARROW_WIDTH: i32 = 120;
const UNIT_WIDTH: i32 = 30;
const DEFAULT_DPI: u32 = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WinKind {
    Static,
    Rule,
    Edit,
    Multiline,
    Password,
    Choice,
    Check,
    Radio,
    Button,
    Pair,
    Color,
    Picture,
    Steps,
    Progress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Placement {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    field: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LayoutPlan {
    width: i32,
    height: i32,
    placements: Vec<Placement>,
}

fn scale(value: i32, dpi: u32) -> i32 {
    i64::from(value)
        .saturating_mul(i64::from(dpi))
        .saturating_div(i64::from(DEFAULT_DPI))
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32
}

fn win_kind(kind: FormKind) -> WinKind {
    match kind {
        FormKind::Note | FormKind::Error | FormKind::Group => WinKind::Static,
        FormKind::Rule => WinKind::Rule,
        FormKind::Text => WinKind::Edit,
        FormKind::Multiline => WinKind::Multiline,
        FormKind::Password => WinKind::Password,
        FormKind::Choice => WinKind::Choice,
        FormKind::Check => WinKind::Check,
        FormKind::Radio => WinKind::Radio,
        FormKind::Button => WinKind::Button,
        FormKind::Pair => WinKind::Pair,
        FormKind::Color => WinKind::Color,
        FormKind::Picture => WinKind::Picture,
        FormKind::Steps => WinKind::Steps,
        FormKind::Progress => WinKind::Progress,
    }
}

fn layout(form: &Form, dpi: u32) -> LayoutPlan {
    let margin = scale(DIALOG_MARGIN, dpi);
    let gap = scale(DIALOG_GAP, dpi);
    let control = scale(DIALOG_CONTROL_HEIGHT, dpi);
    let (fields_max, side_max) = if form.side.is_empty() {
        (scale(form.width as i32, dpi).max(scale(260, dpi)), 0)
    } else {
        let (fields, side) = form.column_widths();
        (
            scale(fields as i32, dpi).max(scale(260, dpi)),
            scale(side as i32, dpi).max(scale(220, dpi)),
        )
    };
    let base_width = if form.side.is_empty() {
        fields_max
    } else {
        fields_max
            .saturating_add(side_max)
            .saturating_add(gap)
            .saturating_add(margin.saturating_mul(2))
    };
    let mut left_y = margin;
    let mut right_y = margin;
    let mut placements = Vec::new();
    let full = fields_max.saturating_sub(margin.saturating_mul(2));
    let half = dialogkinds::half_width(full, gap);
    // a row of two: the field before a `beside` field starts it, the `beside` field joins it
    let mut row_top = margin;
    let mut row_height = 0;
    let mut joins = false;
    for (field_index, field) in form.fields.iter().enumerate() {
        let kind = win_kind(field.kind);
        let height = match kind {
            WinKind::Static if !field.label.is_empty() && field.kind == FormKind::Group => {
                control + gap
            }
            WinKind::Rule => gap,
            WinKind::Pair => control,
            WinKind::Radio => (field.options.len().max(1) as i32).saturating_mul(control),
            WinKind::Multiline => scale(96, dpi),
            WinKind::Picture => scale(
                field
                    .picture
                    .as_ref()
                    .and_then(|picture| picture.raster.as_ref())
                    .map_or(24, |raster| raster.height as i32)
                    .clamp(24, 500),
                dpi,
            ),
            WinKind::Steps => control,
            WinKind::Progress => scale(38, dpi),
            WinKind::Color => scale(58, dpi),
            _ => control,
        };
        let starts_row = !joins
            && form
                .fields
                .get(field_index + 1)
                .is_some_and(|next| next.beside);
        let (x, y, width) = if joins {
            (
                margin.saturating_add(half).saturating_add(gap),
                row_top,
                half,
            )
        } else if starts_row {
            row_top = left_y;
            (margin, left_y, half)
        } else {
            (margin, left_y, full)
        };
        placements.push(Placement {
            x,
            y,
            width,
            height,
            field: field_index,
        });
        if starts_row {
            // the row ends with the field that joins it
            row_height = height;
        } else if joins {
            left_y = row_top
                .saturating_add(row_height.max(height))
                .saturating_add(gap);
        } else {
            left_y = left_y.saturating_add(height).saturating_add(gap);
        }
        joins = starts_row;
    }
    for (side_index, field) in form.side.iter().enumerate() {
        let kind = win_kind(field.kind);
        let height = match kind {
            WinKind::Multiline => scale(96, dpi),
            WinKind::Picture => scale(
                field
                    .picture
                    .as_ref()
                    .and_then(|picture| picture.raster.as_ref())
                    .map_or(24, |raster| raster.height as i32)
                    .clamp(24, 500),
                dpi,
            ),
            WinKind::Progress => scale(38, dpi),
            WinKind::Color => scale(58, dpi),
            WinKind::Radio => (field.options.len().max(1) as i32).saturating_mul(control),
            WinKind::Rule => gap,
            WinKind::Static if field.kind == FormKind::Group => control + gap,
            _ => control,
        };
        placements.push(Placement {
            x: margin.saturating_add(fields_max).saturating_add(gap),
            y: right_y,
            width: side_max,
            height,
            field: form.fields.len().saturating_add(side_index),
        });
        right_y = right_y.saturating_add(height).saturating_add(gap);
    }
    let y = left_y.max(right_y);
    let (column_width, column_height) = if form.side.is_empty() {
        (base_width, y)
    } else {
        dialogkinds::two_column_layout(
            fields_max,
            side_max,
            form.fields.len(),
            form.side.len(),
            margin,
            gap,
            control,
        )
    };
    let base_width = base_width.max(column_width);
    let bottom = y
        .max(column_height)
        .saturating_add(scale(DIALOG_BUTTON_HEIGHT, dpi))
        .saturating_add(margin);
    LayoutPlan {
        width: base_width,
        height: bottom,
        placements,
    }
}

#[derive(Clone, Copy)]
struct Control {
    field: usize,
    option: Option<usize>,
    hwnd: HWND,
}

struct DialogState {
    controller: *mut Controller,
    form: Form,
    controls: Vec<Control>,
    font: HFONT,
    closed: bool,
    picture_drag: Option<(HWND, i32, i32)>,
    /// The dark look's brushes; `None` for the light look.
    dark: Option<darkmode::Brushes>,
}

#[allow(clippy::collapsible_if)]
unsafe extern "system" fn dialog_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if let Some(dark) = state_of(window).and_then(|state| state.dark.as_ref()) {
        match message {
            WM_ERASEBKGND => {
                dark.erase(window, wparam as HDC);
                return 1;
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN | WM_CTLCOLORSTATIC => {
                return dark.paint(wparam as HDC, message);
            }
            _ => {}
        }
    }
    match message {
        0x004e => {
            if lparam != 0 {
                #[repr(C)]
                struct NmUpDown {
                    hwnd_from: isize,
                    id_from: usize,
                    code: u32,
                    position: i32,
                    delta: i32,
                }
                // SAFETY: WM_NOTIFY with UDN_DELTAPOS supplies a NMUPDOWN-compatible pointer.
                let notify = unsafe { &*(lparam as *const NmUpDown) };
                if notify.code == 0xffff_fd29 {
                    if let Some(state) = state_of(window) {
                        if let Some(arrow) = state
                            .controls
                            .iter()
                            .copied()
                            .find(|control| control.hwnd as isize == notify.hwnd_from)
                        {
                            if let Some(field) = state.form.field_at(arrow.field) {
                                if let Some(spin) = field.spin {
                                    if let Some(buddy) =
                                        state.controls.iter().copied().find(|control| {
                                            control.field == arrow.field
                                                && control.hwnd != arrow.hwnd
                                        })
                                    {
                                        let text = spin
                                            .stepped(read_edit(buddy.hwnd).as_str(), notify.delta);
                                        let current = pdftouch_ui::dialogform::number_of(
                                            read_edit(buddy.hwnd).as_str(),
                                        )
                                        .unwrap_or(spin.min);
                                        let _bounded = dialogkinds::spin_step(
                                            current,
                                            notify.delta,
                                            spin.min,
                                            spin.max,
                                            spin.step,
                                        );
                                        let wide = wide(&text);
                                        // SAFETY: the edit buddy is live; WM_SETTEXT receives a terminated UTF-16 string.
                                        unsafe {
                                            SendMessageW(
                                                buddy.hwnd,
                                                0x000c,
                                                0,
                                                wide.as_ptr() as isize,
                                            )
                                        };
                                        // SAFETY: the controller pointer remains valid while the dialog is open.
                                        let controller = unsafe { &mut *state.controller };
                                        dialogform::handle(
                                            controller,
                                            FormEvent::Text(field.id, text),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
            1
        }
        0x002b => {
            // SAFETY: WM_DRAWITEM supplies a DRAWITEMSTRUCT pointer for the owner-drawn control.
            if lparam != 0 {
                let draw = unsafe {
                    &*(lparam as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT)
                };
                // SAFETY: hwndItem is the live owner-drawn control named by WM_DRAWITEM.
                let parent = unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::GetParent(draw.hwndItem)
                };
                if let Some(state) = state_of(parent) {
                    if let Some(control) = state
                        .controls
                        .iter()
                        .copied()
                        .find(|item| item.hwnd == draw.hwndItem)
                    {
                        if let Some(field) = state.form.field_at(control.field) {
                            if field.kind == FormKind::Picture {
                                let ground = state
                                    .dark
                                    .as_ref()
                                    .map_or(LIGHT_PICTURE_GROUND, |dark| dark.colours().picture);
                                draw_picture(draw.hDC, draw.rcItem, field.picture.as_ref(), ground);
                            } else if field.kind == FormKind::Color {
                                let rect = draw.rcItem;
                                let rgb = dialogkinds::rgb_to_colorref(field.color);
                                // SAFETY: CreateSolidBrush returns a caller-owned GDI brush.
                                let brush = unsafe {
                                    windows_sys::Win32::Graphics::Gdi::CreateSolidBrush(rgb)
                                };
                                if !brush.is_null() {
                                    // SAFETY: live draw context and brush belong to this paint.
                                    unsafe {
                                        windows_sys::Win32::Graphics::Gdi::FillRect(
                                            draw.hDC, &rect, brush,
                                        );
                                        windows_sys::Win32::Graphics::Gdi::FrameRect(
                                            draw.hDC,
                                            &rect,
                                            windows_sys::Win32::Graphics::Gdi::GetStockObject(0),
                                        );
                                        DeleteObject(brush);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            1
        }
        0x0201 => {
            // SAFETY: the child picture control belongs to the live dialog.
            let parent = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetParent(window) };
            if let Some(state) = state_of(parent) {
                if state.controls.iter().any(|control| control.hwnd == window) {
                    let x = (lparam as i16) as i32;
                    let y = ((lparam >> 16) as i16) as i32;
                    state.picture_drag = Some((window, x, y));
                    // SAFETY: capture is released on mouse-up or capture-changed.
                    unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetCapture(window) };
                }
            }
            0
        }
        0x0200 => {
            // SAFETY: window is the live picture control receiving this message.
            if let Some(state) =
                state_of(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetParent(window) })
            {
                if let Some((picture, last_x, last_y)) = state.picture_drag {
                    if picture == window {
                        let x = (lparam as i16) as i32;
                        let y = ((lparam >> 16) as i16) as i32;
                        let dx = x.saturating_sub(last_x);
                        let dy = y.saturating_sub(last_y);
                        if let Some(control) = state
                            .controls
                            .iter()
                            .copied()
                            .find(|item| item.hwnd == window)
                        {
                            if let Some(field) = state.form.field_at(control.field) {
                                // SAFETY: the controller pointer remains valid while the dialog is open.
                                let controller = unsafe { &mut *state.controller };
                                dialogform::handle(
                                    controller,
                                    FormEvent::Drag(field.id, dx as f32, dy as f32),
                                );
                            }
                        }
                        state.picture_drag = Some((window, x, y));
                    }
                }
            }
            0
        }
        0x0202 => {
            // SAFETY: window is the live picture control receiving this message.
            if let Some(state) =
                state_of(unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetParent(window) })
            {
                state.picture_drag = None;
            }
            // SAFETY: this capture belongs to the picture control.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture() };
            0
        }
        WM_COMMAND => {
            let notification = ((wparam >> 16) & 0xffff) as u32;
            let control_id = (wparam & 0xffff) as i32;
            let state = state_of(window);
            if let Some(state) = state {
                let direct = match control_id {
                    1 => Some(FormEvent::Ok),
                    2 => Some(FormEvent::Cancel),
                    _ => None,
                };
                if let Some(event) = direct {
                    // SAFETY: pointer remains valid for the lifetime of the modal dialog.
                    let controller = unsafe { &mut *state.controller };
                    dialogform::handle(controller, event);
                    state.closed = true;
                    // SAFETY: closing this child dialog is done on the UI thread.
                    unsafe { DestroyWindow(window) };
                }
                let control = state.controls.iter().copied().find(|item| {
                    let id = item.hwnd as isize;
                    id == lparam
                });
                if let Some(control) = control {
                    let event = control_event(state, window, control, notification);
                    if let Some(event) = event {
                        let remakes = event.remakes();
                        let kind = event_kind(&event);
                        // SAFETY: pointer remains valid for the lifetime of the modal dialog.
                        let controller = unsafe { &mut *state.controller };
                        dialogform::handle(controller, event);
                        if remakes || kind == EventKind::Close {
                            state.closed = true;
                            // SAFETY: closing this child dialog is done on the UI thread.
                            unsafe { DestroyWindow(window) };
                        }
                    }
                }
                let _ = control_id;
            }
            0
        }
        WM_DESTROY => {
            if let Some(state) = state_of(window) {
                if !state.font.is_null() {
                    // SAFETY: font was created for this dialog and is no longer attached.
                    unsafe { DeleteObject(state.font) };
                    state.font = null_mut();
                }
                // SAFETY: stale pointer is cleared before the window is destroyed.
                unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
            }
            0
        }
        WM_CLOSE => {
            if let Some(state) = state_of(window) {
                if !state.closed {
                    // The title-bar X counts as Cancel; otherwise the controller still holds
                    // the dialog and `show` would open it again.
                    // SAFETY: pointer remains valid for the lifetime of the modal dialog.
                    let controller = unsafe { &mut *state.controller };
                    dialogform::handle(controller, FormEvent::Cancel);
                }
                state.closed = true;
            }
            // SAFETY: this child dialog belongs to this UI thread and is closed by its owner.
            unsafe { DestroyWindow(window) };
            0
        }
        _ => {
            // SAFETY: unhandled dialog messages belong to the default window procedure.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(
                    window, message, wparam, lparam,
                )
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EventKind {
    Update,
    Close,
}

fn event_kind(event: &FormEvent) -> EventKind {
    match event {
        FormEvent::Ok | FormEvent::Cancel => EventKind::Close,
        _ => EventKind::Update,
    }
}

fn state_of(window: HWND) -> Option<&'static mut DialogState> {
    // SAFETY: GWLP_USERDATA contains the boxed DialogState pointer for this live dialog.
    let pointer = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(window, GWLP_USERDATA)
    };
    if pointer == 0 {
        None
    } else {
        // SAFETY: pointer is valid until WM_DESTROY clears it.
        Some(unsafe { &mut *(pointer as *mut DialogState) })
    }
}

fn read_edit(window: HWND) -> String {
    // SAFETY: GetWindowTextLengthW only reads length from a live edit control.
    let length =
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(window) };
    if length <= 0 {
        return String::new();
    }
    let mut text = vec![0u16; length as usize + 1];
    // SAFETY: text is writable and sized to the returned length plus a terminator.
    let got = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            window,
            text.as_mut_ptr(),
            text.len() as i32,
        )
    };
    if got <= 0 {
        String::new()
    } else {
        String::from_utf16_lossy(text.get(..got as usize).unwrap_or(&[]))
    }
}

fn control_event(
    state: &DialogState,
    _dialog: HWND,
    control: Control,
    notification: u32,
) -> Option<FormEvent> {
    if notification == BN_CLICKED && control.field == usize::MAX {
        return Some(FormEvent::Ok);
    }
    if notification == BN_CLICKED && control.field == usize::MAX - 1 {
        return Some(FormEvent::Cancel);
    }
    let field = state.form.field_at(control.field)?;
    match win_kind(field.kind) {
        WinKind::Edit | WinKind::Password | WinKind::Multiline => {
            if notification == EN_CHANGE {
                Some(FormEvent::Text(field.id, read_edit(control.hwnd)))
            } else {
                None
            }
        }
        WinKind::Choice => {
            if notification == CBN_SELCHANGE {
                // SAFETY: control is a live ComboBox.
                let at = unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                        control.hwnd,
                        CB_GETCURSEL,
                        0,
                        0,
                    )
                };
                if at >= 0 {
                    Some(FormEvent::Select(field.id, at as usize))
                } else {
                    None
                }
            } else {
                None
            }
        }
        WinKind::Check => {
            if notification == BN_CLICKED {
                // SAFETY: control is a live Button.
                let checked = unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                        control.hwnd,
                        windows_sys::Win32::UI::WindowsAndMessaging::BM_GETCHECK,
                        0,
                        0,
                    )
                } != 0;
                Some(FormEvent::Check(field.id, checked))
            } else {
                None
            }
        }
        WinKind::Radio => {
            if notification == BN_CLICKED {
                control.option.map(|at| FormEvent::Select(field.id, at))
            } else {
                None
            }
        }
        WinKind::Button => {
            if notification == BN_CLICKED {
                Some(FormEvent::Press(field.id))
            } else {
                None
            }
        }
        WinKind::Steps => {
            if notification == BN_CLICKED {
                control.option.map(|at| FormEvent::Select(field.id, at))
            } else {
                None
            }
        }
        WinKind::Color => {
            if notification == BN_CLICKED {
                choose_color(control.hwnd, field.color).map(|rgb| FormEvent::Color(field.id, rgb))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn choose_color(owner: HWND, initial: [u8; 3]) -> Option<[u8; 3]> {
    let mut colors = [0u32; 16];
    for (at, preset) in dialogform::PRESETS.iter().enumerate() {
        if let Some(slot) = colors.get_mut(at) {
            *slot = dialogkinds::rgb_to_colorref(*preset);
        }
    }
    let mut chosen = dialogkinds::rgb_to_colorref(initial);
    let mut data = windows_sys::Win32::UI::Controls::Dialogs::CHOOSECOLORW {
        lStructSize: std::mem::size_of::<windows_sys::Win32::UI::Controls::Dialogs::CHOOSECOLORW>()
            as u32,
        hwndOwner: owner,
        hInstance: null_mut(),
        rgbResult: chosen,
        lpCustColors: colors.as_mut_ptr(),
        Flags: 0x00000001 | 0x00000100,
        lCustData: 0,
        lpfnHook: None,
        lpTemplateName: null(),
    };
    // SAFETY: the chooser owns this stack structure only for the duration of the call.
    if unsafe { windows_sys::Win32::UI::Controls::Dialogs::ChooseColorW(&mut data) } == 0 {
        None
    } else {
        chosen = data.rgbResult;
        Some(dialogkinds::colorref_to_rgb(chosen))
    }
}

fn create_font(dpi: u32) -> HFONT {
    let height = -((9 * dpi as i32 + 36) / 72);
    // SAFETY: all arguments are values and the returned font is a GDI object owned here.
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            1,
            0,
            0,
            0,
            0,
            wide("Segoe UI").as_ptr(),
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn create_control(
    parent: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    class: &str,
    text: &str,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Option<HWND> {
    let class = wide(class);
    let text = wide(text);
    // SAFETY: parent and strings live for the call; control is destroyed with the dialog.
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            text.as_ptr(),
            style,
            x,
            y,
            width,
            height,
            parent,
            null_mut(),
            instance,
            null(),
        )
    };
    (!window.is_null()).then_some(window)
}

/// What a button of the unsaved-changes question means: Yes saves, No throws the changes away,
/// anything else (Cancel, the close box) keeps everything as it is.
fn unsaved_answer(button: i32) -> Answer {
    match button {
        IDYES => Answer::Save,
        IDNO => Answer::Discard,
        _ => Answer::Cancel,
    }
}

/// Ask the waiting unsaved-changes question (Close, Close All, Exit, the window's close box)
/// and carry out the answer. A close of the whole window that the answer allows is queued as
/// `WM_CLOSE`. Does nothing when no such question waits.
pub fn ask_unsaved(owner: HWND, controller: &mut Controller) {
    // Only this question is taken; any other waiting dialog stays for `show`.
    if !matches!(controller.dialog, Some(Dialog::Unsaved(_))) {
        return;
    }
    let Some(Dialog::Unsaved(target)) = controller.dialog.take() else {
        return;
    };
    let text = wide(&format!(
        "{}\n\nYes saves, No discards the changes, Cancel keeps the document open.",
        controller.unsaved_question(target)
    ));
    let title = wide(WINDOW_TITLE);
    // SAFETY: owner is the live main window; both strings stay alive until MessageBoxW returns.
    let button = unsafe {
        MessageBoxW(
            owner,
            text.as_ptr(),
            title.as_ptr(),
            MB_YESNOCANCEL | MB_ICONQUESTION,
        )
    };
    controller.answer_unsaved(target, unsaved_answer(button));
    if controller.take_effects().contains(&Effect::CloseWindow) {
        // SAFETY: owner is live; the close is handled after this call returns.
        unsafe { PostMessageW(owner, WM_CLOSE, 0, 0) };
    }
}

pub fn show(
    owner: HWND,
    controller: &mut Controller,
    previews: &mut Previews,
    dpi: u32,
) -> Result<(), String> {
    loop {
        let Some(form) = dialogform::form_of(controller, previews) else {
            return Ok(());
        };
        if show_one(owner, controller, previews, dpi, form)? {
            continue;
        }
        return Ok(());
    }
}

fn show_one(
    owner: HWND,
    controller: &mut Controller,
    _previews: &mut Previews,
    dpi: u32,
    form: Form,
) -> Result<bool, String> {
    let instance = {
        // SAFETY: null module name asks for this process's module handle.
        unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(null()) }
    };
    if instance.is_null() {
        return Err("Could not get the application module for the dialog.".to_owned());
    }
    let plan = layout(&form, dpi);
    let title = wide(&form.title);
    // SAFETY: owner is live and state pointer remains valid until the dialog is destroyed.
    let font = create_font(dpi);
    let mut state = Box::new(DialogState {
        controller: controller as *mut Controller,
        form,
        controls: Vec::new(),
        font,
        closed: false,
        picture_drag: None,
        dark: darkmode::colours(&controller.theme).and_then(darkmode::Brushes::new),
    });
    let state_ptr = (&mut *state as *mut DialogState).cast();
    // SAFETY: class is registered with this state pointer and strings live for the call.
    let window = unsafe {
        CreateWindowExW(
            0,
            wide(DIALOG_CLASS_NAME).as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            0,
            0,
            plan.width,
            plan.height,
            owner,
            null_mut(),
            instance,
            state_ptr,
        )
    };
    if window.is_null() {
        if !font.is_null() {
            // SAFETY: font was created above and is not attached to a live control.
            unsafe { DeleteObject(font) };
        }
        return Err("Could not create the Win32 dialog.".to_owned());
    }
    // SAFETY: a live dialog owns this state pointer until WM_DESTROY.
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, state_ptr as isize) };
    if let Err(error) = build_controls(window, instance, &mut state, dpi, &plan) {
        // SAFETY: the failed dialog and its controls are owned by this call.
        unsafe {
            DestroyWindow(window);
        }
        return Err(error);
    }
    darkmode::apply_frame(window, controller.theme.kind);
    if state.dark.is_some() {
        for control in &state.controls {
            darkmode::theme_control(control.hwnd);
        }
    }
    // SAFETY: window is live and ready for display. The owner is disabled while the dialog is
    // open, so its window procedure cannot reach the controller this dialog borrows.
    unsafe {
        ShowWindow(window, SW_SHOW);
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 0);
    }
    if controller.printing.is_some() {
        // SAFETY: window is live; the timer goes away with the window.
        unsafe { SetTimer(window, PRINT_TIMER, PRINT_TICK_MS, None) };
    }

    let mut message = MSG::default();
    loop {
        // SAFETY: message is a valid output structure.
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result == 0 {
            // SAFETY: WM_QUIT ends the dialog; it is reposted for the main message loop.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 1);
                DestroyWindow(window);
                windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(
                    i32::try_from(message.wParam).unwrap_or(0),
                );
            }
            return Ok(false);
        }
        if result == -1 {
            // SAFETY: modal loop failed; enable the owner again and destroy the dialog.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 1);
                DestroyWindow(window);
            }
            return Err("GetMessageW failed while the dialog was open.".to_owned());
        }
        if message.message == WM_TIMER && message.hwnd == window {
            tick_print(owner, &mut state);
        } else {
            // SAFETY: the window and message belong to this UI thread.
            let handled = unsafe { IsDialogMessageW(window, &message) };
            if handled == 0 {
                // SAFETY: the message belongs to this thread and was retrieved successfully.
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::TranslateMessage(&message);
                    windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW(&message);
                }
            }
        }
        if state.closed {
            break;
        }
    }
    // SAFETY: modal dialog is no longer open; the owner is enabled before the dialog goes, so
    // Windows gives the activation back to it.
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 1);
        if state.closed {
            DestroyWindow(window);
        }
    }
    let remakes = state.closed;
    drop(state);
    Ok(remakes)
}

/// One step of a printing job while its progress window waits: the next sheet goes to the
/// printer and the bar moves. When the job is over the window closes and the status bar says how
/// it ended.
fn tick_print(owner: HWND, state: &mut DialogState) {
    // SAFETY: the controller outlives the dialog, and this runs inside the dialog's modal loop.
    let controller = unsafe { &mut *state.controller };
    let more = controller.step_print();
    let fraction = controller
        .printing
        .as_ref()
        .map(|(_, done, total)| progress_fraction(*done, *total));
    match fraction {
        Some(fraction) if more => set_progress(state, fraction),
        _ => {
            state.closed = true;
            let status = controller.shell.status().to_owned();
            if !status.is_empty() {
                crate::set_status(owner, &status);
            }
        }
    }
}

/// Move the progress bar of the window to `fraction` of the job.
fn set_progress(state: &DialogState, fraction: f32) {
    let position = progress_position(fraction);
    for control in &state.controls {
        let is_bar = state
            .form
            .fields
            .get(control.field)
            .is_some_and(|field| field.kind == FormKind::Progress);
        if is_bar {
            // SAFETY: the control is a live progress bar of this dialog.
            unsafe { SendMessageW(control.hwnd, PBM_SETPOS, position, 0) };
        }
    }
}

/// The share of the sheets printed so far, from zero to one.
fn progress_fraction(done: usize, total: usize) -> f32 {
    done as f32 / total.max(1) as f32
}

/// The bar's position out of 10000 for a fraction of the job.
fn progress_position(fraction: f32) -> usize {
    (fraction.clamp(0.0, 1.0) * 10000.0) as usize
}

#[allow(clippy::collapsible_if)]
fn build_controls(
    window: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    state: &mut DialogState,
    dpi: u32,
    plan: &LayoutPlan,
) -> Result<(), String> {
    let button_height = scale(DIALOG_BUTTON_HEIGHT, dpi);
    let button_width = scale(DIALOG_BUTTON_WIDTH, dpi);
    let margin = scale(DIALOG_MARGIN, dpi);
    let gap = scale(DIALOG_GAP, dpi);
    for placement in &plan.placements {
        let Some(field) = state.form.field_at(placement.field) else {
            continue;
        };
        let kind = win_kind(field.kind);
        match kind {
            WinKind::Static => {
                let style = if field.kind == FormKind::Group {
                    WS_CHILD | WS_VISIBLE | BS_GROUPBOX as u32
                } else {
                    WS_CHILD | WS_VISIBLE
                };
                let text = if field.kind == FormKind::Error {
                    field.text.as_str()
                } else if field.kind == FormKind::Group {
                    field.label.as_str()
                } else {
                    field.text.as_str()
                };
                let class = if field.kind == FormKind::Group {
                    "BUTTON"
                } else {
                    "STATIC"
                };
                let control = create_control(
                    window,
                    instance,
                    class,
                    text,
                    style,
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                );
                if let Some(control) = control {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
            }
            WinKind::Rule => {
                let control = create_control(
                    window,
                    instance,
                    "STATIC",
                    "",
                    WS_CHILD | WS_VISIBLE | 0x0010,
                    placement.x,
                    placement.y,
                    placement.width,
                    scale(2, dpi),
                );
                if let Some(control) = control {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                }
            }
            WinKind::Edit | WinKind::Password => {
                let mut style =
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32;
                if kind == WinKind::Password {
                    style |= ES_PASSWORD as u32;
                }
                // the unit is copied out first: the spin box below borrows the dialog mutably
                let unit = field.suffix.clone();
                let edit = Placement {
                    width: edit_width(field, placement.width, dpi),
                    ..*placement
                };
                let control = create_control(
                    window,
                    instance,
                    "EDIT",
                    &field.text,
                    style,
                    edit.x,
                    edit.y,
                    edit.width,
                    edit.height,
                );
                if let Some(control) = control {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                    if !field.hint.is_empty() {
                        let hint = wide(&field.hint);
                        // SAFETY: EM_SETCUEBANNER copies the terminated UTF-16 text during the call.
                        unsafe { SendMessageW(control, 0x1501, 1, hint.as_ptr() as isize) };
                    }
                    if kind == WinKind::Edit {
                        if let Some(spin) = field.spin {
                            build_spin(window, instance, control, &edit, state, spin);
                        }
                    }
                }
                if !unit.is_empty() {
                    let unit_x = edit.x.saturating_add(edit.width).saturating_add(gap);
                    let unit = create_control(
                        window,
                        instance,
                        "STATIC",
                        &unit,
                        WS_CHILD | WS_VISIBLE,
                        unit_x,
                        placement.y,
                        placement
                            .x
                            .saturating_add(placement.width)
                            .saturating_sub(unit_x),
                        placement.height,
                    );
                    if let Some(unit) = unit {
                        state.controls.push(Control {
                            field: placement.field,
                            option: None,
                            hwnd: unit,
                        });
                        set_font(unit, state.font);
                    }
                }
            }
            WinKind::Multiline => {
                let style = WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WS_BORDER
                    | ES_AUTOHSCROLL as u32
                    | 0x0004
                    | 0x1000
                    | 0x0040;
                let control = create_control(
                    window,
                    instance,
                    "EDIT",
                    &field.text,
                    style,
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                );
                if let Some(control) = control {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
            }
            WinKind::Choice => {
                let control = create_control(
                    window,
                    instance,
                    "COMBOBOX",
                    "",
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | CBS_DROPDOWNLIST as u32,
                    placement.x,
                    placement.y,
                    dialogkinds::box_width(
                        placement.width,
                        field.narrow.then(|| scale(NARROW_WIDTH, dpi)),
                        None,
                        gap,
                    ),
                    placement.height,
                );
                if let Some(control) = control {
                    for option in &field.options {
                        let option = wide(option);
                        // SAFETY: control is live and option remains valid for this call.
                        unsafe { SendMessageW(control, CB_ADDSTRING, 0, option.as_ptr() as isize) };
                    }
                    // SAFETY: control is live and selected is bounded by this call.
                    if field.selected < field.options.len() {
                        unsafe { SendMessageW(control, CB_SETCURSEL, field.selected, 0) };
                    }
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
            }
            WinKind::Check => {
                let control = create_control(
                    window,
                    instance,
                    "BUTTON",
                    &field.label,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                );
                if let Some(control) = control {
                    // SAFETY: control is live.
                    unsafe {
                        SendMessageW(
                            control,
                            windows_sys::Win32::UI::WindowsAndMessaging::BM_SETCHECK,
                            if field.checked { 1 } else { 0 },
                            0,
                        )
                    };
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
            }
            WinKind::Radio => {
                for (index, option) in field.options.iter().enumerate() {
                    let y = placement.y + scale(index as i32 * DIALOG_CONTROL_HEIGHT, dpi);
                    let control = create_control(
                        window,
                        instance,
                        "BUTTON",
                        option,
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTORADIOBUTTON as u32,
                        placement.x,
                        placement.y + y - placement.y,
                        placement.width,
                        scale(DIALOG_CONTROL_HEIGHT, dpi),
                    );
                    if let Some(control) = control {
                        if index == field.selected {
                            // SAFETY: control is live.
                            unsafe {
                                SendMessageW(
                                    control,
                                    windows_sys::Win32::UI::WindowsAndMessaging::BM_SETCHECK,
                                    1,
                                    0,
                                )
                            };
                        }
                        state.controls.push(Control {
                            field: placement.field,
                            option: Some(index),
                            hwnd: control,
                        });
                        set_font(control, state.font);
                    }
                }
            }
            WinKind::Button => {
                let control = create_control(
                    window,
                    instance,
                    "BUTTON",
                    &field.label,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                );
                if let Some(control) = control {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
            }
            WinKind::Pair => {
                let label = create_control(
                    window,
                    instance,
                    "STATIC",
                    &field.label,
                    WS_CHILD | WS_VISIBLE,
                    placement.x,
                    placement.y,
                    placement.width / 2,
                    placement.height,
                );
                let value = create_control(
                    window,
                    instance,
                    "STATIC",
                    &field.text,
                    WS_CHILD | WS_VISIBLE,
                    placement.x + placement.width / 2,
                    placement.y,
                    placement.width / 2,
                    placement.height,
                );
                if let Some(control) = label {
                    set_font(control, state.font);
                }
                if let Some(control) = value {
                    set_font(control, state.font);
                }
            }
            WinKind::Color => {
                let swatch_width = scale(26, dpi);
                let swatch = create_control(
                    window,
                    instance,
                    "BUTTON",
                    &field.label,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0000000b,
                    placement.x,
                    placement.y,
                    placement.width.max(swatch_width),
                    scale(26, dpi),
                );
                if let Some(control) = swatch {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
                let hex = create_control(
                    window,
                    instance,
                    "EDIT",
                    &field.text,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
                    placement.x.saturating_add(swatch_width).saturating_add(gap),
                    placement.y,
                    placement.width.saturating_sub(swatch_width + gap),
                    scale(22, dpi),
                );
                if let Some(control) = hex {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                    set_font(control, state.font);
                }
            }
            WinKind::Picture => {
                let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x0000000D;
                let control = create_control(
                    window,
                    instance,
                    DIALOG_CLASS_NAME,
                    "",
                    style,
                    placement.x,
                    placement.y,
                    placement.width,
                    placement.height,
                );
                if let Some(control) = control {
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                }
            }
            WinKind::Steps => {
                let labels = if field.options.len() >= 4 {
                    field.options.clone()
                } else {
                    vec![
                        "First".to_owned(),
                        "Back".to_owned(),
                        "Next".to_owned(),
                        "Last".to_owned(),
                    ]
                };
                let flags = if field.flags.len() >= 4 {
                    field.flags.clone()
                } else {
                    vec![true, true, true, true]
                };
                let button_width = placement.width / 4;
                for at in 0..4 {
                    let label = labels.get(at).cloned().unwrap_or_else(String::new);
                    let control = create_control(
                        window,
                        instance,
                        "BUTTON",
                        &label,
                        WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                        placement.x + at as i32 * button_width,
                        placement.y,
                        button_width,
                        placement.height,
                    );
                    if let Some(control) = control {
                        // SAFETY: the control is live and flags is capped to four entries.
                        if let Some(enabled) = flags.get(at) {
                            unsafe {
                                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
                                    control,
                                    if *enabled { 1 } else { 0 },
                                );
                            }
                        }
                        state.controls.push(Control {
                            field: placement.field,
                            option: Some(at),
                            hwnd: control,
                        });
                        set_font(control, state.font);
                    }
                }
            }
            WinKind::Progress => {
                let control = create_control(
                    window,
                    instance,
                    "msctls_progress32",
                    &field.text,
                    WS_CHILD | WS_VISIBLE,
                    placement.x,
                    placement.y,
                    placement.width,
                    scale(14, dpi),
                );
                if let Some(control) = control {
                    // SAFETY: PBM_SETRANGE32 and PBM_SETPOS are called on a live progress control.
                    unsafe {
                        SendMessageW(control, 0x0407, 0, 10000);
                        SendMessageW(
                            control,
                            0x0402,
                            (field.fraction.clamp(0.0, 1.0) * 10000.0) as usize,
                            0,
                        );
                    }
                    if let Some(colours) = state.dark.as_ref().map(darkmode::Brushes::colours) {
                        darkmode::paint_progress(control, colours);
                    }
                    state.controls.push(Control {
                        field: placement.field,
                        option: None,
                        hwnd: control,
                    });
                }
            }
        }
    }

    let ok_width = button_width;
    let cancel_width = button_width;
    let y = plan.height - margin - button_height;
    let ok_x = plan.width
        - margin
        - ok_width
        - if form_close(&state.form) {
            0
        } else {
            cancel_width + gap
        };
    if form_close(&state.form) {
        let control = create_control(
            window,
            instance,
            "BUTTON",
            &state.form.ok,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            ok_x,
            y,
            ok_width,
            button_height,
        );
        if let (Some(control), Some(field)) = (control, state.form.fields.first()) {
            state.controls.push(Control {
                field: usize::MAX,
                option: None,
                hwnd: control,
            });
            set_font(control, state.font);
            let _ = field;
        }
    } else {
        let ok_control = create_control(
            window,
            instance,
            "BUTTON",
            &state.form.ok,
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
            ok_x,
            y,
            ok_width,
            button_height,
        );
        let cancel_x = plan.width - margin - cancel_width;
        let cancel_control = create_control(
            window,
            instance,
            "BUTTON",
            "Cancel",
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
            cancel_x,
            y,
            cancel_width,
            button_height,
        );
        if let Some(control) = ok_control {
            state.controls.push(Control {
                field: usize::MAX,
                option: None,
                hwnd: control,
            });
            set_font(control, state.font);
        }
        if let Some(control) = cancel_control {
            state.controls.push(Control {
                field: usize::MAX - 1,
                option: None,
                hwnd: control,
            });
            set_font(control, state.font);
        }
    }
    for control in &state.controls {
        let enabled = match control.field {
            usize::MAX => state.form.ok_enabled,
            index => state.form.field_at(index).is_none_or(|field| field.enabled),
        };
        if !enabled {
            // SAFETY: every control in the list is a live child of this dialog.
            unsafe {
                windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(control.hwnd, 0)
            };
        }
    }
    Ok(())
}

/// The width of a text or number box: capped when `narrow`, and short of the unit after it.
fn edit_width(field: &Field, width: i32, dpi: u32) -> i32 {
    dialogkinds::box_width(
        width,
        field.narrow.then(|| scale(NARROW_WIDTH, dpi)),
        (!field.suffix.is_empty()).then(|| scale(UNIT_WIDTH, dpi)),
        scale(DIALOG_GAP, dpi),
    )
}

fn form_close(form: &Form) -> bool {
    form.close
}

/// The ground of a picture preview without a picture in the light look (COLORREF).
const LIGHT_PICTURE_GROUND: u32 = 0x00f0_f0f0;

/// Draws a picture preview. `ground` fills the area when there is no picture yet.
fn draw_picture(
    hdc: HDC,
    rect: windows_sys::Win32::Foundation::RECT,
    picture: Option<&pdftouch_ui::dialogform::Picture>,
    ground: u32,
) {
    let width = rect.right.saturating_sub(rect.left).max(1);
    let height = rect.bottom.saturating_sub(rect.top).max(1);
    // SAFETY: both device contexts are live while the owner-drawn control is painted.
    let memory = unsafe { CreateCompatibleDC(hdc) };
    if memory.is_null() {
        return;
    }
    // SAFETY: memory DC is live and dimensions are bounded by the control.
    let bitmap = unsafe { CreateCompatibleBitmap(hdc, width, height) };
    if bitmap.is_null() {
        // SAFETY: memory DC was created above and is owned here.
        unsafe { DeleteDC(memory) };
        return;
    }
    // SAFETY: the bitmap is selected into the memory DC while all drawing completes.
    let old = unsafe { SelectObject(memory, bitmap) };
    if let Some(raster) = picture.and_then(|picture| picture.raster.as_ref()) {
        let row = raster.width.saturating_mul(4);
        let mut pixels = vec![0u8; row.saturating_mul(raster.height)];
        for y in 0..raster.height {
            for x in 0..raster.width {
                let source = y
                    .saturating_mul(raster.width)
                    .saturating_add(x)
                    .saturating_mul(3);
                let target = y
                    .saturating_mul(raster.width)
                    .saturating_add(x)
                    .saturating_mul(4);
                if let (Some(rgb), Some(dst)) = (
                    raster.rgb.get(source..source.saturating_add(3)),
                    pixels.get_mut(target..target.saturating_add(4)),
                ) {
                    dst[0] = rgb[2];
                    dst[1] = rgb[1];
                    dst[2] = rgb[0];
                    dst[3] = 255;
                }
            }
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: raster.width as i32,
                biHeight: -(raster.height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: pixels.len() as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD::default()],
        };
        // SAFETY: pixels and bitmap info describe the same bounded raster dimensions.
        unsafe {
            StretchDIBits(
                memory,
                0,
                0,
                width,
                height,
                0,
                0,
                raster.width as i32,
                raster.height as i32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                0x00cc0020,
            );
        }
    } else {
        // SAFETY: CreateSolidBrush returns a caller-owned brush.
        let brush = unsafe { windows_sys::Win32::Graphics::Gdi::CreateSolidBrush(ground) };
        if !brush.is_null() {
            // SAFETY: memory DC and brush are live for this fill.
            unsafe {
                windows_sys::Win32::Graphics::Gdi::FillRect(
                    memory,
                    &windows_sys::Win32::Foundation::RECT {
                        left: 0,
                        top: 0,
                        right: width,
                        bottom: height,
                    },
                    brush,
                );
                DeleteObject(brush);
            }
        }
    }
    // SAFETY: source and destination are live device contexts and bitmap dimensions fit.
    unsafe {
        BitBlt(
            hdc, rect.left, rect.top, width, height, memory, 0, 0, SRCCOPY,
        )
    };
    // SAFETY: restore and delete GDI objects owned by this paint.
    if !old.is_null() {
        unsafe { SelectObject(memory, old) };
    }
    // SAFETY: the bitmap and memory DC were created by this paint and are no longer selected.
    unsafe {
        DeleteObject(bitmap);
        DeleteDC(memory);
    }
}

fn set_font(window: HWND, font: HFONT) {
    if !font.is_null() {
        // SAFETY: font is a live GDI font and window is a live child control.
        unsafe { SendMessageW(window, WM_SETFONT, font as usize, 1) };
    }
}

fn build_spin(
    parent: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    buddy: HWND,
    placement: &Placement,
    state: &mut DialogState,
    spin: pdftouch_ui::dialogform::Spin,
) {
    let arrow_width = scale(18, 96);
    let arrow = create_control(
        parent,
        instance,
        "msctls_updown32",
        "",
        WS_CHILD | WS_VISIBLE | WS_TABSTOP | 0x00000004,
        placement
            .x
            .saturating_add(placement.width.saturating_sub(arrow_width)),
        placement.y,
        arrow_width,
        placement.height,
    );
    if let Some(arrow) = arrow {
        // SAFETY: the live up/down control receives its buddy and integer limits.
        unsafe {
            SendMessageW(arrow, 0x0469, buddy as usize, 0);
            SendMessageW(
                arrow,
                0x046f,
                spin.min.clamp(-100000.0, 100000.0).round() as usize,
                spin.max.clamp(-100000.0, 100000.0).round() as i32 as isize,
            );
        }
        state.controls.push(Control {
            field: placement.field,
            option: None,
            hwnd: arrow,
        });
        set_font(arrow, state.font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdftouch_ui::dialogform::{Field, Kind};

    #[test]
    fn layout_scales_and_places_fields() {
        let mut rule = Field::note("");
        rule.kind = Kind::Rule;
        let form = Form {
            title: "Test".to_owned(),
            fields: vec![Field::note("one"), Field::group("Group"), rule],
            side: Vec::new(),
            ok: "OK".to_owned(),
            ok_enabled: true,
            close: false,
            width: 320.0,
        };
        let plan = layout(&form, 192);
        assert_eq!(plan.width, 640);
        assert_eq!(plan.placements.len(), 3);
        assert!(plan.height > plan.placements[2].y);
    }

    #[test]
    fn base_kinds_map_to_native_controls() {
        assert_eq!(win_kind(Kind::Note), WinKind::Static);
        assert_eq!(win_kind(Kind::Error), WinKind::Static);
        assert_eq!(win_kind(Kind::Group), WinKind::Static);
        assert_eq!(win_kind(Kind::Text), WinKind::Edit);
        assert_eq!(win_kind(Kind::Password), WinKind::Password);
        assert_eq!(win_kind(Kind::Choice), WinKind::Choice);
        assert_eq!(win_kind(Kind::Check), WinKind::Check);
        assert_eq!(win_kind(Kind::Radio), WinKind::Radio);
        assert_eq!(win_kind(Kind::Button), WinKind::Button);
        assert_eq!(win_kind(Kind::Pair), WinKind::Pair);
        assert_eq!(win_kind(Kind::Multiline), WinKind::Multiline);
        assert_eq!(win_kind(Kind::Color), WinKind::Color);
        assert_eq!(win_kind(Kind::Picture), WinKind::Picture);
        assert_eq!(win_kind(Kind::Steps), WinKind::Steps);
        assert_eq!(win_kind(Kind::Progress), WinKind::Progress);
    }

    #[test]
    fn side_fields_get_a_separate_right_column() {
        let form = Form {
            title: "Two columns".to_owned(),
            fields: vec![Field::note("left")],
            side: vec![Field::note("right")],
            ok: "OK".to_owned(),
            ok_enabled: true,
            close: false,
            width: 744.0,
        };
        let plan = layout(&form, 96);
        assert_eq!(plan.placements.len(), 2);
        assert!(plan.placements[1].x > plan.placements[0].x);
    }

    #[test]
    fn beside_field_joins_the_row_before_it() {
        let form = Form {
            title: "Row".to_owned(),
            fields: vec![
                Field::note("left"),
                Field {
                    beside: true,
                    ..Field::note("right")
                },
                Field::note("below"),
            ],
            side: Vec::new(),
            ok: "OK".to_owned(),
            ok_enabled: true,
            close: false,
            width: 320.0,
        };
        let plan = layout(&form, 96);
        let (left, right, below) = (plan.placements[0], plan.placements[1], plan.placements[2]);
        assert_eq!(left.y, right.y);
        assert_eq!(left.width, right.width);
        assert!(right.x > left.x + left.width);
        assert!(below.y > left.y);
        assert_eq!(below.x, left.x);
        assert!(below.width > left.width);
    }

    #[test]
    fn beside_as_first_field_keeps_a_full_row() {
        let form = Form {
            title: "First".to_owned(),
            fields: vec![Field {
                beside: true,
                ..Field::note("alone")
            }],
            side: Vec::new(),
            ok: "OK".to_owned(),
            ok_enabled: true,
            close: false,
            width: 320.0,
        };
        let plan = layout(&form, 96);
        assert_eq!(plan.placements[0].x, 18);
        assert!(plan.placements[0].width > 200);
    }

    #[test]
    fn the_unsaved_buttons_map_to_answers() {
        assert_eq!(unsaved_answer(IDYES), Answer::Save);
        assert_eq!(unsaved_answer(IDNO), Answer::Discard);
        assert_eq!(unsaved_answer(2), Answer::Cancel, "Cancel keeps everything");
        assert_eq!(
            unsaved_answer(0),
            Answer::Cancel,
            "a failed box keeps everything"
        );
    }

    #[test]
    fn the_progress_bar_follows_the_sheets_printed() {
        assert_eq!(progress_fraction(0, 4), 0.0);
        assert_eq!(progress_fraction(1, 4), 0.25);
        assert_eq!(
            progress_fraction(3, 0),
            3.0,
            "an empty job does not divide by zero"
        );
        assert_eq!(progress_position(0.25), 2500);
        assert_eq!(progress_position(1.0), 10000);
        assert_eq!(progress_position(7.0), 10000, "a bar never goes past full");
        assert_eq!(progress_position(-1.0), 0, "nor before empty");
    }
}
