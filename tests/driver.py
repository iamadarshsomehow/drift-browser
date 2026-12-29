"""Drives Drift from inside while someone else uses the PC: no real input, no focus, no sound, no screen capture.

The window opens small at the right edge without being activated. Clicks and keys go through the debugging port, which
only this driver turns on, or are posted to Drift's own window. A watcher fails the run if Drift ever comes to the front.
Set DRIFT_EXE and DRIFT_TEST_DATA to choose the program and the folder for test data.
"""
import atexit, base64, ctypes as C, ctypes.wintypes as W, http.server, json, os, shutil, socket, struct, subprocess, sys, threading, time, urllib.request, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.environ.get("DRIFT_EXE", ROOT + "/dist/drift.exe")
DATA = os.environ.get("DRIFT_TEST_DATA", os.path.join(os.environ["TEMP"], "drift-tests")).replace("\\", "/")
PORT, WEB = 9444, 8771
L = f"http://localhost:{WEB}"
sys.stdout.reconfigure(encoding="utf8")

u, g, k = C.WinDLL("user32", use_last_error=True), C.WinDLL("gdi32"), C.WinDLL("kernel32", use_last_error=True)
u.SetProcessDpiAwarenessContext(C.c_void_p(-4))
u.GetForegroundWindow.restype = u.GetWindowDC.restype = W.HWND
g.CreateCompatibleDC.restype = g.CreateCompatibleBitmap.restype = g.SelectObject.restype = C.c_void_p
u.PostMessageW.argtypes = [W.HWND, C.c_uint, C.c_size_t, C.c_ssize_t]
u.GetWindowLongPtrW.restype = C.c_ssize_t
u.IsWindowVisible.argtypes = [W.HWND]
u.GetClassNameW.argtypes = [W.HWND, W.LPWSTR, C.c_int]

# ---------- Results ----------
results = []
def ok(name, passed, info=""):
    results.append((name, bool(passed)))
    print(("PASS  " if passed else "FAIL  ") + name + (f"  [{info}]" if info != "" else ""), flush=True)
    return bool(passed)

def until(check, seconds=8, every=.05):
    end = time.time() + seconds
    while time.time() < end:
        try:
            value = check()
            if value: return value
        except (OSError, Exception): pass
        time.sleep(every)
    return False

# ---------- A site to visit ----------
hits = []  # (host, path, headers)
PAGES = {
    "/popups": "<!doctype html><title>Popups</title><script>msg='';onmessage=e=>msg=e.data;if(location.search=='?auto')setTimeout(()=>open('/autopop'),200)</script><body style='margin:0'><button id=b style='position:fixed;left:0;top:0;width:200px;height:100px' onclick=\"w=window.open('/child')\">open</button><a id=a style='position:fixed;left:0;top:120px;width:200px;height:60px;background:#ccc' target=_blank href=/blank>blank</a>",
    "/opens": "<!doctype html><title>Opens</title><body style='margin:0'><button style='position:fixed;left:0;top:0;width:200px;height:100px' onclick=\"w=window.open(to)\">open</button>",
    "/polls": "<!doctype html><title>Polls</title><script>setInterval(()=>open('/polled'),100)</script>polls",
    "/draft": "<!doctype html><title>Page /draft</title><div contenteditable>a letter not sent yet</div>",
    "/child": "<title>Child</title><script>if(opener)opener.postMessage('hello from child','*')</script>child",
    "/banner": "<!doctype html><title>Banner</title><body style='margin:0'><p style='margin:0;height:100px'>text</p><div id=ad style='height:150px;background:orange'>annoying</div><div id=keep>keep</div>",
    "/form": "<!doctype html><title>Form</title><input id=i><textarea id=t></textarea>",
    "/article": "<!doctype html><title>Article</title><nav><p>" + "Menu words that are not part of it. " * 5 + "</p></nav><article><h1>The heading</h1>" + ("<p>" + "A sentence with enough words to count as reading. " * 8 + "</p><script>1</script>") * 5 + "</article>",
    "/fullvideo": "<!doctype html><title>Full</title><body style='margin:0;height:100vh;background:#345' onclick='document.body.requestFullscreen()'>click me",
    "/video": "<!doctype html><title>Video</title><canvas id=c width=640 height=360 hidden></canvas><video id=v style='width:400px'></video><script>const x=c.getContext('2d');setInterval(()=>{x.fillStyle='hsl('+Date.now()/20%360+',70%,50%)';x.fillRect(0,0,640,360)},50);const a=new AudioContext(),d=a.createMediaStreamDestination(),m=c.captureStream(20);m.addTrack(d.stream.getAudioTracks()[0]);v.srcObject=m;v.play()</script>",
}
def png(w, h, rgba):
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    rows = b"".join(b"\0" + rgba[y * w * 4:y * w * 4 + w * 4] for y in range(h))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows, 6)) + chunk(b"IEND", b"")

