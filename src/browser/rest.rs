//! Resting: with no page open Drift lets the engine go, and shows a still picture of its own window instead. The first
//! press, key or drop starts the engine again; what was typed or clicked meanwhile is passed on once it is there.

use super::*;
use std::hash::{Hash, Hasher};
use windows::Win32::{
    Graphics::Imaging::*,
    System::{DataExchange::*, Memory::*},
};

/// How long nothing has to happen first.
const PATIENCE: f64 = 12.0;
/// How many pictures are kept, for windows and tabs that come back the same way.
const KEPT: usize = 3;

type Job = Box<dyn FnOnce(&mut App)>;

#[derive(Default)]
pub(super) struct Rest {
    /// Nothing needed the engine at the start; `begin` decides.
    pub undecided: bool,
    still: Option<Still>,
    waking: bool,
    typed: String,
    press: Option<(u32, WPARAM, LPARAM)>,
    jobs: Vec<Job>,
    caret: bool,
}

/// The picture: runs of the same pixel, so a mostly plain window takes little room.
struct Still {
    key: u64,
    size: (i32, i32),
    /// Where the address field's caret stands: left, top, height.
    caret: [i32; 3],
    runs: Vec<(u32, u32)>,
}

impl Still {
    fn new(key: u64, size: (i32, i32), caret: [i32; 3], pixels: &[u32]) -> Self {
        let runs = pixels.chunk_by(|a, b| a == b).map(|r| (r.len() as u32, r[0])).collect();
        Self { key, size, caret, runs }
    }

    fn write(&self) -> Vec<u8> {
        let head = [self.size.0, self.size.1, self.caret[0], self.caret[1], self.caret[2]];
        head.iter().flat_map(|n| n.to_le_bytes()).chain(self.runs.iter().flat_map(|(n, p)| [n.to_le_bytes(), p.to_le_bytes()]).flatten()).collect()
    }

    fn read(key: u64, bytes: &[u8]) -> Option<Self> {
        let words: Vec<u32> = bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        let (head, rest) = words.split_at_checked(5)?;
        let n = |i: usize| head[i] as i32;
        let still = Self { key, size: (n(0), n(1)), caret: [n(2), n(3), n(4)], runs: rest.chunks_exact(2).map(|r| (r[0], r[1])).collect() };
        let whole = still.runs.iter().map(|r| r.0 as u64).sum::<u64>() == n(0).max(0) as u64 * n(1).max(0) as u64;
        (whole && bytes.len() % 4 == 0 && rest.len() % 2 == 0).then_some(still)
    }

    fn pixels(&self) -> Vec<u32> {
        let mut all = Vec::with_capacity(self.size.0 as usize * self.size.1 as usize);
        self.runs.iter().for_each(|&(n, p)| all.resize(all.len() + n as usize, p));
        all
    }
}

/// A PNG's pixels as the window wants them.
fn decode(png: &[u8]) -> Result<((i32, i32), Vec<u32>)> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let same = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame)?;
        let (mut w, mut h) = (0, 0);
        same.GetSize(&mut w, &mut h)?;
        let mut pixels = vec![0u32; w as usize * h as usize];
        let bytes = std::slice::from_raw_parts_mut(pixels.as_mut_ptr() as *mut u8, pixels.len() * 4);
        same.CopyPixels(std::ptr::null(), w * 4, bytes)?;
        Ok(((w as i32, h as i32), pixels))
    }
}

/// On a scaled screen the engine rounds a picture's size up.
fn trim(from: (i32, i32), pixels: Vec<u32>, to: (i32, i32)) -> Option<Vec<u32>> {
    let fits = |a: i32, b: i32| b > 0 && (0..3).contains(&(a - b));
    (fits(from.0, to.0) && fits(from.1, to.1)).then(|| pixels.chunks_exact(from.0 as usize).take(to.1 as usize).flat_map(|row| &row[..to.0 as usize]).copied().collect())
}

fn copied_text(hwnd: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(hwnd)).ok()?;
        let text = GetClipboardData(13).ok().and_then(|h| { // CF_UNICODETEXT
            let h = HGLOBAL(h.0);
            let p = GlobalLock(h) as *const u16;
            if p.is_null() {
                return None;
            }
            let all = std::slice::from_raw_parts(p, GlobalSize(h) / 2);
            let text = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or(&[]));
            _ = GlobalUnlock(h);
            Some(text)
        });
        _ = CloseClipboard();
        text.map(|t| t.chars().filter(|c| !c.is_control()).take(20_000).collect())
    }
}

