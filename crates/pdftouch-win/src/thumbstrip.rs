//! The page thumbnail strip: a child window at the right edge of the page area that shows a small
//! picture of every page with its number under it. The current page is framed; a click goes to
//! that page. What a thumbnail is drawn from (its document and `page_version`, Invariant 4) is kept
//! by `StripState` in `pdftouch-ui`, which draws a few pictures a frame; this module does the
//! window, the cells on the screen and the pixels. The arithmetic (which cell a click is in, the
//! scroll limits, the pixels' layout) is plain functions so that it is tested without a window.

use std::ptr::{null, null_mut};

use pdftouch_ui::panelstate::{PER_FRAME, StripState};
use pdftouch_ui::printjob::Raster;
use pdftouch_ui::thumbs;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER,
    DT_SINGLELINE, DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, HDC,
    InvalidateRect, PAINTSTRUCT, RGBQUAD, SRCCOPY, SetBkMode, SetTextColor, StretchDIBits,
    TRANSPARENT,
};
use windows_sys::Win32::UI::Controls::SetScrollInfo;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetParent, GetScrollInfo, RegisterClassExW,
    SB_BOTTOM, SB_LINEDOWN, SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK,
    SB_TOP, SB_VERT, SCROLLINFO, SIF_ALL, SIF_PAGE, SIF_POS, SIF_RANGE, SW_HIDE, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WM_LBUTTONDOWN, WM_MOUSEWHEEL,
    WM_PAINT, WM_VSCROLL, WNDCLASSEXW, WS_CHILD, WS_VSCROLL,
};

use crate::darkmode::pick;
use crate::{AppState, MAX_RENDER_PIXELS, MAX_RENDER_SIDE, scaled, set_status, wide, with_state};

/// The window class of the strip.
const CLASS_NAME: &str = "PDFTouchWinThumbs";
/// The strip's width in interface pixels (at 96 dpi).
const PANEL_WIDTH: u32 = 120;
/// The page area keeps at least this much width, as the property list leaves it.
const PAGE_AREA_MIN: u32 = 160;
/// Padding above and below a thumbnail's box, in interface pixels.
const CELL_PAD: u32 = 4;
/// Lines the wheel moves per notch.
const WHEEL_LINES: i32 = 3;
/// One notch of the wheel.
const WHEEL_DELTA: i32 = 120;
/// The fill of the current page's cell (0x00BBGGRR).
const CURRENT_FILL: u32 = 0x00F7_EBDD;
/// The frame of the current page's cell.
const CURRENT_FRAME: u32 = 0x00C5_6A1F;
/// The strip's background.
const BACKGROUND: u32 = 0x00F0_F0F0;
/// The divider on the strip's left edge.
const DIVIDER: u32 = 0x00C0_C0C0;

/// The strip's state: its window, the pictures drawn so far and where it is scrolled to (device
/// pixels).
#[derive(Debug)]
pub struct ThumbStrip {
    /// The child window; null until it is created.
    pub window: HWND,
    /// The pictures of the pages, drawn for their `page_version`.
    pub cache: StripState<Picture>,
    /// How far the strip is scrolled down, in device pixels.
    pub scroll: i32,
}

impl ThumbStrip {
    /// A strip with no window and no pictures.
    pub fn new() -> Self {
        Self {
            window: null_mut(),
            cache: StripState::new(),
            scroll: 0,
        }
    }
}

impl Default for ThumbStrip {
    fn default() -> Self {
        Self::new()
    }
}

/// A thumbnail's pixels, four bytes a pixel (blue, green, red, unused), the top row first, ready
/// for a top-down 32-bit device-independent bitmap. An empty picture (zero size) draws nothing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Picture {
    /// The pixels, `width * height * 4` bytes.
    pub pixels: Vec<u8>,
    /// Width in device pixels.
    pub width: i32,
    /// Height in device pixels.
    pub height: i32,
}

impl Picture {
    /// The picture that draws nothing.
    pub fn empty() -> Self {
        Self::default()
    }