class Site(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *_): pass
    def do_GET(self):
        path = self.path.split("?")[0]
        hits.append((self.headers["Host"], self.path, dict(self.headers)))
        extra, kind = [], "text/html"
        body = PAGES.get(path, f"<!doctype html><title>Page {path}</title><link rel=icon href=/i.png><body style='font:16px sans-serif;height:3000px'>test page {path} <a href=/other>other</a>").encode()
        if path == "/slow": time.sleep(4)
        if path == "/i.png": kind, body = "image/png", png(16, 16, bytes([200, 30, 30, 255]) * 256)
        if path == "/suggest": kind, body = "application/json", b'["ca",["cats","cars"]]'
        if path == "/file.bin": kind, body, extra = "application/octet-stream", b"x" * 5000, [("Content-Disposition", 'attachment; filename="file.bin"')]
        if path == "/cached.js": kind, body, extra = "text/javascript", b"1", [("Cache-Control", "max-age=9999")]
        self.send_response(200)
        for name, value in [("Content-Type", kind + (";charset=utf-8" if "text" in kind else "")), ("Content-Length", str(len(body))), *(extra or [("Cache-Control", "no-store")])]: self.send_header(name, value)
        self.end_headers()
        try: self.wfile.write(body)
        except OSError: pass

server = None
def serve():
    global server
    if not server:
        server = http.server.ThreadingHTTPServer(("127.0.0.1", WEB), Site)
        server.daemon_threads = True
        server.handle_error = lambda *_: None  # a killed engine drops its connections
        threading.Thread(target=server.serve_forever, daemon=True).start()
def count(path): return sum(1 for h in hits if h[1] == path)

