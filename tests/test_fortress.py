"""Drift Fortress, tried from the side of a website: what it runs, what it is told, and what stays behind.

DRIFT_EXE has to be a program built with `--features fortress`. A.localhost and the like all lead to this computer.
"""
import glob, sys
from driver import *
import driver

WANTED = sys.argv[1:]
got = []
def site(name): return f"http://{name}.localhost:{WEB}"
FP = open(os.path.dirname(os.path.abspath(__file__)) + "/fingerprint.js", encoding="utf8").read()
PAGES.update({
    "/borrow": f"<title>borrow</title><meta http-equiv=refresh content='1;url={site('a')}/slow'><iframe src=/beat></iframe><h1>evil</h1>",
    "/beat": "<meta http-equiv=refresh content='1'><script>fetch('/ran-borrowed')</script><img src=x onerror=\"fetch('/ran-borrowed-2')\">",
    "/fp": "<!doctype html><title>fp</title><body><script src=/fp.js></script>",
    "/framed": f"<!doctype html><title>framed</title><body><iframe src='{site('other')}/fp'></iframe>",
    "/runs": "<!doctype html><title>quiet</title><noscript>no scripts here</noscript><script>document.title='ran';fetch('/ran')</script><img src=x onerror=\"fetch('/ran-inline')\"><iframe srcdoc=\"<script>parent.fetch('/ran-frame')</script>\"></iframe><a id=j href=\"javascript:fetch('/ran-link')\" style='position:fixed;left:0;top:0;width:200px;height:100px'>x</a>",
    "/asks": "<!doctype html><title>asks</title><script>(async()=>{const r={};for(const n of ['geolocation','notifications','clipboard-read'])try{r[n]=(await navigator.permissions.query({name:n})).state}catch(e){r[n]=e.name}r.where=await new Promise(k=>navigator.geolocation.getCurrentPosition(()=>k('told'),e=>k('refused')));fetch('/result',{method:'POST',body:JSON.stringify(r)})})()</script>",
    "/cookie": "<!doctype html><title>cookie</title>secret-word-in-page",
    "/inside": f"<!doctype html><title>inside</title><iframe src='{site('other')}/setscookie'></iframe>",
})
class Fort(driver.Site):
    def do_GET(self):
        path = self.path.split("?")[0]
        if path == "/slow":  # an answer that takes long, and then is none
            hits.append((self.headers["Host"], self.path, {})); time.sleep(3); self.send_response(204); self.end_headers(); return
        if path in ("/fp.js", "/hop", "/cookie", "/setscookie", "/hints"):
            hits.append((self.headers["Host"], self.path, dict(self.headers)))
            body = FP.encode() if path == "/fp.js" else PAGES.get(path, "<!doctype html><title>x</title>x").encode()
            self.send_response(302 if path == "/hop" else 200)
            if path == "/hop": self.send_header("Location", site("b") + "/runs")
            if "cookie" in path: self.send_header("Set-Cookie", "id=tracker-1234; Max-Age=9999999")
            if path == "/hints": self.send_header("Accept-CH", "Sec-CH-UA-Platform-Version, Sec-CH-UA-Full-Version-List, Sec-CH-UA-Arch, Sec-CH-UA-Model, Device-Memory, DPR, Viewport-Width, Width, RTT, Downlink, ECT, Sec-CH-Prefers-Color-Scheme, Sec-CH-Viewport-Height")
            self.send_header("Content-Type", "text/javascript" if path == "/fp.js" else "text/html")
            self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
        else: super().do_GET()
    def do_POST(self):
        hits.append((self.headers["Host"], self.path, dict(self.headers)))
        if self.path == "/on":
            self.rfile.read(int(self.headers.get("Content-Length") or 0)); self.send_response(307); self.send_header("Location", site("b") + "/runs"); self.send_header("Content-Length", "0"); self.end_headers(); return
        if self.path in ("/runs", "/on2"):
            self.rfile.read(int(self.headers.get("Content-Length") or 0)); b = PAGES["/runs"].encode(); self.send_response(200); self.send_header("Content-Type", "text/html"); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b); return
        got.append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
        self.send_response(200); self.send_header("Content-Length", "0"); self.end_headers()
