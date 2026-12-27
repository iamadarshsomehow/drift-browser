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
        if not until(lambda: self.ui("document.querySelectorAll('.tab').length>0"), 20): raise SystemExit("The interface didn't come up")
        self.window = until(lambda: self.tool("search", "--pid", str(self.p.pid), "--onlyvisible", "--name", ".").split("\n")[0])
        self.tool("windowmove", self.window, "20", "30", "windowsize", self.window, "1100", "750", "windowfocus", self.window)
        until(lambda: self.state["card"]["w"] + self.state["card"]["x"] == 1092)
    def tool(self, *args): return subprocess.run(["xdotool", *args], capture_output=True, text=True).stdout.strip()
    def ask(self, where, js=""):
        self.s.sendall((json.dumps({"in": where, "js": js}) + "\n").encode())
        return json.loads(self.f.readline())
    def ui(self, js): return self.ask("ui", js)
    def page(self, js): return self.ask("page", js)
    @property
    def state(self): return self.ask("state")
    @property
    def tab(self):
        s = self.state
        return next(t for t in s["tabs"] if t["id"] == s["active"])
    def tell(self, cmd, **data): self.ui(f"post({json.dumps(cmd)},{json.dumps(data)})")
    def key(self, *keys): self.tool("key", "--delay", "30", *keys); time.sleep(.15)
    def type(self, text): self.tool("type", "--delay", "12", text); time.sleep(.15)
    def click(self, x, y, button=1, held=None):
        hold = (["keydown", held], ["keyup", held]) if held else ([], [])
        self.tool("mousemove", "--window", self.window, str(int(x)), str(int(y))); time.sleep(.08)
        self.tool(*hold[0], "click", str(button), *hold[1]); time.sleep(.2)
    def on_page(self, x, y, button=1, held=None):
        c = self.state["card"]
        self.click(c["x"] + x, c["y"] + y, button, held)
    def on(self, css, button=1):
        x, y = self.ui(f"(()=>{{const r=document.querySelector({json.dumps(css)}).getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]}})()")
        self.click(x, y, button)
    def start(self, url):
        self.key("ctrl+l")
        until(lambda: self.ui("field.open&&document.activeElement.id=='input'&&document.hasFocus()"))
        self.type(url); self.key("Return")
    def go(self, url):
        self.start(url)
        return until(lambda: not self.tab["loading"] and self.tab["url"].startswith(url if "://" in url else "http"), 12)
    def toast(self, words): return until(lambda: words in self.ui("$('toast').classList.contains('on')?$('toast').textContent:''"), 6)
    def shot(self, name):
        if not SHOTS: return
        time.sleep(1)  # a screen without a graphics card is slow to draw
        subprocess.run(["import", "-window", self.window, f"{SHOTS}/{name}.png"])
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
    ok("keys go to the empty tab's field", until(lambda: d.ui("document.activeElement.id=='input'&&document.hasFocus()")))
    ok("icons are drawn", d.ui("document.fonts.ready.then(()=>document.fonts.check('13px \"Drift Icons\"'))") and d.ui("[...document.fonts].some(f=>f.family.includes('Drift Icons')&&f.status=='loaded')"))
    ok("no button for what Linux can't do", d.ui("doors.float.node.hidden && getComputedStyle(doors.float.node).display=='none'"))
    d.shot("home")
    ok("an address opens", d.go(L + "/one") and d.tab["title"] == "Page /one", d.tab)
    ok("the page has the keyboard", d.page("document.hasFocus()"))
    ok("the tab says whose page it is", until(lambda: d.ui("document.querySelector('.tab .site').textContent") == "localhost"))
    ok("the site's icon comes", until(lambda: (d.tab["icon"] or "").startswith("data:image/png")))
    ok("the privacy signal goes with a typed address, and pages can read it", asked("/one")[0][1].get("Sec-GPC") == "1" and d.page("navigator.globalPrivacyControl") is True)
    d.go(L + "/two")
    d.on("#helm .door:nth-child(2)")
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
    d.key("ctrl+l"); until(lambda: d.ui("$('input').value") != "")
    ok("the field holds the page's address", d.ui("$('input').value") == L + "/form")
    d.type("one"); ok("history is offered", until(lambda: d.ui("offers.some(o=>o.kind=='history')")))
    d.key("Escape"); ok("Escape puts the field away", until(lambda: not d.ui("field.open")) and until(lambda: d.page("document.hasFocus()")))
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
    d.on("#rows .tab:nth-child(3)"); ok("a click picks a tab", until(lambda: d.state["tabs"][2]["id"] == d.state["active"]))
    d.on("#rows .tab:nth-child(1)", button=3)
    ok("a right click opens Drift's menu", until(lambda: not d.ui("$('menus').hidden")))
    d.shot("menu")
    d.on("#menu button:first-of-type"); ok("Pin", until(lambda: d.state["tabs"][0]["pinned"]))
    first = d.state["tabs"][1]["id"]
    a, b = [d.ui(f"(()=>{{const r=document.querySelectorAll('#rows .tab')[{n}].getBoundingClientRect();return [r.left+40,r.top+14]}})()") for n in (0, 2)]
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
    ok("another app is only opened after a question", until(lambda: d.ui("$('ask').open&&$('ask-title').textContent") == "Open another app?"))
    d.key("Escape"); ok("Escape is no", until(lambda: not d.ui("$('ask').open")) and until(lambda: d.page("document.hasFocus()")))
    d.go(L + "/camera"); d.on_page(300, 300)
    ok("a page has to ask for your location", until(lambda: "your location" in d.ui("$('ask').open?$('ask-title').textContent:''")))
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
    d.tell("action", id="clear.cookies"); until(lambda: d.ui("$('ask').open")); time.sleep(.2); d.on("#ask-yes")
    ok("until they are cleared", d.toast("Cleared") and d.go(L + "/after") and "kept" not in asked("/after")[0][1].get("Cookie", ""))
    d.tell("action", id="clear.history"); until(lambda: d.ui("$('ask').open")); time.sleep(.2); d.on("#ask-yes")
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
    ok("Settings opens", until(lambda: d.state["settings"]) and until(lambda: "Settings" in d.ui("$('settings').innerText") or d.ui("$('settings').innerText.length>50")))
    d.key("ctrl+f"); d.type("zoom"); ok("Ctrl+F there searches the settings", until(lambda: "Page zoom" in d.ui("$('settings').innerText")))
    d.key("Escape"); d.tell("settings-open"); d.shot("settings")
    ids = d.ui("prefs.implemented")
    ok("lists only what works here", "look" in ids and not {"window.glass", "float.own"} & set(ids))
    d.tell("settings-open", page="about"); time.sleep(.3)
    ok("names the engine", "WebKitGTK 2." in d.ui("$('settings').innerText"), d.ui("$('settings').innerText"))
    d.tell("set", key="look", value="dark")
    ok("dark", until(lambda: d.state["dark"]) and until(lambda: d.page("matchMedia('(prefers-color-scheme:dark)').matches")))
    d.key("ctrl+comma"); time.sleep(.3); d.shot("dark")
    d.tell("set", key="look", value="light"); ok("light", until(lambda: d.page("matchMedia('(prefers-color-scheme:light)').matches")))
    d.tell("set", key="sidebar.position", value="right"); ok("the column on the right", until(lambda: d.state["card"]["x"] == 8))
    d.tell("set", key="sidebar.position", value="left"); d.tell("set", key="sidebar.icons", value=True)
    ok("icons only", until(lambda: d.state["card"]["x"] == 52)); d.shot("icons")
    d.tell("set", key="sidebar.icons", value=False); d.key("ctrl+s")
    ok("Ctrl+S hides the column", until(lambda: d.state["fold"] == "hidden"))
    d.click(2, 300); ok("the edge brings it out", until(lambda: d.ui("root.classList.contains('out')"))); time.sleep(.3); d.shot("out")
    d.click(700, 300); ok("and leaving sends it back", until(lambda: not d.ui("root.classList.contains('out')")))
    d.key("ctrl+s")
    d.tell("bind", id="view.look", keys="Ctrl+G"); d.key("ctrl+g"); ok("a key can be changed", until(lambda: d.state["dark"])); d.key("ctrl+g")
    d.tell("set", key="keys.singleNavigation", value=True); d.tell("newtab"); until(lambda: d.state["blank"]); d.go(L + "/three")
    d.on_page(400, 400); d.key("k"); ok("K goes to the tab before", until(lambda: d.tab["url"] == L + "/one"))
    d.go(L + "/form"); d.on_page(30, 20); d.key("j"); ok("but types in a field", until(lambda: d.page("i.value") == "j"), d.page("i.value"))
    d.quit()
    saved = json.load(open(d.data + "/settings.json"))
    ok("settings are kept", saved.get("keys.singleNavigation") is True and saved["shortcuts"] == {"view.look": "Ctrl+G"}, saved)

