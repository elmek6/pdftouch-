//! Win32 form dialog producer.

use std::ptr::{null, null_mut};

use pdftouch_ui::controller::Controller;
use pdftouch_ui::dialogform::{self, Event as FormEvent, Form, Kind as FormKind, Previews};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateFontW, DeleteObject, FW_NORMAL, HFONT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BN_CLICKED, BS_AUTOCHECKBOX, BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON,
    CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST, CreateWindowExW,
    DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, ES_PASSWORD, GWLP_USERDATA, GetMessageW,
    IsDialogMessageW, MSG, SW_SHOW, SendMessageW, SetWindowLongPtrW, ShowWindow, WM_CLOSE,
    WM_COMMAND, WM_DESTROY, WM_SETFONT, WS_BORDER, WS_CAPTION, WS_CHILD, WS_POPUP, WS_SYSMENU,
    WS_TABSTOP, WS_VISIBLE,
};

const DIALOG_CLASS_NAME: &str = "PDFTouchDialog";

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
const DEFAULT_DPI: u32 = 96;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WinKind {
    Static,
    Rule,
    Edit,
    Password,
    Choice,
    Check,
    Radio,
    Button,
    Pair,
    Unsupported,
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
        FormKind::Password => WinKind::Password,
        FormKind::Choice => WinKind::Choice,
        FormKind::Check => WinKind::Check,
        FormKind::Radio => WinKind::Radio,
        FormKind::Button => WinKind::Button,
        FormKind::Pair => WinKind::Pair,
        FormKind::Multiline
        | FormKind::Color
        | FormKind::Picture
        | FormKind::Steps
        | FormKind::Progress => WinKind::Unsupported,
    }
}

fn layout(form: &Form, dpi: u32) -> LayoutPlan {
    let margin = scale(DIALOG_MARGIN, dpi);
    let gap = scale(DIALOG_GAP, dpi);
    let control = scale(DIALOG_CONTROL_HEIGHT, dpi);
    let base_width = scale(form.width as i32, dpi).max(scale(260, dpi));
    let mut y = margin;
    let mut placements = Vec::new();
    for (field_index, field) in form.fields.iter().enumerate() {
        let kind = win_kind(field.kind);
        let height = match kind {
            WinKind::Static if !field.label.is_empty() && field.kind == FormKind::Group => {
                control + gap
            }
            WinKind::Rule => gap,
            WinKind::Pair => control,
            WinKind::Radio => (field.options.len().max(1) as i32).saturating_mul(control),
            _ => control,
        };
        placements.push(Placement {
            x: margin,
            y,
            width: base_width.saturating_sub(margin.saturating_mul(2)),
            height,
            field: field_index,
        });
        y = y.saturating_add(height).saturating_add(gap);
    }
    let bottom = y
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
}

unsafe extern "system" fn dialog_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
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
        WinKind::Edit | WinKind::Password => {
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
        _ => None,
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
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
    // SAFETY: window is live and ready for display. The owner is disabled while the dialog is
    // open, so its window procedure cannot reach the controller this dialog borrows.
    unsafe {
        ShowWindow(window, SW_SHOW);
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(owner, 0);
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
        // SAFETY: the window and message belong to this UI thread.
        let handled = unsafe { IsDialogMessageW(window, &message) };
        if handled == 0 {
            // SAFETY: the message belongs to this thread and was retrieved successfully.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::TranslateMessage(&message);
                windows_sys::Win32::UI::WindowsAndMessaging::DispatchMessageW(&message);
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
                    placement.width,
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
            WinKind::Unsupported => {
                let control = create_control(
                    window,
                    instance,
                    "STATIC",
                    "(not yet supported)",
                    WS_CHILD | WS_VISIBLE,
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
    Ok(())
}

fn form_close(form: &Form) -> bool {
    form.close
}

fn set_font(window: HWND, font: HFONT) {
    if !font.is_null() {
        // SAFETY: font is a live GDI font and window is a live child control.
        unsafe { SendMessageW(window, WM_SETFONT, font as usize, 1) };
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
        assert_eq!(win_kind(Kind::Multiline), WinKind::Unsupported);
    }
}