driver.Site = Fort
serve()

def start(name): return Drift("fort-" + name)
def allow(a): a.cmd("run", id="view.scripts", wait=1.2)

def scripts():
    a = start("scripts")
    a.go(site("a") + "/runs"); time.sleep(1.5)
    p = a.page("a.localhost")
    p.click(50, 50); time.sleep(.6)
    ran = [h[1] for h in hits if h[1].startswith("/ran")]
    ok("a site runs nothing at first", not ran and a.active()["title"] != "ran", ran)
    ok("and shows what it has for that", "no scripts here" in p.js("document.body.innerText"))
    ok("the button says so", a.ui.js("doors.scripts.label") == "Scripts on this site: blocked" and not a.ui.js("doors.scripts.node.hidden"))
    allow(a)
    ok("they run once allowed", until(lambda: count("/ran") and count("/ran-inline"), 5), a.toast())
    before = count("/ran")
    a.go(site("b") + "/runs"); time.sleep(1)
    ok("another site still runs nothing", count("/ran") == before)
    a.go(site("a") + "/hop"); time.sleep(1.2)
    ok("nor one that an allowed site sends on to", "b.localhost" in a.active()["url"] and count("/ran") == before, a.active()["url"])
    a.cmd("back", wait=1.5)
    a.go(site("a") + "/runs"); until(lambda: count("/ran") > before, 4)
    ok("the allowed one runs again", count("/ran") > before)
    p = a.page("a.localhost"); n = count("/ran")
    p.js(f"location.href='{site('b')}/runs'"); time.sleep(1.5)
    ok("nor one that an allowed page goes to by itself", "b.localhost" in a.active()["url"] and count("/ran") == n, a.active()["url"])
    n0 = len(hits); a.go(site("a") + "/runs"); a.page("a.localhost").js("(()=>{const f=document.createElement('form');f.method='post';f.action='/on';document.body.append(f);f.submit()})()"); time.sleep(2)
    ok("nor one an allowed page's form is sent on to", not [h for h in hits[n0:] if h[0].startswith("b.") and h[1].startswith("/ran")] and [h for h in hits[n0:] if h[1] == "/on"], ([h[:2] for h in hits[n0:]][-6:], a.toast(), a.active()["url"]))
    n = count("/ran"); a.go(site("b") + "/borrow"); time.sleep(8)
    borrowed = [h[1] for h in hits if h[1].startswith("/ran-borrowed")]
    ok("nor one on its way to an allowed one, however long that takes", not borrowed and count("/beat") > 1, (borrowed[:3], count("/beat"), count("/slow"), a.active()["url"]))
    a.go(site("a") + "/runs"); ok("the allowed one still does", until(lambda: count("/ran") > n, 4)); allow(a); n = count("/ran"); a.go(site("a") + "/runs"); time.sleep(1)
    ok("and can be blocked again", count("/ran") == n)
    allow(a)
    for u in (site("b") + "/one", site("c") + "/two", site("a") + "/one", site("c") + "/three"): a.go(u)
    steps = []
    for _ in range(3): a.cmd("back", wait=1.6); steps.append(a.active()["url"].split("//")[1].split(".")[0] + a.active()["url"][-4:])
    ok("Back goes back, whatever the sites may do", steps == ["a/one", "c/two", "b/one"], steps)
    a.go(site("a") + "/runs#part"); n = count("/ran"); a.go(site("b") + "/one"); a.go(site("a") + "/runs#part"); time.sleep(1.5)
    ok("an address with a part of a page opens too", count("/ran") > n and a.active()["title"] == "ran", a.active()["title"])
    a.go(site("b") + "/one"); a.page("/one").js(f"(()=>{{const f=document.createElement('form');f.method='post';f.action='{site('a')}/on2';document.body.append(f);f.submit()}})()"); time.sleep(2)
    ok("a form to an allowed site arrives", count("/on2") == 1 and "/on2" in a.active()["url"], (count("/on2"), a.active()["url"], a.toast()))
    n = count("/ran"); a.restart(); a.go(site("a") + "/runs"); time.sleep(1)
    ok("nothing is allowed after a restart", count("/ran") == n)
    a.close()

