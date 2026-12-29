//! The window's layers: DirectComposition, WebView2 creation, the frame behind them, and input routing.

use crate::tiles::Rect;
use std::collections::HashMap;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{
    core::{*, Result},
    Win32::{
        Foundation::*,
        Graphics::{DirectComposition::*, Dwm::*, Gdi::*},
        System::{Com::IDataObject, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::{
            Accessibility::*,
            Controls::MARGINS,
            Input::{KeyboardAndMouse::*, Pointer::*},
            WindowsAndMessaging::*,
        },
    },
};

/// Calls a WebView2 getter that fills in a string the caller must free.
pub fn text(get: impl FnOnce(*mut PWSTR) -> Result<()>) -> String {
    let mut p = PWSTR::null();
    if get(&mut p).is_ok() { take_pwstr(p) } else { String::new() }
}

pub fn flag(get: impl FnOnce(*mut BOOL) -> Result<()>) -> bool {
    let mut b = BOOL(0);
    get(&mut b).is_ok() && b.as_bool()
}

/// One WebView2 hosted in a visual. Closed when dropped.
pub struct Layer {
    pub comp: ICoreWebView2CompositionController,
    pub ctl: ICoreWebView2Controller,
    pub wv: ICoreWebView2,
    visual: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    lean: std::cell::Cell<bool>,
}

impl Layer {
    /// While nobody sees it, the engine is asked to give back what this view can do without. It still runs.
    pub fn lean(&self, on: bool) {
        if self.lean.replace(on) != on {
            let level = if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
            _ = self.wv.cast::<ICoreWebView2_19>().and_then(|w| unsafe { w.SetMemoryUsageTargetLevel(level) });
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        _ = unsafe { self.ctl.Close() };
    }
}

impl Layer {
    pub fn focus(&self) {
        _ = unsafe { self.ctl.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }

    pub fn scale(&self) -> f64 {
        let mut s = 1.0;
        _ = self.ctl.cast::<ICoreWebView2Controller3>().and_then(|c| unsafe { c.RasterizationScale(&mut s) });
        s
    }

    fn cursor(&self) -> HCURSOR {
        let mut c = HCURSOR::default();
        _ = unsafe { self.comp.Cursor(&mut c) };
        c
    }
}

/// The visuals, bottom to top: the pages, each clipped to its own place, then the interface over everything.
pub struct Stage {
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    pages: IDCompositionVisual2,
    ui: IDCompositionVisual2,
}

impl Stage {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe {
            let device: IDCompositionDesktopDevice = DCompositionCreateDevice2(None)?;
            let target = device.CreateTargetForHwnd(hwnd, true)?;
            let (root, pages, ui) = (device.CreateVisual()?, device.CreateVisual()?, device.CreateVisual()?);
            root.AddVisual(&pages, false, None)?;
            root.AddVisual(&ui, true, &pages)?;
            target.SetRoot(&root)?;
            Ok(Self { device, _target: target, pages, ui })
        }
    }

    /// Starts a WebView2 on a visual of its own. The interface's is shown at once, a page's by `show`.
    /// A private one keeps what it learns in memory, and forgets it with the last private page.
    pub fn create(&self, env: &ICoreWebView2Environment, hwnd: HWND, ui: bool, private: bool, done: impl FnOnce(Result<Layer>) + 'static) -> Result<()> {
        unsafe {
            let (visual, clip) = (self.device.CreateVisual()?, self.device.CreateRectangleClip()?);
            if ui {
                self.ui.RemoveAllVisuals()?;
                self.ui.AddVisual(&visual, true, None)?;
            } else {
                visual.SetClip(&clip)?;
            }
            let handler = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |error, comp| {
                done(error.and_then(|_| {
                    let comp = comp.ok_or(E_POINTER)?;
                    comp.SetRootVisualTarget(&visual)?;
                    let ctl: ICoreWebView2Controller = comp.cast()?;
                    Ok(Layer { wv: ctl.CoreWebView2()?, comp, ctl, visual, clip, lean: Default::default() })
                }));
                Ok(())
            }));
            if private {
                let env = env.cast::<ICoreWebView2Environment10>()?;
                let options = env.CreateCoreWebView2ControllerOptions()?;
                options.SetIsInPrivateModeEnabled(true)?;
                return env.CreateCoreWebView2CompositionControllerWithOptions(hwnd, &options, &handler);
            }
            env.cast::<ICoreWebView2Environment3>()?.CreateCoreWebView2CompositionController(hwnd, &handler)
        }
    }

    /// Shows these pages and no others, the last on top.
    pub fn show(&self, pages: &[&Layer]) -> Result<()> {
        unsafe {
            self.pages.RemoveAllVisuals()?;
            let mut below: Option<&Layer> = None;
            for page in pages {
                match below {
                    Some(b) => self.pages.AddVisual(&page.visual, true, &b.visual)?,
                    None => self.pages.AddVisual(&page.visual, true, None)?,
                }
                below = Some(page);
            }
            self.commit()
        }
    }

    /// Takes the interface off the window.
    pub fn clear(&self) {
        _ = unsafe { self.ui.RemoveAllVisuals() }.and_then(|_| self.commit());
    }

    pub fn commit(&self) -> Result<()> {
        unsafe { self.device.Commit() }
    }
}

