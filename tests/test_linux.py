"""How Drift browses on Linux, on a screen of its own with a real pointer and keyboard.

    cargo build --features test-door,fast-clock
    dbus-run-session xvfb-run -a -s "-screen 0 1280x860x24" python3 tests/test_linux.py [name of a group ...]

Needs xvfb, xdotool and openbox. The socket the tests talk through exists only in builds with `test-door`.
Set DRIFT_EXE to choose the program, and DRIFT_SHOTS to a folder to keep pictures.
"""
import atexit, http.server, json, os, shutil, signal, socket, ssl, struct, subprocess, sys, tempfile, threading, time, zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.environ.get("DRIFT_EXE", ROOT + "/target/debug/drift")
SHOTS = os.environ.get("DRIFT_SHOTS")
DATA = tempfile.mkdtemp(prefix="drift-tests-")
atexit.register(shutil.rmtree, DATA, True)
results = []

def ok(name, passed, info=""):
    results.append((name, bool(passed)))
    print(("PASS  " if passed else "FAIL  ") + name + ("" if passed or info == "" else f"  [{info}]"), flush=True)

def until(check, seconds=8):
    end, value = time.time() + seconds, None
    while time.time() < end:
        value = check()
        if value: return value
        time.sleep(.05)
    return value

# ---------- A site to visit ----------
hits = []
PAGES = {
    "/links": "<title>Links</title><body style='margin:0'><a style='position:fixed;left:0;top:0;width:200px;height:60px;background:#ccc' href='/other?gclid=1&a=2'>clean</a><a style='position:fixed;left:0;top:100px;width:200px;height:60px;background:#ccc' target=_blank href=/blank>blank</a><a style='position:fixed;left:0;top:200px;width:200px;height:60px;background:#ccc' href=/behind>plain</a><a style='position:fixed;left:0;top:300px;width:200px;height:60px;background:#ccc' href='mailto:a@b.c'>mail</a>",
    "/popups": "<title>Popups</title><script>msg='';onmessage=e=>msg=e.data;if(location.search=='?auto')setTimeout(()=>open('/autopop'),200)</script><body style='margin:0'><button style='position:fixed;left:0;top:0;width:200px;height:100px' onclick=\"window.open('/child')\">open</button>",
    "/child": "<title>Child</title><script>if(opener)opener.postMessage('hello from child','*')</script>child",
    "/banner": "<title>Banner</title><body style='margin:0'><p style='margin:0;height:100px'>text</p><div id=ad style='height:150px;background:orange'>annoying</div>",
    "/form": "<title>Form</title><input id=i autofocus><form method=post action=/answer><button id=b>send</button></form>",
    "/article": "<title>Article</title><article><h1>The heading</h1>" + ("<p>" + "A sentence with enough words to count as reading. " * 8 + "</p>") * 5 + "</article>",
    "/full": "<title>Full</title><body style='margin:0;height:100vh;background:#345' onclick='document.body.requestFullscreen()'>click me",
    "/ads": "<title>Ads</title><script>ads='?'</script><script src='http://doubleclick.net:{port}/ad.js' onerror=\"ads='blocked'\" onload=\"ads='loaded'\"></script>",
    "/camera": "<title>Camera</title><body style='margin:0;height:100vh' onclick=\"said='';navigator.geolocation.getCurrentPosition(()=>said='yes',e=>said='no '+e.code)\">ask",
    "/noise": "<title>Noise</title><script>said=''</script><body style='margin:0;height:100vh' onclick=\"a=new Audio('/tone.wav');a.loop=true;a.play().then(()=>said='on',e=>said=''+e)\">play",
    "/spa": "<title>Spa</title><body style='margin:0;height:100vh' onclick=\"history.pushState(0,'','/spa/two')\">x",
}
def png(w, h, rgba):
    chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress((b"\0" + rgba * w) * h)) + chunk(b"IEND", b"")

