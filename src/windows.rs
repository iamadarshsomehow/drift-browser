//! Drift on Windows: startup, the message loop and the window procedure.

use crate::browser::App;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    hash::{Hash, Hasher},
    path::PathBuf,
};
use windows::{
    core::{w, Result, BOOL, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::ValidateRect,
        System::{Com::CoTaskMemFree, LibraryLoader::GetModuleHandleW, Ole::OleInitialize, Threading::*},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

const WM_JOBS: u32 = WM_APP + 1;
/// Sent by a second launch.
const WM_FORWARD: u32 = WM_APP + 2;

type Job = Box<dyn FnOnce(&mut App)>;
enum Queued {
    WithApp(Job),
    /// For dialogs and anything else that runs a message loop of its own, when nothing may hold the app.
    Free(Box<dyn FnOnce()>),
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static JOBS: RefCell<VecDeque<Queued>> = const { RefCell::new(VecDeque::new()) };
    static POSTED: Cell<bool> = const { Cell::new(false) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

fn queue(job: Queued) {
    JOBS.with_borrow_mut(|j| j.push_back(job));
    if !POSTED.replace(true) {
        _ = unsafe { PostMessageW(Some(WINDOW.get()), WM_JOBS, WPARAM(0), LPARAM(0)) };
    }
}

/// Runs a job from the message loop, in order. The engine must not be called from inside most of its own events.
pub fn later(job: impl FnOnce(&mut App) + 'static) {
    queue(Queued::WithApp(Box::new(job)));
}

pub fn later_free(job: impl FnOnce() + 'static) {
    queue(Queued::Free(Box::new(job)));
}

/// Runs at once, for events that need an answer. None: the app is busy further up the stack.
/// Jobs still queued stay queued: one of them may close the very view this event comes from.
pub fn now<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let (result, dirty) = APP.with(|app| app.try_borrow_mut().ok()?.as_mut().map(|a| {
        let r = f(a);
        (r, a.is_dirty())
    }))?;
    // What changed is told from the message loop too. So are jobs it came by while the app was busy.
    if dirty || JOBS.with_borrow(|j| !j.is_empty()) {
        later(|_| {});
    }
    Some(result)
}

fn drain() {
    loop {
        if APP.with(|a| a.try_borrow_mut().is_err()) {
            return;
        }
        let Some(job) = JOBS.with_borrow_mut(|j| j.pop_front()) else { break };
        match job {
            Queued::WithApp(f) => APP.with_borrow_mut(|a| _ = a.as_mut().map(f)),
            Queued::Free(f) => f(),
        }
    }
    APP.with(|a| {
        if let Some(app) = a.try_borrow_mut().ok().as_mut().and_then(|a| a.as_mut()) {
            app.flush();
        }
    });
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let done = LRESULT(0);
    match msg {
        WM_JOBS => {
            POSTED.set(false);
            drain();
            return done;
        }
        WM_FORWARD => {
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    _ = ShowWindow(hwnd, SW_RESTORE);
                }
                _ = SetForegroundWindow(hwnd);
            }
            return done;
        }
        WM_CLOSE => {
            later(|a| a.close_asked());
            return done;
        }
        // Windows may end the process as soon as this returns.
        WM_ENDSESSION if w.0 != 0 => {
            drain();
            _ = now(|a| a.save_and_wait());
        }
        WM_DESTROY => {
            if let Some(app) = APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.take())) {
                app.shut_down();
            }
            unsafe { PostQuitMessage(0) };
            return done;
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            if now(|a| a.paint()).is_none() {
                _ = unsafe { ValidateRect(Some(hwnd), None) };
            }
            return done;
        }
        _ => {
            if let Some(Some(result)) = now(|a| a.message(msg, w, l)) {
                return result;
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = p.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(p.0 as _));
        path
    }
}

/// How whoever started Drift wants its window: normally in front, but a shortcut or a script may say otherwise.
/// Read here because placing the window uses up what SW_SHOWDEFAULT would go by.
fn asked_to_show() -> SHOW_WINDOW_CMD {
    let mut info = STARTUPINFOW::default();
    unsafe { GetStartupInfoW(&mut info) };
    match SHOW_WINDOW_CMD(info.wShowWindow as i32) {
        how if info.dwFlags.contains(STARTF_USESHOWWINDOW) && how != SW_HIDE => how,
        _ => SW_SHOWNORMAL,
    }
}

pub fn say(text: &str) {
    unsafe { MessageBoxW(Some(WINDOW.get()), &HSTRING::from(text), &HSTRING::from(crate::fortress::NAME), MB_OK | MB_ICONINFORMATION) };
}

pub fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let chosen = std::iter::from_fn(|| args.next()).skip_while(|a| a != "--data").nth(1).map(PathBuf::from);
    let folder = chosen.or_else(|| known_folder(&FOLDERID_LocalAppData).map(|p| p.join(crate::fortress::NAME))).ok_or(E_FAIL)?;
    let folder = std::path::absolute(&folder).unwrap_or(folder);
    if let Err(e) = std::fs::create_dir_all(&folder) {
        say(&format!("Drift can't use the folder {}.\n{e}", folder.display()));
        return Ok(());
    }

    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(None)?;

        // One window per data folder: a second launch only brings the first window forward.
        let mut hash = std::hash::DefaultHasher::new();
        folder.to_string_lossy().to_lowercase().hash(&mut hash);
        let class = HSTRING::from(format!("Drift-{:016x}", hash.finish()));
        let alone = CreateMutexW(None, false, &class)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            // The first one may only be starting. One without a window for longer has saved everything and is
            // held up by Windows on its way out, so it must not keep a new one from opening.
            for _ in 0..30 {
                if let Ok(first) = FindWindowW(&class, PCWSTR::null()) {
                    _ = AllowSetForegroundWindow(ASFW_ANY);
                    _ = PostMessageW(Some(first), WM_FORWARD, WPARAM(0), LPARAM(0));
                    return Ok(());
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
        }

        let instance = GetModuleHandleW(None)?;
        let icon = LoadIconW(Some(instance.into()), PCWSTR(1 as _)).unwrap_or_default();
        let class_info = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(window_proc), hInstance: instance.into(), hIcon: icon, hCursor: LoadCursorW(None, IDC_ARROW)?, lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() };
        if RegisterClassW(&class_info) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), &class, w!("Drift"), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 1200, 800, None, None, Some(instance.into()), None)?;
        WINDOW.set(hwnd);
        let downloads = known_folder(&FOLDERID_Downloads).unwrap_or_else(|| folder.join("Downloads"));
        let app = App::new(hwnd, folder, downloads.to_string_lossy().into_owned())?;
        APP.set(Some(app));
        // Showing the window sends it messages the app must be free to answer.
        if let Some((placement, max)) = now(|a| a.start()) {
            _ = SetWindowPlacement(hwnd, &placement);
            _ = ShowWindow(hwnd, match asked_to_show() {
                SW_SHOWNORMAL if max => SW_SHOWMAXIMIZED,
                how => how,
            });
            _ = now(|a| a.begin());
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0) == BOOL(1) {
            _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        _ = CloseHandle(alone);
    }
    Ok(())
}