impl Layer {
    /// Where a page is drawn: its corner, and how much of it shows. `Stage::commit` makes it so.
    pub fn place(&self, at: &Rect, radius: f32) -> Result<()> {
        unsafe {
            let (p, c) = (&self.visual, &self.clip);
            p.SetOffsetX2(at.x as f32)?;
            p.SetOffsetY2(at.y as f32)?;
            c.SetLeft2(0.0)?;
            c.SetTop2(0.0)?;
            c.SetRight2(at.w as f32)?;
            c.SetBottom2(at.h as f32)?;
            c.SetTopLeftRadiusX2(radius)?;
            c.SetTopLeftRadiusY2(radius)?;
            c.SetTopRightRadiusX2(radius)?;
            c.SetTopRightRadiusY2(radius)?;
            c.SetBottomLeftRadiusX2(radius)?;
            c.SetBottomLeftRadiusY2(radius)?;
            c.SetBottomRightRadiusX2(radius)?;
            c.SetBottomRightRadiusY2(radius)
        }
    }
}

// ---------- The frame ----------

/// What the window itself shows behind the layers.
#[derive(Clone, Copy, PartialEq)]
pub struct Look {
    pub dark: bool,
    /// 0xRRGGBB
    pub frame: u32,
    /// Black laid over the blurred desktop, 0 to 1. None: no glass.
    pub glass: Option<f64>,
}

/// Colours the title bar like the frame, so the window looks like one piece.
pub fn dress(hwnd: HWND, look: Look) {
    let set = |what: DWMWINDOWATTRIBUTE, value: u32| _ = unsafe { DwmSetWindowAttribute(hwnd, what, &value as *const u32 as _, 4) };
    let bgr = |c: u32| c >> 16 & 0xff | c & 0xff00 | (c & 0xff) << 16;
    let glass = look.glass.is_some();
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, look.dark as u32);
    set(DWMWA_SYSTEMBACKDROP_TYPE, if glass { DWMSBT_TRANSIENTWINDOW.0 } else { DWMSBT_NONE.0 } as u32);
    set(DWMWA_CAPTION_COLOR, if glass { DWMWA_COLOR_DEFAULT } else { bgr(look.frame) });
    set(DWMWA_BORDER_COLOR, if glass { DWMWA_COLOR_DEFAULT } else { bgr(look.frame) });
    set(DWMWA_TEXT_COLOR, if look.dark { 0x00949494 } else { 0x00707070 });
    let m = if glass { -1 } else { 0 };
    _ = unsafe { DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cxLeftWidth: m, cxRightWidth: m, cyTopHeight: m, cyBottomHeight: m }) };
    _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
}

/// Fills with a colour and how solid it is. Plain GDI fills would leave the window see-through on glass.
fn fill(dc: HDC, r: RECT, rgb: u32, alpha: f64) {
    let part = |shift: u32| ((rgb >> shift & 0xff) as f64 * alpha) as u32;
    let pixel = (alpha * 255.0) as u32 * 0x0100_0000 | part(16) << 16 | part(8) << 8 | part(0);
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: 1, biHeight: 1, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    unsafe { StretchDIBits(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, 0, 0, 1, 1, Some(&pixel as *const u32 as _), &info, DIB_RGB_COLORS, SRCCOPY) };
}

/// Paints the whole window from pixels, top row first.
pub fn paint_pixels(hwnd: HWND, (w, h): (i32, i32), pixels: &[u32]) {
    let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        StretchDIBits(dc, 0, 0, w, h, 0, 0, w, h, Some(pixels.as_ptr() as _), &info, DIB_RGB_COLORS, SRCCOPY);
        _ = EndPaint(hwnd, &ps);
    }
}

