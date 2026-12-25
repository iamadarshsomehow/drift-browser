"""Every setting: changed on the Settings page, its effect looked at, then looked at again after a restart.
`python tests/test_settings.py [name...]`. `sleep` needs a build with `--features fast-clock`, named by DRIFT_FAST_EXE."""
from driver import *

ITEMS = {i["id"]: i for i in json.load(open(ROOT + "/data/settings.json", encoding="utf8"))["items"]}
GROUPS = {g["id"]: g["page"] for g in json.load(open(ROOT + "/data/settings.json", encoding="utf8"))["groups"]}
ROW = """id=>{const i=%s;const visible=n=>n&&n.offsetParent;for(const b of document.querySelectorAll('.advanced[aria-expanded=false]'))b.click();
const at=i.within?[...document.querySelectorAll('#settings .line')].find(n=>n.firstChild.textContent===i.title):document.querySelector(`#settings [data-id="${i.id}"]`);return visible(at)?at:null}"""
touched = set()

class Settings:
    """The Settings page as a user has it: what isn't on screen can't be changed."""
    def __init__(self, a): self.a, self.kept = a, []
    def on(self, id, act):
        touched.add(id)
        item, a = ITEMS[id], self.a
        a.cmd("settings-open", .1, page=GROUPS[item["group"]])
        find = ROW % json.dumps(item)
        if not until(lambda: a.ui.js(f"!!({find})()"), 3): raise RuntimeError(f"{id} is not on the Settings page")
        value = a.ui.js(f"(row=>{{{act}}})(({find})())")
        time.sleep(.3)
        return value
    def switch(self, id): self.on(id, "row.querySelector('[role=switch]').click()")
    def radio(self, id, name): self.on(id, f"row.querySelector('[role=radio][aria-label={json.dumps(name)}]').click()")
    def choose(self, id, name):
        self.on(id, "row.querySelector('.choice').click()")
        self.a.ui.js(f"[...$('menu').querySelectorAll('button')].find(b=>b.lastChild.textContent==={json.dumps(name)}).click()")
        time.sleep(.2)
    def type(self, id, name, text): self.on(id, f"const n=row.querySelector('input[aria-label={json.dumps(name)}]');n.value={json.dumps(text)};n.dispatchEvent(new Event('change'))")
    def press(self, id): self.on(id, "row.querySelector('.pill').click()")
    def done(self): self.a.cmd("settings-close", .2)
    def check(self, name, effect, keep=True):
        ok(name, until(effect, 6))
        if keep: self.kept.append((name, effect))
    def again(self):
        """The same after a restart, both as kept and as seen."""
        before = self.a.prefs()
        self.a.restart()
        after = self.a.prefs()
        ok("every value is kept", after == before, {k: (before[k], after[k]) for k in before if before[k] != after[k]} or "")
        quiet(self.a)
        for name, effect in self.kept: ok("after a restart: " + name, until(effect, 6))
        self.kept = []

def quiet(a, seconds=12): return until(lambda: a.state()["blank"] or not a.active()["loading"] and a.active()["loaded"], seconds)
def order(a): return "".join(t["title"][-1:] or "_" for t in a.tabs())
def style(a, node, what): return a.ui.js(f"getComputedStyle({node}).{what}")
def press_f8(a, command):
    a.cmd("bind", id=command, keys="F8")
    a.press(0x77)
TAB = lambda n, extra="", seen="": f"tab\t{L}/{n}\tPage /{n}\t{extra}" + (f"\t{seen}" if seen else "") + "\n"
ACTIVE = lambda n: f"active\t{L}/{n}\tPage /{n}\n"

