//! A minimal native Win32 window that uses the shared action, menu, and shortcut data.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use pdftouch_ui::action::{Action, Chord, Key};
use pdftouch_ui::controller::{Controller, Effect};
use pdftouch_ui::menu::{Entry, Menu, Submenu};
use pdftouch_ui::store::Store;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_DELETE, VK_END, VK_ESCAPE, VK_F1, VK_F2, VK_F3, VK_F4, VK_F11, VK_HOME, VK_NEXT,
    VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ACCEL, AppendMenuW, CW_USEDEFAULT, CreateAcceleratorTableW, CreateMenu, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyAcceleratorTable, DestroyMenu, DestroyWindow,
    DispatchMessageW, DrawMenuBar, EnableMenuItem, FALT, FCONTROL, FSHIFT, FVIRTKEY, GWLP_USERDATA,
    GetMessageW, GetWindowLongPtrW, HACCEL, HMENU, MF_BYCOMMAND, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, PostMessageW, PostQuitMessage, RegisterClassExW, SW_SHOW, SetMenu,
    SetWindowLongPtrW, ShowWindow, TranslateAcceleratorW, TranslateMessage, WM_CLOSE, WM_COMMAND,
    WM_DESTROY, WM_INITMENUPOPUP, WM_NCCREATE, WM_NCDESTROY, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};

const CLASS_NAME: &str = "PDFTouchWinMain";
const BASE_COMMAND_ID: u32 = 1_000;
const WINDOW_WIDTH: i32 = 1_100;
const WINDOW_HEIGHT: i32 = 760;

type CommandMenuItems = Vec<(HMENU, u32, Action)>;