class Site(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *_): pass
    def do_POST(self):
        self.rfile.read(int(self.headers.get("Content-Length", 0)))
        self.do_GET()
    def do_GET(self):
        path, kind, extra = self.path.split("?")[0], "text/html;charset=utf-8", []
        hits.append((self.path, dict(self.headers)))
        body = ("<!doctype html>" + PAGES.get(path, f"<title>Page {path}</title><link rel=icon href=/i.png><body style='height:3000px'>test page {path}")).replace("{port}", str(PORT)).encode()
        if path == "/slow": time.sleep(3)
        if path == "/i.png": kind, body = "image/png", png(16, 16, bytes([200, 30, 30, 255]))
        if path == "/tone.wav":
            sound = b"".join(struct.pack("<h", 9000 if i // 40 % 2 else -9000) for i in range(32000))
            kind, body = "audio/wav", b"RIFF" + struct.pack("<I", 36 + len(sound)) + b"WAVEfmt " + struct.pack("<IHHIIHH", 16, 1, 1, 16000, 32000, 2, 16) + b"data" + struct.pack("<I", len(sound)) + sound
        if path == "/ad.js": kind, body = "text/javascript", b"1"
        if path == "/cookie": extra = [("Set-Cookie", "kept=yes; Max-Age=9999")]
        if path == "/file.bin": kind, body, extra = "application/octet-stream", b"x" * 5000, [("Content-Disposition", 'attachment; filename="../file.bin"')]
        self.send_response(200)
        for name, value in [("Content-Type", kind), ("Content-Length", str(len(body))), ("Cache-Control", "no-store"), *extra]: self.send_header(name, value)
        self.end_headers()
        try: self.wfile.write(body)
        except OSError: pass

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
server.daemon_threads, server.handle_error = True, lambda *_: None
threading.Thread(target=server.serve_forever, daemon=True).start()
PORT = server.server_address[1]
L = f"http://localhost:{PORT}"
asked = lambda path: [h for h in hits if h[0] == path]

# ---------- Drift ----------
class Drift:
    def __init__(self, folder, *args, settings=None):
        self.data = f"{DATA}/{folder}"
        if settings is not None:
            os.makedirs(self.data, 0o700)
            json.dump(settings, open(self.data + "/settings.json", "w"))
        env = {k: v for k, v in os.environ.items() if "proxy" not in k.lower()}
        env.update(HOME=DATA, GTK_A11Y="none", LIBGL_ALWAYS_SOFTWARE="1")
        if os.geteuid() == 0: env["WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS"] = "1"  # its sandbox needs a real user
        self.env = env
        self.p = subprocess.Popen([EXE, "--data", self.data, *args], env=env, stderr=open(f"{DATA}/stderr.txt", "a"))
        self.s = None
        def reach():
            try:
                s = socket.socket(socket.AF_UNIX)
                s.connect(self.data + "/test.sock")
                self.s, self.f = s, s.makefile("r")
                return True
            except OSError: return False
        if not until(reach, 20): raise SystemExit("Drift didn't start: " + open(f"{DATA}/stderr.txt").read()[-3000:])
        if not until(lambda: self.ui["tabs"], 20): raise SystemExit("The interface didn't come up")
        self.window = until(lambda: self.tool("search", "--pid", str(self.p.pid), "--onlyvisible", "--name", ".").split("\n")[0])
        self.tool("windowmove", self.window, "20", "30", "windowsize", self.window, "1100", "750", "windowfocus", self.window)
        until(lambda: self.state["card"]["w"] + self.state["card"]["x"] == 1092)
    def tool(self, *args): return subprocess.run(["xdotool", *args], capture_output=True, text=True).stdout.strip()
    def ask(self, where, js=""):
        self.s.sendall((json.dumps({"in": where, "js": js}) + "\n").encode())
        return json.loads(self.f.readline())
    @property
    def ui(self): """What the interface shows."""; return self.ask("ui")
    def place(self, name): """Where a widget is: left, top, width, height."""; return self.ask("find", name)
    def row(self, n): """The tab in that place, from 0."""; return f"tab-{self.state['tabs'][n]['id']}"
    def page(self, js, of=None):
        """Runs a script in the page in front, or in the one whose address ends as said."""
        self.s.sendall((json.dumps({"in": "page", "js": js, **({"of": of} if of else {})}) + "\n").encode())
        return json.loads(self.f.readline())
    @property
    def state(self): return self.ask("state")
    @property
    def tab(self):
        s = self.state
        return next(t for t in s["tabs"] if t["id"] == s["active"])
    def tell(self, cmd, **data):
        self.s.sendall((json.dumps({"in": "tell", "say": {"cmd": cmd, **data}}) + "\n").encode())
        said = json.loads(self.f.readline())
        assert said is True, said
    def key(self, *keys): self.tool("key", "--delay", "30", *keys); time.sleep(.15)
    def type(self, text): self.tool("type", "--delay", "12", text); time.sleep(.15)
    def click(self, x, y, button=1, held=None):
        hold = (["keydown", held], ["keyup", held]) if held else ([], [])
        self.tool("mousemove", "--window", self.window, str(int(x)), str(int(y))); time.sleep(.08)
        self.tool(*hold[0], "click", str(button), *hold[1]); time.sleep(.2)
    def on_page(self, x, y, button=1, held=None):
        c = self.state["card"]
        self.click(c["x"] + x, c["y"] + y, button, held)
    def on(self, name, button=1):
        x, y, w, h = until(lambda: self.place(name))
        self.click(x + w / 2, y + h / 2, button)
    def start(self, url):
        self.key("ctrl+l")
        until(lambda: self.ui["open"] and self.ui["focus"])
        self.type(url); self.key("Return")
    def go(self, url):
        self.start(url)
        return until(lambda: not self.tab["loading"] and self.tab["url"].startswith(url if "://" in url else "http"), 12)
    def toast(self, words): return until(lambda: words in self.ui["toast"], 6)
    def shot(self, name):
        if not SHOTS: return
        time.sleep(1)  # a screen without a graphics card is slow to draw
        subprocess.run(["import", "-window", self.window, f"{SHOTS}/{name}.png"])
    def pixel(self, x, y):
        out = subprocess.run(["import", "-window", self.window, "-crop", f"1x1+{int(x)}+{int(y)}", "-depth", "8", "rgb:-"], capture_output=True).stdout
        return tuple(out[:3])
    def drag(self, x0, y0, x1, y1, button=1, held=None, drop=True, steps=8):
        to = lambda x, y: self.tool("mousemove", "--window", self.window, str(int(x)), str(int(y)))
        to(x0, y0); time.sleep(.15)
        if held: self.tool("keydown", held)
        self.tool("mousedown", str(button)); time.sleep(.1)
        for i in range(1, steps + 1): to(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps); time.sleep(.04)
        time.sleep(.15)
        if drop: self.tool("mouseup", str(button))
        if held: self.tool("keyup", held)
        time.sleep(.4)
    def id(self, name): return next((t["id"] for t in self.state["tabs"] if t["url"].endswith("/" + name)), None)
    def tile(self, name): return next((t for t in self.state["tiles"] if t["id"] == self.id(name)), None)
    def do(self, what): self.tell("run", id=what); time.sleep(.35)
    def beside(self, name):
        self.key("alt+t"); until(lambda: self.state["blank"]); time.sleep(.2)
        self.type(f"{L}/{name}"); self.key("Return")
        return until(lambda: self.id(name) and self.tab["loaded"] and not self.tab["loading"])
    def quit(self):
        self.s.close()
        self.p.send_signal(signal.SIGTERM)
        try: return self.p.wait(15) == 0
        except subprocess.TimeoutExpired: self.p.kill(); return False

# ---------- What is tested ----------
def browsing():
    d = Drift("browsing")
    s = d.state
    ok("starts with one empty tab", len(s["tabs"]) == 1 and s["blank"])
    ok("keys go to the empty tab's field", until(lambda: d.ui["focus"]))
    kids = lambda: [p for p in subprocess.run(["pgrep", "-f", "WebKit(Web|Network)Process"], capture_output=True, text=True).stdout.split() if f"PPid:\t{d.p.pid}\n" in open(f"/proc/{p}/status").read()]
    ok("no web engine runs for it", not kids(), kids())
    ok("no button for what Linux can't do", d.place("float") is None and d.place("read"))
    d.shot("home")
    ok("an address opens", d.go(L + "/one") and until(lambda: d.tab["title"] == "Page /one"), d.tab)
    ok("the page has the keyboard", d.page("document.hasFocus()"))
    ok("the tab says whose page it is", until(lambda: d.ui["tabs"][0]["shows"] == "localhost"))
    ok("the site's icon comes", until(lambda: (d.tab["icon"] or "").startswith("data:image/png")))
    ok("the privacy signal goes with a typed address, and pages can read it", asked("/one")[0][1].get("Sec-GPC") == "1" and d.page("navigator.globalPrivacyControl") is True)
    d.go(L + "/two")
    d.on("back")
    ok("Back", until(lambda: d.tab["url"] == L + "/one"))
    d.key("alt+Right")
    ok("Alt+Right goes forward", until(lambda: d.tab["url"] == L + "/two"))
    n = len(asked("/two")); d.key("F5")
    ok("F5 reloads", until(lambda: len(asked("/two")) > n))
    d.go(L + "/spa"); d.on_page(100, 100)
    ok("a page's own change of address shows", until(lambda: d.tab["url"].endswith("/spa/two")))
    d.go(L + "/form"); d.type("hello")
    ok("typing goes to the page", until(lambda: d.page("i.value") == "hello"), d.page("i.value"))
    d.shot("page")
    d.key("ctrl+l"); until(lambda: d.ui["open"])
    ok("the field holds the page's address", d.ui["text"] == L + "/form")
    d.type("one"); ok("history is offered", until(lambda: any(o["kind"] == "history" for o in d.ui["offers"])))
    d.key("Escape"); ok("Escape puts the field away", until(lambda: not d.ui["open"]) and until(lambda: d.page("document.hasFocus()")))
    d.start(L + "/slow")
    ok("an address on its way isn't shown as the page's", until(lambda: d.tab["loading"]) and d.tab["url"] == L + "/form", d.tab)
    d.key("F5"); ok("F5 stops a page on its way", until(lambda: not d.tab["loading"], 2) and d.tab["url"] == L + "/form", d.tab)
    with socket.socket() as s: s.bind(("127.0.0.1", 0)); shut = s.getsockname()[1]
    d.start(f"localhost:{shut}/nothing")
    ok("a page that can't be reached says so", until(lambda: "couldn't be opened" in (d.page("document.body.innerText") or "")) and until(lambda: not d.tab["loading"]) and d.tab["url"] == f"http://localhost:{shut}/nothing", d.tab)
    d.shot("excuse"); time.sleep(.6)
    ok("and isn't remembered", "/nothing" not in open(d.data + "/history.txt").read())
    d.start("localhost:1/nothing"); ok("nor is one the engine refuses", until(lambda: d.tab["url"].endswith(":1/nothing") and "couldn't be opened" in d.page("document.body.innerText")), d.tab)
    Site.protocol_version = "HTTP/1.0"; late = http.server.ThreadingHTTPServer(("127.0.0.1", shut), Site); threading.Thread(target=late.serve_forever, daemon=True).start()
    d.start(f"localhost:{shut}/nothing"); ok("until it can be", until(lambda: d.tab["title"] == "Page /nothing")); late.shutdown()
    d.tell("close", id=d.state["active"]); ok("the engine goes once no page is left", until(lambda: d.state["blank"]) and until(lambda: not kids(), 18), kids())
    ok("and comes back for the next", d.go(L + "/one") and until(lambda: d.tab["title"] == "Page /one" and d.page("document.hasFocus()")))
    ok("quits cleanly", d.quit())

def tabs():
    d = Drift("tabs")
    d.go(L + "/links")
    d.on_page(100, 230, button=2)
    ok("a middle click opens behind", until(lambda: len(d.state["tabs"]) == 2 and d.state["tabs"][1]["title"] == "Page /behind") and d.tab["url"] == L + "/links", d.state["tabs"])
    ok("the site sees which page sent it", (asked("/behind") or [("", {})])[0][1].get("Referer", "").startswith(L))
    d.on_page(100, 230, held="ctrl")
    ok("so does Ctrl+click", until(lambda: len(d.state["tabs"]) == 3) and d.tab["url"] == L + "/links")
    d.on_page(100, 130)
    ok("a link with a window of its own opens in front", until(lambda: d.tab["url"] == L + "/blank"), d.tab)
    d.key("ctrl+w"); ok("Ctrl+W closes", until(lambda: len(d.state["tabs"]) == 3))
    d.key("ctrl+shift+t"); ok("Ctrl+Shift+T brings it back", until(lambda: d.tab["url"] == L + "/blank" and len(d.state["tabs"]) == 4))
    d.key("ctrl+1"); ok("Ctrl+1 picks the first", until(lambda: d.tab["url"] == L + "/links"))
    d.key("ctrl+Tab"); ok("Ctrl+Tab the next", until(lambda: d.state["tabs"][1]["id"] == d.state["active"]))
    d.on(d.row(2)); ok("a click picks a tab", until(lambda: d.state["tabs"][2]["id"] == d.state["active"]))
    d.on(d.row(0), button=3)
    ok("a right click opens Drift's menu", until(lambda: "Pin" in d.ui["menu"]))
    d.shot("menu")
    d.on("menu-pin"); ok("Pin", until(lambda: d.state["tabs"][0]["pinned"]))
    first = d.state["tabs"][1]["id"]
    a, b = [(x + 40, y + 14) for x, y, *_ in (until(lambda: d.place(d.row(n))) for n in (1, 3))]
    to = lambda x, y: ("mousemove", "--window", d.window, str(int(x)), str(int(y)))
    d.tool(*to(*a), "mousedown", "1")
    for i in range(1, 9): d.tool(*to(a[0], a[1] + (b[1] - a[1]) * i / 8 + 2)); time.sleep(.03)
    d.tool("mouseup", "1")
    ok("tabs can be dragged", until(lambda: d.state["tabs"][3]["id"] == first))
    d.key("ctrl+t"); ok("Ctrl+T opens an empty tab", until(lambda: d.state["blank"]))
    want = [t["url"] for t in d.state["tabs"] if t["url"]]
    d.quit()
    d = Drift("tabs", L + "/outside")
    ok("tabs come back, and an address from outside opens", until(lambda: d.tab["url"] == L + "/outside") and [t["url"] for t in d.state["tabs"]][:4] == want and d.state["tabs"][0]["pinned"], d.state["tabs"])
    subprocess.run([EXE, "--data", d.data, L + "/second"], env=d.env, timeout=10)
    ok("a second launch hands its address to the first", until(lambda: d.tab["url"] == L + "/second"))
    d.quit()

def popups():
    d = Drift("popups")
    d.go(L + "/popups")
    d.on_page(100, 50)
    ok("a popup the user asked for opens", until(lambda: d.tab["url"] == L + "/child"))
    d.key("ctrl+1"); ok("and stays linked to its page", until(lambda: d.page("msg") == "hello from child"))
    time.sleep(6.5)
    d.go(L + "/popups?auto")
    ok("others are refused, and Drift says so", d.toast("Popup blocked") and not asked("/autopop"))
    d.go(L + "/links"); d.on_page(100, 330)
    ok("another app is only opened after a question", until(lambda: d.ui["ask"] == "Open another app?"))
    d.key("Escape"); ok("Escape is no", until(lambda: not d.ui["ask"]) and until(lambda: d.page("document.hasFocus()")))
    d.go(L + "/camera"); d.on_page(300, 300)
    ok("a page has to ask for your location", until(lambda: "your location" in (d.ui["ask"] or "")))
    d.shot("ask")
    d.key("Escape"); ok("and takes no for an answer", until(lambda: d.page("said") == "no 1"), d.page("said"))
    d.quit()

def privacy():
    d = Drift("privacy", settings={"downloads": DATA})
    d.go(L + "/ads")
    ok("ads are blocked", until(lambda: d.page("ads") == "blocked") and not asked("/ad.js"), d.page("ads"))
    ok("and the button says so", d.state["blocking"])
    d.key("ctrl+shift+b"); ok("Ctrl+Shift+B turns it off", until(lambda: not d.state["blocking"]))
    d.go(L + "/links"); d.on_page(100, 30)
    ok("click ids are taken out of links", until(lambda: d.tab["url"] == L + "/other?a=2"), d.tab["url"])
    d.start(L + "/typed?fbclid=9")
    ok("and out of typed addresses", until(lambda: d.tab["url"] == L + "/typed"))
    d.start(L + "/file.bin")
    ok("a file is saved under a safe name", d.toast("Saved file.bin") and os.path.getsize(DATA + "/file.bin") == 5000)
    ok("and the tab keeps its page", until(lambda: not d.tab["loading"]) and d.tab["url"] == L + "/typed")
    d.start(L + "/file.bin")
    ok("the next one doesn't replace it", until(lambda: os.path.exists(DATA + "/file (1).bin")))
    d.go(L + "/cookie"); d.quit()
    d = Drift("privacy"); d.go(L + "/again")
    ok("cookies are kept", "kept=yes" in asked("/again")[0][1].get("Cookie", ""))
    d.tell("action", id="clear.cookies"); until(lambda: d.ui["ask"]); time.sleep(.2); d.on("ask-yes")
    ok("until they are cleared", d.toast("Cleared") and d.go(L + "/after") and "kept" not in asked("/after")[0][1].get("Cookie", ""))
    d.tell("action", id="clear.history"); until(lambda: d.ui["ask"]); time.sleep(.2); d.on("ask-yes")
    ok("history can be cleared", until(lambda: open(d.data + "/history.txt").read() == ""))
    ok("the data folder is private", os.stat(d.data).st_mode & 0o777 == 0o700)
    d.quit()

def tools():
    d = Drift("tools")
    d.go(L + "/banner"); d.key("ctrl+shift+h"); time.sleep(.4); d.on_page(300, 180)
    gone = lambda: d.page("getComputedStyle(ad).display") == "none"
    ok("something can be hidden", until(gone))
    d.key("F5"); time.sleep(.5); ok("and stays hidden", until(gone))
    d.key("ctrl+shift+u"); ok("and brought back", until(lambda: not gone()))
    d.go(L + "/article"); d.key("ctrl+shift+r")
    ok("reading mode", until(lambda: d.page("!!document.getElementById('drift-reader')")))
    d.shot("reader"); d.key("ctrl+shift+r")
    ok("and out of it", until(lambda: not d.page("!!document.getElementById('drift-reader')")))
    d.key("ctrl+f"); d.type("heading"); d.shot("find")
    d.key("Return"); d.key("Escape")
    ok("Escape closes finding and gives the page the keys", until(lambda: d.page("document.hasFocus()")))
    d.key("ctrl+plus"); d.key("ctrl+plus")
    ok("zoom", d.toast("121%") and until(lambda: json.load(open(d.data + "/zoom.json")) == {"localhost": 1.21} if os.path.exists(d.data + "/zoom.json") else False))
    d.key("ctrl+0"); ok("Ctrl+0 undoes it", d.toast("100%"))
    d.go(L + "/full"); d.on_page(300, 300)
    ok("a page can fill the screen", until(lambda: d.state["fullscreen"] and d.page("innerWidth") == 1280 and d.page("innerHeight") == 860), [d.state["card"], d.page("[innerWidth,innerHeight]")])
    d.key("Escape"); ok("Escape brings the window back", until(lambda: not d.state["fullscreen"] and d.state["card"]["w"] < 1000), d.state["card"])
    d.key("F11"); ok("F11 fills the screen", until(lambda: d.state["fullscreen"] and d.state["card"]["w"] == 1280))
    d.key("F11"); ok("and back", until(lambda: not d.state["fullscreen"] and d.state["card"]["w"] < 1000))
    d.quit()

def settings():
    d = Drift("settings")
    d.go(L + "/one"); d.key("ctrl+comma")
    ok("Settings opens", until(lambda: d.state["settings"]) and until(lambda: "Ask before quitting" in (d.ui["settings"] or "") or len(d.ui["settings"] or "") > 200))
    d.key("ctrl+f"); d.type("zoom"); ok("Ctrl+F there searches the settings", until(lambda: "Page zoom" in d.ui["settings"]))
    d.key("Escape"); ok("Escape empties the search, and then leaves", until(lambda: "Page zoom" not in d.ui["settings"]) and (d.key("Escape") or until(lambda: not d.state["settings"])) and until(lambda: d.page("document.hasFocus()")))
    d.tell("settings-open"); d.shot("settings")
    ids = d.ui["built"]
    ok("lists only what works here", "look" in ids and not {"window.glass", "float.own"} & set(ids))
    d.tell("settings-open", page="about"); time.sleep(.3)
    ok("names the engine", until(lambda: "WebKitGTK 2." in d.ui["settings"]), d.ui["settings"])
    for name in ("general", "appearance", "themes", "tabs", "browsing", "privacy", "keyboard"): d.on("page-" + name); d.shot("settings-" + name)
    d.on("page-general"); d.on("advanced"); d.on("switch-quit.confirm"); ok("a switch switches", until(lambda: json.load(open(d.data + "/settings.json")).get("quit.confirm") is True)); d.on("switch-quit.confirm")
    d.on("page-keyboard"); d.key("ctrl+f"); d.type("print"); until(lambda: "Print" in d.ui["settings"]); d.key("Escape"); d.on("page-keyboard"); time.sleep(.3)
    d.on("key-file.newTab"); until(lambda: "Type a shortcut" in d.ui["settings"]); d.key("g"); ok("a shortcut needs Ctrl or Alt", until(lambda: "Add Ctrl or Alt" in d.ui["settings"]))
    d.key("ctrl+w"); ok("one that is taken says by what", until(lambda: "Used by Close" in d.ui["settings"]) and d.state["settings"]); d.key("ctrl+shift+y")
    ok("and a free one is kept", until(lambda: json.load(open(d.data + "/settings.json")).get("shortcuts") == {"file.newTab": "Ctrl+Shift+Y"})); d.tell("bind", id="file.newTab", keys=None)
    d.tell("set", key="look", value="dark")
    ok("dark", until(lambda: d.state["dark"]) and until(lambda: d.page("matchMedia('(prefers-color-scheme:dark)').matches")))
    d.key("ctrl+comma"); time.sleep(.3); d.shot("dark")
    d.tell("set", key="look", value="light"); ok("light", until(lambda: d.page("matchMedia('(prefers-color-scheme:light)').matches")))
    d.tell("set", key="sidebar.position", value="right"); ok("the column on the right", until(lambda: d.state["card"]["x"] == 8))
    d.tell("set", key="sidebar.position", value="left"); d.tell("set", key="sidebar.icons", value=True)
    ok("icons only", until(lambda: d.state["card"]["x"] == 52)); d.shot("icons")
    d.tell("set", key="sidebar.icons", value=False); d.key("ctrl+s")
    ok("Ctrl+S hides the column", until(lambda: d.state["fold"] == "hidden"))
    d.click(2, 300); ok("the edge brings it out", until(lambda: d.ui["out"])); time.sleep(.3); d.shot("out")
    d.click(700, 300); ok("and leaving sends it back", until(lambda: not d.ui["out"]))
    d.key("ctrl+s")
    d.tell("bind", id="view.look", keys="Ctrl+G"); d.key("ctrl+g"); ok("a key can be changed", until(lambda: d.state["dark"])); d.key("ctrl+g")
    d.tell("set", key="keys.singleNavigation", value=True); d.tell("newtab"); until(lambda: d.state["blank"]); d.go(L + "/three")
    d.on_page(400, 400); d.key("k"); ok("K goes to the tab before", until(lambda: d.tab["url"] == L + "/one"))
    d.go(L + "/form"); d.on_page(30, 20); d.key("j"); ok("but types in a field", until(lambda: d.page("i.value") == "j"), d.page("i.value"))
    d.quit()
    saved = json.load(open(d.data + "/settings.json"))
    ok("settings are kept", saved.get("keys.singleNavigation") is True and saved["shortcuts"] == {"view.look": "Ctrl+G"}, saved)

def pages_of(d):
    """The processes of its pages."""
    kids = subprocess.run(["pgrep", "-f", "WebKitWebProcess"], capture_output=True, text=True).stdout.split()
    def mine(p):
        try: return f"PPid:\t{d.p.pid}\n" in open(f"/proc/{p}/status").read()
        except OSError: return False
    return [p for p in kids if mine(p)]

def memory():
    d = Drift("memory", settings={"tabs.sleep.pace": "sooner"})
    d.go(L + "/one"); d.go(L + "/two"); d.tell("newtab"); until(lambda: d.state["blank"]); d.go(L + "/form"); d.type("draft")
    d.tell("newtab"); until(lambda: d.state["blank"])
    ok("a tab left alone sleeps", until(lambda: d.state["tabs"][0]["asleep"] and not d.state["tabs"][0]["loaded"], 15))
    time.sleep(2.5); ok("one with something typed doesn't", d.state["tabs"][1]["loaded"])
    d.key("ctrl+1"); ok("it wakes on its page", until(lambda: d.tab["loaded"] and not d.tab["loading"] and d.page("location.pathname") == "/two"))
    ok("with its Back history", d.state["canBack"]); d.key("alt+Left"); ok("which works", until(lambda: d.tab["url"] == L + "/one"))
    n = len(asked("/one"))
    for p in pages_of(d): os.kill(int(p), signal.SIGKILL)
    ok("a crashed page loads again", until(lambda: len(asked("/one")) > n) and until(lambda: d.page("location.pathname") == "/one"))
    d.quit()
    d = Drift("spares", settings={"tabs.sleep": False})
    d.go(L + "/one"); d.tell("newtab"); until(lambda: d.state["blank"]); d.go(f"http://127.0.0.1:{PORT}/two")
    was = pages_of(d); d.key("ctrl+w")
    ok("a closed tab's process ends", until(lambda: len(pages_of(d)) < len(was), 8), was); ok("and the other page lives on", d.page("location.pathname") == "/one")
    d.quit()

def https():
    """Needs a name that isn't a local one: 127.0.0.1 drift-test.example in /etc/hosts."""
    try: there = socket.gethostbyname("drift-test.example") == "127.0.0.1"
    except OSError: there = False
    if not there: return print("SKIP  drift-test.example isn't in /etc/hosts")
    d = Drift("https")
    D = f"http://drift-test.example:{PORT}"
    d.go(D + "/plain")
    ok("a site without https opens as asked", until(lambda: d.tab["title"] == "Page /plain") and d.tab["url"] == D + "/plain", d.tab)
    ok("and says it isn't secure", until(lambda: d.ui["tabs"][0]["shows"] == "Not secure: drift-test.example"))
    cert = DATA + "/cert.pem"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", cert, "-out", DATA + "/c.pem", "-days", "2", "-subj", "/CN=drift-test.example"], capture_output=True, check=True)
    open(cert, "a").write(open(DATA + "/c.pem").read())
    tls = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site); tls.handle_error = lambda *_: None
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); context.load_cert_chain(cert)
    tls.socket = context.wrap_socket(tls.socket, server_side=True); threading.Thread(target=tls.serve_forever, daemon=True).start()
    d.start(f"https://drift-test.example:{tls.server_address[1]}/secret")
    ok("a false certificate is refused", until(lambda: "couldn't prove" in (d.page("document.body.innerText") or "")) and not asked("/secret"), d.tab)
    d.quit()