def show(r):
    for k_, v in r.items(): print("   ", k_, json.dumps(v)[:200])
def judge(r, where):
    nav, w, f = r["nav"], r["worker"], r["iframe"]
    w = w if isinstance(w, dict) else {}
    f = f if isinstance(f, dict) else {}
    ok(where + ": the processor and memory are everyone's", (nav["cores"], nav.get("mem")) == (4, 8), nav)
    ok(where + ": in a worker too", (w.get("cores"), w.get("mem"), w.get("g")) == (4, 8, "none") and w.get("tz") == "UTC", r["worker"])
    ok(where + ": and in a frame made on the spot", (f.get("cores"), f.get("mem"), f.get("s"), f.get("q")) == (4, 8, 1920, "undefined"), r["iframe"])
    ok(where + ": however it gets there", all(x == "none" or x.startswith("4,") and x.endswith(",undefined,1920,UTC") for x in (r["byIndex"], r["byParser"], r["nested"], r["object"])), [r[x] for x in ("byIndex", "byParser", "nested", "object")])
    ok(where + ": the time zone is Greenwich", r["tz"].startswith("UTC 0"), r["tz"])
    ok(where + ": the screen is everyone's", r["screen"].startswith("1920,1080,1920,1040,24,1,") and ",0,0," in r["screen"], r["screen"])
    ok(where + ": no graphics card", (r["webgl"], r["webgpu"]) == ("none", "none"), (r["webgl"], r["webgpu"]))
    ok(where + ": no address by way of calls", r["rtc"] == "none", r["rtc"])
    ok(where + ": no canvas, sound, voices, battery, network, keyboard", r["canvasData"] != "b81ad319" and r["audio"].startswith("ERR") and (r["voices"], r["battery"], r["conn"], r["kbd"]) == ("none",) * 4, [r[x] for x in ("canvasURL", "canvasData", "offscreen", "audio", "voices", "battery", "conn", "kbd")])
    ok(where + ": no devices, no finer brand, no WebAssembly", (r["media"], r["uach"], r["wasm"]) == ("none", "none", "undefined"), (r["media"], r["uach"], r["wasm"]))
    tricks(r, where, "4,8,undefined,1920,UTC")

def tricks(r, where, same):
    k = r["tricks"] if isinstance(r["tricks"], dict) else {}
    ok(where + ": tricks get nothing", [k.get(x) for x in ("twofaced", "regexp", "construct", "call", "pixels", "dates")] == ["no", "no", "no", "no", 0, "0,0,-3600000"], r["tricks"])
    ok(where + ": nor by breaking the shield, or going across", all(k.get(x) in ("none", same) for x in ("sabotage", "across", "back", "deep")), [k.get(x) for x in ("sabotage", "across", "back", "deep")])
    gap = str(k.get("gap")).split(","); ok(where + ": every date is read in Greenwich", gap[:2] == ["2", "2"] and all(x in ("0", "NaN") for x in [gap[2], gap[4], gap[5], gap[8]]) and gap[3] in ("1219842525000", "NaN") and gap[6:8] == ["10", "14"], k.get("gap"))
    ok(where + ": no word of memory or video chip", k.get("memory") == "undefined,undefined,undefined", k.get("memory"))
    ok(where + ": nor frames caught early", all(k.get(x) in ("none", same) for x in ("onload", "element")), (k.get("onload"), k.get("element")))
    ok(where + ": nor workers", (k.get("worker"), k.get("hoisted"), k.get("module")) == ("4,8,UTC", "4,UTC", "hello 4"), [k.get(x) for x in ("worker", "hoisted", "module")])

