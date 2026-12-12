//! Printing on Windows: the installed printers, the driver's own settings window and a print
//! job drawn with GDI.
//!
//! This is the one place that talks to `winspool` and GDI, so it is where the `unsafe` of
//! printing is. Every call is wrapped once, here, and hands back plain values: names, a
//! [`Caps`], a [`Job`] to draw sheets on. The decisions (which pages, where on the paper)
//! are [`pdftouch_print`]'s, the pixels are [`crate::printjob`]'s.

use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDCW, DEVMODEW, DIB_RGB_COLORS, DM_IN_BUFFER,
    DM_IN_PROMPT, DM_OUT_BUFFER, DeleteDC, GetDeviceCaps, HALFTONE, HDC, LOGPIXELSX, LOGPIXELSY,
    PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, SRCCOPY, SetStretchBltMode,
    StretchDIBits,
};
use windows_sys::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, GetPrinterW,
    OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE, PRINTER_INFO_2W,
    PRINTER_INFO_4W,
};
use windows_sys::Win32::Storage::Xps::{AbortDoc, DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::IDOK;

use crate::printjob::{DevMode, Raster};

/// The names of the installed printers.
pub fn printers() -> Vec<String> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut needed, mut returned) = (0u32, 0u32);
    // SAFETY: the first call only asks how many bytes the answer takes.
    unsafe {
        EnumPrintersW(
            flags,
            null(),
            4,
            null_mut(),
            0,
            &raw mut needed,
            &raw mut returned,
        );
    }
    if needed == 0 {
        return Vec::new();
    }
    // 8-byte units, so the array of `PRINTER_INFO_4W` the call writes is aligned
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    let bytes = buffer.len() as u32 * 8;
    // SAFETY: the buffer is `bytes` long and lives past the call.
    let ok = unsafe {
        EnumPrintersW(
            flags,
            null(),
            4,
            buffer.as_mut_ptr().cast(),
            bytes,
            &raw mut needed,
            &raw mut returned,
        )
    };
    if ok == 0 {
        return Vec::new();
    }
    let infos = buffer.as_ptr().cast::<PRINTER_INFO_4W>();
    let mut names = Vec::new();
    for index in 0..returned as usize {
        // SAFETY: the call wrote `returned` structures at the start of the buffer, and the
        // names they point to are inside it.
        let name = unsafe { text_at((*infos.add(index)).pPrinterName) };
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            names.push(name);
        }
    }
    names
}

/// What the Print window says under the printer's name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrinterInfo {
    /// "Ready", "Paused", "Offline"…
    pub status: String,
    /// The driver's name.
    pub kind: String,
}

/// The printer's status and driver; empty texts when the spooler does not say.
pub fn printer_info(printer: &str) -> PrinterInfo {
    let name = wide(printer);
    let mut handle = PRINTER_HANDLE::default();
    // SAFETY: `name` is a terminated string and `handle` is written by the call.
    if unsafe { OpenPrinterW(name.as_ptr(), &raw mut handle, null()) } == 0 {
        return PrinterInfo::default();
    }
    let info = printer_info_open(handle);
    // SAFETY: the handle was opened above and is closed once.
    unsafe { ClosePrinter(handle) };
    info
}

fn printer_info_open(handle: PRINTER_HANDLE) -> PrinterInfo {
    let mut needed = 0u32;
    // SAFETY: no buffer, the call only says how many bytes it needs.
    unsafe { GetPrinterW(handle, 2, null_mut(), 0, &raw mut needed) };
    if needed == 0 || needed > 1 << 20 {
        return PrinterInfo::default();
    }
    // 8-byte units, so the structure the call writes is aligned
    let mut buffer = vec![0u64; (needed as usize).div_ceil(8)];
    let bytes = buffer.len() as u32 * 8;
    // SAFETY: the buffer is `bytes` long and lives past the call.
    let ok = unsafe {
        GetPrinterW(
            handle,
            2,
            buffer.as_mut_ptr().cast(),
            bytes,
            &raw mut needed,
        )
    };
    if ok == 0 {
        return PrinterInfo::default();
    }
    let info = buffer.as_ptr().cast::<PRINTER_INFO_2W>();
    // SAFETY: the call wrote one structure at the start of the buffer, and the texts it points
    // to are inside it.
    let (status, kind) = unsafe { ((*info).Status, text_at((*info).pDriverName)) };
    PrinterInfo {
        status: status_text(status).to_owned(),
        kind: kind.unwrap_or_default(),
    }
}