/// Paints the frame and the ground of the places no page covers yet.
pub fn paint(hwnd: HWND, look: Look, bare: &[RECT], radius: f64) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let (frame, solid) = look.glass.map_or((look.frame, 1.0), |dark| (0, dark));
        fill(dc, ps.rcPaint, frame, solid);
        for r in bare.iter().copied() {
            let ground = if look.dark { 0x1c1c1c } else { 0xffffff };
            let n = radius.round() as i32;
            fill(dc, RECT { top: r.top + n, bottom: r.bottom - n, ..r }, ground, 1.0);
            // The round ends, a row of pixels at a time.
            for y in 0..n {
                let inset = (radius - (radius * radius - (radius - y as f64 - 0.5).powi(2)).max(0.0).sqrt()).round() as i32;
                let (left, right) = (r.left + inset, r.right - inset);
                fill(dc, RECT { left, right, top: r.top + y, bottom: r.top + y + 1 }, ground, 1.0);
                fill(dc, RECT { left, right, top: r.bottom - y - 1, bottom: r.bottom - y }, ground, 1.0);
            }
        }
        _ = EndPaint(hwnd, &ps);
    }
}

// ---------- Input ----------

/// A tab's page, by the tab's id, or the interface.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Which {
    Page(u32),
    Ui,
}

/// Where things are, for deciding who gets a press.
pub struct Scene<'a> {
    /// The pages on screen and their places, bottom to top.
    pub pages: Vec<(u32, &'a Layer, RECT)>,
    pub ui: Option<&'a Layer>,
    /// Parts of the pages the interface has claimed.
    pub regions: &'a [RECT],
}

pub fn inside(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

impl Scene<'_> {
    pub fn at(&self, p: POINT) -> Which {
        if self.regions.iter().any(|r| inside(r, p)) {
            return Which::Ui;
        }
        self.pages.iter().rev().find(|(_, _, r)| inside(r, p)).map_or(Which::Ui, |t| Which::Page(t.0))
    }

    fn page(&self, id: u32) -> Option<&(u32, &Layer, RECT)> {
        self.pages.iter().find(|t| t.0 == id)
    }

    fn layer(&self, which: Which) -> Option<&Layer> {
        match which {
            Which::Page(id) => self.page(id).map(|t| t.1),
            Which::Ui => self.ui,
        }
    }

    /// A point in the window as the layer counts it.
    fn local(&self, which: Which, p: POINT) -> POINT {
        match which {
            Which::Page(id) => self.page(id).map_or(p, |(_, _, r)| POINT { x: p.x - r.left, y: p.y - r.top }),
            Which::Ui => p,
        }
    }
}

#[derive(Default)]
pub struct Input {
    over: Option<Which>,
    /// The layer that got the press keeps the pointer until every button is up.
    held: Option<Which>,
    /// Whether a button was down at the last word of the mouse.
    pressed: bool,
    tracking: bool,
    pointers: HashMap<u32, Which>,
    dragged: Option<(IDataObject, Option<Which>)>,
}

pub fn point(l: LPARAM) -> POINT {
    POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 }
}

fn to_client(hwnd: HWND, mut p: POINT) -> POINT {
    _ = unsafe { ScreenToClient(hwnd, &mut p) };
    p
}