def appearance():
    a = Drift("s-appearance", TAB("a") + ACTIVE("b"))
    s = Settings(a); quiet(a)
    scheme = lambda want: a.page("/b").js(f"matchMedia('(prefers-color-scheme: {want})').matches")
    frame = lambda: a.pixel(a.ui.js("column.getBoundingClientRect().left") + 4, 500)
    s.radio("look", "Light"); s.check("light", lambda: not a.state()["dark"] and scheme("light") and frame() == (244, 244, 244))
    s.radio("look", "Dark"); s.check("dark", lambda: a.state()["dark"] and scheme("dark") and frame() == (19, 19, 19))
    s.kept.pop(0)
    card = lambda: {k: round(v) for k, v in a.state()["card"].items()}
    width = a.ui.js("innerWidth")
    s.radio("tabs.layout", "Right"); s.check("the column on the right", lambda: card()["x"] == 8 and card()["w"] == width - 240 and a.ui.js("column.getBoundingClientRect().left") >= card()["w"], False)
    s.radio("tabs.layout", "Icons only"); s.check("icons only", lambda: a.state()["fold"] == "icons" and card()["w"] == width - 60)
    s.again()
    s.radio("tabs.layout", "Left"); s.check("the column on the left", lambda: card()["x"] == 232, False)
    tall = a.ui.js("document.querySelector('.tab').offsetHeight")
    s.switch("sidebar.roomy"); s.check("roomier rows", lambda: a.ui.js("document.querySelector('.tab').offsetHeight") > tall)
    ink = style(a, "document.querySelector('.tab:not([aria-selected=true]) .title')", "color")
    s.switch("tabs.highContrast"); s.check(f"stronger titles than {ink}", lambda: style(a, "document.querySelector('.tab:not([aria-selected=true]) .title')", "color") == "rgb(237, 237, 237)")
    s.radio("glyph", "Letters"); s.check("letters for icons", lambda: a.ui.js("document.querySelectorAll('.tab .mark.letter').length") == 2 and a.active()["icon"])
    s.radio("layout.cards", "Edge to edge"); s.check("the page edge to edge", lambda: card()["r"] == 0 and card()["x"] + card()["w"] == width and abs(card()["h"] - a.ui.js("innerHeight")) <= 1)
    s.switch("motion.instant"); s.check("no movement", lambda: a.ui.js("root.classList.contains('still')&&document.getAnimations().length===0") and style(a, "$('toast')", "transitionDuration").strip("0s, .") == "")
    s.switch("sidebar.hides"); s.check("the column away", lambda: a.state()["fold"] == "hidden" and card()["x"] == 0 and card()["w"] == width)
    s.again()

def glass():
    a = Drift("s-glass", ACTIVE("b"), {"look": "dark"})
    s = Settings(a); quiet(a)
    def backdrop():
        v = C.c_int(0)
        C.WinDLL("dwmapi").DwmGetWindowAttribute(W.HWND(a.h), 38, C.byref(v), 4)
        return v.value
    ok("no glass at first", backdrop() == 1, backdrop())
    s.switch("window.glass"); s.check("glass behind the window", lambda: backdrop() == 3 and a.ui.js("root.classList.contains('glass')"))
    clear = sum(a.pixel(100, 500))
    s.on("window.glass.dark", "const n=row.querySelector('input[type=range]');n.value=80;n.dispatchEvent(new Event('input'));n.dispatchEvent(new Event('change'))")
    s.check("a dark layer over it", lambda: a.prefs()["window.glass.dark"] == .8 and sum(a.pixel(100, 500)) < max(clear, 90) / 2)
    s.again()

def home():
    a = Drift("s-home", settings={"look": "light"})
    s = Settings(a)
    top = lambda: a.ui.js("$('field').getBoundingClientRect().top")
    was = top()
    s.switch("newtab.high"); s.done(); s.check("the field higher up", lambda: top() < was - 40)
    paint = lambda: style(a, "$('home')", "backgroundImage")
    ok("plain at first", paint() == "none")
    s.radio("home.theme", "Solid colour"); s.check("a colour", lambda: "rgb(232, 223, 208)" in paint(), False)
    s.radio("home.theme", "Gradient"); s.radio("home.theme", "Sea"); s.done()
    s.check("a gradient", lambda: "linear-gradient" in paint() and "rgb(191, 224, 220)" in paint())
    s.again()

def loading_line():
    a = Drift("s-line", ACTIVE("b"))
    s = Settings(a); quiet(a)
    s.switch("fold.loadingLine"); s.done()
    def runs():
        a.cmd("go", text=L + "/slow")
        seen = until(lambda: a.ui.js("$('line').className") == "run" and float(style(a, "$('line')", "width")[:-2]) > 5, 3)
        quiet(a); a.go(L + "/b")
        return seen
    s.check("a line while loading", runs)
    s.again()

