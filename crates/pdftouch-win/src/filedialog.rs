use std::ffi::OsString;
use std::ffi::c_void;
use std::mem::transmute_copy;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use pdftouch_ui::filedialog::FileFilter;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows_sys::core::GUID;

const FILE_OPEN_CLSID: GUID = GUID {
    data1: 0xDC1C_5A9C,
    data2: 0xE88A,
    data3: 0x4DDE,
    data4: [0xA5, 0xA1, 0x60, 0xF8, 0x2A, 0x20, 0xAE, 0xF7],
};
const FILE_OPEN_IID: GUID = GUID {
    data1: 0xD57C_7288,
    data2: 0xD4AD,
    data3: 0x4768,
    data4: [0xBE, 0x02, 0x9D, 0x96, 0x95, 0x32, 0xD9, 0x60],
};
const FILE_OPEN_OPTIONS: u32 = 0x0000_0040 | 0x0000_0200 | 0x0000_0800 | 0x0000_1000;
const FILE_SYSTEM_PATH: u32 = 0x8005_8000;
const CANCELLED: u32 = 0x8007_04C7;
const MAX_DIALOG_ITEMS: u32 = 4_096;
const MAX_PATH_UNITS: usize = 32_768;
const PICTURES: [&str; 8] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];
const OPEN_FILTERS: [FileFilter; 3] = [
    FileFilter {
        name: "PDF documents",
        extensions: &["pdf"],
    },
    FileFilter {
        name: "Pictures",
        extensions: &PICTURES,
    },
    FileFilter {
        name: "All files",
        extensions: &["*"],
    },
];

#[repr(C)]
struct FilterSpec {
    name: *const u16,
    pattern: *const u16,
}

type HResult = i32;
type Show = unsafe extern "system" fn(*mut c_void, HWND) -> HResult;
type SetFileTypes = unsafe extern "system" fn(*mut c_void, u32, *const FilterSpec) -> HResult;
type SetOptions = unsafe extern "system" fn(*mut c_void, u32) -> HResult;
type GetResults = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HResult;
type GetCount = unsafe extern "system" fn(*mut c_void, *mut u32) -> HResult;
type GetItemAt = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HResult;
type GetDisplayName = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> HResult;
type Release = unsafe extern "system" fn(*mut c_void) -> u32;

pub struct ComApartment;

impl ComApartment {
    pub fn initialize() -> Result<Self, String> {
        // SAFETY: COM is initialized on the UI thread before any dialog objects are created.
        let result = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        if result < 0 {
            return Err(format!(
                "Could not initialize the Windows file dialog (HRESULT 0x{:08X}).",
                result as u32
            ));
        }
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: initialize succeeded on this thread, including the S_FALSE case.
        unsafe { CoUninitialize() };
    }
}

pub struct WinFileDialogs {
    owner: HWND,
}

impl WinFileDialogs {
    pub const fn new(owner: HWND) -> Self {
        Self { owner }
    }

    pub fn open_documents(&self) -> Option<Vec<PathBuf>> {
        self.open(&OPEN_FILTERS)
    }

    fn open(&self, filters: &[FileFilter]) -> Option<Vec<PathBuf>> {
        let dialog = match create_file_dialog(filters) {
            Ok(dialog) => dialog,
            Err(error) => {
                self.show_error(&error);
                return None;
            }
        };
        // SAFETY: dialog is a live IFileOpenDialog and owner is the program's top-level window.
        let result = unsafe { (method::<Show>(dialog.0, 3))(dialog.0, self.owner) };
        if result as u32 == CANCELLED {
            return None;
        }
        if result < 0 {
            self.show_error(&format!(
                "The Open dialog failed (HRESULT 0x{:08X}).",
                result as u32
            ));
            return None;
        }

        match selected_paths(dialog.0) {
            Ok(paths) => Some(paths),
            Err(error) => {
                self.show_error(&error);
                None
            }
        }
    }

