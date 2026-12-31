"""Drift Fortress on Linux, tried from the side of a website. Runs as tests/test_linux.py does, with a program built with
`--features fortress,test-door`. A.localhost and the like all lead to this computer.
"""
import glob, os, sys
HERE = os.path.dirname(os.path.abspath(__file__))
wanted, sys.argv = sys.argv[1:], [sys.argv[0], "none of its own groups"]
try: exec(compile(open(HERE + "/test_linux.py", encoding="utf8").read().split("\nfor group in GROUPS:")[0], "test_linux.py", "exec"))
except SystemExit: pass

got = []
FP = open(HERE + "/fingerprint.js", encoding="utf8").read()
def at(name): return f"http://{name}.localhost:{PORT}"
PAGES.update({
    "/borrow": f"<title>borrow</title><meta http-equiv=refresh content='1;url={at('a')}/slow'><iframe src=/beat></iframe><h1>evil</h1>",
    "/beat": "<meta http-equiv=refresh content='1'><script>fetch('/ran-borrowed')</script><img src=x onerror=\"fetch('/ran-borrowed-2')\">",
    "/fp": "<title>fp</title><body><script src=/fp.js></script>",
    "/framed": f"<title>framed</title><body><iframe src='{at('other')}/fp'></iframe>",
    "/runs": "<title>quiet</title><noscript>no scripts here</noscript><script>document.title='ran';fetch('/ran')</script><img src=x onerror=\"fetch('/ran-inline')\"><iframe srcdoc=\"<script>parent.fetch('/ran-frame')</script>\"></iframe><svg><script>fetch('/ran-svg')</script></svg><iframe src=/runs2></iframe><a href=\"javascript:fetch('/ran-link')\" style='position:fixed;left:0;top:0;width:200px;height:100px'>x</a>",
    "/runs2": "<script>fetch('/ran-inner')</script>",
    "/holds": f"<title>holds</title><iframe src='{at('a')}/runs2'></iframe><iframe srcdoc=\"<script>parent.fetch('/ran-held')</script>\"></iframe><script>fetch('/ran-held')</script>",
    "/asks": "<title>asks</title><script>(async()=>{const r={};r.where=await new Promise(k=>navigator.geolocation?navigator.geolocation.getCurrentPosition(()=>k('told'),e=>k('refused')):k('none'));r.lang=navigator.languages.join();r.font=document.fonts.check('12px serif');fetch('/result',{method:'POST',body:JSON.stringify(r)})})()</script>",
})
def do_GET(self, plain=Site.do_GET):
    path = self.path.split("?")[0]
    if path == "/slow":
        hits.append((self.path, {})); time.sleep(3); self.send_response(204); self.end_headers(); return
    if path not in ("/fp.js", "/hop", "/setscookie"): return plain(self)
    hits.append((self.path, dict(self.headers)))
    body = FP.encode() if path == "/fp.js" else b"x"
    self.send_response(302 if path == "/hop" else 200)
    if path == "/hop": self.send_header("Location", at("b") + "/runs")
    if path == "/setscookie": self.send_header("Set-Cookie", "id=tracker-1234; Max-Age=9999999")
    self.send_header("Content-Type", "text/javascript" if path == "/fp.js" else "text/html"); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
def do_POST(self):
    hits.append((self.path, dict(self.headers)))
    if self.path in ("/on", "/runs"):
        self.rfile.read(int(self.headers.get("Content-Length") or 0)); b = b"" if self.path == "/on" else PAGES["/runs"].encode()
        self.send_response(307 if self.path == "/on" else 200)
        if self.path == "/on": self.send_header("Location", at("b") + "/runs")
        self.send_header("Content-Type", "text/html"); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b); return
    got.append(json.loads(self.rfile.read(int(self.headers["Content-Length"])))); self.send_response(200); self.send_header("Content-Length", "0"); self.end_headers()
Site.do_GET, Site.do_POST = do_GET, do_POST
ran = lambda: sorted({h[0] for h in hits if h[0].startswith("/ran")})