/// Someone who has the screen read to them needs the real interface.
fn screen_is_read() -> bool {
    let mut on = BOOL(0);
    _ = unsafe { SystemParametersInfoW(SPI_GETSCREENREADER, 0, Some(&mut on as *mut _ as _), Default::default()) };
    on.as_bool()
}

impl App {
    fn client(&self) -> (i32, i32) {
        let mut r = RECT::default();
        _ = unsafe { GetClientRect(self.hwnd, &mut r) };
        (r.right, r.bottom)
    }

    /// Everything the window shows with no page open. The same number means the same picture.
    fn still_key(&self) -> u64 {
        let place = |id: &Value| self.tabs.iter().position(|t| id == t.id);
        let mut state = self.state();
        state["platform"] = json!(env!("DRIFT_VERSION"));
        state["active"] = json!(place(&state["active"]));
        state["tiles"] = Value::Null;
        for t in state["tabs"].as_array_mut().into_iter().flatten() {
            t["id"] = Value::Null;
            t["tiled"] = json!(place(&t["tiled"]));
        }
        let mut hash = std::hash::DefaultHasher::new();
        (state.to_string(), self.prefs.message().to_string(), self.client(), self.look().glass.is_some()).hash(&mut hash);
        hash.finish()
    }

    fn stills(&self) -> PathBuf {
        self.folder.join("Resting")
    }

    /// Nothing on screen or in memory needs the engine.
    fn idle(&self) -> bool {
        self.tabs.iter().all(|t| t.view == 0 && t.target.is_none() && (!t.private || fortress::ON && t.blank()))
            && self.visible().iter().all(|id| self.tab(*id).is_some_and(Tab::blank))
            && self.group(self.active).is_none()
            && self.parked.is_empty()
            && !self.settings
            && self.field.is_none()
            && self.menu.is_none()
            && self.question.is_none()
            && self.carry.is_none()
            && self.floating.is_none()
            && !self.recording
            && !self.minimized
            && !self.is_full()
    }

    fn may_rest(&self) -> bool {
        self.ui_ready && self.blocker_done && self.rest.still.is_none() && self.used.elapsed().as_secs_f64() > PATIENCE && self.idle() && !screen_is_read()
    }

    /// Once the window is on screen: with a picture that fits, the engine can wait until it is needed.
    pub fn begin(&mut self) {
        if !std::mem::take(&mut self.rest.undecided) {
            return;
        }
        let key = self.still_key();
        let found = std::fs::read(self.stills().join(format!("{key:016x}"))).ok().and_then(|b| Still::read(key, &b)).filter(|s| s.size == self.client());
        match found.filter(|_| self.idle() && !screen_is_read()) {
            Some(still) => {
                self.rest.still = Some(still);
                self.repaint();
                self.show_caret();
            }
            None => self.start_engine(),
        }
    }