/// The words for the spooler's status bits, the most telling first.
fn status_text(status: u32) -> &'static str {
    const WORDS: [(u32, &str); 11] = [
        (0x2, "Error"),
        (0x8, "Paper jam"),
        (0x10, "Out of paper"),
        (0x40, "Paper problem"),
        (0x80, "Offline"),
        (0x1, "Paused"),
        (0x4, "Being deleted"),
        (0x400, "Printing"),
        (0x200, "Busy"),
        (0x1000, "Not available"),
        (0x2000, "Waiting"),
    ];
    WORDS
        .iter()
        .find(|(bit, _)| status & bit != 0)
        .map_or("Ready", |(_, word)| word)
}

/// The default printer's name, when there is one.
pub fn default_printer() -> Option<String> {
    let mut length = 0u32;
    // SAFETY: asks for the length of the name.
    unsafe { GetDefaultPrinterW(null_mut(), &raw mut length) };
    if length == 0 {
        return None;
    }
    let mut name = vec![0u16; length as usize];
    // SAFETY: the buffer has the `length` characters the call asked for.
    let ok = unsafe { GetDefaultPrinterW(name.as_mut_ptr(), &raw mut length) };
    (ok != 0)
        .then(|| from_wide(&name))
        .filter(|n| !n.is_empty())
}

/// The driver's current settings, shown to nobody.
pub fn default_devmode(printer: &str) -> Result<DevMode, String> {
    driver(printer, None, false).and_then(|mode| mode.ok_or_else(|| "no settings".to_owned()))
}

/// The driver's own settings window (paper, orientation, duplex, colour, tray…), starting
/// from the settings chosen before; `None` when it was cancelled.
pub fn driver_dialog(printer: &str, before: Option<&DevMode>) -> Result<Option<DevMode>, String> {
    driver(printer, before, true)
}

fn driver(
    printer: &str,
    before: Option<&DevMode>,
    prompt: bool,
) -> Result<Option<DevMode>, String> {
    let name = wide(printer);
    let mut handle = PRINTER_HANDLE::default();
    // SAFETY: `name` is a terminated string and `handle` is written by the call.
    if unsafe { OpenPrinterW(name.as_ptr(), &raw mut handle, null()) } == 0 {
        return Err(format!("The printer \"{printer}\" cannot be opened."));
    }
    let result = driver_open(handle, &name, before, prompt);
    // SAFETY: the handle was opened above and is closed once.
    unsafe { ClosePrinter(handle) };
    result
}

fn driver_open(
    handle: PRINTER_HANDLE,
    name: &[u16],
    before: Option<&DevMode>,
    prompt: bool,
) -> Result<Option<DevMode>, String> {
    // SAFETY: no output buffer, so the call returns the size one needs.
    let size =
        unsafe { DocumentPropertiesW(null_mut(), handle, name.as_ptr(), null_mut(), null(), 0) };
    let Some(size) = usize::try_from(size).ok().filter(|size| *size > 0) else {
        return Err("The printer driver gave no settings.".to_owned());
    };
    let mut out = vec![0u64; size.div_ceil(8)];
    // SAFETY: `out` holds at least the `size` bytes the driver asked for.
    let got = unsafe {
        DocumentPropertiesW(
            null_mut(),
            handle,
            name.as_ptr(),
            out.as_mut_ptr().cast(),
            null(),
            DM_OUT_BUFFER,
        )
    };
    if got != IDOK {
        return Err("The printer driver did not give its settings.".to_owned());
    }
    if prompt {
        // the earlier settings are shown again only when they are the driver's size
        let start: Vec<u64> = before
            .map(DevMode::bytes)
            .filter(|bytes| bytes.len() == size)
            .map_or_else(|| out.clone(), aligned);
        let mut shown = start;
        // SAFETY: both buffers hold `size` bytes; the window belongs to the active window.
        let answer = unsafe {
            DocumentPropertiesW(
                active_window(),
                handle,
                name.as_ptr(),
                out.as_mut_ptr().cast(),
                shown.as_mut_ptr().cast(),
                DM_IN_BUFFER | DM_OUT_BUFFER | DM_IN_PROMPT,
            )
        };
        if answer < 0 {
            return Err("The printer settings window failed.".to_owned());
        }
        if answer != IDOK {
            return Ok(None);
        }
    }
    Ok(DevMode::from_bytes(unaligned(&out, size)))
}