near = lambda a, b, by=1.6: abs(a - b) <= by
centre = lambda t: (t["x"] + t["w"] / 2, t["y"] + t["h"] / 2)
def sound(d):
    """Tiles that don't float lie inside the area, without overlapping."""
    s = d.state; area, all_ = s["area"], [t for t in s["tiles"] if not t["float"]]
    inside = all_ and all(t["x"] >= area["x"] - 1 and t["y"] >= area["y"] - 1 and t["x"] + t["w"] <= area["x"] + area["w"] + 1.6 and t["y"] + t["h"] <= area["y"] + area["h"] + 1.6 for t in all_)
    return bool(inside and all(p["x"] + p["w"] <= q["x"] + .5 or q["x"] + q["w"] <= p["x"] + .5 or p["y"] + p["h"] <= q["y"] + .5 or q["y"] + q["h"] <= p["y"] + .5 for i, p in enumerate(all_) for q in all_[i + 1:]))
def saved(folder, tabs, settings=None):
    """A Drift that finds a session: (name, workspace, kind)."""
    os.makedirs(f"{DATA}/{folder}", 0o700)
    open(f"{DATA}/{folder}/session.txt", "w").write("".join(f"{kind}\t{L}/{n}\tPage /{n}\t\t{int(time.time())}\t{space}\n" for n, space, kind in tabs))
    if settings: json.dump(settings, open(f"{DATA}/{folder}/settings.json", "w"))
    return Drift(folder)