    fn show_error(&self, message: &str) {
        let text = wide(message);
        let title = wide("PDF Touch+");
        // SAFETY: both UTF-16 strings remain alive until MessageBoxW returns.
        unsafe {
            MessageBoxW(
                self.owner,
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn create_file_dialog(filters: &[FileFilter]) -> Result<ComPtr, String> {
    let mut raw = null_mut();
    // SAFETY: class and interface identifiers have the COM ABI layout; raw is a valid out pointer.
    let result = unsafe {
        CoCreateInstance(
            &FILE_OPEN_CLSID,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &FILE_OPEN_IID,
            &mut raw,
        )
    };
    if result < 0 {
        if !raw.is_null() {
            drop(ComPtr(raw));
        }
        return Err(format!(
            "Could not create the Open dialog (HRESULT 0x{:08X}).",
            result as u32
        ));
    }
    if raw.is_null() {
        return Err("The Open dialog factory returned no interface.".to_owned());
    }
    let dialog = ComPtr(raw);

    if !filters.is_empty() {
        let names = filters
            .iter()
            .map(|filter| wide(filter.name))
            .collect::<Vec<_>>();
        let patterns = filters
            .iter()
            .map(|filter| wide(&filter_pattern(filter)))
            .collect::<Vec<_>>();
        let specs = names
            .iter()
            .zip(patterns.iter())
            .map(|(name, pattern)| FilterSpec {
                name: name.as_ptr(),
                pattern: pattern.as_ptr(),
            })
            .collect::<Vec<_>>();
        let count = u32::try_from(specs.len())
            .map_err(|_| "The Open dialog has too many file filters.".to_owned())?;
        // SAFETY: the dialog is live and every filter string remains valid for the call.
        let result =
            unsafe { (method::<SetFileTypes>(dialog.0, 4))(dialog.0, count, specs.as_ptr()) };
        if result < 0 {
            return Err(format!(
                "Could not set the Open dialog's file types (HRESULT 0x{:08X}).",
                result as u32
            ));
        }
    }

    // SAFETY: dialog is a live IFileOpenDialog; these flags restrict results to existing files.
    let result = unsafe { (method::<SetOptions>(dialog.0, 9))(dialog.0, FILE_OPEN_OPTIONS) };
    if result < 0 {
        return Err(format!(
            "Could not configure the Open dialog (HRESULT 0x{:08X}).",
            result as u32
        ));
    }
    Ok(dialog)
}

fn selected_paths(dialog: *mut c_void) -> Result<Vec<PathBuf>, String> {
    let mut array = null_mut();
    // SAFETY: dialog is a live IFileOpenDialog and array is a valid out pointer.
    let result = unsafe { (method::<GetResults>(dialog, 27))(dialog, &mut array) };
    if result < 0 {
        if !array.is_null() {
            drop(ComPtr(array));
        }
        return Err(format!(
            "Could not read the selected files (HRESULT 0x{:08X}).",
            result as u32
        ));
    }
    if array.is_null() {
        return Err("The Open dialog returned no selected-file list.".to_owned());
    }
    let array = ComPtr(array);
    let mut count = 0_u32;
    // SAFETY: array is a live IShellItemArray and count is a valid out pointer.
    let result = unsafe { (method::<GetCount>(array.0, 7))(array.0, &mut count) };
    if result < 0 {
        return Err(format!(
            "Could not count the selected files (HRESULT 0x{:08X}).",
            result as u32
        ));
    }
    if count > MAX_DIALOG_ITEMS {
        return Err("The Open dialog returned too many files.".to_owned());
    }

    let mut paths = Vec::with_capacity(count as usize);
    for index in 0..count {
        let mut item = null_mut();
        // SAFETY: array and index are valid; item is a valid out pointer.
        let result = unsafe { (method::<GetItemAt>(array.0, 8))(array.0, index, &mut item) };
        if result < 0 {
            if !item.is_null() {
                drop(ComPtr(item));
            }
            return Err(format!(
                "Could not read selected file {} (HRESULT 0x{:08X}).",
                index + 1,
                result as u32
            ));
        }
        if item.is_null() {
            return Err(format!(
                "The Open dialog returned no file at position {}.",
                index + 1
            ));
        }
        paths.push(item_path(ComPtr(item))?);
    }
    Ok(paths)
}

fn item_path(item: ComPtr) -> Result<PathBuf, String> {
    let mut display_name = null_mut();
    // SAFETY: item is a live IShellItem and display_name is a valid out pointer.
    let result = unsafe {
        (method::<GetDisplayName>(item.0, 5))(item.0, FILE_SYSTEM_PATH, &mut display_name)
    };
    if result < 0 {
        if !display_name.is_null() {
            // SAFETY: this pointer was returned by IShellItem::GetDisplayName.
            unsafe { CoTaskMemFree(display_name.cast()) };
        }
        return Err(format!(
            "Could not read a selected file path (HRESULT 0x{:08X}).",
            result as u32
        ));
    }
    if display_name.is_null() {
        return Err("The Shell returned no selected file path.".to_owned());
    }
    let display_name = CoTaskMem(display_name.cast());
    let mut length = 0_usize;
    while length < MAX_PATH_UNITS {
        // SAFETY: the Shell allocates a null-terminated path; the bound limits inspection.
        if unsafe { display_name.0.cast::<u16>().add(length).read() } == 0 {
            // SAFETY: length was found by scanning the Shell's null-terminated allocation.
            let path = unsafe { std::slice::from_raw_parts(display_name.0.cast::<u16>(), length) };
            return Ok(PathBuf::from(std::ffi::OsString::from_wide(path)));
        }
        length += 1;
    }
    Err("A selected file path is too long.".to_owned())
}

struct ComPtr(*mut c_void);

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the pointer is an owned COM interface with Release in vtable slot 2.
            unsafe { (method::<Release>(self.0, 2))(self.0) };
        }
    }
}

struct CoTaskMem(*mut c_void);

impl Drop for CoTaskMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this pointer was returned by IShellItem::GetDisplayName.
            unsafe { CoTaskMemFree(self.0) };
        }
    }
}