fn aligned(bytes: &[u8]) -> Vec<u64> {
    let mut words = vec![0u64; bytes.len().div_ceil(8)];
    for (slot, chunk) in words.iter_mut().zip(bytes.chunks(8)) {
        let mut word = [0u8; 8];
        for (target, byte) in word.iter_mut().zip(chunk) {
            *target = *byte;
        }
        *slot = u64::from_ne_bytes(word);
    }
    words
}

fn unaligned(words: &[u64], size: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_ne_bytes()).collect();
    bytes.truncate(size);
    bytes
}

fn active_window() -> HWND {
    // SAFETY: no arguments; a null result is a window-less dialog, which Windows allows.
    unsafe { GetActiveWindow() }
}

/// What the device says about the paper: sizes in points, the origin at the paper's
/// top-left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caps {
    /// The whole sheet: width and height.
    pub paper: (f64, f64),
    /// The part the device can print on: x, y, width, height.
    pub printable: (f64, f64, f64, f64),
    /// Dots per inch, across and down.
    pub dpi: (f64, f64),
}

impl Caps {
    /// A4 with nothing lost at the edges, for a window without a printer.
    pub const A4: Self = Self {
        paper: (595.276, 841.89),
        printable: (0.0, 0.0, 595.276, 841.89),
        dpi: (300.0, 300.0),
    };

    fn of(dc: HDC) -> Option<Self> {
        let get = |index| {
            // SAFETY: `dc` is a live device context.
            unsafe { GetDeviceCaps(dc, index as i32) }
        };
        let (dpi_x, dpi_y) = (f64::from(get(LOGPIXELSX)), f64::from(get(LOGPIXELSY)));
        if dpi_x <= 0.0 || dpi_y <= 0.0 {
            return None;
        }
        let points = |dots: i32, dpi: f64| f64::from(dots) * 72.0 / dpi;
        let paper = (
            points(get(PHYSICALWIDTH), dpi_x),
            points(get(PHYSICALHEIGHT), dpi_y),
        );
        // the drawing surface is the printable part; its size is HORZRES / VERTRES, but the
        // device may answer with the whole sheet there, so the margins come from the offset
        let (x, y) = (
            points(get(PHYSICALOFFSETX), dpi_x),
            points(get(PHYSICALOFFSETY), dpi_y),
        );
        let (width, height) = (
            points(get(windows_sys::Win32::Graphics::Gdi::HORZRES), dpi_x),
            points(get(windows_sys::Win32::Graphics::Gdi::VERTRES), dpi_y),
        );
        (paper.0 > 0.0 && paper.1 > 0.0 && width > 0.0 && height > 0.0).then_some(Self {
            paper,
            printable: (x, y, width, height),
            dpi: (dpi_x, dpi_y),
        })
    }
}

/// A device context of a printer, closed when it goes.
struct Device(HDC);

impl Device {
    fn open(printer: &str, mode: Option<&DevMode>) -> Result<Self, String> {
        let driver = wide("winspool");
        let name = wide(printer);
        let words = mode.map(|mode| aligned(mode.bytes()));
        let pointer = words
            .as_ref()
            .map_or(null(), |words| words.as_ptr().cast::<DEVMODEW>());
        // SAFETY: strings are terminated; the settings are an aligned copy of what the driver
        // gave, alive for the call.
        let dc = unsafe { CreateDCW(driver.as_ptr(), name.as_ptr(), null(), pointer) };
        if dc.is_null() {
            Err(format!("The printer \"{printer}\" cannot be used."))
        } else {
            Ok(Self(dc))
        }
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: the context was created in `open` and is deleted once.
        unsafe { DeleteDC(self.0) };
    }
}

/// What a printer with these settings can do: paper size, printable area, resolution.
pub fn caps(printer: &str, mode: Option<&DevMode>) -> Result<Caps, String> {
    let device = Device::open(printer, mode)?;
    Caps::of(device.0).ok_or_else(|| format!("The printer \"{printer}\" gave no paper size."))
}

/// A print job on a printer: sheets are drawn one after the other and the job is finished or
/// given up. A job that is dropped before it is finished is given up.
pub struct Job {
    device: Device,
    caps: Caps,
    sheet_open: bool,
    done: bool,
}