colour = lambda d, name, css: d.page(f"(document.documentElement.style.background=document.body.style.background='{css}','')", "/" + name)

def split():
    d = Drift("split")
    d.go(L + "/one")
    ok("one page has no tiles", d.state["tiles"] == [])
    d.beside("two")
    one, two = d.tile("one"), d.tile("two")
    ok("Alt+T opens a page beside the first", one and two and sound(d) and near(two["x"] - one["x"] - one["w"], 8), d.state["tiles"])
    ok("each page has the size of its tile", until(lambda: near(d.page("innerWidth", "/one"), one["w"]) and near(d.page("innerWidth", "/two"), two["w"])), [d.page("innerWidth", "/one"), one["w"]])
    ok("both are visible", d.page("document.visibilityState", "/one") == d.page("document.visibilityState", "/two") == "visible")
    colour(d, "one", "rgb(200,10,90)"); colour(d, "two", "rgb(10,150,90)")
    shows = lambda t, c: d.pixel(t["x"] + t["w"] / 2, t["y"] + t["h"] - 40) == c
    ok("both are really drawn", until(lambda: shows(one, (200, 10, 90)) and shows(two, (10, 150, 90))), [d.pixel(*centre(one)), d.pixel(*centre(two))])
    px = d.pixel(two["x"] - 1, two["y"] + two["h"] / 2)
    ok("the neon border is round the page you're on", px[2] > 180 and px[0] < 90, px)
    gap = d.pixel(one["x"] + one["w"] + 3, one["y"] + 200)
    ok("the window shows between them", max(gap) - min(gap) < 8 and gap != (255, 255, 255), gap)
    d.shot("split")
    d.click(*centre(one))
    ok("a click goes to the page it is on, and marks it", until(lambda: d.state["active"] == one["id"]) and until(lambda: d.page("document.hasFocus()", "/one")))
    d.key("ctrl+alt+Right"); ok("Ctrl+Alt+Right goes beside", until(lambda: d.state["active"] == two["id"]) and until(lambda: d.page("document.hasFocus()", "/two")))
    d.key("alt+shift+h"); ok("so does Alt+Shift+H, the other way", until(lambda: d.state["active"] == one["id"]))
    d.tell("activate", id=two["id"]); d.go(L + "/form"); d.type("typed")
    ok("typing goes to the tile you're on", until(lambda: d.page("i.value", "/form") == "typed"))
    form = d.tile("form"); d.tool("mousemove", "--window", d.window, *(str(int(v)) for v in centre(one)))
    d.tool("click", "5"); ok("the wheel goes to the page it is over", until(lambda: d.page("scrollY", "/one") > 0) and d.state["active"] == form["id"])
    d.click(*centre(one)); d.key("ctrl+f"); d.type("page"); ok("finding stays with its page", until(lambda: d.state["active"] == one["id"])); d.shot("tile-find"); d.key("Escape")
    d.key("ctrl+t"); until(lambda: d.state["blank"]); ok("a new tab has the window to itself", d.state["tiles"] == [])
    d.tell("activate", id=one["id"]); ok("going back brings both", until(lambda: len(d.state["tiles"]) == 2))
    d.key("ctrl+w"); ok("closing one leaves the other alone and in front", until(lambda: d.state["tiles"] == [] and d.tab["url"] == L + "/form"))
    d.beside("full"); f = d.tile("full"); d.click(*centre(f))
    ok("a page in a tile can fill the screen", until(lambda: d.state["fullscreen"] and d.page("innerWidth", "/full") == 1280), d.state["area"]); d.key("Escape")
    ok("and goes back to its tile", until(lambda: not d.state["fullscreen"] and len(d.state["tiles"]) == 2 and near(d.page("innerWidth", "/full"), d.tile("full")["w"])), d.state["tiles"])
    kids = [p for p in subprocess.run(["pgrep", "-f", "WebKitWebProcess"], capture_output=True, text=True).stdout.split() if f"PPid:\t{d.p.pid}\n" in open(f"/proc/{p}/status").read()]
    n = len(asked("/full")), len(asked("/form"))
    for p in kids: os.kill(int(p), signal.SIGKILL)
    ok("crashed tiles load again where they were", until(lambda: len(asked("/full")) > n[0] and len(asked("/form")) > n[1]) and len(d.state["tiles"]) == 2 and sound(d))
    until(lambda: d.page("location.pathname", "/form") == "/form"); d.tell("activate", id=d.id("full")); d.key("ctrl+w"); time.sleep(.3)
    d.do("tiles.open"); d.do("tiles.open"); s = d.state
    ok("an empty tile asks where to go, and isn't split again", len(s["tiles"]) == 2 and s["blank"] and near(s["card"]["w"], s["tiles"][1]["w"])); d.shot("empty-tile")
    f = d.tile("form"); d.click(*centre(f)); d.key("ctrl+l"); time.sleep(.3)
    ok("the field is in the tile you're on", until(lambda: d.place("input") and d.place("input")[0] >= f["x"] and sum(d.place("input")[::2]) <= f["x"] + f["w"]))
    d.quit()