# ---------- The debugging port ----------
class Cdp:
    """One target's session. Keeps the events it hears."""
    def __init__(self, url):
        host, path = url[5:].split("/", 1)
        name, port = host.split(":")
        self.s = socket.create_connection((name, int(port)), 5)
        self.s.settimeout(12)
        self.s.sendall(f"GET /{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {base64.b64encode(b'0' * 16).decode()}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode())
        self.f, self.n, self.events = self.s.makefile("rb"), 0, []
        while self.f.readline().strip(): pass
    def send(self, method, **params):
        self.n += 1
        m = json.dumps({"id": self.n, "method": method, "params": params}).encode()
        size = bytes([128 | len(m)]) if len(m) < 126 else bytes([254]) + struct.pack(">H", len(m)) if len(m) < 65536 else bytes([255]) + struct.pack(">Q", len(m))
        self.s.sendall(b"\x81" + size + b"\0\0\0\0" + m)
        return self.n
    def read(self):
        data, last = b"", False
        while not last:
            head = self.f.read(2)
            if len(head) < 2: raise ConnectionError("closed")
            last, n = head[0] & 128, head[1] & 127
            if n == 126: n = struct.unpack(">H", self.f.read(2))[0]
            elif n == 127: n = struct.unpack(">Q", self.f.read(8))[0]
            data += self.f.read(n)
        return json.loads(data)
    def call(self, method, **params):
        n = self.send(method, **params)
        while True:
            r = self.read()
            if r.get("id") == n:
                if "error" in r: raise RuntimeError(r["error"])
                return r["result"]
            self.events.append(r)
    def js(self, code, gesture=True):
        r = self.call("Runtime.evaluate", expression=code, returnByValue=True, awaitPromise=True, userGesture=gesture)
        if "exceptionDetails" in r: raise RuntimeError(r["exceptionDetails"].get("exception", {}).get("description"))
        return r["result"].get("value")
    def click(self, x, y, button="left", mods=0):
        for kind in ("mouseMoved", "mousePressed", "mouseReleased"):
            self.call("Input.dispatchMouseEvent", type=kind, x=x, y=y, button="none" if kind == "mouseMoved" else button, clickCount=0 if kind == "mouseMoved" else 1, modifiers=mods)
    def key(self, key, code="", vk=0, mods=0, text=""):
        for kind in ("keyDown" if text else "rawKeyDown", "keyUp"):
            self.call("Input.dispatchKeyEvent", type=kind, key=key, code=code or key, windowsVirtualKeyCode=vk, nativeVirtualKeyCode=vk, modifiers=mods, **({"text": text} if text and kind == "keyDown" else {}))
    def shot(self, file):
        open(file, "wb").write(base64.b64decode(self.call("Page.captureScreenshot", format="png")["data"]))
    def close(self): self.s.close()

# ---------- Drift ----------
def pid_of(h):
    p = W.DWORD()
    u.GetWindowThreadProcessId(h, C.byref(p))
    return p.value
def class_of(h):
    name = C.create_unicode_buffer(99)
    u.GetClassNameW(h, name, 99)
    return name.value
def windows_of(pid, cls=None):
    out = []
    @C.WINFUNCTYPE(C.c_bool, W.HWND, W.LPARAM)
    def each(h, _):
        if pid_of(h) == pid and u.IsWindowVisible(h) and (cls is None or class_of(h).startswith(cls)): out.append(h)
        return True
    u.EnumWindows(each, 0)
    return out
def idle():
    class Last(C.Structure): _fields_ = [("size", W.UINT), ("time", W.DWORD)]
    last = Last(8)
    u.GetLastInputInfo(C.byref(last))
    return (k.GetTickCount() - last.time) / 1000

def seat(width=700, height=1000):
    """Small, at the right edge of the work area."""
    r = W.RECT()
    u.SystemParametersInfoW(0x30, 0, C.byref(r), 0)
    h = min(height, r.bottom - r.top)
    return f"window\t{r.right - width}\t{r.top}\t{width}\t{h}\t0\n"

live = []
@atexit.register
def end_all():
    for a in live: a.kill()

class Drift:
    def __init__(self, name, session="", settings=None, keep=False, args="", exe=None, debug=True, rests=False, height=1000, place=None):
        self.data, self.args, self.exe, self.debug, self.rests = f"{DATA}/{name}", args, exe or EXE, debug, rests
        if not keep: shutil.rmtree(self.data, ignore_errors=True)
        os.makedirs(self.data + "/files", exist_ok=True)
        if not keep:
            open(self.data + "/session.txt", "w", encoding="utf8").write((place or seat(height=height)) + session)
            json.dump({"downloads": (self.data + "/files").replace("/", "\\"), **(settings or {})}, open(self.data + "/settings.json", "w"))
        self.start()

    def start(self):
        assert not [a for a in live if a is not self], "one window at a time"
        env = dict(os.environ)
        if self.debug: env["WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS"] = f"--remote-debugging-port={PORT} --remote-allow-origins=* --mute-audio {self.args}"
        info = subprocess.STARTUPINFO(dwFlags=subprocess.STARTF_USESHOWWINDOW, wShowWindow=4)  # SW_SHOWNOACTIVATE
        self.t0, self.sessions, self.forward, self._ui = time.time(), {}, False, None
        self.p = subprocess.Popen([self.exe, "--data", self.data], env=env, startupinfo=info)
        live.append(self)
        threading.Thread(target=self.watch, args=(self.p,), daemon=True).start()
        self.h = until(lambda: windows_of(self.p.pid, "Drift-"), 8, .005)[0]
        self.shown = time.time()
        if self.debug and not self.rests and not until(lambda: self.state()["tabs"] is not None, 20): raise SystemExit("the interface never answered")

    def watch(self, p):
        """Notices Drift, or its engine's windows, taking the front from whoever is using the PC. Right after real input it was their doing:
        they clicked it, or closed the window above it."""
        was, ours, last = False, [p.pid], None
        threading.Thread(target=lambda: (time.sleep(1), ours.extend(self.engine())), daemon=True).start()
        while p.poll() is None:
            at_front = u.GetForegroundWindow()
            front = pid_of(at_front) in ours
            if front and not was:
                self.forward, quiet, at = True, idle(), W.POINT()
                u.GetCursorPos(C.byref(at))
                l, t, right, b = self.rect()
                before = "nothing" if not last else class_of(last) + ("" if u.IsWindowVisible(last) else ", gone or hidden")
                print(f"{'FAIL ' if quiet > 1 else 'NOTE '} Drift came to the front {time.time() - self.t0:.1f} s after its start, {quiet:.1f} s after the last real input, the pointer {'on' if l <= at.x < right and t <= at.y < b else 'off'} its window; before it: {before}", flush=True)
                if quiet > 1: results.append(("never comes to the front by itself", False))
            was = front
            if not front: last = at_front
            time.sleep(.02)

    # The interface and pages
    def targets(self): return json.load(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/json", timeout=3))
    def _open(self, t):
        if t["id"] not in self.sessions: self.sessions[t["id"]] = Cdp(t["webSocketDebuggerUrl"])
        return self.sessions[t["id"]]
    def page(self, url, wait=10):
        def find():
            return [t for t in self.targets() if t["type"] == "page" and url in t["url"] and not t["url"].startswith("data:text/html")]
        found = until(find, wait)
        if not found: raise RuntimeError("no page " + url)
        return self._open(found[0])
    @property
    def ui(self):
        if self._ui is None:
            t = [t for t in self.targets() if t["type"] == "page" and t["title"] == "Drift" and t["url"].startswith(("data:text/html", "about:blank"))]
            if not t: raise RuntimeError("no interface")
            self._ui = self._open(t[0])
        return self._ui
    def fresh(self):
        """Forgets the sessions, after the engine was replaced."""
        self.sessions, self._ui = {}, None
    def cmd(self, name, wait=.15, **data):
        self.ui.js(f"post({json.dumps(name)},{json.dumps(data)});0")
        time.sleep(wait)
    def state(self): return json.loads(self.ui.js("JSON.stringify(state)"))
    def prefs(self): return json.loads(self.ui.js("JSON.stringify(prefs.values)"))
    def tabs(self): return self.state()["tabs"]
    def active(self):
        s = self.state()
        return next(t for t in s["tabs"] if t["id"] == s["active"])
    def go(self, url, wait=12):
        self.cmd("go", text=url)
        return until(lambda: not self.active()["loading"] and self.active()["loaded"], wait)
    def toast(self): return self.ui.js("$('toast').classList.contains('on')?$('toast').textContent:''")

    # The window
    @property
    def scale(self): return u.GetDpiForWindow(self.h) / 96
    @property
    def title(self):
        n = C.create_unicode_buffer(500)
        u.GetWindowTextW(self.h, n, 500)
        return n.value
    def rect(self):
        r = W.RECT()
        u.GetWindowRect(self.h, C.byref(r))
        return r.left, r.top, r.right, r.bottom
    def mouse(self, msg, x, y, keys=0):
        s = self.scale
        u.PostMessageW(self.h, msg, keys, int(y * s) << 16 | int(x * s) & 0xffff)
    def post(self, msg, w, l=0): u.PostMessageW(self.h, msg, w, l)
    def press(self, vk):
        """A key with nothing held. Ctrl and the like can't be posted: Drift asks Windows whether they are down."""
        self.post(0x100, vk, 1)
        self.post(0x101, vk, 0xC0000001)
        time.sleep(.25)
    def link(self, page, x, y, button="left", ctrl=False):
        """Clicks a link in a page. Posting the press to the window would make the engine bring it to the front, so the
        press goes through the port, and the window only hears the button come up, which is where Drift reads Ctrl."""
        self.mouse(0x208 if button == "middle" else 0x202, 100, 700, 8 if ctrl else 0)
        time.sleep(.1)
        page.click(x, y, button, 2 if ctrl else 0)
    def shot(self, file=None):
        """The window as Windows composes it, without looking at the screen. Returns (width, height, RGBA)."""
        l, t, r, b = self.rect()
        w, h = r - l, b - t
        d = u.GetWindowDC(self.h)
        m = g.CreateCompatibleDC(C.c_void_p(d))
        bmp = g.CreateCompatibleBitmap(C.c_void_p(d), w, h)
        g.SelectObject(C.c_void_p(m), C.c_void_p(bmp))
        u.PrintWindow(self.h, C.c_void_p(m), 2)
        info = C.create_string_buffer(struct.pack("<IiiHHIIiiII", 40, w, -h, 1, 32, 0, 0, 0, 0, 0, 0) + b"\0" * 8)
        buf = C.create_string_buffer(w * h * 4)
        g.GetDIBits(C.c_void_p(m), C.c_void_p(bmp), 0, h, buf, info, 0)
        x = bytearray(buf.raw)
        x[0::4], x[2::4] = x[2::4], x[0::4]
        x[3::4] = b"\xff" * (w * h)
        g.DeleteObject(C.c_void_p(bmp)); g.DeleteDC(C.c_void_p(m)); u.ReleaseDC(self.h, C.c_void_p(d))
        if file: open(file, "wb").write(png(w, h, bytes(x)))
        return w, h, bytes(x)
    def pixel(self, x, y):
        """A colour by interface pixels, from the top left of the client area."""
        w, h, px = self.shot()
        p = W.POINT(0, 0)
        u.ClientToScreen(self.h, C.byref(p))
        l, t, *_ = self.rect()
        at = ((int(y * self.scale) + p.y - t) * w + int(x * self.scale) + p.x - l) * 4
        return tuple(px[at:at + 3])

    def asked(self): return until(lambda: self.ui.js("$('ask').open&&$('ask-title').textContent"), 4)
    def answer(self, yes=True):
        """Answers Drift's own question. Returns whether there was one."""
        if not self.asked(): return False
        self.ui.js(f"$('ask').querySelector('[value={'yes' if yes else 'no'}]').click()")
        time.sleep(.3)
        return True

    def engine(self):
        """The engine's own main process, a child of this Drift."""
        return [p["ProcessId"] for p in processes() if p["ParentProcessId"] == self.p.pid and "--type=" not in (p["CommandLine"] or "")]
    def close(self):
        u.PostMessageW(self.h, 0x10, 0, 0)
        try: self.p.wait(10)
        except subprocess.TimeoutExpired: self.kill()
        if self in live: live.remove(self)
        self.sessions = {}
        # The next start with this folder must not meet the old engine.
        until(lambda: not [p for p in processes() if self.data.replace("/", "\\") + "\\" in (p["CommandLine"] or "")], 10, .3)
        return self.p.returncode
    def kill(self):
        if self.p.poll() is None: self.p.kill()
        if self in live: live.remove(self)
    def restart(self):
        self.close()
        self.start()
    def errors(self):
        f = self.data + "/error.log"
        return open(f, encoding="utf8").read() if os.path.exists(f) else ""

def processes():
    out = subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Select-Object ProcessId,ParentProcessId,CommandLine | ConvertTo-Json -Compress"], capture_output=True, text=True, encoding="utf8", errors="replace").stdout
    found = json.loads(out or "[]")
    return found if isinstance(found, list) else [found]

def run(tests):
    """Runs the functions named on the command line, or all of them. Exits with 1 if anything failed."""
    serve()
    for name in sys.argv[1:] or list(tests):
        print(f"-- {name}")
        try: tests[name]()
        except Exception as e:
            import traceback
            ok(name + " ran to its end", False, traceback.format_exc(limit=-2).replace("\n", " | "))
        for a in list(live): a.close()
    failed = [n for n, passed in results if not passed]
    print(f"{len(results) - len(failed)} passed, {len(failed)} failed" + "".join("\n  " + n for n in failed))
    sys.exit(bool(failed))

if __name__ == "__main__":
    # Only the pages, for scripts/test-hands-on.ps1.
    serve()
    time.sleep(600)