struct AppState {
    controller: Controller,
    actions: Vec<Action>,
    menu: HMENU,
    command_menus: CommandMenuItems,
    accelerators: HACCEL,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("PDF Touch+ Win32: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let actions = Action::all();
    let (menu, command_menus) = build_menu(&actions)?;
    let accelerators = match build_accelerators(&actions) {
        Ok(table) => table,
        Err(error) => {
            // SAFETY: menu is a valid, unattached menu owned by this process.
            unsafe { DestroyMenu(menu) };
            return Err(error);
        }
    };
    let mut state = Box::new(AppState {
        controller: Controller::new(Store::in_memory()),
        actions,
        menu,
        command_menus,
        accelerators,
    });

    // SAFETY: a null module name asks for this process's module handle.
    let instance = unsafe { GetModuleHandleW(null()) };
    if instance.is_null() {
        // SAFETY: these handles were created successfully and are not attached to a window.
        unsafe {
            DestroyMenu(state.menu);
            DestroyAcceleratorTable(state.accelerators);
        }
        return Err("GetModuleHandleW failed.".to_owned());
    }

    let class_name = wide(CLASS_NAME);
    let window_class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(window_proc),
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
    if unsafe { RegisterClassExW(&window_class) } == 0 {
        // SAFETY: these handles are still owned by this process and are not attached to a window.
        unsafe {
            DestroyMenu(state.menu);
            DestroyAcceleratorTable(state.accelerators);
        }
        return Err("RegisterClassExW failed.".to_owned());
    }

    let title = wide(&state.controller.title);
    let state_pointer = (&mut *state as *mut AppState).cast::<c_void>();
    // SAFETY: the registered class is valid; state_pointer remains stable until the message loop ends.
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            state_pointer,
        )
    };
    if window.is_null() {
        // SAFETY: no window owns these handles when creation fails.
        unsafe {
            DestroyMenu(state.menu);
            DestroyAcceleratorTable(state.accelerators);
        }
        return Err("CreateWindowExW failed.".to_owned());
    }

    // SAFETY: window is a live top-level window and menu was created by this process.
    if unsafe { SetMenu(window, state.menu) } == 0 {
        // SAFETY: window is live; destroying it also clears the state pointer in WM_NCDESTROY.
        unsafe { DestroyWindow(window) };
        // SAFETY: the loop did not take ownership of these handles.
        unsafe {
            DestroyMenu(state.menu);
            DestroyAcceleratorTable(state.accelerators);
        }
        return Err("SetMenu failed.".to_owned());
    }

    // SAFETY: window is live.
    unsafe {
        ShowWindow(window, SW_SHOW);
        DrawMenuBar(window);
    }

    let mut message = MSG::default();
    loop {
        // SAFETY: message is a valid out parameter; a null HWND reads this thread's queue.
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result == 0 {
            break;
        }
        if result == -1 {
            // SAFETY: the window and its resources are no longer in use by the queue loop.
            unsafe {
                DestroyMenu(state.menu);
                DestroyAcceleratorTable(state.accelerators);
            }
            return Err("GetMessageW failed.".to_owned());
        }
        // SAFETY: both handles and the message belong to this UI thread.
        if unsafe { TranslateAcceleratorW(window, state.accelerators, &message) } == 0 {
            // SAFETY: message was retrieved successfully from this thread's queue.
            unsafe {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }

    // SAFETY: the window has been destroyed and no longer uses either handle.
    unsafe {
        DestroyMenu(state.menu);
        DestroyAcceleratorTable(state.accelerators);
    }
    Ok(())
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCCREATE => {
            // SAFETY: WM_NCCREATE supplies a valid CREATESTRUCTW in lparam.
            let create = unsafe {
                &*(lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW)
            };
            // SAFETY: this is the initial state pointer passed to CreateWindowExW.
            unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize) };
            // SAFETY: default processing is required for WM_NCCREATE.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_INITMENUPOPUP => {
            if let Some(enabled) = with_state(window, |state| {
                state
                    .command_menus
                    .iter()
                    .map(|(menu, id, action)| (*menu, *id, state.controller.enabled(*action)))
                    .collect::<Vec<_>>()
            }) {
                for (menu, id, is_enabled) in enabled {
                    // SAFETY: menu and command identifier refer to an item created for this window.
                    unsafe {
                        EnableMenuItem(
                            menu,
                            id,
                            MF_BYCOMMAND | if is_enabled { 0 } else { MF_GRAYED },
                        );
                    }
                }
                // SAFETY: window's menu has just had its state updated.
                unsafe { DrawMenuBar(window) };
            }
            // SAFETY: default processing handles the native popup-menu lifecycle.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_COMMAND => {
            let command = (wparam & 0xFFFF) as u32;
            let close = with_state(window, |state| {
                let Some(action) = action_for_id(&state.actions, command) else {
                    return false;
                };
                if !state.controller.enabled(action) {
                    return false;
                }
                state.controller.perform(action);
                let requested_close = state
                    .controller
                    .take_effects()
                    .contains(&Effect::CloseWindow);
                requested_close && !state.controller.close_requested()
            })
            .unwrap_or(false);
            if close {
                // SAFETY: queue a close after the controller borrow has ended.
                unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
            }
            0
        }
        WM_CLOSE => {
            let blocked =
                with_state(window, |state| state.controller.close_requested()).unwrap_or(false);
            if !blocked {
                // SAFETY: the close check has completed; destruction is deferred until now.
                unsafe { DestroyWindow(window) };
            }
            0
        }
        WM_DESTROY => {
            // SAFETY: this is the UI thread's top-level window teardown.
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_NCDESTROY => {
            // SAFETY: state is owned by run() and outlives the window; clear the stale window slot.
            unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
            // SAFETY: default processing completes the non-client destruction.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        _ => {
            // SAFETY: all unhandled messages are delegated to the standard window procedure.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

fn with_state<R>(window: HWND, callback: impl FnOnce(&mut AppState) -> R) -> Option<R> {
    // SAFETY: window_proc stores this pointer during WM_NCCREATE and clears it at WM_NCDESTROY.
    let pointer = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) as *mut AppState };
    if pointer.is_null() {
        return None;
    }
    // SAFETY: window callbacks and the state are confined to the same UI thread; callbacks below
    // do not synchronously dispatch messages that could alias this mutable borrow.
    Some(callback(unsafe { &mut *pointer }))
}