def moving():
    d = saved("moving", [("one", 1, "active"), ("two", 1, "tab"), ("three", 1, "tab")]); until(lambda: not d.tab["loading"])
    d.key("alt+a"); ok("Alt+A tiles every tab", until(lambda: len(d.state["tiles"]) == 3) and sound(d), d.state["tiles"])
    ok("all of them load", until(lambda: all(t["loaded"] and not t["loading"] for t in d.state["tabs"])))
    time.sleep(.4); one = d.tile("one"); edge = one["x"] + one["w"] + 4
    d.drag(edge, 300, edge - 120, 320)
    ok("the border can be pulled", near(d.tile("one")["w"], one["w"] - 120, 4) and sound(d), [one["w"], d.tile("one")["w"]])
    ok("and the page follows", until(lambda: near(d.page("innerWidth", "/one"), d.tile("one")["w"])))
    e = d.tile("one"); d.drag(e["x"] + e["w"] + 4, 300, 10, 300); ok("but not until a page is gone", d.tile("one")["w"] >= 139 and sound(d))
    e = d.tile("one"); x = str(int(e["x"] + e["w"] + 4)); d.tool("mousemove", "--window", d.window, x, "300"); d.tool("click", "--repeat", "2", "--delay", "80", "1"); time.sleep(.4)
    ok("a double click evens them out", near(d.tile("one")["w"], one["w"], 3) or d.tile("one")["w"] > 200, [d.tile("one")["w"], one["w"]])
    d.do("tiles.even"); d.tell("activate", id=d.id("one")); a = d.tile("one")["w"]; d.key("alt+shift+Right")
    ok("Alt+Shift+Right moves the border", until(lambda: d.tile("one")["w"] > a + 15))
    d.key("ctrl+alt+shift+Right"); ok("Ctrl+Alt+Shift+Right swaps", until(lambda: d.tile("one")["x"] > a) and sound(d))
    before = d.state["tiles"]; one, two = d.tile("one"), next(t for t in before if t["id"] != d.id("one"))
    d.drag(one["x"] + one["w"] / 2, one["y"] + 6, *centre(two), drop=False)
    ok("a handle carries its page, and shows where it would land", until(lambda: d.ui["hint"])); d.shot("carry")
    d.tool("mouseup", "1"); time.sleep(.4)
    ok("dropped on the middle of another they change places", near(d.tile("one")["x"], two["x"]) and near(d.tile("one")["w"], two["w"]), d.state["tiles"])
    one = d.tile("one"); other = next(t for t in d.state["tiles"] if t["id"] != one["id"]); was = d.state["tiles"]
    d.drag(one["x"] + one["w"] / 2, one["y"] + 6, *centre(other), drop=False); d.key("Escape"); d.tool("mouseup", "1"); time.sleep(.3)
    ok("Escape lets go", d.state["tiles"] == was and not d.ui["hint"])
    d.click(one["x"] + one["w"] / 2, one["y"] + 6); ok("a click on a handle opens its menu", until(lambda: "Take out of the tiles" in d.ui["menu"])); d.shot("tile-menu"); d.key("Escape")
    d.drag(*centre(one), other["x"] + other["w"] / 2, other["y"] + 20, held="alt")
    ok("Alt and the mouse move a page from anywhere in it", d.tile("one")["y"] < d.tile(next(n for n in ("two", "three") if d.id(n) == other["id"]))["y"] and sound(d), d.state["tiles"])
    d.do("tiles.big"); ok("one can fill the window", len(d.state["tiles"]) == 1 and near(d.state["card"]["w"], d.state["area"]["w"])); d.do("tiles.big")
    d.tell("activate", id=d.id("one")); d.do("tiles.lift"); f = d.tile("one")
    ok("a page can float above the others", f["float"] and d.state["tiles"][-1]["id"] == f["id"] and sound(d))
    colour(d, "one", "rgb(90,20,200)"); ok("and is drawn there", until(lambda: d.pixel(f["x"] + 40, f["y"] + f["h"] - 40) == (90, 20, 200))); d.shot("float")
    d.click(next(t for t in d.state["tiles"] if not t["float"])["x"] + 30, 400); time.sleep(.3)
    ok("it stays above when another is used", d.state["active"] != f["id"] and d.pixel(f["x"] + 40, f["y"] + f["h"] - 40) == (90, 20, 200))
    d.drag(f["x"] + f["w"] / 2, f["y"] + 6, f["x"] + f["w"] / 2 + 50, f["y"] + 46); g = d.tile("one")
    ok("it moves with the pointer", near(g["x"], f["x"] + 50, 8) and near(g["y"], f["y"] + 40, 8) and near(g["w"], f["w"]), [f, g])
    d.drag(*centre(g), g["x"] + g["w"] / 2 - 60, g["y"] + g["h"] / 2 - 50, button=3, held="alt"); h = d.tile("one")
    ok("Alt and the right button change its size", h["w"] < g["w"] - 30 and h["h"] < g["h"] - 20, [g, h])
    d.tell("activate", id=d.id("one")); d.do("tiles.lift"); ok("and it comes down again", not d.tile("one")["float"] and sound(d))
    d.do("tiles.leave"); ok("a page leaves the tiles", d.state["tiles"] == [] and d.tab["url"] == L + "/one")
    row = d.place(f"tab-{d.id('two')}"); row = row[0] + 40, row[1] + 14
    a = d.state["area"]; d.do("tiles.leave"); d.tell("activate", id=d.id("two")); d.do("tiles.leave"); d.tell("activate", id=d.id("one")); time.sleep(.3)
    d.drag(*row, a["x"] + a["w"] - 40, a["y"] + a["h"] / 2, steps=14)
    ok("a tab pulled over the page becomes a tile there", len(d.state["tiles"]) == 2 and d.tile("two")["x"] > d.tile("one")["x"], d.state["tiles"])
    d.quit()