    /// The pixels of a rendered page, turned to the order Windows draws. A picture that does not
    /// hold the pixels its size says, or is too large, is `None`.
    pub fn from_raster(raster: &Raster) -> Option<Self> {
        let (width, height) = (raster.width, raster.height);
        if width == 0 || height == 0 || width > MAX_RENDER_SIDE || height > MAX_RENDER_SIDE {
            return None;
        }
        let count = width.checked_mul(height)?;
        if count > MAX_RENDER_PIXELS {
            return None;
        }
        let source = raster.rgb.get(..count.checked_mul(3)?)?;
        let mut pixels = vec![0_u8; count.checked_mul(4)?];
        let (targets, _) = pixels.as_chunks_mut::<4>();
        let (triples, _) = source.as_chunks::<3>();
        for (target, &[red, green, blue]) in targets.iter_mut().zip(triples) {
            *target = [blue, green, red, 0];
        }
        Some(Self {
            pixels,
            width: i32::try_from(width).ok()?,
            height: i32::try_from(height).ok()?,
        })
    }
}

/// The strip's width in device pixels for a page area `client_width` wide; zero while the strip
/// is not shown. A narrow window gives the strip less, but never the page area's minimum.
pub fn panel_width_for(state: &AppState, client_width: i32) -> i32 {
    if !visible(state) {
        return 0;
    }
    scaled(PANEL_WIDTH, state.dpi).min(
        client_width
            .saturating_sub(scaled(PAGE_AREA_MIN, state.dpi))
            .max(0),
    )
}

/// Whether the strip shows: Page Thumbnails is on and a document is open.
pub fn visible(state: &AppState) -> bool {
    state.controller.show_thumbs && state.controller.shell.current().is_some()
}

/// The height of one cell in device pixels: the box, the number and the padding around them.
pub fn row_pixels(dpi: u32) -> i32 {
    scaled(thumbs::row_height().round() as u32, dpi).max(1)
}

/// The cell a click at `y` (client pixels) lands in, when the strip is scrolled `scroll` down.
/// `None` above the first cell or below the last.
pub fn cell_at(y: i32, scroll: i32, row: i32, count: usize) -> Option<usize> {
    if row <= 0 {
        return None;
    }
    let at = i64::from(y) + i64::from(scroll);
    if at < 0 {
        return None;
    }
    let index = usize::try_from(at / i64::from(row)).ok()?;
    (index < count).then_some(index)
}

/// The height of all the cells, in device pixels.
pub fn content_height(count: usize, row: i32) -> i32 {
    let row = usize::try_from(row.max(0)).unwrap_or(0);
    i32::try_from(count.saturating_mul(row)).unwrap_or(i32::MAX)
}

/// A scroll position kept inside the content: zero at the top, the last view at the bottom.
pub fn clamp_scroll(scroll: i32, content: i32, view: i32) -> i32 {
    scroll.clamp(0, content.saturating_sub(view).max(0))
}

/// The offset that centres `size` in `space`, never negative.
pub fn centred(space: i32, size: i32) -> i32 {
    space.saturating_sub(size).max(0) / 2
}

/// The scroll position after one step of the wheel (`delta` as the wheel reports it).
pub fn wheel_scroll(scroll: i32, delta: i32, row: i32, content: i32, view: i32) -> i32 {
    let notches = delta / WHEEL_DELTA;
    let step = notches.saturating_mul(WHEEL_LINES).saturating_mul(row);
    clamp_scroll(scroll.saturating_sub(step), content, view)
}

/// Register the strip's window class. Called once, before the main window is created.
pub fn register(instance: windows_sys::Win32::Foundation::HINSTANCE) -> Result<(), String> {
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
        return Err("RegisterClassExW failed for the thumbnail strip.".to_owned());
    }
    Ok(())
}

/// Create the strip as a hidden child of `parent`; the layout shows it when it is wanted.
pub fn create(parent: HWND, instance: HINSTANCE) -> Result<HWND, String> {
    let class_name = wide(CLASS_NAME);
    // SAFETY: parent is live while its controls are created and the class is registered above.
    let window = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            null(),
            WS_CHILD | WS_VSCROLL,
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
        return Err("Could not create the thumbnail strip.".to_owned());
    }
    Ok(window)
}

/// Show or hide the strip as the layout says; the page area beside it is laid out by the caller.
pub fn show(strip: HWND, shown: bool) {
    if strip.is_null() {
        return;
    }
    // SAFETY: strip is a live child of the main window (checked above).
    unsafe { ShowWindow(strip, if shown { SW_SHOW } else { SW_HIDE }) };
}