    /// Called every few seconds while the engine runs.
    pub(super) fn consider_rest(&mut self) {
        self.drop_spare();
        if !self.may_rest() {
            return;
        }
        self.with_input(|i, s| i.left(s));
        let Some(wv) = self.ui.as_ref().map(|u| u.wv.clone()) else { return };
        let (view, used) = (self.ui_view, self.used);
        let calm = move |a: &App| a.ui_view == view && a.used == used && a.may_rest();
        // The interface says no if something was typed or is still on screen, and otherwise where the caret stands.
        let asked = json!({"expression": "resting()", "awaitPromise": true, "returnByValue": true});
        _ = self.devtools(&wv.clone(), "Runtime.evaluate", asked, move |a, reply| {
            let spot: Vec<f64> = reply["result"]["value"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect();
            let (&[x, y, h], true) = (&spot[..], calm(a)) else { return };
            let caret = [x, y, h].map(|v| (v * a.scale).round() as i32);
            let key = a.still_key();
            _ = a.devtools(&wv, "Page.captureScreenshot", json!({"format": "png", "optimizeForSpeed": true}), move |a, reply| {
                if !calm(a) || a.still_key() != key {
                    return;
                }
                match decode(&store::from_base64(reply["data"].as_str().unwrap_or(""))) {
                    Ok((size, pixels)) => match trim(size, pixels, a.client()) {
                        Some(pixels) => a.go_to_rest(Still::new(key, a.client(), caret, &pixels)),
                        None => a.log("resting", format!("a picture of {size:?} for a window of {:?}", a.client())),
                    },
                    Err(e) => a.log("resting", e),
                }
            });
        });
    }

    fn go_to_rest(&mut self, still: Still) {
        let folder = self.stills();
        _ = std::fs::create_dir_all(&folder);
        let mut old: Vec<_> = std::fs::read_dir(&folder).into_iter().flatten().flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
        old.sort();
        let extra = (old.len() + 1).saturating_sub(KEPT);
        old.iter().take(extra).for_each(|f| _ = std::fs::remove_file(&f.1));
        self.saver.write(folder.join(format!("{:016x}", still.key)), still.write());

        // The picture lies ready under the interface before that goes.
        self.rest = Rest { still: Some(still), ..Default::default() };
        self.repaint();
        self.stop_timer(TIMER_REST);
        self.stop_timer(TIMER_BLOCKER);
        self.dying = self.env.take().map(|env| (env, vec![]));
        self.ui = None;
        self.stage.clear();
        (self.ui_view, self.ui_ready) = (0, false);
        (self.blocker, self.blocker_done) = (None, false);
        self.forget_private();
        self.regions.clear();
        self.input = Input::default();
        self.focus = Which::Ui;
        if unsafe { GetForegroundWindow() } == self.hwnd {
            _ = unsafe { SetFocus(Some(self.hwnd)) };
        }
        self.show_caret();
    }

    fn repaint(&self) {
        unsafe {
            _ = InvalidateRect(Some(self.hwnd), None, false);
            // Not at once: painting asks for the app, which is in use here.
        }
    }

    /// The engine that was let go has gone. True: that was all there is to do.
    pub(super) fn rested(&mut self) -> bool {
        if self.rest.still.is_none() {
            return false;
        }
        self.stop_timer(TIMER_ENGINE);
        self.dying = None;
        if self.rest.waking && self.env.is_none() {
            self.start_engine();
        }
        true
    }

    pub(super) fn wake(&mut self) {
        if self.rest.still.is_none() || std::mem::replace(&mut self.rest.waking, true) {
            return;
        }
        // A new engine must not meet the old one on its way out.
        if self.dying.is_some() { self.timer(TIMER_ENGINE, 4000) } else { self.start_engine() }
    }

    pub(super) fn waking(&self) -> bool {
        self.rest.still.is_some()
    }

    /// The interface is there again. It gets what was typed first, and a moment to draw itself before the picture goes.
    pub(super) fn woken(&mut self) {
        self.hide_caret();
        self.hand_over();
        if self.rest.still.is_none() {
            return;
        }
        self.timer(TIMER_WOKEN, 90);
    }

    /// Someone types, so a page is about to be asked for. Its view is made beside the interface, not after it.
    pub(super) fn get_page_ready(&mut self) {
        if self.active().blank() && !self.active().private {
            self.make_view(self.active);
        }
    }

    pub(super) fn typing_at_rest(&self) -> bool {
        !self.rest.typed.is_empty()
    }

    /// Enter was pressed before the interface was there to hear it. What it would do with these words needs no interface.
    fn go_early(&mut self) {
        let Some((line, _)) = self.rest.typed.split_once('\r') else { return };
        let mut text = String::new();
        for c in line.chars() {
            if c == '\u{8}' { _ = text.pop() } else { text.push(c) }
        }
        self.rest.typed.clear();
        self.go(self.meant(&text, false));
    }

    /// A page that was made ready and never asked for.
    fn drop_spare(&mut self) {
        let spare = |t: &Tab| t.blank() && t.view != 0 && t.target.is_none() && t.pending.is_none() && t.popup.is_none();
        if self.used.elapsed().as_secs_f64() > PATIENCE {
            self.tabs.iter_mut().filter(|t| spare(t)).for_each(|t| _ = unload(t));
        }
    }

    fn hand_over(&mut self) {
        let typed = std::mem::take(&mut self.rest.typed);
        if !typed.is_empty() {
            self.send(json!({"type": "typed", "text": typed}));
        }
    }

    pub(super) fn picture_gone(&mut self) {
        self.stop_timer(TIMER_WOKEN);
        let rest = std::mem::take(&mut self.rest);
        self.repaint();
        if let Some((msg, w, l)) = rest.press {
            let (up, plain) = (WPARAM(w.0 & !0x73), msg);
            _ = self.message(WM_MOUSEMOVE, up, l);
            _ = self.message(plain, w, l);
            _ = self.message(plain + 1, up, l);
        }
        rest.jobs.into_iter().for_each(|job| later(job));
    }

    /// Runs a command, after the engine is back if it was resting.
    pub(super) fn when_awake(&mut self, job: impl FnOnce(&mut App) + 'static) {
        if self.rest.still.is_none() {
            return later(job);
        }
        self.rest.jobs.push(Box::new(job));
        self.wake();
    }

    /// The window changed under the picture.
    pub(super) fn check_still(&mut self) {
        if !self.minimized && self.rest.still.as_ref().is_some_and(|s| s.key != self.still_key()) {
            self.wake();
        }
    }

    pub(super) fn still_message(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let done = Some(LRESULT(0));
        if msg == WM_CHAR && self.active().blank() && !self.settings {
            match char::from_u32(w.0 as u32) {
                Some('\u{16}') => self.rest.typed += &copied_text(self.hwnd).unwrap_or_default(),
                Some(c) if c == '\r' || c == '\u{8}' || !c.is_control() => self.rest.typed.push(c),
                // Half of a character beyond the first 65536; the interface takes the next ones itself.
                _ => return done,
            }
            if self.ui_ready {
                self.hand_over();
            } else {
                self.wake();
                self.get_page_ready();
                self.go_early();
            }
            return done;
        }
        self.rest.still.as_ref()?;
        match msg {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                self.rest.press = Some((msg, w, l));
                self.wake();
                done
            }
            WM_MOUSEWHEEL => {
                self.wake();
                done
            }
            WM_MOUSEFIRST..=WM_MOUSELAST => done,
            WM_SETFOCUS => {
                self.show_caret();
                done
            }
            WM_KILLFOCUS => {
                self.hide_caret();
                done
            }
            _ => None,
        }
    }