impl Job {
    /// Start a document on a printer. `output` sends it to a file instead of the printer's
    /// port (what "Microsoft Print to PDF" and the tests use).
    pub fn start(
        printer: &str,
        mode: Option<&DevMode>,
        title: &str,
        output: Option<&Path>,
    ) -> Result<Self, String> {
        let device = Device::open(printer, mode)?;
        let caps = Caps::of(device.0)
            .ok_or_else(|| format!("The printer \"{printer}\" gave no paper size."))?;
        let title = wide(title);
        let file = output.map(|path| wide(&path.display().to_string()));
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: title.as_ptr(),
            lpszOutput: file.as_ref().map_or(null(), |file| file.as_ptr()),
            lpszDatatype: null(),
            fwType: 0,
        };
        // SAFETY: `info` and the strings it points to live past the call.
        if unsafe { StartDocW(device.0, &raw const info) } <= 0 {
            return Err(format!("The printer \"{printer}\" did not accept the job."));
        }
        Ok(Self {
            device,
            caps,
            sheet_open: false,
            done: false,
        })
    }

    /// The device's paper and resolution.
    pub fn caps(&self) -> Caps {
        self.caps
    }

    /// Begin the next sheet.
    pub fn begin_sheet(&mut self) -> Result<(), String> {
        // SAFETY: the document is started.
        if unsafe { StartPage(self.device.0) } <= 0 {
            return Err("The printer did not accept a page.".to_owned());
        }
        self.sheet_open = true;
        Ok(())
    }

    /// Draw a picture on the sheet. `rect` is where it goes on the paper, in points from the
    /// paper's top-left corner; the device's unprintable margin is taken off here.
    pub fn draw(&mut self, picture: &Raster, rect: (f64, f64, f64, f64)) {
        let (Ok(width), Ok(height)) = (i32::try_from(picture.width), i32::try_from(picture.height))
        else {
            return;
        };
        if width == 0 || height == 0 {
            return;
        }
        let dib = picture.dib();
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let info = BITMAPINFO {
            bmiHeader: header,
            bmiColors: Default::default(),
        };
        let Caps {
            printable: (margin_x, margin_y, ..),
            dpi: (dpi_x, dpi_y),
            ..
        } = self.caps;
        let dots = |points: f64, dpi: f64| (points * dpi / 72.0).round() as i32;
        let (x, y, w, h) = rect;
        let left = dots(x - margin_x, dpi_x);
        let top = dots(y - margin_y, dpi_y);
        let right = dots(x + w - margin_x, dpi_x);
        let bottom = dots(y + h - margin_y, dpi_y);
        // SAFETY: the context is live, `dib` holds `height` rows of the padded width and `info`
        // describes exactly that.
        unsafe {
            SetStretchBltMode(self.device.0, HALFTONE);
            StretchDIBits(
                self.device.0,
                left,
                top,
                right - left,
                bottom - top,
                0,
                0,
                width,
                height,
                dib.as_ptr().cast(),
                &raw const info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }

    /// Finish the sheet.
    pub fn end_sheet(&mut self) {
        if self.sheet_open {
            // SAFETY: a page is open.
            unsafe { EndPage(self.device.0) };
            self.sheet_open = false;
        }
    }

    /// Finish the document: the printer starts.
    pub fn finish(mut self) {
        self.end_sheet();
        // SAFETY: the document is started and ended once.
        unsafe { EndDoc(self.device.0) };
        self.done = true;
    }

    /// Give the document up: nothing more is printed.
    pub fn abort(mut self) {
        self.give_up();
    }

    fn give_up(&mut self) {
        if !self.done {
            // SAFETY: the document is started and given up once.
            unsafe { AbortDoc(self.device.0) };
            self.done = true;
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.give_up();
    }
}

/// A Rust string as a terminated UTF-16 one.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// UTF-16 up to the first zero.
fn from_wide(text: &[u16]) -> String {
    let end = text
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(text.len());
    String::from_utf16_lossy(text.get(..end).unwrap_or(text))
}

/// A terminated UTF-16 string a Windows call returned.
///
/// # Safety
/// `pointer` is null or points at a terminated string that stays valid for the call.
unsafe fn text_at(pointer: *const u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0;
    // SAFETY: the string is terminated, so the walk stops inside it.
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    // SAFETY: `length` units were just read.
    let units = unsafe { std::slice::from_raw_parts(pointer, length) };
    Some(String::from_utf16_lossy(units))
}
