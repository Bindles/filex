//! The Windows shell: one instance, the tray icon and the global hotkey.
//!
//! The shell window is a hidden top-level window on the main thread. GPUI's
//! Win32 message loop delivers its messages, so a tray click, a hotkey or a
//! second launch can call into the app without a second thread or any IPC.

use gpui::{App, AsyncApp};
use std::cell::RefCell;
use std::ffi::c_void;
use std::time::Instant;

type Handle = *mut c_void;

const WM_NULL: u32 = 0x0000;
const WM_COMMAND: u32 = 0x0111;
const WM_HOTKEY: u32 = 0x0312;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_CONTEXTMENU: u32 = 0x007B;
const WM_APP: u32 = 0x8000;
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW: u32 = WM_APP + 2;

const ID_OPEN: u32 = 1;
const ID_PAUSE: u32 = 2;
const ID_RESUME: u32 = 3;
const ID_QUIT: u32 = 4;

const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x0000_0001;
const NIF_ICON: u32 = 0x0000_0002;
const NIF_TIP: u32 = 0x0000_0004;

const MF_STRING: u32 = 0x0000_0000;
const MF_GRAYED: u32 = 0x0000_0001;
const MF_SEPARATOR: u32 = 0x0000_0800;
const TPM_RIGHTBUTTON: u32 = 0x0000_0002;
const TPM_BOTTOMALIGN: u32 = 0x0000_0020;
const TPM_RETURNCMD: u32 = 0x0000_0100;

const MOD_CONTROL: u32 = 0x0002;
const MOD_SHIFT: u32 = 0x0004;
const MOD_NOREPEAT: u32 = 0x4000;
const VK_SPACE: u32 = 0x20;
const VK_P: u32 = 0x50;
const VK_R: u32 = 0x52;
const HOTKEY_OPEN: i32 = 1;
const HOTKEY_PAUSE: i32 = 2;
const HOTKEY_RESUME: i32 = 3;

const ERROR_ALREADY_EXISTS: u32 = 183;
const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const IDI_APPLICATION: usize = 32512;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct WndClassExW {
    cb_size: u32,
    style: u32,
    wnd_proc: Option<unsafe extern "system" fn(Handle, u32, usize, isize) -> isize>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu_name: *const u16,
    class_name: *const u16,
    icon_small: Handle,
}

#[repr(C)]
struct NotifyIconDataW {
    cb_size: u32,
    hwnd: Handle,
    u_id: u32,
    u_flags: u32,
    callback_message: u32,
    h_icon: Handle,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid_item: [u8; 16],
    balloon_icon: Handle,
}

#[link(name = "shell32")]
extern "system" {
    fn Shell_NotifyIconW(message: u32, data: *const NotifyIconDataW) -> i32;
}

extern "system" {
    fn CreateMutexW(attrs: *mut c_void, owner: i32, name: *const u16) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetLastError() -> u32;
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn RegisterClassExW(class: *const WndClassExW) -> u16;
    fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        param: *mut c_void,
    ) -> Handle;
    fn DestroyWindow(hwnd: Handle) -> i32;
    fn DefWindowProcW(hwnd: Handle, msg: u32, wparam: usize, lparam: isize) -> isize;
    fn FindWindowW(class: *const u16, title: *const u16) -> Handle;
    fn PostMessageW(hwnd: Handle, msg: u32, wparam: usize, lparam: isize) -> i32;
    fn Sleep(ms: u32);
    fn RegisterHotKey(hwnd: Handle, id: i32, modifiers: u32, key: u32) -> i32;
    fn UnregisterHotKey(hwnd: Handle, id: i32) -> i32;
    fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    fn CreatePopupMenu() -> Handle;
    fn AppendMenuW(menu: Handle, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenuEx(
        menu: Handle,
        flags: u32,
        x: i32,
        y: i32,
        hwnd: Handle,
        params: *mut c_void,
    ) -> i32;
    fn DestroyMenu(menu: Handle) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: Handle) -> i32;
}