/// Repaint the strip after its page, its pictures or its scroll changed.
pub fn invalidate(strip: HWND) {
    if strip.is_null() {
        return;
    }
    // SAFETY: strip is a live window; a null rectangle repaints all of it.
    unsafe { InvalidateRect(strip, null(), 0) };
}

/// Go to a page from the strip, the way the page area's keys do: the page scrolls to its top.
fn goto_page(window: HWND, state: &mut AppState, page: usize) -> Result<(), String> {
    let before = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    state.controller.shell.go_page(page);
    let after = state
        .controller
        .shell
        .current()
        .map(|open| (open.key, open.page));
    if before != after {
        state.scroll_x = 0;
        state.scroll_y = 0;
    }
    crate::refresh_property_panel(state)?;
    crate::update_page_view(window, state, None)?;
    // SAFETY: window is live; the whole page area is painted again.
    unsafe { InvalidateRect(window, null(), 1) };
    invalidate(state.thumbs.window);
    Ok(())
}

/// Put the strip at (`left`, `top`) with the given size in the main window's client pixels.
pub fn place(strip: HWND, left: i32, top: i32, width: i32, height: i32) -> Result<(), String> {
    if strip.is_null() {
        return Ok(());
    }
    // SAFETY: strip is a live child of the main window; a zero flag set moves and sizes it.
    if unsafe {
        SetWindowPos(
            strip,
            null_mut(),
            left,
            top,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    } == 0
    {
        return Err("SetWindowPos failed for the thumbnail strip.".to_owned());
    }
    Ok(())
}

/// Paint the strip: the pictures in view (a few drawn a frame), the number under each, and the
/// current page's cell framed.
fn paint_strip(strip: HWND) -> Result<(), String> {
    let parent = parent_of(strip);
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: paint is a valid out parameter and strip is in its paint cycle.
    let hdc = unsafe { BeginPaint(strip, &mut paint) };
    if hdc.is_null() {
        return Ok(());
    }
    let result = match with_state(parent, |state| draw(strip, state, hdc)) {
        Some(result) => result,
        None => Err("The page window state is unavailable.".to_owned()),
    };
    // SAFETY: BeginPaint succeeded for this window and paint descriptor.
    unsafe { EndPaint(strip, &paint) };
    result
}

/// What the strip paints, given the program's state. Returns an error text for the status bar.
fn draw(strip: HWND, state: &mut AppState, hdc: HDC) -> Result<(), String> {
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: client is a valid out parameter and strip is live.
    if unsafe { GetClientRect(strip, &mut client) } == 0 {
        return Err("GetClientRect failed for the thumbnail strip.".to_owned());
    }
    let width = client.right.saturating_sub(client.left).max(0);
    let height = client.bottom.saturating_sub(client.top).max(0);
    fill(hdc, &client, pick(BACKGROUND, |p| p.page_area))?;
    let dpi = state.dpi;
    let row = row_pixels(dpi);
    state.thumbs.cache.set_density(f64::from(dpi) / 96.0);
    let Some((count, current)) = state.thumbs.cache.begin(&state.controller.shell) else {
        return Ok(());
    };
    let content = content_height(count, row);
    // the strip scrolls to the current page when that changed
    if height > 0
        && state.thumbs.cache.arrived(
            current,
            row as f32,
            state.thumbs.scroll as f32,
            height as f32,
        )
        && let Some(to) = state.thumbs.cache.take_scroll()
    {
        state.thumbs.scroll = to.round() as i32;
    }
    state.thumbs.scroll = clamp_scroll(state.thumbs.scroll, content, height);
    update_scroll_bar(strip, content, height, state.thumbs.scroll);

    let seen = thumbs::visible_rows(count, row as f32, state.thumbs.scroll as f32, height as f32);
    let near = seen.start.saturating_sub(1)..(seen.end + 1).min(count);
    // the pages in view first, then the one either side
    let mut order: Vec<usize> = seen.clone().collect();
    order.extend(near.clone().filter(|page| !seen.contains(page)));
    let mut budget = PER_FRAME;
    for page in order {
        state
            .thumbs
            .cache
            .refresh(&mut state.controller.shell, page, &mut budget, |raster| {
                Picture::from_raster(raster).unwrap_or_else(Picture::empty)
            });
    }
    // pictures still owed are drawn at the next paint, but only when this one drew something:
    // a page with no renderer is never fresh and must not repaint forever
    let owed = near
        .clone()
        .any(|page| !state.thumbs.cache.is_fresh(&state.controller.shell, page));
    if owed && budget < PER_FRAME {
        // SAFETY: strip is live; repainting it again is what the owed pictures need.
        unsafe { InvalidateRect(strip, null(), 0) };
    }

    // SAFETY: CreateSolidBrush has no pointer arguments and returns a caller-owned brush.
    let divider = unsafe { CreateSolidBrush(pick(DIVIDER, |p| p.separator)) };
    if divider.is_null() {
        return Err("Could not create the strip divider brush.".to_owned());
    }
    let edge = RECT {
        left: 0,
        top: 0,
        right: 1,
        bottom: height,
    };
    // SAFETY: edge and divider are valid for this synchronous call.
    unsafe { FillRect(hdc, &edge, divider) };
    // SAFETY: divider is a GDI brush created above and no longer in use.
    unsafe { DeleteObject(divider) };

    let box_px = scaled(thumbs::SIZE as u32, dpi);
    let pad = scaled(CELL_PAD, dpi);
    let label_px = scaled(thumbs::LABEL as u32, dpi);
    // SAFETY: the mode and colour are set on the strip's own device context.
    unsafe {
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, pick(0x0040_4040, |p| p.text));
    }
    for page in seen {
        let top = row
            .saturating_mul(page as i32)
            .saturating_sub(state.thumbs.scroll);
        let cell = RECT {
            left: 0,
            top,
            right: width,
            bottom: top.saturating_add(row),
        };
        let is_current = page == current;
        if is_current {
            fill(hdc, &cell, pick(CURRENT_FILL, |p| p.selected))?;
        }
        if let Some(thumb) = state.thumbs.cache.get(page) {
            let picture = &thumb.image;
            if !picture.pixels.is_empty() {
                let x = centred(width, picture.width);
                let y = top
                    .saturating_add(pad)
                    .saturating_add(centred(box_px, picture.height));
                draw_picture(hdc, x, y, picture)?;
            }
        }
        let label_top = top.saturating_add(pad).saturating_add(box_px);
        let mut label = RECT {
            left: 0,
            top: label_top,
            right: width,
            bottom: label_top.saturating_add(label_px),
        };
        let text = wide(&(page + 1).to_string());
        // SAFETY: text is NUL-terminated (wide appends it) and label is a valid rectangle.
        unsafe {
            DrawTextW(
                hdc,
                text.as_ptr(),
                -1,
                &mut label,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER,
            );
        }
        if is_current {
            frame(hdc, &cell)?;
        }
    }
    Ok(())
}