def layouts():
    d = saved("layouts", [("one", 1, "active"), ("two", 1, "tab"), ("three", 1, "tab"), ("four", 1, "tab")])
    d.do("tiles.all"); time.sleep(.3)
    columns = lambda: len({round(t["x"]) for t in d.state["tiles"]}); rows = lambda: len({round(t["y"]) for t in d.state["tiles"]})
    d.tell("set", key="tiles.style", value="columns"); ok("columns", until(lambda: columns() == 4 and rows() == 1), d.state["tiles"])
    d.tell("set", key="tiles.style", value="master"); ok("one large page and a stack", until(lambda: columns() == 2 and rows() == 3) and sound(d), d.state["tiles"])
    d.tell("set", key="tiles.style", value="grid"); ok("a grid", until(lambda: columns() == 2 and rows() == 2) and sound(d)); time.sleep(.3)
    d.tell("set", key="tiles.border", value="glow"); d.shot("grid"); d.tell("set", key="look", value="dark"); d.shot("grid-dark")
    d.key("alt+y"); ok("the next layout by key", d.toast("Dwindle"))
    d.tell("set", key="tiles.gap", value=20); time.sleep(.3); s = d.state["tiles"]
    ok("wider gaps", sound(d) and any(near(q["x"] - p["x"] - p["w"], 20) for p in s for q in s), s)
    d.tell("set", key="tiles.gap", value=0); time.sleep(.3); ok("no gaps", sound(d))
    one = d.tile("one"); edge = one["x"] + one["w"]; d.drag(edge, 300, edge - 60, 300); ok("and the border can still be pulled", near(d.tile("one")["w"], one["w"] - 60, 4), [one, d.tile("one")])
    d.tell("set", key="tiles.hover", value=True); d.tell("activate", id=d.id("one")); time.sleep(.3); two = next(t for t in d.state["tiles"] if t["id"] != d.id("one"))
    d.tool("mousemove", "--window", d.window, *(str(int(v)) for v in centre(d.tile("one")))); time.sleep(.2); d.tool("mousemove", "--window", d.window, *(str(int(v)) for v in centre(two)))
    ok("the tile under the pointer can get the keys", until(lambda: d.state["active"] == two["id"]))
    d.tool("windowsize", d.window, "800", "600"); time.sleep(.6); ok("tiles follow the window, smaller too", until(lambda: d.state["area"]["w"] < 700) and sound(d), d.state["area"])
    d.tool("windowsize", d.window, "1100", "750"); until(lambda: d.state["area"]["w"] > 800); time.sleep(.3)
    where = lambda: sorted((next(x["url"] for x in d.state["tabs"] if x["id"] == t["id"]), round(t["x"]), round(t["y"]), round(t["w"]), round(t["h"])) for t in d.state["tiles"])
    was = where(); d.quit(); d = Drift("layouts"); ok("tiles come back after a restart", until(lambda: where() == was), [was, where()])
    d.tell("set", key="tiles.auto", value=True); d.tell("set", key="tiles.hover", value=False); d.do("tiles.leave"); n = len(d.state["tiles"])
    d.key("ctrl+t"); time.sleep(.4); ok("new tabs can open as tiles", len(d.state["tiles"]) == 2 and d.state["blank"], [n, d.state["tiles"]])
    d.quit()