def scripts():
    d = Drift("scripts")
    d.go(at("a") + "/runs"); time.sleep(1.5); d.on_page(50, 50); time.sleep(.6)
    ok("a site runs nothing at first", not ran() and d.tab["title"] == "quiet", (ran(), d.tab["title"]))
    d.do("view.scripts"); time.sleep(2)
    ok("they run once allowed", "/ran" in ran() and d.state["scripts"], (ran(), d.ui["toast"]))
    hits.clear(); d.go(at("b") + "/runs"); time.sleep(1.2)
    ok("another site still runs nothing", not ran(), ran())
    d.go(at("b") + "/holds"); time.sleep(1.2)
    ok("nor by holding an allowed one in a frame", not ran(), ran())
    d.start(at("a") + "/hop"); time.sleep(2)
    ok("nor one that an allowed site sends on to", "b.localhost" in d.tab["url"] and not ran(), (d.tab["url"], ran()))
    d.go(at("a") + "/runs"); until(ran, 4); ok("the allowed one runs again", "/ran" in ran(), ran())
    hits.clear(); d.page(f"(location.href='{at('b')}/runs','')"); time.sleep(2)
    ok("nor one that an allowed page goes to by itself", "b.localhost" in d.tab["url"] and not ran(), (d.tab["url"], ran()))
    d.go(at("a") + "/runs"); hits.clear(); d.page("(()=>{const f=document.createElement('form');f.method='post';f.action='/on';document.body.append(f);f.submit();return ''})()"); time.sleep(2)
    ok("nor one an allowed page's form is sent on to", asked("/on") and not ran(), (ran(), [h[0] for h in hits][-6:], d.tab["url"]))
    hits.clear(); d.start(at("b") + "/borrow"); time.sleep(9)
    ok("nor one on its way to an allowed one, however long that takes", not [r for r in ran() if "borrowed" in r] and asked("/beat") and asked("/slow"), (ran(), len(asked("/beat")), len(asked("/slow")), d.tab["url"]))
    d.go(at("a") + "/runs"); ok("the allowed one still does", until(lambda: "/ran" in ran(), 5)); d.do("view.scripts"); time.sleep(1.5); hits.clear(); d.go(at("a") + "/runs"); time.sleep(1)
    ok("and can be blocked again", not ran(), ran())
    d.do("view.scripts"); time.sleep(1.5)
    for u in (at("b") + "/one", at("c") + "/two", at("a") + "/one", at("c") + "/three"): d.go(u)
    steps = []
    for _ in range(3): d.do("tabs.back"); time.sleep(1.6); steps.append(d.tab["url"].split("//")[1].split(".")[0] + d.tab["url"][-4:])
    ok("Back goes back, whatever the sites may do", steps == ["a/one", "c/two", "b/one"], steps)
    d.quit()

def fingerprint():
    d = Drift("fp")
    d.go(at("a") + "/fp"); d.do("view.scripts")
    if ok("the measuring page ran", until(lambda: got, 40)) or got:
        for k, v in got[-1].items(): print("   ", k, json.dumps(v)[:220])
        judge(got[-1], "page")
    print("    speed", d.page("(()=>{let t=Date.now(),s=0;for(let i=0;i<2e7;i++)s+=i%7;return ''+(Date.now()-t)})()"))
    n = len(got); d.go(at("a") + "/framed")
    if until(lambda: len(got) > n, 40): judge(got[-1], "frame of another site")
    else: ok("the frame ran", False)
    print("    HEAD", [h for h in hits if h[0] == "/framed"][-1][1])
    d.quit()

