//! A minimal native Win32 window that uses the shared action, menu, and shortcut data.

use std::ffi::c_void;
use std::ptr::{null, null_mut};

mod filedialog;

use pdftouch_ui::action::{Action, Chord, Key};
use pdftouch_ui::controller::{Controller, Effect};
use pdftouch_ui::icons::{self, IconSize};
use pdftouch_ui::menu::{Entry, Menu, Submenu};
use pdftouch_ui::store::Store;
use pdftouch_ui::view::{self, Fit};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateDIBSection, CreateSolidBrush, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    EndPaint, FillRect, InvalidateRect, PAINTSTRUCT, SRCCOPY, SelectObject, StretchDIBits,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::Controls::{
    BTNS_BUTTON, CCS_TOP, ICC_BAR_CLASSES, ILC_COLOR32, INITCOMMONCONTROLSEX, ImageList_Add,
    ImageList_Create, ImageList_Destroy, InitCommonControlsEx, NMTTDISPINFOW, SB_SETTEXTW,
    SBARS_SIZEGRIP, STATUSCLASSNAMEW, TB_ADDBUTTONSW, TB_BUTTONSTRUCTSIZE, TB_ENABLEBUTTON,
    TB_SETBITMAPSIZE, TB_SETBUTTONSIZE, TB_SETIMAGELIST, TBBUTTON, TBSTATE_ENABLED, TBSTYLE_FLAT,
    TBSTYLE_TOOLTIPS, TOOLBARCLASSNAMEW, TTN_GETDISPINFOW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_DELETE, VK_END, VK_ESCAPE, VK_F1, VK_F2, VK_F3, VK_F4, VK_F11,
    VK_HOME, VK_NEXT, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ACCEL, AppendMenuW, CW_USEDEFAULT, CreateAcceleratorTableW, CreateMenu, CreatePopupMenu,
    CreateWindowExW, DefWindowProcW, DestroyAcceleratorTable, DestroyMenu, DestroyWindow,
    DispatchMessageW, DrawMenuBar, EnableMenuItem, FALT, FCONTROL, FSHIFT, FVIRTKEY, GWLP_USERDATA,
    GetClientRect, GetMessageW, GetScrollInfo, GetWindowLongPtrW, HACCEL, HMENU, MF_BYCOMMAND,
    MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, PostQuitMessage,
    RegisterClassExW, SB_BOTTOM, SB_ENDSCROLL, SB_HORZ, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN,
    SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_TOP, SB_VERT, SCROLLINFO, SIF_ALL, SIF_PAGE,
    SIF_POS, SIF_RANGE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetMenu,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TranslateAcceleratorW,
    TranslateMessage, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DPICHANGED, WM_HSCROLL,
    WM_INITMENUPOPUP, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_PAINT, WM_SIZE,
    WM_VSCROLL, WNDCLASSEXW, WS_CHILD, WS_HSCROLL, WS_OVERLAPPEDWINDOW, WS_VISIBLE, WS_VSCROLL,
};

const CLASS_NAME: &str = "PDFTouchWinMain";
const BASE_COMMAND_ID: u32 = 1_000;
const WINDOW_WIDTH: i32 = 1_100;
const WINDOW_HEIGHT: i32 = 760;
const DEFAULT_DPI: u32 = 96;
const MAX_DPI: u32 = 960;
const PAGE_MARGIN: i32 = 24;
const MAX_RENDER_SIDE: usize = 8_192;
const MAX_RENDER_PIXELS: usize = 12_000_000;
const MAX_VIEW_SIDE: i32 = 1_000_000;

type CommandMenuItems = Vec<(HMENU, u32, Action)>;
type ToolbarActions = Vec<(u32, Action)>;

struct AppState {
    controller: Controller,
    actions: Vec<Action>,
    menu: HMENU,
    command_menus: CommandMenuItems,
    accelerators: HACCEL,
    toolbar: HWND,
    status_bar: HWND,
    image_list: windows_sys::Win32::UI::Controls::HIMAGELIST,
    toolbar_actions: ToolbarActions,
    tooltips: Vec<(u32, Vec<u16>)>,
    dpi: u32,
    scroll_x: i32,
    scroll_y: i32,
    fit: Option<Fit>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("PDF Touch+ Win32: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let _com_apartment = filedialog::ComApartment::initialize()?;
    let controls = INITCOMMONCONTROLSEX {
        dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    // SAFETY: controls points to a valid initialization descriptor for the toolbar and status bar.
    if unsafe { InitCommonControlsEx(&controls) } == 0 {
        return Err("InitCommonControlsEx failed.".to_owned());
    }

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
        toolbar: null_mut(),
        status_bar: null_mut(),
        image_list: 0,
        toolbar_actions: Vec::new(),
        tooltips: Vec::new(),
        dpi: DEFAULT_DPI,
        scroll_x: 0,
        scroll_y: 0,
        fit: None,
    });

    // SAFETY: a null module name asks for this process's module handle.
    let instance = unsafe { GetModuleHandleW(null()) };
    if instance.is_null() {
        destroy_resources(&mut state);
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
        destroy_resources(&mut state);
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
            WS_OVERLAPPEDWINDOW | WS_HSCROLL | WS_VSCROLL,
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
        destroy_resources(&mut state);
        return Err("CreateWindowExW failed.".to_owned());
    }
    // SAFETY: window is live and GetDpiForWindow accepts any valid HWND.
    let dpi = unsafe { GetDpiForWindow(window) };
    state.dpi = if dpi == 0 {
        DEFAULT_DPI
    } else {
        bounded_dpi(dpi)
    };
    if let Err(error) = create_child_controls(window, instance, &mut state) {
        // SAFETY: the live top-level window owns any child controls created before the failure.
        unsafe { DestroyWindow(window) };
        destroy_resources(&mut state);
        return Err(error);
    }

