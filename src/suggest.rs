//! Asks the search engine for suggestions on a thread of its own: no cookies, no redirects, and no long waits. The first answer of a slow connection may take two seconds.

use crate::address;
use std::{ffi::c_void, ptr, sync::mpsc::*, time::Duration};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};

/// Closes itself. WinHTTP handles are plain pointers.
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}
fn handle(h: *mut c_void) -> Option<Handle> {
    (!h.is_null()).then_some(Handle(h))
}

/// Sends the words asked about and the address to ask. `done` gets the words and the answers.
pub fn start(done: impl Fn(String, Vec<String>) + Send + 'static) -> Sender<(String, String)> {
    let (tx, rx) = channel::<(String, String)>();
    std::thread::spawn(move || {
        let Some(session) = handle(unsafe { WinHttpOpen(w!("Mozilla/5.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) }) else { return };
        _ = unsafe { WinHttpSetTimeouts(session.0, 2500, 2500, 2500, 2500) };
        while let Ok(mut ask) = rx.recv() {
            // Only the last of several quick questions is worth asking.
            loop {
                match rx.recv_timeout(Duration::from_millis(120)) {
                    Ok(newer) => ask = newer,
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            if let Some(body) = get(&session, &ask.1) {
                let words = address::suggestions(&body, &ask.0);
                done(ask.0, words);
            }
        }
    });
    tx
}

fn get(session: &Handle, url: &str) -> Option<Vec<u8>> {
    let path = url.strip_prefix("https://")?;
    let at = path.find('/')?;
    unsafe {
        let host = handle(WinHttpConnect(session.0, &HSTRING::from(&path[..at]), 443, 0))?;
        let request = handle(WinHttpOpenRequest(host.0, w!("GET"), &HSTRING::from(&path[at..]), PCWSTR::null(), PCWSTR::null(), ptr::null(), WINHTTP_FLAG_SECURE))?;
        let off = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION;
        WinHttpSetOption(Some(request.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off.to_ne_bytes())).ok()?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request.0, ptr::null_mut()).ok()?;
        let (mut status, mut size) = (0u32, 4u32);
        WinHttpQueryHeaders(request.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut status as *mut _ as _), &mut size, ptr::null_mut()).ok()?;
        let mut body = vec![];
        while status == 200 && body.len() < 65536 {
            let mut part = [0u8; 4096];
            let mut read = 0;
            WinHttpReadData(request.0, part.as_mut_ptr() as _, part.len() as u32, &mut read).ok()?;
            if read == 0 {
                return Some(body);
            }
            body.extend_from_slice(&part[..read as usize]);
        }
        None
    }
}