/// Fill a rectangle with a solid colour.
fn fill(hdc: HDC, rect: &RECT, colour: u32) -> Result<(), String> {
    // SAFETY: CreateSolidBrush has no pointer arguments and returns a caller-owned brush.
    let brush = unsafe { CreateSolidBrush(colour) };
    if brush.is_null() {
        return Err("Could not create a thumbnail brush.".to_owned());
    }
    // SAFETY: rect and brush are valid for this synchronous call.
    let filled = unsafe { FillRect(hdc, rect, brush) };
    // SAFETY: brush is no longer in use.
    unsafe { DeleteObject(brush) };
    if filled == 0 {
        return Err("Could not paint the thumbnail strip.".to_owned());
    }
    Ok(())
}

/// Draw the cell of the current page with a two-pixel frame.
fn frame(hdc: HDC, cell: &RECT) -> Result<(), String> {
    // SAFETY: CreateSolidBrush has no pointer arguments and returns a caller-owned brush.
    let brush = unsafe { CreateSolidBrush(CURRENT_FRAME) };
    if brush.is_null() {
        return Err("Could not create the frame brush.".to_owned());
    }
    let inset = RECT {
        left: cell.left + 1,
        top: cell.top + 1,
        right: cell.right - 1,
        bottom: cell.bottom - 1,
    };
    // SAFETY: inset and brush are valid for this synchronous call; FrameRect draws one pixel.
    unsafe {
        FrameRect(hdc, &inset, brush);
        FrameRect(hdc, cell, brush);
        DeleteObject(brush);
    }
    Ok(())
}