def judge(r, where):
    nav, w, f = r["nav"], r["worker"] if isinstance(r["worker"], dict) else {}, r["iframe"] if isinstance(r["iframe"], dict) else {}
    ok(where + ": the processor is everyone's", nav["cores"] == 4, nav)
    ok(where + ": in a worker too", (w.get("cores"), w.get("g"), w.get("tz")) == (4, "none", "UTC"), r["worker"])
    ok(where + ": and in a frame made on the spot", (f.get("cores"), f.get("s"), f.get("q")) == (4, 1920, "undefined"), r["iframe"])
    ok(where + ": however it gets there", all(x == "none" or x.startswith("4,") and x.endswith(",undefined,1920,UTC") for x in (r["byIndex"], r["byParser"], r["nested"], r["object"])), [r[x] for x in ("byIndex", "byParser", "nested", "object")])
    ok(where + ": Greenwich and English", r["tz"].startswith("UTC 0 en-US") and nav["lang"] == "en-US,en", (r["tz"], nav["lang"]))
    ok(where + ": the screen is everyone's", r["screen"].startswith("1920,1080,1920,1040,24,1,"), r["screen"])
    ok(where + ": no graphics card, calls, sound, voices, devices, WebAssembly", (r["webgl"], r["webgpu"], r["rtc"], r["voices"], r["media"], r["wasm"]) == ("none", "none", "none", "none", "none", "undefined") and str(r["audio"]).startswith("ERR"), [r[x] for x in ("webgl", "webgpu", "rtc", "voices", "media", "wasm", "audio")])
    ok(where + ": what is drawn can't be read back", r["canvasURL"] == r["canvasAgain"], (r["canvasURL"], r["canvasAgain"]))
    tricks(r, where, "4,,undefined,1920,UTC")

def tricks(r, where, same):
    k = r["tricks"] if isinstance(r["tricks"], dict) else {}
    ok(where + ": tricks get nothing", [k.get(x) for x in ("twofaced", "regexp", "construct", "call", "pixels")] == ["no", "no", "no", "no", 0] and k.get("dates") in ("0,0,-3600000", "NaN,0,-3600000"), r["tricks"])
    ok(where + ": nor by breaking the shield, or going across", all(k.get(x) in ("none", same) for x in ("sabotage", "across", "back", "deep")), [k.get(x) for x in ("sabotage", "across", "back", "deep")])
    gap = str(k.get("gap")).split(","); ok(where + ": every date is read in Greenwich", gap[:2] == ["2", "2"] and all(x in ("0", "NaN") for x in [gap[2], gap[4], gap[5], gap[8]]) and gap[3] in ("1219842525000", "NaN") and gap[6:8] == ["10", "14"], k.get("gap"))
    ok(where + ": no word of memory or video chip", k.get("memory") == "undefined,undefined,undefined", k.get("memory"))
    ok(where + ": nor frames caught early", all(k.get(x) in ("none", same) for x in ("onload", "element")), (k.get("onload"), k.get("element")))
    ok(where + ": nor workers", str(k.get("worker")).startswith("4,") and str(k.get("worker")).endswith("UTC") and k.get("hoisted") == "4,UTC" and k.get("module") == "hello 4", [k.get(x) for x in ("worker", "hoisted", "module")])

def leaving():
    d = Drift("leaving")
    d.start(f"http://plain.test:{PORT}/plain"); time.sleep(2)
    ok("plain http is not opened", not asked("/plain") and "secure connection" in (d.page("document.body.innerText") or ""), d.page("document.body.innerText"))
    d.go(at("a") + "/asks"); d.do("view.scripts")
    ok("no permission is given, and nobody is asked", until(lambda: got and got[-1].get("where") in ("refused", "none"), 8), got[-1:])
    d.go(at("a") + "/setscookie"); d.go(at("a") + "/setscookie?second")
    ok("a site keeps its cookie while Drift is open", "tracker-1234" in asked("/setscookie?second")[-1][1].get("Cookie", ""))
    time.sleep(1); d.p.kill(); d.p.wait(); time.sleep(1)
    left = []
    for f in glob.glob(DATA + "/**/*", recursive=True) + glob.glob(DATA + "/**/.*", recursive=True) + glob.glob(DATA + "/.*/**/*", recursive=True):
        if os.path.isfile(f):
            b = open(f, "rb").read()
            left += [(f[len(DATA):], w) for w in (b"tracker-1234", b"a.localhost") if w in b]
    ok("nothing of it is on the disk, even after a crash", not left, left[:6])

for group in (scripts, fingerprint, leaving):
    if not wanted or group.__name__ in wanted:
        print("-- " + group.__name__, flush=True)
        try: group()
        except Exception as e: ok(f"{group.__name__} ran to its end", False, repr(e))
bad = [n for n, passed in results if not passed]
print(f"{len(results) - len(bad)} of {len(results)} passed", bad)
sys.exit(bool(bad))