def memory():
    d = Drift("memory", settings={"tabs.sleep.pace": "sooner"})
    d.go(L + "/one"); d.go(L + "/two"); d.tell("newtab"); until(lambda: d.state["blank"]); d.go(L + "/form"); d.type("draft")
    d.tell("newtab"); until(lambda: d.state["blank"])
    ok("a tab left alone sleeps", until(lambda: d.state["tabs"][0]["asleep"] and not d.state["tabs"][0]["loaded"], 15))
    time.sleep(2.5); ok("one with something typed doesn't", d.state["tabs"][1]["loaded"])
    d.key("ctrl+1"); ok("it wakes on its page", until(lambda: d.tab["loaded"] and not d.tab["loading"] and d.page("location.pathname") == "/two"))
    ok("with its Back history", d.state["canBack"]); d.key("alt+Left"); ok("which works", until(lambda: d.tab["url"] == L + "/one"))
    kids = subprocess.run(["pgrep", "-f", "WebKitWebProcess"], capture_output=True, text=True).stdout.split()
    mine = [p for p in kids if f"PPid:\t{d.p.pid}\n" in open(f"/proc/{p}/status").read()]
    n = len(asked("/one"))
    for p in mine[1:]: os.kill(int(p), signal.SIGKILL)
    ok("a crashed page loads again", until(lambda: len(asked("/one")) > n) and until(lambda: d.page("location.pathname") == "/one"))
    os.kill(int(mine[0]), signal.SIGKILL)
    time.sleep(1); ok("so does a crashed interface", until(lambda: d.ui("document.querySelectorAll('.tab').length") == len(d.state["tabs"]), 10))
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
    ok("and says it isn't secure", until(lambda: d.ui("document.querySelector('.tab .site').textContent") == "Not secure: drift-test.example"))
    cert = DATA + "/cert.pem"
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", cert, "-out", DATA + "/c.pem", "-days", "2", "-subj", "/CN=drift-test.example"], capture_output=True, check=True)
    open(cert, "a").write(open(DATA + "/c.pem").read())
    tls = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site); tls.handle_error = lambda *_: None
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); context.load_cert_chain(cert)
    tls.socket = context.wrap_socket(tls.socket, server_side=True); threading.Thread(target=tls.serve_forever, daemon=True).start()
    d.start(f"https://drift-test.example:{tls.server_address[1]}/secret")
    ok("a false certificate is refused", until(lambda: "couldn't prove" in (d.page("document.body.innerText") or "")) and not asked("/secret"), d.tab)
    d.quit()

GROUPS = [browsing, tabs, popups, privacy, tools, settings, memory, https]
subprocess.Popen(["openbox"], stderr=subprocess.DEVNULL)
time.sleep(.5)
for group in GROUPS:
    if not sys.argv[1:] or group.__name__ in sys.argv[1:]:
        print(f"-- {group.__name__}", flush=True)
        try: group()
        except Exception as e: ok(f"{group.__name__} ran to its end", False, repr(e))
bad = [n for n, p in results if not p]
print(f"{len(results) - len(bad)} of {len(results)} passed" + (": " + "; ".join(bad) if bad else ""))
sys.exit(bool(bad))