/// Copy a picture onto the strip at (`x`, `y`), one device pixel to each of its own.
fn draw_picture(hdc: HDC, x: i32, y: i32, picture: &Picture) -> Result<(), String> {
    let image_size = u32::try_from(picture.pixels.len())
        .map_err(|_| "A thumbnail is too large for Windows.".to_owned())?;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: picture.width,
            biHeight: -picture.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: image_size,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [RGBQUAD {
            rgbBlue: 0,
            rgbGreen: 0,
            rgbRed: 0,
            rgbReserved: 0,
        }],
    };
    // SAFETY: the pixels and the header describe a top-down 32-bit DIB for this GDI call.
    let result = unsafe {
        StretchDIBits(
            hdc,
            x,
            y,
            picture.width,
            picture.height,
            0,
            0,
            picture.width,
            picture.height,
            picture.pixels.as_ptr().cast(),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        )
    };
    if result == -1 {
        return Err("Windows could not draw a thumbnail.".to_owned());
    }
    Ok(())
}

/// Tell the vertical scroll bar its range, page and position.
fn update_scroll_bar(strip: HWND, content: i32, view: i32, scroll: i32) {
    let info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
        nMin: 0,
        nMax: content.saturating_sub(1).max(0),
        nPage: u32::try_from(view.max(0)).unwrap_or(0),
        nPos: scroll,
        nTrackPos: 0,
    };
    // SAFETY: info is a valid descriptor and strip is a live window with a vertical bar.
    unsafe { SetScrollInfo(strip, SB_VERT, &info, 1) };
}

/// The main window that owns the strip.
fn parent_of(strip: HWND) -> HWND {
    // SAFETY: strip is a live window; GetParent accepts any handle.
    unsafe { GetParent(strip) }
}

/// The strip's client height in device pixels.
fn view_height(strip: HWND) -> i32 {
    let mut client = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: client is a valid out parameter and strip is live.
    if unsafe { GetClientRect(strip, &mut client) } == 0 {
        return 0;
    }
    client.bottom.saturating_sub(client.top).max(0)
}

/// Scroll the strip from its bar.
fn scroll_from_bar(strip: HWND, wparam: WPARAM) {
    let code = (wparam & 0xFFFF) as i32;
    let track = i32::try_from((wparam >> 16) & 0xFFFF).unwrap_or(0);
    let view = view_height(strip);
    let mut info = SCROLLINFO {
        cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
        fMask: SIF_ALL,
        nMin: 0,
        nMax: 0,
        nPage: 0,
        nPos: 0,
        nTrackPos: 0,
    };
    // SAFETY: info is a valid out descriptor and strip has a vertical bar.
    unsafe { GetScrollInfo(strip, SB_VERT, &mut info) };
    let parent = parent_of(strip);
    with_state(parent, |state| {
        let row = row_pixels(state.dpi);
        let content = content_height(state.controller.shell.page_count(), row);
        let current = state.thumbs.scroll;
        let next = match code {
            SB_LINEUP => current.saturating_sub(row),
            SB_LINEDOWN => current.saturating_add(row),
            SB_PAGEUP => current.saturating_sub(view),
            SB_PAGEDOWN => current.saturating_add(view),
            SB_THUMBPOSITION | SB_THUMBTRACK => track,
            SB_TOP => 0,
            SB_BOTTOM => content,
            _ => return,
        };
        state.thumbs.scroll = clamp_scroll(next, content, view);
    });
    invalidate(strip);
}

/// Scroll the strip with the wheel.
fn scroll_from_wheel(strip: HWND, wparam: WPARAM) {
    let delta = ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    let view = view_height(strip);
    with_state(parent_of(strip), |state| {
        let row = row_pixels(state.dpi);
        let content = content_height(state.controller.shell.page_count(), row);
        state.thumbs.scroll = wheel_scroll(state.thumbs.scroll, delta, row, content, view);
    });
    invalidate(strip);
}