    // SAFETY: window is a live top-level window and menu was created by this process.
    if unsafe { SetMenu(window, state.menu) } == 0 {
        // SAFETY: window is live; destroying it also clears the state pointer in WM_NCDESTROY.
        unsafe { DestroyWindow(window) };
        destroy_resources(&mut state);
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
            // SAFETY: the message loop has failed; close the window before releasing its controls.
            unsafe { DestroyWindow(window) };
            destroy_resources(&mut state);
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

    destroy_resources(&mut state);
    Ok(())
}

fn create_child_controls(
    window: HWND,
    instance: windows_sys::Win32::Foundation::HINSTANCE,
    state: &mut AppState,
) -> Result<(), String> {
    let (image_list, toolbar_actions) = create_image_list(&state.actions, state.dpi)?;
    // SAFETY: window is a live parent and the class is registered by InitCommonControlsEx.
    let toolbar = unsafe {
        CreateWindowExW(
            0,
            TOOLBARCLASSNAMEW,
            null(),
            WS_CHILD | WS_VISIBLE | TBSTYLE_FLAT | TBSTYLE_TOOLTIPS | CCS_TOP as u32,
            0,
            0,
            0,
            0,
            window,
            null_mut(),
            instance,
            null(),
        )
    };
    if toolbar.is_null() {
        // SAFETY: the image list was created above and is not attached to any control.
        unsafe { ImageList_Destroy(image_list) };
        return Err("Could not create the toolbar.".to_owned());
    }

    // SAFETY: toolbar is a live common-control toolbar and image_list belongs to this process.
    unsafe {
        SendMessageW(
            toolbar,
            TB_BUTTONSTRUCTSIZE,
            std::mem::size_of::<TBBUTTON>(),
            0,
        );
        SendMessageW(toolbar, TB_SETIMAGELIST, 0, image_list as LPARAM);
    }
    let mut buttons = Vec::with_capacity(toolbar_actions.len());
    for (index, (id, action)) in toolbar_actions.iter().copied().enumerate() {
        let Some(bitmap_index) = i32::try_from(index).ok() else {
            // SAFETY: both controls are children owned by the live window.
            unsafe {
                DestroyWindow(toolbar);
                ImageList_Destroy(image_list);
            }
            return Err("The toolbar has too many icons.".to_owned());
        };
        let Some(command_id) = i32::try_from(id).ok() else {
            // SAFETY: both controls are children owned by the live window.
            unsafe {
                DestroyWindow(toolbar);
                ImageList_Destroy(image_list);
            }
            return Err(format!(
                "Invalid toolbar command id for {}.",
                action.label()
            ));
        };
        buttons.push(TBBUTTON {
            iBitmap: bitmap_index,
            idCommand: command_id,
            fsState: if state.controller.enabled(action) {
                TBSTATE_ENABLED as u8
            } else {
                0
            },
            fsStyle: BTNS_BUTTON as u8,
            bReserved: [0; 6],
            dwData: 0,
            iString: 0,
        });
    }
    if !buttons.is_empty() {
        // SAFETY: buttons is a valid array for the duration of this synchronous message.
        let added = unsafe {
            SendMessageW(
                toolbar,
                TB_ADDBUTTONSW,
                buttons.len(),
                buttons.as_ptr() as LPARAM,
            )
        };
        if added == 0 {
            // SAFETY: both controls are children owned by the live window.
            unsafe {
                DestroyWindow(toolbar);
                ImageList_Destroy(image_list);
            }
            return Err("Could not add toolbar buttons.".to_owned());
        }
    }

    // SAFETY: window is a live parent and the status-bar class is initialized.
    let status_bar = unsafe {
        CreateWindowExW(
            0,
            STATUSCLASSNAMEW,
            null(),
            WS_CHILD | WS_VISIBLE | SBARS_SIZEGRIP,
            0,
            0,
            0,
            0,
            window,
            null_mut(),
            instance,
            null(),
        )
    };
    if status_bar.is_null() {
        // SAFETY: toolbar is a live child and its image list is no longer needed.
        unsafe {
            DestroyWindow(toolbar);
            ImageList_Destroy(image_list);
        }
        return Err("Could not create the status bar.".to_owned());
    }

    state.toolbar = toolbar;
    state.status_bar = status_bar;
    state.image_list = image_list;
    state.toolbar_actions = toolbar_actions;
    state.tooltips = state
        .toolbar_actions
        .iter()
        .map(|(id, action)| (*id, wide(&action.tip())))
        .collect();
    // SAFETY: status_bar is live and SendMessageW copies this text synchronously.
    let ready = wide(state.controller.shell.status());
    unsafe {
        SendMessageW(status_bar, SB_SETTEXTW, 0, ready.as_ptr() as LPARAM);
    }
    layout_controls(window, toolbar, status_bar, state.dpi)?;
    Ok(())
}

fn create_image_list(
    actions: &[Action],
    dpi: u32,
) -> Result<(windows_sys::Win32::UI::Controls::HIMAGELIST, ToolbarActions), String> {
    let mut icons = Vec::new();
    for action in actions.iter().copied() {
        let Some(name) = action.icon() else {
            continue;
        };
        let pixels = icons::load(name, IconSize::Tool)
            .ok_or_else(|| format!("Could not load toolbar icon {name}."))?;
        let id = command_id(actions, action)
            .ok_or_else(|| format!("Missing toolbar command id for {}.", action.label()))?;
        icons.push((id, action, pixels));
    }
    if icons.is_empty() {
        return Err("No toolbar icons are defined.".to_owned());
    }
    let count = i32::try_from(icons.len()).map_err(|_| "Too many toolbar icons.".to_owned())?;
    let side = scaled(IconSize::Tool.pixels(), dpi);
    // SAFETY: dimensions and initial capacity are positive and bounded.
    let image_list = unsafe { ImageList_Create(side, side, ILC_COLOR32, count, 4) };
    if image_list == 0 {
        return Err("Could not create the 32-bit toolbar image list.".to_owned());
    }
    for (_, action, pixels) in &icons {
        let bitmap = match icon_bitmap(pixels, side) {
            Ok(bitmap) => bitmap,
            Err(error) => {
                // SAFETY: image_list is valid and no control owns it yet.
                unsafe { ImageList_Destroy(image_list) };
                return Err(error);
            }
        };
        // SAFETY: bitmap and image_list are valid; the list copies the bitmap pixels.
        let index = unsafe { ImageList_Add(image_list, bitmap, null_mut()) };
        // SAFETY: icon_bitmap created bitmap as a GDI object owned by this call.
        unsafe { DeleteObject(bitmap) };
        if index < 0 {
            // SAFETY: image_list is valid and no control owns it yet.
            unsafe { ImageList_Destroy(image_list) };
            return Err(format!(
                "Could not add the {} toolbar icon.",
                action.label()
            ));
        }
    }
    let toolbar_actions = icons
        .into_iter()
        .map(|(id, action, _)| (id, action))
        .collect();
    Ok((image_list, toolbar_actions))
}

fn icon_bitmap(
    pixels: &icons::Pixels,
    side: i32,
) -> Result<windows_sys::Win32::Graphics::Gdi::HBITMAP, String> {
    let source_len = pixels
        .width
        .checked_mul(pixels.height)
        .and_then(|length| length.checked_mul(4))
        .ok_or_else(|| "Toolbar icon dimensions overflow.".to_owned())?;
    if pixels.width == 0 || pixels.height == 0 || pixels.rgba.len() != source_len || side <= 0 {
        return Err("Toolbar icon data has invalid dimensions.".to_owned());
    }
    let side_usize = usize::try_from(side).map_err(|_| "Invalid toolbar icon size.".to_owned())?;
    let byte_len = side_usize
        .checked_mul(side_usize)
        .and_then(|length| length.checked_mul(4))
        .ok_or_else(|| "Scaled toolbar icon size overflow.".to_owned())?;
    let header = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: side,
        biHeight: -side,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: u32::try_from(byte_len).unwrap_or(u32::MAX),
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let info = BITMAPINFO {
        bmiHeader: header,
        bmiColors: [windows_sys::Win32::Graphics::Gdi::RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }],
    };
    let mut bits = null_mut();
    // SAFETY: info describes a top-down 32-bit DIB; bits is a valid output pointer.
    let bitmap =
        unsafe { CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if bitmap.is_null() || bits.is_null() {
        if !bitmap.is_null() {
            // SAFETY: bitmap was returned by CreateDIBSection.
            unsafe { DeleteObject(bitmap) };
        }
        return Err("Could not allocate a toolbar icon bitmap.".to_owned());
    }
    // SAFETY: bits points to the byte_len bytes allocated by CreateDIBSection above.
    let destination = unsafe { std::slice::from_raw_parts_mut(bits.cast::<u8>(), byte_len) };
    for y in 0..side_usize {
        let source_y = y.saturating_mul(pixels.height) / side_usize;
        for x in 0..side_usize {
            let source_x = x.saturating_mul(pixels.width) / side_usize;
            let source_offset = (source_y * pixels.width + source_x) * 4;
            let Some(source) = pixels.rgba.get(source_offset..source_offset + 4) else {
                // SAFETY: bitmap is a GDI object created above and is not yet attached.
                unsafe { DeleteObject(bitmap) };
                return Err("Toolbar icon pixel data is truncated.".to_owned());
            };
            let destination_offset = (y * side_usize + x) * 4;
            let Some(target) = destination.get_mut(destination_offset..destination_offset + 4)
            else {
                // SAFETY: bitmap is a GDI object created above and is not yet attached.
                unsafe { DeleteObject(bitmap) };
                return Err("Scaled toolbar icon buffer is too small.".to_owned());
            };
            let alpha = u16::from(source[3]);
            target.copy_from_slice(&[
                (u16::from(source[2]) * alpha / 255) as u8,
                (u16::from(source[1]) * alpha / 255) as u8,
                (u16::from(source[0]) * alpha / 255) as u8,
                source[3],
            ]);
        }
    }
    Ok(bitmap)
}

fn layout_controls(window: HWND, toolbar: HWND, status_bar: HWND, dpi: u32) -> Result<(), String> {
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: client is a valid out parameter and window is a live HWND.
    if unsafe { GetClientRect(window, &mut client) } == 0 {
        return Err("GetClientRect failed while laying out the toolbar.".to_owned());
    }
    let width = client.right.saturating_sub(client.left).max(0);
    let height = client.bottom.saturating_sub(client.top).max(0);
    let toolbar_height = scaled(40, dpi);
    let status_height = scaled(22, dpi);
    let flags = SWP_NOZORDER | SWP_NOACTIVATE;
    // SAFETY: both child controls belong to window and remain valid during this call.
    if unsafe { SetWindowPos(toolbar, null_mut(), 0, 0, width, toolbar_height, flags) } == 0 {
        return Err("SetWindowPos failed for the toolbar.".to_owned());
    }
    // SAFETY: both child controls belong to window and remain valid during this call.
    if unsafe {
        SetWindowPos(
            status_bar,
            null_mut(),
            0,
            height.saturating_sub(status_height),
            width,
            status_height.min(height),
            flags,
        )
    } == 0
    {
        return Err("SetWindowPos failed for the status bar.".to_owned());
    }
    // SAFETY: toolbar is live; the packed button dimensions are scaled for the current monitor.
    unsafe {
        SendMessageW(
            toolbar,
            TB_SETBITMAPSIZE,
            0,
            packed_size(
                scaled(IconSize::Tool.pixels(), dpi),
                scaled(IconSize::Tool.pixels(), dpi),
            ),
        );
        SendMessageW(
            toolbar,
            TB_SETBUTTONSIZE,
            0,
            packed_size(scaled(32, dpi), scaled(32, dpi)),
        );
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Viewport {
    width: i32,
    height: i32,
}

struct PageFrame {
    left: i32,
    top: i32,
    width: i32,
    height: i32,
    bitmap: Option<PageBitmap>,
    status: Option<String>,
}

struct PageBitmap {
    data: Vec<u8>,
    width: usize,
    height: usize,
    stride: usize,
}

struct PaintBuffer {
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP,
    previous: windows_sys::Win32::Graphics::Gdi::HGDIOBJ,
}

impl PaintBuffer {
    fn new(
        target: windows_sys::Win32::Graphics::Gdi::HDC,
        width: i32,
        height: i32,
    ) -> Result<Self, String> {
        // SAFETY: target is the live device context returned by BeginPaint.
        let dc = unsafe { CreateCompatibleDC(target) };
        if dc.is_null() {
            return Err("Could not create the page back buffer.".to_owned());
        }
        // SAFETY: target is live and width and height are positive client dimensions.
        let bitmap = unsafe { CreateCompatibleBitmap(target, width, height) };
        if bitmap.is_null() {
            // SAFETY: dc was created above and has no selected bitmap.
            unsafe { DeleteDC(dc) };
            return Err("Could not allocate the page back buffer.".to_owned());
        }
        // SAFETY: bitmap is a GDI bitmap and dc is the compatible memory context above.
        let previous = unsafe { SelectObject(dc, bitmap) };
        if previous.is_null() || previous as isize == -1 {
            // SAFETY: bitmap was created above and selection failed.
            unsafe { DeleteObject(bitmap) };
            // SAFETY: dc was created above and owns no selected bitmap.
            unsafe { DeleteDC(dc) };
            return Err("Could not select the page back buffer.".to_owned());
        }
        Ok(Self {
            dc,
            bitmap,
            previous,
        })
    }
}

impl Drop for PaintBuffer {
    fn drop(&mut self) {
        // SAFETY: restore the original object before deleting the selected bitmap.
        unsafe { SelectObject(self.dc, self.previous) };
        // SAFETY: bitmap is owned by this back buffer and is no longer selected.
        unsafe { DeleteObject(self.bitmap) };
        // SAFETY: dc was created for this back buffer and has no selected owned bitmap now.
        unsafe { DeleteDC(self.dc) };
    }
}

fn viewport(window: HWND, dpi: u32) -> Result<Viewport, String> {
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: client is a valid out parameter and window is a live HWND.
    if unsafe { GetClientRect(window, &mut client) } == 0 {
        return Err("GetClientRect failed while sizing the page area.".to_owned());
    }
    let width = client.right.saturating_sub(client.left).max(0);
    let height = client
        .bottom
        .saturating_sub(client.top)
        .saturating_sub(scaled(40 + 22, dpi))
        .max(0);
    Ok(Viewport { width, height })
}

fn page_size_points(state: &mut AppState) -> Option<(f64, f64)> {
    state.controller.shell.layout().map(|layout| layout.size)
}

fn page_pixel_size(size: (f64, f64), zoom: f64, dpi: u32) -> Option<(i32, i32)> {
    let factor = f64::from(bounded_dpi(dpi)) / 96.0;
    let width = size.0 * zoom * factor;
    let height = size.1 * zoom * factor;
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || width > f64::from(MAX_VIEW_SIDE - PAGE_MARGIN * 2)
        || height > f64::from(MAX_VIEW_SIDE - PAGE_MARGIN * 2)
    {
        return None;
    }
    Some((width.ceil() as i32, height.ceil() as i32))
}

fn content_size(page: (i32, i32)) -> (i32, i32) {
    (
        page.0.saturating_add(PAGE_MARGIN * 2).min(MAX_VIEW_SIDE),
        page.1.saturating_add(PAGE_MARGIN * 2).min(MAX_VIEW_SIDE),
    )
}

fn render_scale(size: (f64, f64), zoom: f64, dpi: u32) -> Option<f64> {
    if !size.0.is_finite() || !size.1.is_finite() || size.0 <= 0.0 || size.1 <= 0.0 {
        return None;
    }
    let base = zoom * f64::from(bounded_dpi(dpi)) / 96.0;
    if !base.is_finite() || base <= 0.0 {
        return None;
    }
    let side_limit = (MAX_RENDER_SIDE as f64 / size.0).min(MAX_RENDER_SIDE as f64 / size.1);
    let area_limit = (MAX_RENDER_PIXELS as f64 / (size.0 * size.1)).sqrt();
    let scale = base.min(side_limit).min(area_limit);
    (scale.is_finite() && scale > 0.0).then_some(scale)
}

fn fit_page(state: &mut AppState, fit: Fit, view: Viewport, dpi: u32) {
    let Some(size) = page_size_points(state) else {
        state.fit = Some(fit);
        return;
    };
    let factor = f64::from(bounded_dpi(dpi)) / 96.0;
    let margin = f64::from(scaled(PAGE_MARGIN as u32, dpi)) * 2.0;
    let room = (
        (f64::from(view.width) - margin).max(1.0) / factor,
        (f64::from(view.height) - margin).max(1.0) / factor,
    );
    if let Some(zoom) = view::zoom_fitting(size, room, fit == Fit::Width) {
        state.controller.shell.set_zoom(zoom);
        state.controller.fitted = Some((fit, zoom));
        if let Some(open) = state.controller.shell.current_mut() {
            open.fitted = true;
        }
    }
    state.fit = Some(fit);
    state.scroll_x = 0;
    state.scroll_y = 0;
}

fn update_scrollbars(window: HWND, state: &mut AppState) -> Result<(), String> {
    let view = viewport(window, state.dpi)?;
    let page = page_size_points(state)
        .and_then(|size| page_pixel_size(size, state.controller.shell.zoom(), state.dpi));
    let content = page.map_or((view.width, view.height), content_size);
    state.scroll_x = state
        .scroll_x
        .clamp(0, content.0.saturating_sub(view.width).max(0));
    state.scroll_y = state
        .scroll_y
        .clamp(0, content.1.saturating_sub(view.height).max(0));

    let horizontal = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: content.0.saturating_sub(1),
        nPage: u32::try_from(view.width.max(0)).unwrap_or(0),
        nPos: state.scroll_x,
        nTrackPos: 0,
    };
    let vertical = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: content.1.saturating_sub(1),
        nPage: u32::try_from(view.height.max(0)).unwrap_or(0),
        nPos: state.scroll_y,
        nTrackPos: 0,
    };
    // SAFETY: both descriptors are valid and window owns standard horizontal and vertical bars.
    unsafe {
        SetScrollInfo(window, SB_HORZ, &horizontal, 1);
        SetScrollInfo(window, SB_VERT, &vertical, 1);
    }
    Ok(())
}

fn update_page_view(
    window: HWND,
    state: &mut AppState,
    requested_fit: Option<Fit>,
) -> Result<(), String> {
    let view = viewport(window, state.dpi)?;
    if let Some(fit) = requested_fit.or(state.fit) {
        fit_page(state, fit, view, state.dpi);
    }
    update_scrollbars(window, state)
}

fn render_frame(state: &mut AppState, window: HWND) -> Result<Option<PageFrame>, String> {
    let view = viewport(window, state.dpi)?;
    let Some(layout) = state.controller.shell.layout() else {
        return Ok(None);
    };
    let size = layout.size;
    let status = layout
        .error
        .map(|error| format!("Page is read-only: {error}"));
    let zoom = state.controller.shell.zoom();
    let Some((width, height)) = page_pixel_size(size, zoom, state.dpi) else {
        return Err("The page dimensions are invalid or too large to display.".to_owned());
    };
    let content = content_size((width, height));
    let margin = scaled(PAGE_MARGIN as u32, state.dpi);
    let left = if content.0 <= view.width {
        (view.width - width) / 2
    } else {
        margin.saturating_sub(state.scroll_x)
    };
    let toolbar_top = scaled(40, state.dpi);
    let top = toolbar_top.saturating_add(if content.1 <= view.height {
        (view.height - height) / 2
    } else {
        margin.saturating_sub(state.scroll_y)
    });
    let bitmap = match render_scale(size, zoom, state.dpi) {
        Some(scale) => state.controller.shell.render(scale),
        None => return Err("The page cannot be rendered at a finite size.".to_owned()),
    };
    let bitmap = bitmap.map(|bitmap| PageBitmap {
        data: bitmap.data,
        width: bitmap.width,
        height: bitmap.height,
        stride: bitmap.stride,
    });
    Ok(Some(PageFrame {
        left,
        top,
        width,
        height,
        bitmap,
        status,
    }))
}

fn scroll_from_message(window: HWND, state: &mut AppState, bar: i32, code: u16) {
    let mut info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_ALL,
        nMin: 0,
        nMax: 0,
        nPage: 0,
        nPos: 0,
        nTrackPos: 0,
    };
    // SAFETY: info is a valid output descriptor and bar selects a standard window scrollbar.
    if unsafe { GetScrollInfo(window, bar, &mut info) } == 0 {
        return;
    }
    let horizontal = bar == SB_HORZ;
    let current = if horizontal {
        state.scroll_x
    } else {
        state.scroll_y
    };
    let line = scaled(48, state.dpi);
    let page = i32::try_from(info.nPage).unwrap_or(i32::MAX);
    let next = match i32::from(code) {
        SB_LINEUP => current.saturating_sub(line),
        SB_LINEDOWN => current.saturating_add(line),
        SB_PAGEUP => current.saturating_sub(page),
        SB_PAGEDOWN => current.saturating_add(page),
        SB_THUMBPOSITION | SB_THUMBTRACK => info.nTrackPos,
        SB_TOP => 0,
        SB_BOTTOM => info.nMax,
        SB_ENDSCROLL => current,
        _ => return,
    };
    let limit = info.nMax.saturating_sub(page.saturating_sub(1)).max(0);
    if horizontal {
        state.scroll_x = next.clamp(0, limit);
    } else {
        state.scroll_y = next.clamp(0, limit);
    }
}