impl Input {
    /// Passes a mouse message on. Returns the layer a button went down on.
    pub fn mouse(&mut self, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, scene: &Scene) -> Option<Which> {
        let wheel = msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL;
        let p = if wheel { to_client(hwnd, point(l)) } else { point(l) };
        let which = self.held.unwrap_or_else(|| scene.at(p));
        if self.over != Some(which) {
            self.leave(scene);
            self.over = Some(which);
        }
        if !self.tracking {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            self.tracking = unsafe { TrackMouseEvent(&mut t) }.is_ok();
        }
        let down = [WM_LBUTTONDOWN, WM_RBUTTONDOWN, WM_MBUTTONDOWN, WM_XBUTTONDOWN, WM_LBUTTONDBLCLK, WM_RBUTTONDBLCLK, WM_MBUTTONDBLCLK, WM_XBUTTONDBLCLK].contains(&msg);
        if down && self.held.is_none() {
            self.held = Some(which);
            unsafe { SetCapture(hwnd) };
        }
        let keys = (w.0 & 0xffff) as i32;
        let side = [WM_XBUTTONDOWN, WM_XBUTTONUP, WM_XBUTTONDBLCLK].contains(&msg);
        // A wheel's turn is signed; the side buttons' number is not.
        let data = if wheel { (w.0 >> 16) as i16 as i32 as u32 } else if side { (w.0 >> 16 & 0xffff) as u32 } else { 0 };
        if let Some(layer) = scene.layer(which) {
            _ = unsafe { layer.comp.SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND(msg as i32), COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS(keys), data, scene.local(which, p)) };
        }
        let buttons = 0x73; // MK_LBUTTON, MK_RBUTTON, MK_MBUTTON, MK_XBUTTON1 and MK_XBUTTON2
        self.pressed = keys & buttons != 0;
        if self.held.is_some() && !down && !wheel && !self.pressed {
            self.held = None;
            _ = unsafe { ReleaseCapture() };
        }
        down.then_some(which)
    }

    fn leave(&mut self, scene: &Scene) {
        if let Some(layer) = self.over.take().and_then(|o| scene.layer(o)) {
            _ = unsafe { layer.comp.SendMouseInput(COREWEBVIEW2_MOUSE_EVENT_KIND_LEAVE, COREWEBVIEW2_MOUSE_EVENT_VIRTUAL_KEYS_NONE, 0, POINT::default()) };
        }
    }

    pub fn left(&mut self, scene: &Scene) {
        self.tracking = false;
        if self.held.is_none() {
            self.leave(scene);
        }
    }

    pub fn capture_lost(&mut self) {
        (self.held, self.pressed) = (None, false);
    }

    /// The page under the pointer.
    pub fn over(&self) -> Option<Which> {
        self.over
    }

    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    pub fn is_held(&self) -> bool {
        self.held.is_some()
    }

    /// The cursor the layer under the pointer wants.
    pub fn cursor(&self, scene: &Scene) -> Option<HCURSOR> {
        self.over.and_then(|o| scene.layer(o)).map(|l| l.cursor()).filter(|c| !c.is_invalid())
    }

    /// Passes touch and pen on. False: not a finger or a pen, so Windows should turn it into mouse messages.
    pub fn pointer(&mut self, hwnd: HWND, env: &ICoreWebView2Environment, msg: u32, w: WPARAM, scene: &Scene) -> Result<(bool, Option<Which>)> {
        let id = (w.0 & 0xffff) as u32;
        let mut kind = POINTER_INPUT_TYPE::default();
        let mut touch = POINTER_TOUCH_INFO::default();
        let mut pen = POINTER_PEN_INFO::default();
        unsafe {
            GetPointerType(id, &mut kind)?;
            let base = match kind {
                PT_TOUCH => {
                    GetPointerTouchInfo(id, &mut touch)?;
                    touch.pointerInfo
                }
                PT_PEN => {
                    GetPointerPenInfo(id, &mut pen)?;
                    pen.pointerInfo
                }
                _ => return Ok((false, None)),
            };
            let at = to_client(hwnd, base.ptPixelLocation);
            let down = msg == WM_POINTERDOWN;
            let which = if down { scene.at(at) } else { *self.pointers.get(&id).unwrap_or(&scene.at(at)) };
            if down {
                self.pointers.insert(id, which);
            } else if msg == WM_POINTERUP {
                self.pointers.remove(&id);
            }
            let Some(layer) = scene.layer(which) else { return Ok((true, None)) };

            // Everything is moved from the screen to the layer's own corner, in pixels and in hundredths of a millimetre.
            let (mut device, mut display) = (RECT::default(), RECT::default());
            GetPointerDeviceRects(base.sourceDevice, &mut device, &mut display)?;
            let corner = scene.local(which, to_client(hwnd, POINT::default()));
            let shift = |p: POINT| POINT { x: p.x + corner.x, y: p.y + corner.y };
            let metric = |p: POINT| POINT {
                x: p.x * (device.right - device.left) / (display.right - display.left).max(1),
                y: p.y * (device.bottom - device.top) / (display.bottom - display.top).max(1),
            };
            let area = |r: RECT| RECT { left: r.left + corner.x, top: r.top + corner.y, right: r.right + corner.x, bottom: r.bottom + corner.y };

            let info = env.cast::<ICoreWebView2Environment3>()?.CreateCoreWebView2PointerInfo()?;
            info.SetPointerKind(kind.0 as u32)?;
            info.SetPointerId(id)?;
            info.SetFrameId(base.frameId)?;
            info.SetPointerFlags(base.pointerFlags.0)?;
            info.SetPointerDeviceRect(device)?;
            info.SetDisplayRect(display)?;
            info.SetPixelLocation(shift(base.ptPixelLocation))?;
            info.SetPixelLocationRaw(shift(base.ptPixelLocationRaw))?;
            info.SetHimetricLocation(metric(shift(base.ptPixelLocation)))?;
            info.SetHimetricLocationRaw(metric(shift(base.ptPixelLocationRaw)))?;
            info.SetTime(base.dwTime)?;
            info.SetHistoryCount(base.historyCount)?;
            info.SetInputData(base.InputData)?;
            info.SetKeyStates(base.dwKeyStates)?;
            info.SetPerformanceCount(base.PerformanceCount)?;
            info.SetButtonChangeKind(base.ButtonChangeType.0)?;
            if kind == PT_TOUCH {
                info.SetTouchFlags(touch.touchFlags)?;
                info.SetTouchMask(touch.touchMask)?;
                info.SetTouchContact(area(touch.rcContact))?;
                info.SetTouchContactRaw(area(touch.rcContactRaw))?;
                info.SetTouchOrientation(touch.orientation)?;
                info.SetTouchPressure(touch.pressure)?;
            } else {
                info.SetPenFlags(pen.penFlags)?;
                info.SetPenMask(pen.penMask)?;
                info.SetPenPressure(pen.pressure)?;
                info.SetPenRotation(pen.rotation)?;
                info.SetPenTiltX(pen.tiltX)?;
                info.SetPenTiltY(pen.tiltY)?;
            }
            layer.comp.SendPointerInput(COREWEBVIEW2_POINTER_EVENT_KIND(msg as i32), &info)?;
            Ok((true, down.then_some(which)))
        }
    }

    /// Passes a drag on, telling one layer goodbye and the other hello as it crosses between them.
    pub fn drag(&mut self, hwnd: HWND, step: Drag, keys: u32, at: POINTL, effect: *mut DROPEFFECT, scene: &Scene) -> Result<()> {
        let effect = effect as *mut u32;
        let p = to_client(hwnd, POINT { x: at.x, y: at.y });
        let which = scene.at(p);
        let target = |w: Which| scene.layer(w).and_then(|l| l.comp.cast::<ICoreWebView2CompositionController3>().ok());
        if let Drag::Enter(data) = &step {
            self.dragged = data.clone().map(|d| (d, None));
        }
        let Some((data, over)) = &mut self.dragged else { return Ok(()) };
        let next = if matches!(step, Drag::Leave) { None } else { Some(which) };
        unsafe {
            if *over != next {
                if let Some(t) = over.and_then(target) {
                    t.DragLeave()?;
                }
                *over = next;
                if let Some(t) = next.and_then(target) {
                    // Entering narrows the effect to what is under the pointer; what follows needs all that was offered.
                    let mut offered = effect.as_ref().copied().unwrap_or(0);
                    t.DragEnter(&*data, keys, scene.local(which, p), &mut offered)?;
                    if matches!(step, Drag::Enter(_)) {
                        *effect = offered;
                    }
                }
            }
            match step {
                Drag::Over => target(which).map_or(Ok(()), |t| t.DragOver(keys, scene.local(which, p), effect))?,
                Drag::Drop => {
                    let sent = target(which).map_or(Ok(()), |t| t.Drop(&*data, keys, scene.local(which, p), effect));
                    self.dragged = None;
                    sent?;
                }
                Drag::Leave => self.dragged = None,
                Drag::Enter(_) => {}
            }
        }
        Ok(())
    }
}