def new_tabs():
    a = Drift("s-newtabs", TAB("a") + ACTIVE("b") + TAB("c"))
    s = Settings(a); quiet(a)
    def new():
        """Where a new tab opens: the order with it, then it is closed again."""
        a.cmd("activate", id=next(t["id"] for t in a.tabs() if t["title"] == "Page /b"))
        a.cmd("newtab", .3)
        seen = order(a)
        a.cmd("close", id=a.state()["active"])
        return seen
    ok("at the end at first", new() == "abc_")
    above = lambda: a.ui.js("$('newtab').getBoundingClientRect().top<$('rows').getBoundingClientRect().top")
    s.switch("tabs.newAfterCurrent"); s.done(); s.check("after the tab you're on", lambda: new() == "ab_c")
    ok("the New tab row is below at first", not above())
    s.switch("tabs.newRowTop"); s.done(); s.check("the New tab row on top", above)
    s.again()
    s.choose("tabs.newPlace", "Top"); s.done(); s.check("on top", lambda: new() == "_abc", False)
    s.choose("tabs.newPlace", "Bottom"); s.done(); s.check("at the bottom", lambda: new().startswith("abc_"))
    a.cmd("newtab"); a.cmd("newtab")
    ok("one empty tab is enough at first", order(a).count("_") == 1)
    s.switch("tabs.newEveryTime"); s.done()
    def another():
        n = order(a).count("_")
        a.cmd("newtab", .3)
        return order(a).count("_") == n + 1
    s.check("always another tab", another)
    s.again()

def closing():
    a = Drift("s-closing", TAB("a") + TAB("b") + TAB("c") + ACTIVE("d"))
    s = Settings(a); quiet(a)
    s.switch("tabs.closeGoesBack"); s.done()
    def back():
        """From a to d, then d closed: back on a rather than beside it."""
        ids = {t["title"][-1]: t["id"] for t in a.tabs()}
        a.cmd("activate", .4, id=ids["a"]); a.cmd("activate", .4, id=ids["d"]); a.cmd("close", .4, id=ids["d"])
        there = a.active()["title"] == "Page /a"
        press_f8(a, "file.reopen"); time.sleep(.3)
        return there
    s.check("closing goes back", back)
    s.again()
    s.switch("tabs.keepWindow"); s.done()
    def stays():
        for t in a.tabs(): a.cmd("close", id=t["id"])
        press_f8(a, "file.closeTab"); time.sleep(.5)
        return a.p.poll() is None and a.state()["blank"]
    s.check("the window stays without tabs", stays)
    s.again()
    s.switch("tabs.keepWindow"); s.done()
    a.post(0x100, 0x77, 1)
    ok("off, the last empty tab takes the window with it", until(lambda: a.p.poll() is not None, 6))
    live.remove(a)

def idle_tabs():
    old = int(time.time()) - 13 * 3600
    a = Drift("s-idle", TAB("p", "pin", old) + TAB("x", "", old) + TAB("y", "", old + 7200) + ACTIVE("b"))
    s = Settings(a); quiet(a)
    ok("nothing closes by itself at first", order(a) == "pxyb")
    s.choose("tabs.close.after", "After 12 hours"); s.done()
    ok("a tab left alone for 13 hours closes, a pin and a newer one stay", until(lambda: order(a) == "pyb"), order(a))
    f = a.data + "/session.txt"
    a.close()
    lines = open(f, encoding="utf8").read().replace(str(old + 7200), str(old))
    open(f, "w", encoding="utf8").write(lines)
    a.start()
    ok("after a restart: also when Drift starts", order(a) == "pb", order(a))
    s.choose("tabs.close.after", "Never")
    link_page = L + "/popups"
    a.go(link_page)
    s.switch("tabs.lazy"); s.done()
    def lazy():
        n, page = count("/blank"), a.page("/popups")
        a.link(page, 60, 150, ctrl=True)
        opened = until(lambda: a.tabs()[-1]["url"].endswith("/blank"), 4)
        time.sleep(.7)
        waits = count("/blank") == n
        a.cmd("activate", id=a.tabs()[-1]["id"])
        loads = until(lambda: count("/blank") == n + 1)
        a.cmd("close", .3, id=a.state()["active"])
        a.cmd("activate", .5, id=next(t["id"] for t in a.tabs() if t["url"] == link_page))
        return opened and waits and loads
    s.check("a tab opened behind waits to load", lazy)
    s.again()