fn paint_page(window: HWND, hdc: windows_sys::Win32::Graphics::Gdi::HDC) -> Result<(), String> {
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: client is a valid out parameter and window is live.
    if unsafe { GetClientRect(window, &mut client) } == 0 {
        return Err("GetClientRect failed while painting the page.".to_owned());
    }
    let width = client.right.saturating_sub(client.left).max(0);
    let height = client.bottom.saturating_sub(client.top).max(0);
    if width == 0 || height == 0 {
        return Ok(());
    }
    let buffer = PaintBuffer::new(hdc, width, height)?;
    // SAFETY: CreateSolidBrush has no pointer arguments and returns a caller-owned brush.
    let background = unsafe { CreateSolidBrush(0x00F0_F0F0) };
    if background.is_null() {
        return Err("Could not create the page-area background brush.".to_owned());
    }
    // SAFETY: client and background are valid for this synchronous GDI call.
    if unsafe { FillRect(buffer.dc, &client, background) } == 0 {
        // SAFETY: background is a GDI brush created above and is no longer in use.
        unsafe { DeleteObject(background) };
        return Err("Could not clear the page back buffer.".to_owned());
    }
    // SAFETY: background is a GDI brush created above and is no longer in use.
    unsafe { DeleteObject(background) };

    let frame = with_state(window, |state| render_frame(state, window))
        .ok_or_else(|| "The page window state is unavailable.".to_owned())??;
    if let Some(frame) = frame {
        if let Some(status) = frame.status.as_deref() {
            set_status(window, status);
        }
        let page_rect = RECT {
            left: frame.left,
            top: frame.top,
            right: frame.left.saturating_add(frame.width),
            bottom: frame.top.saturating_add(frame.height),
        };
        // SAFETY: CreateSolidBrush has no pointer arguments and returns a caller-owned brush.
        let white = unsafe { CreateSolidBrush(0x00FF_FFFF) };
        if white.is_null() {
            return Err("Could not create the page background brush.".to_owned());
        }
        // SAFETY: page_rect and white are valid for this synchronous GDI call.
        if unsafe { FillRect(buffer.dc, &page_rect, white) } == 0 {
            // SAFETY: white is a GDI brush created above and is no longer in use.
            unsafe { DeleteObject(white) };
            return Err("Could not clear the page background.".to_owned());
        }
        // SAFETY: white is a GDI brush created above and is no longer in use.
        unsafe { DeleteObject(white) };

        if let Some(bitmap) = frame.bitmap.as_ref() {
            draw_bitmap(buffer.dc, &frame, bitmap)?;
        }
    }
    // SAFETY: both device contexts and their client-sized regions are live for this copy.
    if unsafe { BitBlt(hdc, 0, 0, width, height, buffer.dc, 0, 0, SRCCOPY) } == 0 {
        return Err("Could not present the rendered page.".to_owned());
    }
    Ok(())
}