    fn show_caret(&mut self) {
        let Some(still) = self.rest.still.as_ref().filter(|_| !self.rest.waking && !self.rest.caret && unsafe { GetFocus() } == self.hwnd) else { return };
        let [x, y, h] = still.caret;
        unsafe {
            if CreateCaret(self.hwnd, None, self.scale.round().max(1.0) as i32, h).is_ok() {
                _ = SetCaretPos(x, y);
                _ = ShowCaret(Some(self.hwnd));
                self.rest.caret = true;
            }
        }
    }

    fn hide_caret(&mut self) {
        if std::mem::take(&mut self.rest.caret) {
            _ = unsafe { DestroyCaret() };
        }
    }

    /// Paints the picture, if there is one that fits.
    pub(super) fn paint_still(&self) -> bool {
        let Some(still) = self.rest.still.as_ref().filter(|s| s.size == self.client()) else { return false };
        layers::paint_pixels(self.hwnd, still.size, &still.pixels());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_come_back() {
        let pixels = [7, 7, 7, 9, 9, 0xff00_ff00];
        let still = Still::new(5, (3, 2), [1, 0, 2], &pixels);
        assert_eq!(still.runs, [(3, 7), (2, 9), (1, 0xff00_ff00)]);
        let bytes = still.write();
        let again = Still::read(5, &bytes).unwrap();
        assert_eq!((again.size, again.caret, again.pixels()), ((3, 2), [1, 0, 2], pixels.to_vec()));
        assert_eq!(trim((3, 2), vec![1, 2, 3, 4, 5, 6], (2, 1)), Some(vec![1, 2]));
        assert_eq!(trim((3, 2), vec![0; 6], (4, 2)), None);
        // One that was cut off is not used.
        assert!(Still::read(5, &bytes[..bytes.len() - 8]).is_none() && Still::read(5, &bytes[..7]).is_none() && Still::read(5, &[]).is_none());
    }
}