fn build_menu(actions: &[Action]) -> Result<(HMENU, CommandMenuItems), String> {
    // SAFETY: CreateMenu has no arguments and returns a new menu owned by this process.
    let root = unsafe { CreateMenu() };
    if root.is_null() {
        return Err("CreateMenu failed.".to_owned());
    }
    let mut command_menus = Vec::new();

    for menu in Menu::ALL {
        // SAFETY: CreatePopupMenu returns a new submenu owned by this process.
        let popup = unsafe { CreatePopupMenu() };
        if popup.is_null() {
            // SAFETY: root is a valid, not-yet-attached menu.
            unsafe { DestroyMenu(root) };
            return Err("CreatePopupMenu failed.".to_owned());
        }
        if let Err(error) = append_entries(popup, menu.entries(), actions, &mut command_menus) {
            // SAFETY: both handles are valid menus not yet attached to a window.
            unsafe {
                DestroyMenu(popup);
                DestroyMenu(root);
            }
            return Err(error);
        }

        let title = wide(&format!("&{}", menu.label()));
        // SAFETY: popup is a valid submenu, and AppendMenuW copies the supplied title.
        let appended =
            unsafe { AppendMenuW(root, MF_POPUP | MF_STRING, popup as usize, title.as_ptr()) };
        if appended == 0 {
            // SAFETY: these menu handles have not been transferred to a window.
            unsafe {
                DestroyMenu(popup);
                DestroyMenu(root);
            }
            return Err("AppendMenuW failed for a menu title.".to_owned());
        }
    }
    Ok((root, command_menus))
}

fn append_entries(
    menu: HMENU,
    entries: &[Entry],
    actions: &[Action],
    command_menus: &mut CommandMenuItems,
) -> Result<(), String> {
    for entry in entries {
        match entry {
            Entry::Separator => {
                // SAFETY: menu is a valid popup menu under construction.
                if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                    return Err("AppendMenuW failed for a separator.".to_owned());
                }
            }
            Entry::Command(action) => {
                let Some(id) = command_id(actions, *action) else {
                    return Err(format!("Missing command id for {}.", action.label()));
                };
                let shortcut = action
                    .shortcuts()
                    .first()
                    .map(|chord| chord.label())
                    .unwrap_or_default();
                let suffix = if shortcut.is_empty() {
                    String::new()
                } else {
                    format!("\t{shortcut}")
                };
                let label = wide(&format!("{}{suffix}", action.label()));
                let flags = MF_STRING | if action.ready() { 0 } else { MF_GRAYED };
                // SAFETY: menu is valid, id is a command identifier, and AppendMenuW copies label.
                if unsafe { AppendMenuW(menu, flags, id as usize, label.as_ptr()) } == 0 {
                    return Err(format!("AppendMenuW failed for {}.", action.label()));
                }
                command_menus.push((menu, id, *action));
            }
            Entry::Submenu(submenu) => {
                let popup = append_submenu(*submenu, actions, command_menus)?;
                let label = wide(submenu.label());
                // SAFETY: popup is a valid submenu, and AppendMenuW copies the supplied label.
                if unsafe {
                    AppendMenuW(menu, MF_POPUP | MF_STRING, popup as usize, label.as_ptr())
                } == 0
                {
                    // SAFETY: popup has not been attached to another menu.
                    unsafe { DestroyMenu(popup) };
                    return Err("AppendMenuW failed for a submenu.".to_owned());
                }
            }
        }
    }
    Ok(())
}

fn append_submenu(
    submenu: Submenu,
    actions: &[Action],
    command_menus: &mut CommandMenuItems,
) -> Result<HMENU, String> {
    // SAFETY: CreatePopupMenu returns a new submenu owned by this process.
    let popup = unsafe { CreatePopupMenu() };
    if popup.is_null() {
        return Err("CreatePopupMenu failed.".to_owned());
    }
    if let Err(error) = append_entries(popup, submenu.entries(), actions, command_menus) {
        // SAFETY: popup is a valid menu not yet attached to another menu.
        unsafe { DestroyMenu(popup) };
        return Err(error);
    }
    Ok(popup)
}