def spaces():
    d = saved("spaces", [("one", 1, "active"), ("two", 1, "tab"), ("three", 3, "tab"), ("four", 3, "tab")])
    urls = lambda: [t["url"].rsplit("/", 1)[-1] for t in d.state["tabs"]]
    ok("a workspace shows only its own tabs", urls() == ["one", "two"] and d.state["spaces"] == [1, 3], d.state["spaces"]); d.shot("spaces")
    d.key("alt+3"); ok("Alt+3 goes to another", until(lambda: urls() == ["three", "four"]) and until(lambda: d.tab["loaded"]))
    d.key("ctrl+Tab"); d.key("ctrl+Tab"); d.key("ctrl+Tab"); ok("Ctrl+Tab stays in it", d.state["space"] == 3)
    d.key("alt+n"); ok("a new one starts empty", until(lambda: d.state["space"] == 2 and d.state["blank"]))
    d.key("alt+1"); ok("and goes when left empty", until(lambda: d.state["spaces"] == [1, 3]))
    d.key("alt+shift+3"); ok("Alt+Shift+3 takes the tab along", until(lambda: d.state["space"] == 3 and "one" in urls()), urls())
    d.on("space-1"); ok("a click on its number goes there", until(lambda: d.state["space"] == 1 and urls() == ["two"]))
    d.key("ctrl+shift+a"); d.tell("field-open", mode="tabs"); d.type("four"); until(lambda: len(d.ui["offers"]) == 1)
    ok("search finds tabs in all of them", d.ui["offers"][0]["sub"].startswith("Workspace 3")); d.key("Return"); ok("and goes there", until(lambda: d.state["space"] == 3 and d.tab["url"].endswith("/four")))
    d.quit(); d = Drift("spaces"); ok("they come back after a restart", d.state["space"] == 3 and d.state["spaces"] == [1, 3])
    for _ in range(4): d.key("ctrl+w")
    ok("closing the last tab of one goes to another", until(lambda: d.state["space"] == 1 and d.state["spaces"] == [1]) and d.p.poll() is None, d.state["spaces"])
    d.quit()