unsafe fn method<T: Copy>(interface: *mut c_void, slot: usize) -> T {
    // SAFETY: callers provide a live COM interface and a slot from its documented vtable.
    let table = unsafe { *(interface.cast::<*mut *mut c_void>()) };
    // SAFETY: callers provide a slot within that interface's vtable.
    let entry = unsafe { *table.add(slot) };
    // SAFETY: each call site uses the exact function signature for the documented slot.
    unsafe { transmute_copy(&entry) }
}

fn filter_pattern(filter: &FileFilter) -> String {
    if filter.extensions.contains(&"*") {
        return "*.*".to_owned();
    }
    filter
        .extensions
        .iter()
        .map(|extension| format!("*.{extension}"))
        .collect::<Vec<_>>()
        .join(";")
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The most files one drop brings in; the rest are ignored.
const MAX_DROPPED_FILES: u32 = 1_000;
/// The longest path Windows hands over (characters, without the end mark).
const MAX_DROPPED_UNITS: usize = 32_767;

/// The files dropped on the window, read from the drop handle, which is released here.
pub fn take_dropped_files(drop: HDROP) -> Vec<PathBuf> {
    // SAFETY: drop is the handle of the WM_DROPFILES message, valid until DragFinish.
    let count = unsafe { DragQueryFileW(drop, u32::MAX, null_mut(), 0) };
    let mut files = Vec::new();
    for index in 0..count.min(MAX_DROPPED_FILES) {
        // SAFETY: drop is valid; a null buffer asks only for the length of the name.
        let length = unsafe { DragQueryFileW(drop, index, null_mut(), 0) } as usize;
        if length == 0 || length > MAX_DROPPED_UNITS {
            continue;
        }
        let mut buffer = vec![0_u16; length + 1];
        let capacity = u32::try_from(buffer.len()).unwrap_or(u32::MAX);
        // SAFETY: buffer holds capacity units; Windows writes at most that many, with an end mark.
        let copied = unsafe { DragQueryFileW(drop, index, buffer.as_mut_ptr(), capacity) };
        if let Some(units) = buffer.get(..copied as usize) {
            files.push(path_from_units(units));
        }
    }
    // SAFETY: drop came with this message and is released once, after its names are read.
    unsafe { DragFinish(drop) };
    files
}

/// A path from the UTF-16 units Windows gives (no end mark).
pub fn path_from_units(units: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(units))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_filter_patterns_are_windows_globs() {
        let pdf = FileFilter {
            name: "PDF documents",
            extensions: &["pdf"],
        };
        let pictures = FileFilter {
            name: "Pictures",
            extensions: &["jpg", "jpeg", "png"],
        };
        let all = FileFilter {
            name: "All files",
            extensions: &["*"],
        };
        assert_eq!(filter_pattern(&pdf), "*.pdf");
        assert_eq!(filter_pattern(&pictures), "*.jpg;*.jpeg;*.png");
        assert_eq!(filter_pattern(&all), "*.*");
    }

    #[test]
    fn native_open_dialog_accepts_its_filter_configuration() {
        let _apartment = ComApartment::initialize().expect("COM should initialize for the test");
        let filter = FileFilter {
            name: "PDF documents",
            extensions: &["pdf"],
        };
        let dialog =
            create_file_dialog(&[filter]).expect("the native Open dialog should initialize");
        assert!(!dialog.0.is_null());
    }

    #[test]
    fn dropped_paths_keep_their_spaces_and_non_ascii_letters() {
        let text = "C:\\Belgeler\\Şirket raporu ı.pdf";
        let units: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(path_from_units(&units), PathBuf::from(text));
        assert_eq!(path_from_units(&[]), PathBuf::new());
    }
}