fn build_accelerators(actions: &[Action]) -> Result<HACCEL, String> {
    let mut entries = Vec::new();
    for action in actions {
        let Some(id) = command_id(actions, *action).and_then(|id| u16::try_from(id).ok()) else {
            return Err(format!("Invalid accelerator id for {}.", action.label()));
        };
        for chord in action.shortcuts() {
            if let Some(accelerator) = accelerator(*chord, id) {
                entries.push(accelerator);
                if chord.key == Key::Plus && !chord.shift {
                    let mut shifted = accelerator;
                    shifted.fVirt |= FSHIFT;
                    entries.push(shifted);
                }
            }
        }
    }
    if entries.is_empty() {
        return Err("No keyboard shortcuts are defined.".to_owned());
    }
    // SAFETY: entries remain alive for the duration of the call and contain valid virtual keys.
    let table = unsafe { CreateAcceleratorTableW(entries.as_ptr(), entries.len() as i32) };
    if table.is_null() {
        return Err("CreateAcceleratorTableW failed.".to_owned());
    }
    Ok(table)
}

fn accelerator(chord: Chord, command: u16) -> Option<ACCEL> {
    let key = virtual_key(chord.key)?;
    let mut flags = FVIRTKEY;
    if chord.ctrl {
        flags |= FCONTROL;
    }
    if chord.shift {
        flags |= FSHIFT;
    }
    if chord.alt {
        flags |= FALT;
    }
    Some(ACCEL {
        fVirt: flags,
        key,
        cmd: command,
    })
}

fn virtual_key(key: Key) -> Option<u16> {
    Some(match key {
        Key::A => b'A' as u16,
        Key::C => b'C' as u16,
        Key::D => b'D' as u16,
        Key::E => b'E' as u16,
        Key::F => b'F' as u16,
        Key::G => b'G' as u16,
        Key::I => b'I' as u16,
        Key::K => b'K' as u16,
        Key::L => b'L' as u16,
        Key::M => b'M' as u16,
        Key::N => b'N' as u16,
        Key::O => b'O' as u16,
        Key::P => b'P' as u16,
        Key::Q => b'Q' as u16,
        Key::R => b'R' as u16,
        Key::S => b'S' as u16,
        Key::T => b'T' as u16,
        Key::V => b'V' as u16,
        Key::W => b'W' as u16,
        Key::X => b'X' as u16,
        Key::Y => b'Y' as u16,
        Key::Z => b'Z' as u16,
        Key::Num0 => b'0' as u16,
        Key::Num1 => b'1' as u16,
        Key::Num2 => b'2' as u16,
        Key::Plus => VK_OEM_PLUS,
        Key::Minus => VK_OEM_MINUS,
        Key::Delete => VK_DELETE,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::Tab => VK_TAB,
        Key::Escape => VK_ESCAPE,
        Key::F1 => VK_F1,
        Key::F2 => VK_F2,
        Key::F3 => VK_F3,
        Key::F4 => VK_F4,
        Key::F11 => VK_F11,
    })
}

fn command_id(actions: &[Action], action: Action) -> Option<u32> {
    actions
        .iter()
        .position(|candidate| *candidate == action)
        .and_then(|index| u32::try_from(index).ok())
        .and_then(|index| BASE_COMMAND_ID.checked_add(index))
}

fn action_for_id(actions: &[Action], id: u32) -> Option<Action> {
    let index = usize::try_from(id.checked_sub(BASE_COMMAND_ID)?).ok()?;
    actions.get(index).copied()
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_ids_round_trip_for_each_menu_action() {
        let actions = Action::all();
        for action in actions.iter().copied() {
            let id = command_id(&actions, action);
            assert_eq!(id.and_then(|id| action_for_id(&actions, id)), Some(action));
        }
        assert_eq!(action_for_id(&actions, BASE_COMMAND_ID - 1), None);
    }

    #[test]
    fn shortcuts_preserve_virtual_keys_and_modifiers() {
        let chord = Chord::ctrl(Key::O);
        let accel = accelerator(chord, 7);
        assert!(accel.is_some_and(|accel| {
            accel.key == b'O' as u16 && accel.fVirt & FCONTROL != 0 && accel.cmd == 7
        }));
        assert_eq!(virtual_key(Key::Tab), Some(VK_TAB));
        assert_eq!(virtual_key(Key::Plus), Some(VK_OEM_PLUS));
    }
}