def sleep():
    fast = os.environ.get("DRIFT_FAST_EXE")
    if not fast: return print("not run: needs DRIFT_FAST_EXE")
    a = Drift("s-sleep", TAB("a") + ACTIVE("b"), exe=fast)
    s = Settings(a); quiet(a)
    ids = {t["title"][-1]: t["id"] for t in a.tabs()}
    away = lambda: next(t for t in a.tabs() if t["title"][-1:] == "b")
    s.radio("tabs.sleep", "Never"); s.done()
    a.cmd("activate", id=ids["a"]); quiet(a); time.sleep(3)
    ok("never: awake", not away()["asleep"])
    s.radio("tabs.sleep", "Sooner"); s.done()
    s.check("a tab left alone sleeps", lambda: away()["asleep"], False)
    clear = lambda: float(style(a, "tabNodes.get(%d).children[1]" % away()["id"], "opacity"))
    ok("not dimmed at first", clear() == 1)
    s.switch("tabs.sleep.dim"); s.done(); time.sleep(.4)
    s.check("a sleeping tab dims", lambda: clear() < .8, False)
    n = count("/b")
    a.cmd("activate", id=ids["b"])
    ok("it wakes as it was, without loading again", until(lambda: not away()["asleep"]) and a.page("/b").js("document.title") == "Page /b" and count("/b") == n)
    s.again()
    ids = {t["title"][-1]: t["id"] for t in a.tabs()}
    a.cmd("activate", id=ids["a"]); time.sleep(2)
    ok("after a restart: sleeps at the next look, within half a minute, and dims", until(lambda: away()["asleep"] and clear() < .8, 32, .5))

def drafts():
    """Text in an editor keeps its tab awake, where another goes to sleep."""
    fast = os.environ.get("DRIFT_FAST_EXE")
    if not fast: return print("not run: needs DRIFT_FAST_EXE")
    a = Drift("s-drafts", TAB("a") + TAB("draft") + ACTIVE("b"), {"tabs.sleep.pace": "sooner"}, exe=fast)
    quiet(a)
    ids = {t["title"]: t["id"] for t in a.tabs()}
    for title in ("Page /draft", "Page /a"): a.cmd("activate", id=ids[title]); quiet(a)
    asleep = lambda: {t["title"]: t["asleep"] for t in a.tabs()}
    ok("a draft in an editor stays awake", until(lambda: asleep()["Page /b"], 35, .5) and (time.sleep(3) or not asleep()["Page /draft"]), asleep())

def searching():
    a = Drift("s-search", ACTIVE("titled"))
    s = Settings(a); quiet(a)
    s.choose("search.engine", "DuckDuckGo"); s.done()
    a.cmd("go", 1, text="example words")
    ok("another engine", until(lambda: a.active()["url"].startswith("https://duckduckgo.com/?q=example%20words")), a.active()["url"])
    s.choose("search.engine", "Custom"); s.type("search.engine", "Custom search address", L + "/search?q=%s"); s.done()
    def searched(text, where, shift=0):
        """`where` gets the words of `text`, with a number that no earlier page matches."""
        unique = str(time.time_ns())[-8:]
        if "%s" in where: text, where = f"{text} {unique}", where.replace("%s", f"{unique}")
        n = count(where)
        a.cmd("field-open", mode="address"); a.ui.js("input.value='';input.focus()")
        a.ui.call("Input.insertText", text=text); time.sleep(.3)
        a.ui.key("Enter", vk=13, text="\r", mods=8 if shift else 0)
        seen = until(lambda: count(where) == n + 1, 5)
        quiet(a)
        return seen
    s.check("an engine of one's own", lambda: searched("two words", "/search?q=two%20words%20%s"))
    s.choose("search.shift", "Custom"); s.type("search.shift", "Custom search address", L + "/second?q=%s"); s.done()
    s.check("Shift+Enter asks the other", lambda: searched("two words", "/second?q=two%20words%20%s", 1))
    s.on("search.keywords", f"row.querySelector('.pill').click();const [w,t]=['Word','Search address'].map(n=>row.querySelector(`input[aria-label='${{n}}']`));w.value='zz';t.value='{L}/zz?q=%s';w.dispatchEvent(new Event('input'));[...row.querySelectorAll('.pill')].find(b=>b.textContent=='Save').click()")
    s.done()
    s.check("a word for a site", lambda: searched("zz cats", "/zz?q=cats%20%s"))
    ok("Enter searches at first", searched("page titled", "/search?q=page%20titled%20%s"))
    s.switch("field.top"); s.done()
    for _ in range(3): a.go(L + "/titled")  # now the place most visited
    s.check("Enter takes the top place", lambda: searched("page titled", "/titled"))
    s.again()