/// A click on a cell goes to its page.
fn click(strip: HWND, lparam: LPARAM) {
    let y = ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32;
    let parent = parent_of(strip);
    let target = with_state(parent, |state| {
        let row = row_pixels(state.dpi);
        let count = state.controller.shell.page_count();
        cell_at(y, state.thumbs.scroll, row, count)
    })
    .flatten();
    let Some(page) = target else {
        return;
    };
    if let Some(Err(error)) = with_state(parent, |state| goto_page(parent, state, page)) {
        eprintln!("PDF Touch+ Win32: {error}");
        set_status(parent, &error);
    }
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
            if let Err(error) = paint_strip(window) {
                eprintln!("PDF Touch+ Win32: {error}");
            }
            0
        }
        WM_LBUTTONDOWN => {
            click(window, lparam);
            0
        }
        WM_MOUSEWHEEL => {
            scroll_from_wheel(window, wparam);
            0
        }
        WM_VSCROLL => {
            scroll_from_bar(window, wparam);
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
    use pdftouch_ui::printjob::Raster;

    use super::{
        Picture, cell_at, centred, clamp_scroll, content_height, row_pixels, wheel_scroll,
    };

    #[test]
    fn a_click_lands_in_the_cell_it_is_in() {
        // rows 120 px tall, five pages, not scrolled
        assert_eq!(cell_at(0, 0, 120, 5), Some(0));
        assert_eq!(cell_at(119, 0, 120, 5), Some(0));
        assert_eq!(cell_at(120, 0, 120, 5), Some(1));
        assert_eq!(cell_at(599, 0, 120, 5), Some(4));
        assert_eq!(cell_at(600, 0, 120, 5), None, "below the last page");
        assert_eq!(cell_at(-1, 0, 120, 5), None, "above the strip");
    }

    #[test]
    fn a_click_counts_the_scroll_and_has_no_cell_without_pages() {
        // scrolled down by one and a half rows: the top of the view is inside page 1
        assert_eq!(cell_at(0, 180, 120, 5), Some(1));
        assert_eq!(cell_at(0, 0, 120, 0), None);
        assert_eq!(
            cell_at(10, 0, 0, 5),
            None,
            "a row with no height has no cells"
        );
        assert_eq!(cell_at(i32::MAX, i32::MAX, 120, 5), None);
    }

    #[test]
    fn the_scroll_stays_inside_the_content() {
        assert_eq!(clamp_scroll(-50, 1000, 300), 0);
        assert_eq!(clamp_scroll(900, 1000, 300), 700);
        assert_eq!(
            clamp_scroll(10, 100, 300),
            0,
            "content shorter than the view"
        );
        assert_eq!(content_height(3, 120), 360);
        assert_eq!(content_height(usize::MAX, i32::MAX), i32::MAX);
    }

    #[test]
    fn the_wheel_moves_three_rows_a_notch_and_stops_at_the_ends() {
        assert_eq!(wheel_scroll(0, -120, 120, 2000, 300), 360);
        assert_eq!(wheel_scroll(360, 120, 120, 2000, 300), 0);
        assert_eq!(wheel_scroll(0, -120 * 1000, 120, 2000, 300), 1700);
        assert_eq!(
            wheel_scroll(0, 7, 120, 2000, 300),
            0,
            "a partial notch moves nothing"
        );
    }

    #[test]
    fn a_picture_is_centred_and_a_cell_is_a_row() {
        assert_eq!(centred(120, 96), 12);
        assert_eq!(
            centred(96, 120),
            0,
            "a picture wider than the strip starts at its edge"
        );
        assert_eq!(row_pixels(96), 120, "the thumbnails' row at 96 dpi");
        assert_eq!(row_pixels(192), 240);
    }

    #[test]
    fn a_raster_turns_to_bgra_top_row_first() {
        let raster = Raster {
            width: 2,
            height: 1,
            rgb: vec![1, 2, 3, 4, 5, 6],
        };
        let picture = Picture::from_raster(&raster).expect("a valid raster");
        assert_eq!((picture.width, picture.height), (2, 1));
        assert_eq!(picture.pixels, vec![3, 2, 1, 0, 6, 5, 4, 0]);
    }

    #[test]
    fn a_hostile_raster_draws_nothing() {
        let short = Raster {
            width: 2,
            height: 2,
            rgb: vec![0; 5],
        };
        assert_eq!(
            Picture::from_raster(&short),
            None,
            "fewer bytes than its size says"
        );
        let empty = Raster {
            width: 0,
            height: 4,
            rgb: Vec::new(),
        };
        assert_eq!(Picture::from_raster(&empty), None);
        let huge = Raster {
            width: usize::MAX,
            height: 2,
            rgb: Vec::new(),
        };
        assert_eq!(Picture::from_raster(&huge), None, "the size overflows");
        assert!(Picture::empty().pixels.is_empty());
    }
}