/// What the shell asks the window to do. Open and Resume both bring it back.
pub struct Callbacks {
    pub open: fn(&mut App),
    pub pause: fn(&mut App),
    pub resume: fn(&mut App),
    pub inbox: fn(&mut App),
    pub quit: fn(&mut App),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestKind {
    Open,
    Resume,
    Inbox,
}

struct ShellState {
    app: AsyncApp,
    hwnd: Handle,
    open: fn(&mut App),
    pause: fn(&mut App),
    resume: fn(&mut App),
    inbox: fn(&mut App),
    quit: fn(&mut App),
}

thread_local! {
    static STATE: RefCell<Option<ShellState>> = const { RefCell::new(None) };
    static REQUEST: RefCell<Option<Instant>> = const { RefCell::new(None) };
    static KIND: RefCell<Option<RequestKind>> = const { RefCell::new(None) };
}

/// One process holds the named mutex. The handle closes when this value drops.
pub struct Instance {
    handle: Handle,
}

impl Drop for Instance {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn mutex_name() -> String {
    std::env::var("FILEX_SINGLE_INSTANCE")
        .unwrap_or_else(|_| "Local\\Filex.SingleInstance".to_string())
}

/// Claims the single-instance mutex. Returns `None` when another Filex owns it.
pub fn claim() -> Option<Instance> {
    claim_named(&mutex_name())
}

fn claim_named(name: &str) -> Option<Instance> {
    let name = wide(name);
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
    if handle.is_null() {
        // Without a mutex, run anyway: a single process without a shell is
        // better than refusing to start.
        return Some(Instance { handle });
    }
    let error = unsafe { GetLastError() };
    if error == ERROR_ALREADY_EXISTS {
        unsafe {
            CloseHandle(handle);
        }
        return None;
    }
    Some(Instance { handle })
}

/// Asks the first instance to show its window. Returns false if it never
/// answered, for example while it is still starting.
pub fn wake_existing() -> bool {
    let class = wide("FilexShell");
    for _ in 0..60 {
        let hwnd = unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if !hwnd.is_null() && unsafe { PostMessageW(hwnd, WM_SHOW, 0, 0) } != 0 {
            return true;
        }
        unsafe {
            Sleep(50);
        }
    }
    false
}

/// Builds the hidden shell window, adds the tray icon and registers the
/// global hotkey. Must run on the thread that runs the GPUI message loop.
pub fn install(app: AsyncApp, callbacks: Callbacks) {
    let hwnd = unsafe { create_shell_window() };
    if hwnd.is_null() {
        eprintln!("shell: cannot create the shell window: error {}", unsafe {
            GetLastError()
        });
        return;
    }
    let tray = add_tray(hwnd);
    let hotkey = register_hotkey(hwnd, HOTKEY_OPEN, VK_SPACE, "Ctrl+Shift+Space");
    let pause = register_hotkey(hwnd, HOTKEY_PAUSE, VK_P, "Ctrl+Shift+P");
    let resume = register_hotkey(hwnd, HOTKEY_RESUME, VK_R, "Ctrl+Shift+R");
    println!(
        "tray_ready={tray} hotkey_ready={hotkey} hotkey_pause_ready={pause} hotkey_resume_ready={resume}"
    );
    STATE.with(|cell| {
        *cell.borrow_mut() = Some(ShellState {
            app,
            hwnd,
            open: callbacks.open,
            pause: callbacks.pause,
            resume: callbacks.resume,
            inbox: callbacks.inbox,
            quit: callbacks.quit,
        })
    });
}

fn register_hotkey(hwnd: Handle, id: i32, key: u32, name: &str) -> bool {
    let ok = unsafe {
        RegisterHotKey(hwnd, id, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, key) != 0
    };
    if !ok {
        eprintln!(
            "shell: {name} is already taken: error {}",
            unsafe { GetLastError() }
        );
    }
    ok
}

/// The moment a shell action asked for the window, if one did.
pub fn take_request() -> Option<Instant> {
    REQUEST.with(|slot| slot.borrow_mut().take())
}

/// Why the shell asked for the window. `None` means no answer is waiting.
pub fn take_kind() -> Option<RequestKind> {
    KIND.with(|slot| slot.borrow_mut().take())
}

/// Removes the tray icon, unregisters the keys and destroys the hidden window.
pub fn cleanup() {
    let state = STATE.with(|cell| cell.borrow_mut().take());
    if let Some(state) = state {
        unsafe {
            remove_tray(state.hwnd);
            UnregisterHotKey(state.hwnd, HOTKEY_OPEN);
            UnregisterHotKey(state.hwnd, HOTKEY_PAUSE);
            UnregisterHotKey(state.hwnd, HOTKEY_RESUME);
            if !state.hwnd.is_null() {
                DestroyWindow(state.hwnd);
            }
        }
    }
}

fn call(target: fn(&mut App)) {
    let app = STATE.with(|cell| cell.borrow().as_ref().map(|state| state.app.clone()));
    if let Some(app) = app {
        app.update(|cx| target(cx));
    }
}

fn request_open(kind: RequestKind) {
    let target = STATE.with(|cell| {
        cell.borrow().as_ref().map(|state| match kind {
            RequestKind::Open => state.open,
            RequestKind::Resume => state.resume,
            RequestKind::Inbox => state.inbox,
        })
    });
    let Some(target) = target else {
        return;
    };
    REQUEST.with(|slot| *slot.borrow_mut() = Some(Instant::now()));
    KIND.with(|slot| *slot.borrow_mut() = Some(kind));
    call(target);
}

fn request_pause() {
    let target = STATE.with(|cell| cell.borrow().as_ref().map(|state| state.pause));
    if let Some(target) = target {
        call(target);
    }
}

fn request_inbox() {
    request_open(RequestKind::Inbox);
}

fn request_quit() {
    let target = STATE.with(|cell| cell.borrow().as_ref().map(|state| state.quit));
    if let Some(target) = target {
        call(target);
    }
}

fn handle_command(id: u32) {
    match id {
        ID_OPEN => request_open(RequestKind::Open),
        ID_PAUSE => request_pause(),
        ID_RESUME => request_open(RequestKind::Resume),
        ID_QUIT => request_quit(),
        _ => {}
    }
}

fn show_menu(hwnd: Handle) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let open = wide("Open");
        let pause = wide("Pause");
        let resume = wide("Resume");
        let quit = wide("Quit");
        AppendMenuW(menu, MF_STRING, ID_OPEN as usize, open.as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ID_PAUSE as usize, pause.as_ptr());
        AppendMenuW(menu, MF_STRING, ID_RESUME as usize, resume.as_ptr());
        let _ = MF_GRAYED;
        AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
        AppendMenuW(menu, MF_STRING, ID_QUIT as usize, quit.as_ptr());
        let mut point = Point { x: 0, y: 0 };
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let command = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            point.x,
            point.y,
            hwnd,
            std::ptr::null_mut(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        if command > 0 {
            handle_command(command as u32);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: Handle,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    match msg {
        WM_TRAY => {
            let event = (lparam as usize & 0xffff) as u32;
            if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                request_open(RequestKind::Open);
            } else if event == WM_RBUTTONUP || event == WM_CONTEXTMENU {
                show_menu(hwnd);
            }
            0
        }
        WM_SHOW => {
            request_open(RequestKind::Open);
            0
        }
        WM_HOTKEY => {
            match wparam as i32 {
                // Ctrl+Shift+Space is the Inbox line (DESIGN section 12).
                HOTKEY_OPEN => request_inbox(),
                HOTKEY_PAUSE => request_pause(),
                HOTKEY_RESUME => request_open(RequestKind::Resume),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            handle_command((wparam & 0xffff) as u32);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn create_shell_window() -> Handle {
    let instance = GetModuleHandleW(std::ptr::null());
    let class = wide("FilexShell");
    let title = wide("FilexShell");
    let window_class = WndClassExW {
        cb_size: std::mem::size_of::<WndClassExW>() as u32,
        style: 0,
        wnd_proc: Some(wnd_proc),
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: std::ptr::null_mut(),
        cursor: std::ptr::null_mut(),
        background: std::ptr::null_mut(),
        menu_name: std::ptr::null(),
        class_name: class.as_ptr(),
        icon_small: std::ptr::null_mut(),
    };
    if RegisterClassExW(&window_class) == 0 {
        let error = GetLastError();
        if error != ERROR_CLASS_ALREADY_EXISTS {
            return std::ptr::null_mut();
        }
    }
    CreateWindowExW(
        0,
        class.as_ptr(),
        title.as_ptr(),
        0,
        0,
        0,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
        instance,
        std::ptr::null_mut(),
    )
}

fn tray_data(hwnd: Handle) -> NotifyIconDataW {
    let mut data: NotifyIconDataW = unsafe { std::mem::zeroed() };
    data.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
    data.hwnd = hwnd;
    data.u_id = 1;
    data.u_flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.callback_message = WM_TRAY;
    data.h_icon = unsafe { LoadIconW(std::ptr::null_mut(), IDI_APPLICATION as *const u16) };
    let tip = wide("Filex - Ctrl+Shift+Space for a note");
    for (slot, unit) in data.tip.iter_mut().zip(tip).take(127) {
        *slot = unit;
    }
    data
}

fn add_tray(hwnd: Handle) -> bool {
    let data = tray_data(hwnd);
    unsafe { Shell_NotifyIconW(NIM_ADD, &data) != 0 }
}

fn remove_tray(hwnd: Handle) {
    let mut data: NotifyIconDataW = unsafe { std::mem::zeroed() };
    data.cb_size = std::mem::size_of::<NotifyIconDataW>() as u32;
    data.hwnd = hwnd;
    data.u_id = 1;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

extern "system" {
    fn OpenClipboard(hwnd: Handle) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: Handle) -> Handle;
    fn CloseClipboard() -> i32;
    fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    fn GlobalLock(mem: Handle) -> *mut c_void;
    fn GlobalUnlock(mem: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
}

#[repr(C)]
struct ProcessMemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
}

#[link(name = "psapi")]
extern "system" {
    fn GetProcessMemoryInfo(
        process: Handle,
        counters: *mut ProcessMemoryCounters,
        cb: u32,
    ) -> i32;
}

/// Copies text to the Windows clipboard. Used by the crash-note button.
pub fn copy_to_clipboard(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return false;
        }
        EmptyClipboard();
        let mem = GlobalAlloc(0x0002, bytes); // GMEM_MOVEABLE
        if mem.is_null() {
            CloseClipboard();
            return false;
        }
        let ptr = GlobalLock(mem) as *mut u16;
        if ptr.is_null() {
            CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
        GlobalUnlock(mem);
        let ok = !SetClipboardData(13, mem).is_null(); // CF_UNICODETEXT
        CloseClipboard();
        ok
    }
}

/// The working set of this process in MB, for the About speed panel.
pub fn memory_mb() -> f64 {
    let mut counters = ProcessMemoryCounters {
        cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
    };
    let ok = unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok == 0 {
        0.0
    } else {
        counters.working_set_size as f64 / (1024.0 * 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_sees_the_first_holder() {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "Local\\Filex.Test.{}.{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let first = claim_named(&name).expect("first claim wins");
        assert!(claim_named(&name).is_none(), "second claim is refused");
        drop(first);
        assert!(
            claim_named(&name).is_some(),
            "after the holder exits, the name is free again"
        );
    }
}