def suggestions():
    a = Drift("s-suggest", ACTIVE("b"), {"search.engine": "duckduckgo"})
    s = Settings(a); quiet(a)
    def offered():
        a.cmd("field-open", mode="address"); a.ui.js("input.value='';input.focus()")
        a.ui.call("Input.insertText", text="weather tom")
        seen = until(lambda: a.ui.js("offers.filter(o=>o.kind=='suggest').length") > 0, 3)
        a.cmd("field-close")
        return seen
    ok("none at first", not offered())
    s.switch("search.suggest"); s.done()
    s.check("the engine's suggestions", offered)
    s.again()

def pages():
    a = Drift("s-pages", ACTIVE("b"))
    s = Settings(a); quiet(a)
    wide = a.page("/b").js("outerWidth&&innerWidth")
    s.on("pageZoom", "for(let i=0;i<5;i++)row.querySelector('[aria-label=More]').click()"); s.done()
    s.check("pages start at 125%", lambda: abs(wide / a.page("/b").js("innerWidth") - 1.25) < .03)
    s.switch("newtab.floating"); s.done()
    def floating():
        n = len(a.tabs())
        a.cmd("newtab", .3)
        over = a.ui.js("field.open&&root.classList.contains('over')") and len(a.tabs()) == n
        a.cmd("go", text=L + "/made")
        return over and until(lambda: len(a.tabs()) == n + 1 and a.active()["url"] == L + "/made") and quiet(a)
    s.check("a new tab starts in a field over the page", floating)
    a.go(L + "/b")
    s.again()

def fresh():
    a = Drift("s-fresh", TAB("p", "pin") + TAB("a") + ACTIVE("b"))
    s = Settings(a)
    s.choose("start.fresh", "Open a New Tab page"); s.done()
    a.restart()
    ok("Drift starts on a new tab with its pins", order(a) == "p_" and a.state()["blank"] and a.prefs()["start.fresh"], order(a))
    s.on("start.fresh", "")

def video():
    a = Drift("s-video", TAB("a") + f"active\t{L}/video\tVideo\n")
    s = Settings(a); quiet(a)
    page = a.page("/video")
    ids = [t["id"] for t in a.tabs()]
    out = lambda: page.js("!!document.pictureInPictureElement")
    # Pages may not start sound by themselves, so it starts as if clicked.
    plays = lambda: until(lambda: page.js("v.play().then(()=>!v.paused&&v.videoWidth>0)"))
    ok("a video plays", plays())
    def leave():
        a.cmd("activate", 1, id=ids[0])
        seen = until(out, 2)
        a.cmd("activate", 1, id=ids[1])
        return bool(seen), not out()
    s.radio("float.own", "Never"); s.done()
    ok("never: it stays", leave() == (False, True))
    s.radio("float.own", "Switching tabs"); s.done()
    ok("it floats when its tab is left, and goes back in", leave() == (True, True))
    a.post(0x1C, 0); time.sleep(.8)
    ok("and stays when only the app is left", not out())
    s.radio("float.own", "Tabs or apps"); s.done()
    a.post(0x1C, 0)
    ok("it floats when another app comes forward", until(out, 3))
    a.post(0x1C, 1)
    ok("and goes back in on return", until(lambda: not out(), 3))
    s.again()
    page = a.page("/video"); ids = [t["id"] for t in a.tabs()]
    plays()
    ok("after a restart: still floats", leave() == (True, True) and a.prefs()["float.away"])