pub enum Drag {
    Enter(Option<IDataObject>),
    Over,
    Leave,
    Drop,
}

type DragSink = fn(Drag, u32, POINTL, *mut DROPEFFECT);

/// Hands Windows' drag and drop to a function.
#[implement(IDropTarget)]
struct Target(DragSink);

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        (self.0)(Drag::Enter(data.cloned()), keys.0, *at, effect);
        Ok(())
    }
    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        (self.0)(Drag::Over, keys.0, *at, effect);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        (self.0)(Drag::Leave, 0, POINTL::default(), &mut DROPEFFECT::default());
        Ok(())
    }
    fn Drop(&self, _: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        (self.0)(Drag::Drop, keys.0, *at, effect);
        Ok(())
    }
}

pub fn accept_drops(hwnd: HWND, sink: DragSink) -> Result<()> {
    unsafe { RegisterDragDrop(hwnd, &IDropTarget::from(Target(sink))) }
}

/// Gives screen readers the layer that has the keyboard.
pub fn accessible(hwnd: HWND, w: WPARAM, l: LPARAM, layer: &Layer) -> Option<LRESULT> {
    if l.0 as i32 != UiaRootObjectId {
        return None;
    }
    unsafe {
        let provider: IRawElementProviderSimple = layer.comp.cast::<ICoreWebView2CompositionController2>().ok()?.AutomationProvider().ok()?.cast().ok()?;
        Some(UiaReturnRawElementProvider(hwnd, w, l, &provider))
    }
}