def fingerprint():
    a = start("fp")
    a.go(site("a") + "/fp"); allow(a)
    if ok("the measuring page ran", until(lambda: len(got) > 0, 30)): show(got[-1]); judge(got[-1], "page")
    p = a.page("/fp")
    slow = p.js("(()=>{let t=performance.now(),s=0;for(let i=0;i<2e7;i++)s+=i%7;return performance.now()-t})()")
    ok("scripts are interpreted, not compiled", slow > 80, round(slow))
    ok("media queries see the same screen", p.js("matchMedia('(device-width:1920px)').matches&&!matchMedia('(prefers-color-scheme:dark)').matches"))
    n = len(got)
    a.go(site("a") + "/framed")
    if ok("so did one inside another site", until(lambda: len(got) > n, 30)): judge(got[-1], "frame of another site")
    a.close()

def headers():
    a = start("headers")
    a.go(site("a") + "/hints"); a.go(site("a") + "/hints?again"); time.sleep(.5)
    h = {k_.lower(): v for k_, v in [x for x in hits if x[1] == "/hints?again"][-1][2].items()}
    print("   ", h)
    ok("the site asked for details and got none of this computer's", not {"device-memory", "dpr", "viewport-width", "rtt", "downlink", "ect", "sec-ch-viewport-height", "sec-ch-device-memory", "sec-ch-dpr", "sec-ch-viewport-width"} & set(h), sorted(h))
    ok("the platform's version is everyone's", h.get("sec-ch-ua-platform-version", '"10.0.0"') == '"10.0.0"' and "webview" not in str(h).lower(), h.get("sec-ch-ua-platform-version"))
    ok("the language is plain English, the signal is there", h["accept-language"].startswith("en-US,en") and h.get("sec-gpc") == "1")
    a.close()

def leaving():
    a = start("http")
    a.go("http://plain.test:8771/plain"); time.sleep(1)
    ok("plain http is not opened", not count("/plain"), a.toast())
    a.go(site("a") + "/asks"); allow(a)
    if ok("the asking page ran", until(lambda: got and "where" in got[-1], 10)):
        ok("no permission is given, and nobody is asked", got[-1]["where"] == "refused", got[-1])
    v = a.prefs()
    ok("what Fortress is for can't be turned off", [v[x] for x in ("shield", "sites.keep", "privacy.httpsFirst", "search.suggest", "downloads.ask")] == [True, False, True, False, True])
    a.cmd("set", key="privacy.httpsFirst", value=False)
    ok("not even by asking", a.prefs()["privacy.httpsFirst"])
    ok("searches go to DuckDuckGo", v["search.engine"] == "duckduckgo")
    a.close()

def traces():
    a = start("traces")
    a.go(site("a") + "/cookie"); a.go(site("a") + "/cookie?second"); time.sleep(.5)
    ok("a site keeps its cookie while Drift is open", "tracker-1234" in [x for x in hits if x[1] == "/cookie?second"][-1][2].get("Cookie", ""))
    a.go(site("a") + "/inside"); time.sleep(1); a.go(site("c") + "/inside"); time.sleep(1)
    inner = [x[2].get("Cookie") for x in hits if x[1] == "/setscookie"]
    ok("one inside another site doesn't", inner and not any(inner), inner)
    time.sleep(1); a.kill(); time.sleep(3)
    left = []
    for f in glob.glob(a.data + "/**/*", recursive=True):
        if os.path.isfile(f):
            try: b = open(f, "rb").read()
            except OSError: continue
            for word in ("tracker-1234", "a.localhost", "secret-word-in-page"):
                if word.encode() in b or word.encode("utf-16-le") in b: left.append((f[len(a.data):], word))
    ok("nothing of it is on the disk, even after a crash", not left, left[:6])
    a.start(); hits.clear(); a.go(site("a") + "/cookie"); time.sleep(.5)
    ok("nor known after it", len(a.tabs()) == 1 and not hits[0][2].get("Cookie"), hits[0][2].get("Cookie"))
    a.close()

for test in (scripts, fingerprint, headers, leaving, traces):
    if not WANTED or test.__name__ in WANTED:
        print("##", test.__name__); test()
bad = [n for n, passed in results if not passed]
print(f"{len(results) - len(bad)} of {len(results)} passed", bad)
sys.exit(bool(bad))