def privacy():
    a = Drift("s-privacy", ACTIVE("b"), {"shield": False})  # the ad blocker does some of this too
    s = Settings(a); quiet(a)
    def arrives(typed):
        a.go(typed)
        return a.active()["url"]
    ok("click ids are taken out at first", arrives(L + "/c?fbclid=1&a=2") == L + "/c?a=2")
    s.switch("privacy.clickIDs"); s.done()
    s.check("off, they stay", lambda: arrives(L + "/c?fbclid=1&a=2") == L + "/c?fbclid=1&a=2")
    def signal():
        n = len(hits)
        a.go(L + "/gpc"); a.cmd("reload", .8)
        return [h[2].get("Sec-GPC") for h in hits[n:] if h[1] == "/gpc"][-1], a.page("/gpc").js("navigator.globalPrivacyControl===true")
    ok("the signal is sent at first", signal() == ("1", True))
    s.switch("privacy.gpc"); s.done()
    s.check("off, it isn't", lambda: signal() == (None, False))
    ok("https is tried first", arrives("http://example.com/").startswith("https://example.com"))
    s.switch("privacy.httpsFirst"); s.done()
    s.check("off, the page loads as asked", lambda: arrives("http://example.com/") == "http://example.com/" and a.title.startswith("Not secure: example.com"))
    s.again()

TRACKERS = """(async()=>{const go=u=>new Promise(d=>{const s=document.createElement('script');s.src=u;s.onload=()=>d(1);s.onerror=()=>d(0);document.head.append(s)});
return (await Promise.all(['https://static.criteo.net/js/ld/ld.js','https://cdn.taboola.com/libtrc/msn/loader.js','https://acdn.adnxs.com/ast/ast.js'].map(go))).join('')})()"""
def tracking():
    a = Drift("s-tracking", "active\thttps://example.com/\tExample\n")
    s = Settings(a); quiet(a)
    sites = ["example.com", "example.org", "example.net"]
    def got():
        """On another site each time: the engine keeps its mind made up about the one on screen."""
        sites.append(sites.pop(0))
        a.go(f"https://{sites[0]}/")
        return a.page(sites[0]).js(TRACKERS)
    s.check("ads are blocked at first", lambda: got() == "000", False)
    s.switch("shield"); s.done(); time.sleep(1)
    s.check("off, they load", lambda: got() == "111")
    s.switch("sites.keep"); s.done()
    s.kept.clear()
    s.check("the engine's strict tracking prevention stops them by itself", lambda: got() == "000")
    s.again()

def clearing():
    a = Drift("s-clear", ACTIVE("titled"))
    s = Settings(a); quiet(a)
    page = a.page("/titled")
    page.js("document.cookie='k=1;max-age=9999';localStorage.k=1;0")
    load = "new Promise(d=>{const s=document.createElement('script');s.src='/cached.js';s.onload=()=>d(1);document.head.append(s)})"
    page.js(load); a.cmd("reload", 1); quiet(a); a.page("/titled").js(load)
    ok("a file is cached", count("/cached.js") == 1)
    s.press("clear.cache"); ok("it asks first", a.answer(False)); time.sleep(.5)
    s.press("clear.cache"); a.answer()
    ok("the cache is cleared", until(lambda: a.toast() == "Cleared"))
    s.done(); a.cmd("reload", 1); quiet(a); a.page("/titled").js(load)
    ok("and the file is fetched again", count("/cached.js") == 2, count("/cached.js"))
    kept = lambda: a.page("/titled").js("document.cookie+(localStorage.k||'')")
    ok("cookies are still there", kept() == "k=11", kept())
    s.press("clear.cookies"); a.answer()
    ok("cookies and site data are cleared", until(lambda: kept() == ""), kept())
    known = lambda: until(lambda: "Page /titled" in open(a.data + "/history.txt", encoding="utf8").read(), 2)
    ok("history is kept", known())
    s.press("clear.history"); a.answer(); time.sleep(1)
    ok("history is cleared", not known() and not os.path.exists(a.data + "/icons"))
    s.done(); a.cmd("go", 1, text=L + "/after"); a.restart()
    ok("after a restart: still", "titled" not in open(a.data + "/history.txt", encoding="utf8").read() and kept is not None)