fn draw_bitmap(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    frame: &PageFrame,
    bitmap: &PageBitmap,
) -> Result<(), String> {
    let pixel_count = bitmap
        .width
        .checked_mul(bitmap.height)
        .ok_or_else(|| "Rendered page dimensions overflow.".to_owned())?;
    let source_row = bitmap
        .width
        .checked_mul(3)
        .ok_or_else(|| "Rendered page row size overflow.".to_owned())?;
    let source_len = bitmap
        .stride
        .checked_mul(bitmap.height)
        .ok_or_else(|| "Rendered page buffer size overflow.".to_owned())?;
    let output_len = pixel_count
        .checked_mul(4)
        .ok_or_else(|| "Rendered page display buffer size overflow.".to_owned())?;
    if bitmap.width == 0
        || bitmap.height == 0
        || bitmap.width > MAX_RENDER_SIDE
        || bitmap.height > MAX_RENDER_SIDE
        || pixel_count > MAX_RENDER_PIXELS
        || bitmap.stride < source_row
        || bitmap.data.len() < source_len
        || output_len > MAX_RENDER_PIXELS * 4
    {
        return Err("PDFium returned a page bitmap with invalid dimensions.".to_owned());
    }
    let width =
        i32::try_from(bitmap.width).map_err(|_| "Rendered page width is too large.".to_owned())?;
    let height = i32::try_from(bitmap.height)
        .map_err(|_| "Rendered page height is too large.".to_owned())?;
    let image_size = u32::try_from(output_len)
        .map_err(|_| "Rendered page bitmap is too large for Windows.".to_owned())?;
    let mut pixels = vec![0_u8; output_len];
    for y in 0..bitmap.height {
        for x in 0..bitmap.width {
            let source_offset = y * bitmap.stride + x * 3;
            let target_offset = (y * bitmap.width + x) * 4;
            let Some(source) = bitmap.data.get(source_offset..source_offset + 3) else {
                return Err("PDFium returned incomplete page pixels.".to_owned());
            };
            let Some(target) = pixels.get_mut(target_offset..target_offset + 4) else {
                return Err("The page display buffer is incomplete.".to_owned());
            };
            target.copy_from_slice(&[source[2], source[1], source[0], 0]);
        }
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: image_size,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [windows_sys::Win32::Graphics::Gdi::RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }],
    };
    // SAFETY: pixels and info describe a valid top-down 32-bit DIB for this GDI call.
    let result = unsafe {
        StretchDIBits(
            hdc,
            frame.left,
            frame.top,
            frame.width,
            frame.height,
            0,
            0,
            width,
            height,
            pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    if result == -1 {
        return Err("Windows could not draw the rendered PDF page.".to_owned());
    }
    Ok(())
}

fn set_status(window: HWND, text: &str) {
    let status_bar = with_state(window, |state| state.status_bar).unwrap_or(null_mut());
    if status_bar.is_null() {
        return;
    }
    let text = wide(text);
    // SAFETY: status_bar is live and SendMessageW copies the UTF-16 text synchronously.
    unsafe { SendMessageW(status_bar, SB_SETTEXTW, 0, text.as_ptr() as LPARAM) };
}

fn scaled(logical: u32, dpi: u32) -> i32 {
    let value = u64::from(logical)
        .saturating_mul(u64::from(bounded_dpi(dpi)))
        .saturating_add(48)
        / 96;
    i32::try_from(value.clamp(1, 32_767)).unwrap_or(32_767)
}

fn bounded_dpi(dpi: u32) -> u32 {
    dpi.clamp(48, MAX_DPI)
}

fn packed_size(width: i32, height: i32) -> LPARAM {
    let width = u32::try_from(width.clamp(1, 32_767)).unwrap_or(32_767);
    let height = u32::try_from(height.clamp(1, 32_767)).unwrap_or(32_767);
    ((height << 16) | width) as LPARAM
}

fn update_toolbar(toolbar: HWND, enabled: &[(u32, bool)]) {
    if toolbar.is_null() {
        return;
    }
    for (id, is_enabled) in enabled {
        // SAFETY: toolbar and command identifiers were created together for this window.
        unsafe {
            SendMessageW(
                toolbar,
                TB_ENABLEBUTTON,
                usize::try_from(*id).unwrap_or(0),
                if *is_enabled { 1 } else { 0 },
            );
        }
    }
}

fn destroy_resources(state: &mut AppState) {
    if state.image_list != 0 {
        // SAFETY: the window and its child controls have already been destroyed or never created.
        unsafe { ImageList_Destroy(state.image_list) };
        state.image_list = 0;
    }
    if !state.menu.is_null() {
        // SAFETY: menu is owned by this process and no longer attached to a live window.
        unsafe { DestroyMenu(state.menu) };
        state.menu = null_mut();
    }
    if !state.accelerators.is_null() {
        // SAFETY: accelerator table is owned by this process and the message loop has ended.
        unsafe { DestroyAcceleratorTable(state.accelerators) };
        state.accelerators = null_mut();
    }
}

fn perform_action(window: HWND, state: &mut AppState, action: Action) -> bool {
    let before = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    state.controller.perform(action);
    let effects = state.controller.take_effects();
    complete_action(window, state, action, before, effects)
}

fn open_selected_files(window: HWND, state: &mut AppState, files: Vec<std::path::PathBuf>) -> bool {
    let before = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    state.controller.open_files(files);
    let effects = state.controller.take_effects();
    complete_action(window, state, Action::Open, before, effects)
}

fn complete_action(
    window: HWND,
    state: &mut AppState,
    action: Action,
    before: Option<(u64, usize)>,
    effects: Vec<Effect>,
) -> bool {
    let mut requested_fit = effects.iter().find_map(|effect| match effect {
        Effect::Fit(fit) => Some(*fit),
        _ => None,
    });
    let requested_close = effects.contains(&Effect::CloseWindow);
    let after = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    if before != after {
        state.scroll_x = 0;
        state.scroll_y = 0;
    }
    if state
        .controller
        .shell
        .current()
        .is_some_and(|open| !open.fitted)
    {
        requested_fit.get_or_insert(Fit::Page);
    }
    if matches!(
        action,
        Action::ZoomIn | Action::ZoomOut | Action::ActualSize
    ) {
        state.fit = None;
        state.controller.fitted = None;
    }
    if let Some(fit) = requested_fit {
        state.fit = Some(fit);
    }

    if let Some(title) = state.controller.new_title() {
        let title = wide(&title);
        // SAFETY: window is live and SetWindowTextW reads the string synchronously.
        unsafe { SetWindowTextW(window, title.as_ptr()) };
    }
    let status = state.controller.shell.status().to_owned();
    set_status_bar(
        state.status_bar,
        if status.is_empty() { "Ready" } else { &status },
    );
    if let Err(error) = update_page_view(window, state, requested_fit) {
        eprintln!("PDF Touch+ Win32: {error}");
        set_status_bar(state.status_bar, &error);
    }
    let enabled = state
        .toolbar_actions
        .iter()
        .map(|(id, action)| (*id, state.controller.enabled(*action)))
        .collect::<Vec<_>>();
    update_toolbar(state.toolbar, &enabled);
    // SAFETY: window is live and the whole client area is to be painted again.
    unsafe { InvalidateRect(window, null(), 1) };
    requested_close && !state.controller.close_requested()
}

fn set_status_bar(status_bar: HWND, text: &str) {
    if status_bar.is_null() {
        return;
    }
    let text = wide(text);
    // SAFETY: status_bar is live and SendMessageW copies the UTF-16 text synchronously.
    unsafe { SendMessageW(status_bar, SB_SETTEXTW, 0, text.as_ptr() as LPARAM) };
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
            if let Some((menu_items, toolbar, toolbar_items)) = with_state(window, |state| {
                let menu_items = state
                    .command_menus
                    .iter()
                    .map(|(menu, id, action)| (*menu, *id, state.controller.enabled(*action)))
                    .collect::<Vec<_>>();
                let toolbar_items = state
                    .toolbar_actions
                    .iter()
                    .map(|(id, action)| (*id, state.controller.enabled(*action)))
                    .collect::<Vec<_>>();
                (menu_items, state.toolbar, toolbar_items)
            }) {
                for (menu, id, is_enabled) in menu_items {
                    // SAFETY: menu and command identifier refer to an item created for this window.
                    unsafe {
                        EnableMenuItem(
                            menu,
                            id,
                            MF_BYCOMMAND | if is_enabled { 0 } else { MF_GRAYED },
                        );
                    }
                }
                update_toolbar(toolbar, &toolbar_items);
                // SAFETY: window's menu has just had its state updated.
                unsafe { DrawMenuBar(window) };
            }
            // SAFETY: default processing handles the native popup-menu lifecycle.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_NOTIFY => {
            if lparam != 0 {
                // SAFETY: WM_NOTIFY passes a valid NMHDR pointer in lparam.
                let header =
                    unsafe { &*(lparam as *const windows_sys::Win32::UI::Controls::NMHDR) };
                if header.code == TTN_GETDISPINFOW {
                    let id = u32::try_from(header.idFrom).ok();
                    let supplied = with_state(window, |state| {
                        let Some(id) = id else {
                            return false;
                        };
                        let Some((_, text)) = state
                            .tooltips
                            .iter()
                            .find(|(candidate, _)| *candidate == id)
                        else {
                            return false;
                        };
                        // SAFETY: the toolbar's notification points to a live tooltip structure.
                        let info = unsafe { &mut *(lparam as *mut NMTTDISPINFOW) };
                        info.lpszText = text.as_ptr() as *mut u16;
                        true
                    })
                    .unwrap_or(false);
                    if supplied {
                        return 0;
                    }
                }
            }
            // SAFETY: other notifications are delegated to the standard window procedure.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_COMMAND => {
            let command = (wparam & 0xFFFF) as u32;
            let action = with_state(window, |state| {
                let action = action_for_id(&state.actions, command)?;
                state.controller.enabled(action).then_some(action)
            })
            .flatten();
            let close = match action {
                Some(Action::Open) => filedialog::WinFileDialogs::new(window)
                    .open_documents()
                    .and_then(|files| {
                        with_state(window, |state| open_selected_files(window, state, files))
                    })
                    .unwrap_or(false),
                Some(action) => with_state(window, |state| perform_action(window, state, action))
                    .unwrap_or(false),
                None => false,
            };
            if close {
                // SAFETY: queue a close after the controller borrow has ended.
                unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
            }
            0
        }
        WM_SIZE => {
            if let Some(Err(error)) = with_state(window, |state| {
                if state.toolbar.is_null() || state.status_bar.is_null() {
                    return Ok(());
                }
                layout_controls(window, state.toolbar, state.status_bar, state.dpi)?;
                update_page_view(window, state, None)
            }) {
                eprintln!("PDF Touch+ Win32: {error}");
                set_status(window, &error);
            }
            // SAFETY: window is live and its client dimensions have changed.
            unsafe { InvalidateRect(window, null(), 1) };
            0
        }
        WM_HSCROLL | WM_VSCROLL => {
            let bar = if message == WM_HSCROLL {
                SB_HORZ
            } else {
                SB_VERT
            };
            let code = (wparam & 0xFFFF) as u16;
            if let Some(Err(error)) = with_state(window, |state| {
                scroll_from_message(window, state, bar, code);
                update_scrollbars(window, state)
            }) {
                eprintln!("PDF Touch+ Win32: {error}");
            }
            // SAFETY: window is live and the scroll position changed.
            unsafe { InvalidateRect(window, null(), 1) };
            0
        }
        WM_MOUSEWHEEL => {
            let delta = i32::from(((wparam >> 16) & 0xFFFF) as u16 as i16) / 120;
            if delta != 0 {
                // SAFETY: GetKeyState reads the current state of a virtual key on this UI thread.
                let control = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
                if let Some(Err(error)) = with_state(window, |state| {
                    if control {
                        let zoom = view::zoom_stepped(state.controller.shell.zoom(), delta);
                        state.controller.shell.set_zoom(zoom);
                        state.fit = None;
                        state.controller.fitted = None;
                    } else {
                        state.scroll_y = state
                            .scroll_y
                            .saturating_sub(delta.saturating_mul(scaled(48, state.dpi)));
                    }
                    update_page_view(window, state, None)
                }) {
                    eprintln!("PDF Touch+ Win32: {error}");
                    set_status(window, &error);
                }
                // SAFETY: window is live and the zoom or scroll position changed.
                unsafe { InvalidateRect(window, null(), 1) };
            }
            0
        }
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            // SAFETY: paint is a valid out parameter and window is in its paint cycle.
            let hdc = unsafe { BeginPaint(window, &mut paint) };
            if hdc.is_null() {
                return 0;
            }
            if let Err(error) = paint_page(window, hdc) {
                eprintln!("PDF Touch+ Win32: {error}");
                set_status(window, &error);
            }
            // SAFETY: BeginPaint succeeded for this window and paint descriptor.
            unsafe { EndPaint(window, &paint) };
            0
        }
        WM_DPICHANGED => {
            let dpi = bounded_dpi(u32::try_from(wparam & 0xFFFF).unwrap_or(DEFAULT_DPI));
            if let Some((actions, toolbar, old_image_list)) = with_state(window, |state| {
                state.dpi = dpi;
                (state.actions.clone(), state.toolbar, state.image_list)
            }) {
                match create_image_list(&actions, dpi) {
                    Ok((image_list, _)) => {
                        // SAFETY: toolbar and image list are live and owned by this process.
                        unsafe {
                            SendMessageW(toolbar, TB_SETIMAGELIST, 0, image_list as LPARAM);
                        }
                        if let Some(()) = with_state(window, |state| state.image_list = image_list)
                        {
                            if old_image_list != 0 {
                                // SAFETY: toolbar now uses the replacement image list.
                                unsafe { ImageList_Destroy(old_image_list) };
                            }
                        } else {
                            // SAFETY: the new list was not installed into a live application state.
                            unsafe { ImageList_Destroy(image_list) };
                        }
                    }
                    Err(error) => eprintln!("PDF Touch+ Win32: {error}"),
                }
            }
            if lparam != 0 {
                // SAFETY: WM_DPICHANGED supplies the suggested window bounds in lparam.
                let suggested = unsafe { &*(lparam as *const RECT) };
                // SAFETY: window is live; these bounds are the system's suggested DPI adjustment.
                if unsafe {
                    SetWindowPos(
                        window,
                        null_mut(),
                        suggested.left,
                        suggested.top,
                        suggested.right.saturating_sub(suggested.left),
                        suggested.bottom.saturating_sub(suggested.top),
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                } == 0
                {
                    eprintln!("PDF Touch+ Win32: SetWindowPos failed for WM_DPICHANGED.");
                }
            }
            if let Some(Err(error)) = with_state(window, |state| {
                if state.toolbar.is_null() || state.status_bar.is_null() {
                    return Ok(());
                }
                layout_controls(window, state.toolbar, state.status_bar, state.dpi)?;
                update_page_view(window, state, None)
            }) {
                eprintln!("PDF Touch+ Win32: {error}");
                set_status(window, &error);
            }
            // SAFETY: window is live and its DPI-dependent page area changed.
            unsafe { InvalidateRect(window, null(), 1) };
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

    #[test]
    fn toolbar_dimensions_follow_monitor_dpi() {
        assert_eq!(scaled(24, 96), 24);
        assert_eq!(scaled(24, 144), 36);
        assert_eq!(scaled(22, 120), 28);
        assert_eq!(scaled(24, u32::MAX), 240);
    }

    #[test]
    fn page_view_dimensions_follow_zoom_and_dpi() {
        assert_eq!(page_pixel_size((612.0, 792.0), 1.0, 96), Some((612, 792)));
        assert_eq!(page_pixel_size((612.0, 792.0), 1.0, 144), Some((918, 1188)));
        assert_eq!(content_size((612, 792)), (660, 840));
        assert_eq!(page_pixel_size((f64::INFINITY, 10.0), 1.0, 96), None);
    }

    #[test]
    fn render_scale_caps_hostile_page_bitmaps() {
        let scale = render_scale((100_000.0, 100_000.0), 4.0, 96);
        assert!(scale.is_some_and(|scale| {
            scale.is_finite()
                && 100_000.0 * scale <= MAX_RENDER_SIDE as f64
                && 100_000.0 * 100_000.0 * scale * scale <= MAX_RENDER_PIXELS as f64
        }));
        assert_eq!(render_scale((0.0, 10.0), 1.0, 96), None);
    }
}