def private():
    os.makedirs(DATA + "/private-files")
    d = Drift("private", settings={"downloads": DATA + "/private-files", "tabs.sleep": False})
    d.go(L + "/one"); d.page("(localStorage.x='mine','')")
    d.key("ctrl+shift+n"); until(lambda: d.state["private"]); ok("an empty private tab says so", until(lambda: d.ui["prompt"].startswith("Private")))
    d.go(L + "/cookie?secret"); d.shot("private")
    ok("a private tab says so", d.tab["private"] and d.tool("getwindowname", d.window).endswith("(private)"), d.tool("getwindowname", d.window))
    d.page("(localStorage.x='secret','')"); d.go(L + "/secret2")
    ok("it keeps its own cookies", "kept=yes" in asked("/secret2")[0][1].get("Cookie", ""))
    ok("and shares none", d.page("localStorage.x", "/one") == "mine" and "kept" not in d.page("document.cookie", "/one"))
    d.go(L + "/ads?secret"); ok("ads are blocked there too", until(lambda: d.page("ads") == "blocked"))
    d.go(L + "/popups?secret"); d.on_page(100, 50); ok("what it opens is private too", until(lambda: d.tab["url"] == L + "/child") and d.tab["private"])
    d.key("ctrl+w"); time.sleep(.3); d.go(L + "/file.bin?secret"); ok("files are still saved", until(lambda: os.path.exists(DATA + "/private-files/file.bin")))
    d.tell("activate", id=next(t["id"] for t in d.state["tabs"] if t["private"])); d.key("ctrl+plus"); d.do("bookmarks.show"); d.key("Escape")
    while any(t["private"] for t in d.state["tabs"]): d.tell("close", id=next(t["id"] for t in d.state["tabs"] if t["private"])); time.sleep(.2)
    d.key("ctrl+shift+t"); time.sleep(.3); ok("a closed one doesn't come back", not any("secret" in t["url"] or "child" in t["url"] for t in d.state["tabs"]))
    d.key("ctrl+shift+n"); until(lambda: d.state["private"]); d.go(L + "/secret3"); ok("the next one starts anew", "kept" not in asked("/secret3")[0][1].get("Cookie", ""))
    time.sleep(.8); d.quit(); found = []
    for folder, _, files in os.walk(d.data):
        for f in files:
            data = open(f"{folder}/{f}", "rb").read() if os.path.isfile(f"{folder}/{f}") else b""
            if b"secret" in data or b"/child" in data: found.append(f"{folder}/{f}")
    ok("nothing of it is written down", not found, found)
    d = Drift("private"); ok("and it is gone after a restart", [t["url"] for t in d.state["tabs"]] == [L + "/one"], d.state["tabs"]); d.quit()

def extras():
    files = DATA + "/extra-files"
    os.makedirs(files)
    d = Drift("extras", settings={"downloads": files})
    d.go(L + "/one"); d.key("ctrl+shift+d"); ok("Ctrl+Shift+D bookmarks a page", d.toast("Bookmarked") and d.state["marked"])
    d.go(L + "/two"); d.key("ctrl+l"); d.type("one"); ok("bookmarks come first when you type", until(lambda: d.ui["offers"] and d.ui["offers"][0]["kind"] == "bookmark"), d.ui["offers"]); d.key("Escape")
    d.key("ctrl+shift+o"); until(lambda: len(d.ui["offers"]) == 1); d.shot("bookmarks"); d.key("Return"); ok("the list opens them", until(lambda: d.tab["url"] == L + "/one"))
    d.key("F1"); ok("F1 lists every command", until(lambda: d.ui["mode"] == "commands" and len(d.ui["offers"]) > 50), len(d.ui["offers"])); d.shot("commands")
    ok("but none Linux can't do", not any(o["id"] == "view.float" for o in d.ui["offers"]))
    d.type("grid"); d.key("ctrl+a"); d.type("mute"); until(lambda: len(d.ui["offers"]) == 1); d.key("Return")
    ok("Enter does what is picked", until(lambda: d.tab["muted"])); d.key("ctrl+m"); ok("Ctrl+M undoes it", until(lambda: not d.tab["muted"]))
    d.go(L + "/noise"); d.on_page(200, 200); ok("a tab with sound says so", until(lambda: d.tab["audible"], 10) and until(lambda: sum(t["sound"] for t in d.ui["tabs"]) == 1), d.page("said")); d.shot("sound")
    d.go(L + "/one"); d.key("ctrl+shift+s"); ok("a picture of the whole page", d.toast("Saved localhost") , os.listdir(files) if os.path.exists(files) else None)
    shot = [f for f in os.listdir(files) if f.endswith(".png")]; data = open(f"{files}/{shot[0]}", "rb").read() if shot else bytes(24)
    ok("all of it, down to the end", struct.unpack(">I", data[20:24])[0] >= 3000, struct.unpack(">II", data[16:24]))
    d.tell("action", id="bookmarks.export"); dialog = until(lambda: d.tool("search", "--name", "^Save bookmarks$").split("\n")[0]); time.sleep(1)
    d.tool("windowfocus", dialog); time.sleep(.3); d.key("Return"); file = files + "/Drift bookmarks.html"
    ok("bookmarks go to a file", until(lambda: os.path.exists(file) and L + "/one" in open(file).read()), os.listdir(files))
    os.remove(file); open(files + "/a.html", "w").write(f'<DL><DT><A HREF="{L}/brought">Brought in</A><DT><A HREF="{L}/one">Known</A></DL>')
    d.tell("action", id="bookmarks.import"); dialog = until(lambda: d.tool("search", "--name", "^Bring bookmarks in$").split("\n")[0]); time.sleep(1.5)
    d.tool("windowfocus", dialog, "mousemove", "--window", dialog, "260", "108"); time.sleep(.3); d.tool("click", "1"); time.sleep(.6)
    d.key("Return")
    ok("and come from one, without those already there", d.toast("Added 1 bookmark")); d.tool("windowfocus", d.window)
    d.quit(); d = Drift("extras"); d.go(L + "/one"); ok("bookmarks are kept", d.state["marked"]); d.quit()

GROUPS = [browsing, tabs, popups, privacy, tools, settings, memory, https, split, moving, layouts, spaces, private, extras]
# Without keys and clicks of its own: many window managers keep Alt with the mouse and Ctrl+Alt with arrows for themselves.
open(DATA + "/openbox.xml", "w").write('<openbox_config xmlns="http://openbox.org/3.4/rc"><keyboard></keyboard><mouse></mouse></openbox_config>')
subprocess.Popen(["openbox", "--config-file", DATA + "/openbox.xml"], stderr=subprocess.DEVNULL)
time.sleep(.5)
for group in GROUPS:
    if not sys.argv[1:] or group.__name__ in sys.argv[1:]:
        print(f"-- {group.__name__}", flush=True)
        try: group()
        except Exception as e: ok(f"{group.__name__} ran to its end", False, repr(e))
bad = [n for n, p in results if not p]
print(f"{len(results) - len(bad)} of {len(results)} passed" + (": " + "; ".join(bad) if bad else ""))
sys.exit(bool(bad))