def keyboard():
    a = Drift("s-keys", TAB("a") + ACTIVE("b") + TAB("c"))
    s = Settings(a); quiet(a)
    def back():
        a.go(L + "/b"); a.go(L + "/deep")
        a.page("/deep").key("Backspace", vk=8)
        return until(lambda: a.active()["url"] == L + "/b", 2)
    ok("Backspace does nothing at first", not back())
    s.switch("keys.backspaceBack"); s.done()
    s.check("Backspace goes back", back)
    def steps():
        a.cmd("activate", .5, id=next(t["id"] for t in a.tabs() if t["url"] == L + "/a")); quiet(a)
        a.page("/a").key("j", "KeyJ", 74); time.sleep(.4)
        on = a.active()["url"] == L + "/b"; quiet(a)
        a.page("/b").key("k", "KeyK", 75); time.sleep(.4)
        off = a.active()["url"] == L + "/a"
        a.page("/a").key("/", "Slash", 191); time.sleep(.4)
        blank = a.state()["blank"]
        a.cmd("close", .3, id=a.state()["active"]); a.cmd("activate", .3, id=next(t["id"] for t in a.tabs() if t["url"] == L + "/b"))
        return on and off and blank
    s.switch("keys.singleNavigation"); s.done()
    s.check("J, K and / step and open", steps)
    a.go(L + "/form")
    page = a.page("/form"); page.js("i.focus()"); page.key("j", "KeyJ", 74, text="j")
    ok("typing keeps its letters", page.js("i.value") == "j" and a.active()["url"] == L + "/form")
    page.key("Backspace", vk=8); time.sleep(.3)
    ok("and Backspace", page.js("i.value") == "" and a.active()["url"] == L + "/form")
    a.go(L + "/b")
    s.again()

def quitting():
    a = Drift("s-quit", ACTIVE("b"))
    s = Settings(a); quiet(a)
    s.switch("quit.confirm"); s.done()
    a.post(0x10, 0)
    ok("it asks", a.asked() == "Quit Drift?")
    a.ui.key("Escape", vk=27); time.sleep(.5)
    ok("Escape is no", a.p.poll() is None and not a.ui.js("$('ask').open"))
    a.post(0x10, 0); a.asked(); a.ui.key("Enter", vk=13, text="\r")
    ok("Enter quits", until(lambda: a.p.poll() is not None, 8))
    live.remove(a); time.sleep(2)
    a.start()
    a.post(0x10, 0)
    ok("after a restart: still asks", a.answer(False) and a.p.poll() is None)
    a.post(0x10, 0); a.answer()
    ok("and quits", until(lambda: a.p.poll() is not None, 8))
    live.remove(a)

def files():
    """The folder picker and the save dialog are Windows' own and take the front: see scripts/test-hands-on.ps1."""
    a = Drift("s-files", ACTIVE("b"))
    s = Settings(a); quiet(a)
    there = a.data + "/other"
    os.makedirs(there, exist_ok=True)
    a.cmd("set", key="downloads", value=os.path.abspath(there))
    ok("the row shows the folder", s.on("downloads.folder", "return row.innerText").count("other")); s.done()
    def lands():
        n = len(os.listdir(there))
        a.go(L + "/file.bin")
        return until(lambda: len(os.listdir(there)) == n + 1, 4)
    s.check("files go to the folder chosen", lands)
    s.again()

def about():
    a = Drift("s-about", ACTIVE("b"))
    s = Settings(a)
    text = s.on("updates.version", "return row.innerText")
    version = next(l.split('"')[1] for l in open(ROOT + "/Cargo.toml") if l.startswith("version"))
    ok("the version and the engine's", version in text and a.state()["platform"]["engine"] in text, text.replace("\n", " "))
    s.done()
    shown = set()
    for page in set(GROUPS.values()):
        a.cmd("settings-open", .2, page=page)
        shown |= set(a.ui.js("[...document.querySelectorAll('.advanced[aria-expanded=false]')].forEach(b=>b.click());[...document.querySelectorAll('#settings [data-id]')].map(n=>n.dataset.id)"))
    built = set(json.loads(a.ui.js("JSON.stringify(prefs.implemented)")))
    ok("only what is built is shown", all(i in built or any(ITEMS[b].get("within") == i for b in built) for i in shown), shown - built)

run({f.__name__: f for f in (appearance, glass, home, loading_line, new_tabs, closing, idle_tabs, sleep, drafts, searching, suggestions, pages, fresh, video, privacy, tracking, clearing, keyboard, quitting, files, about)})
