"""How Drift browses. `python tests/test_browser.py [name...]`; see driver.py for what it may and may not do."""
from driver import *

def quiet(a, seconds=12): return until(lambda: not a.active()["loading"] and a.active()["loaded"], seconds)
def titles(a): return [t["title"] for t in a.tabs()]
def row(a, title):
    """The middle of a tab's row, in interface pixels."""
    return a.ui.js(f"(()=>{{const r=[...document.querySelectorAll('.tab')].find(t=>t.title.startsWith({json.dumps(title)})).getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]}})()")
def bind_and_press(a, command, vk=0x77):
    """Gives a command F8, then posts that key to Drift's own window."""
    a.cmd("bind", id=command, keys="F8")
    a.press(vk)
TAB = lambda n, extra="": f"tab\t{L}/{n}\tPage /{n}\t{extra}\n"
ACTIVE = lambda n: f"active\t{L}/{n}\tPage /{n}\n"

def address():
    a = Drift("address", settings={"search.engine": "custom", "search.custom": L + "/search?q=%s"})
    ok("starts on a blank tab with its field", a.state()["blank"] and a.ui.js("getComputedStyle($('field')).visibility") == "visible")
    for typed, where in [(f"localhost:{WEB}/typed", "/typed"), (f"127.0.0.1:{WEB}/four", "/four"), ("two words", "/search?q=two%20words"), ("node.js", "/search?q=node.js"),
                         ("javascript:alert(1)", "/search?q=javascript%3Aalert%281%29"), ("file:///c:/windows/win.ini", "/search?q=file%3A%2F%2F%2Fc%3A%2Fwindows%2Fwin.ini"), ("ça 50%", "/search?q=%C3%A7a%2050%25")]:
        before = count(where)
        a.go(typed)
        ok(f"typed: {typed}", until(lambda: count(where) == before + 1), a.active()["url"])
    a.go(L + "/titled")
    ok("the window title starts with the host", until(lambda: a.title == "localhost - Page /titled"), a.title)
    a.cmd("go-url", url="file:///c:/windows/win.ini")
    ok("a page address that isn't http is refused", a.active()["url"] == L + "/titled")
    a.cmd("back", 1)
    ok("back", "/search" in a.active()["url"], a.active()["url"])
    a.cmd("forward", 1)
    ok("forward", a.active()["url"] == L + "/titled")
    n = count("/titled")
    a.cmd("reload")
    ok("reload", until(lambda: count("/titled") == n + 1))
    a.cmd("field-open", mode="address")
    ok("the field opens over the page with its address", a.ui.js("root.classList.contains('over')&&input.value") == L + "/titled")
    a.ui.js("input.value='titl';input.dispatchEvent(new Event('input'))")
    ok("history is offered", until(lambda: a.ui.js("list.innerText").count("Page /titled")))
    a.ui.key("ArrowDown", vk=40); a.ui.key("Enter", vk=13, text="\r")
    ok("Enter on an offer goes there", until(lambda: count("/titled") == n + 2) and not a.ui.js("field.open"))
    a.cmd("field-open", mode="tabs")
    a.ui.key("Escape", vk=27)
    ok("Escape puts the field away", until(lambda: not a.ui.js("field.open")))
    before = len(a.tabs())
    for bad in ['{"cmd":"nope"}', '{"cmd":"close","id":-1}', '{"cmd":"close","id":4294967295}', '{"cmd":"move","id":999,"to":99999}', '"x"', "null", '{"cmd":"set","key":"look","value":"pink"}', '{"cmd":"regions","rects":[{"x":1e300,"y":0,"w":1,"h":1}]}']:
        a.ui.js(f"chrome.webview.postMessage({bad});0")
    ok("nonsense from the interface changes nothing", len(a.tabs()) == before and a.prefs()["look"] == "system")
    a.page("/titled").js("try{chrome.webview.postMessage({cmd:'set',key:'look',value:'dark'})}catch(e){};0")
    time.sleep(.4)
    ok("a page's messages change nothing", a.prefs()["look"] == "system")

def shortcuts():
    a = Drift("shortcuts", TAB("one") + ACTIVE("two") + TAB("three"))
    quiet(a)
    n = count("/two")
    a.press(0x74)
    ok("F5 reloads", until(lambda: count("/two") == n + 1))
    at = lambda: a.active()["title"]
    bind_and_press(a, "tabs.next"); ok("next tab", until(lambda: at() == "Page /three"))
    bind_and_press(a, "tabs.previous"); ok("previous tab", until(lambda: at() == "Page /two"))
    for command, seen in [("tabs.duplicate", lambda: titles(a).count("Page /two") == 2), ("file.closeTab", lambda: titles(a).count("Page /two") == 1), ("file.reopen", lambda: titles(a).count("Page /two") == 2),
                          ("tabs.pin", lambda: a.active()["pinned"]), ("view.fold", lambda: a.state()["fold"] == "hidden"), ("view.fold", lambda: a.state()["fold"] == "open"),
                          ("app.settings", lambda: a.state()["settings"]), ("app.settings", lambda: not a.state()["settings"]), ("tabs.search", lambda: a.ui.js("field.open&&field.mode") == "tabs"),
                          ("history.show", lambda: a.ui.js("field.open&&field.mode") == "history"), ("file.openAddress", lambda: a.ui.js("field.open&&field.mode") == "address"),
                          ("view.look", lambda: a.prefs()["look"] != "system"), ("view.zoomIn", lambda: a.toast() == "110%"), ("view.zoomOut", lambda: a.toast() == "100%"), ("file.newTab", lambda: a.state()["blank"])]:
        if command == "tabs.search": quiet(a)
        bind_and_press(a, command)
        ok(command, until(seen, 5))
    tabs = len(a.tabs())
    a.cmd("bind", id="file.newTab", keys=None)
    a.press(0x77)
    ok("a key taken away does nothing", len(a.tabs()) == tabs)
    a.cmd("set", key="tabs.newEveryTime", value=True)
    a.cmd("bind", id="file.newTab", keys="F8")
    for _ in range(5): a.post(0x100, 0x77, 1 << 30 | 1)
    time.sleep(.3)
    ok("a held key counts once", len(a.tabs()) == tabs)
    a.press(0x77)
    ok("a fresh press counts", until(lambda: len(a.tabs()) == tabs + 1))
    a.restart()
    ok("a changed key is kept", next(k["keys"] for k in json.loads(a.ui.js("JSON.stringify(keys)")) if k["id"] == "file.newTab") == "F8")

def popups():
    a = Drift("popups", f"active\t{L}/popups\tPopups\n")
    quiet(a)
    opener = a.page("/popups")
    a.link(opener, 60, 50)
    ok("a click opens a tab", until(lambda: a.active()["title"] == "Child"), titles(a))
    ok("the opener link survives", until(lambda: a.page("/popups").js("msg") == "hello from child"))
    ok("the opener can close it", a.page("/popups").js("w.close();1") and until(lambda: len(a.tabs()) == 1))
    a.link(opener, 60, 150)
    ok("target=_blank opens a tab in front", until(lambda: a.active()["url"].endswith("/blank")))
    first = a.tabs()[0]["id"]
    for name, do in [("Ctrl+click", lambda: a.link(opener, 60, 150, ctrl=True)), ("a middle click", lambda: a.link(opener, 60, 150, "middle"))]:
        a.cmd("activate", .5, id=first)
        n = len(a.tabs())
        do()
        ok(name + " opens a tab behind", until(lambda: len(a.tabs()) == n + 1) and a.state()["active"] == first)
    n = len(a.tabs())
    a.go(L + "/popups?auto")
    ok("a popup nobody asked for is refused", until(lambda: a.toast() == "Popup blocked") and len(a.tabs()) == n and not count("/autopop"))

# Scripts blocked by name, one uBlock swaps for an empty copy (the real gpt.js reports a version), and a normal one.
AD_TEST = """(async()=>{const r={};const add=(k,u)=>new Promise(d=>{const s=document.createElement('script');s.src=u;s.onload=()=>{r[k]='loaded';d()};s.onerror=()=>{r[k]='blocked';d()};document.head.append(s)});
await Promise.all([add('criteo','https://static.criteo.net/js/ld/ld.js'),add('taboola','https://cdn.taboola.com/libtrc/msn/loader.js'),add('adnxs','https://acdn.adnxs.com/ast/ast.js'),add('gpt','https://securepubads.g.doubleclick.net/tag/js/gpt.js'),add('good','https://cdnjs.cloudflare.com/ajax/libs/jquery/3.7.1/jquery.min.js')]);
const v=()=>window.googletag&&googletag.getVersion&&googletag.getVersion();for(let i=0;i<20&&!v();i++)await new Promise(d=>setTimeout(d,100));r.gpt=v()?'real':'empty';return r})()"""
CLEAN = {"criteo": "blocked", "taboola": "blocked", "adnxs": "blocked", "gpt": "empty", "good": "loaded"}
ADS = {"criteo": "loaded", "taboola": "loaded", "adnxs": "loaded", "gpt": "real", "good": "loaded"}
def ads():
    a = Drift("ads", "active\thttps://example.com/\tExample\n")
    def test(name, host, want):
        quiet(a)
        page = a.page(host)
        until(lambda: page.js("document.readyState") == "complete")
        got = page.js(AD_TEST)
        ok(name, got == want, "" if got == want else got)
    ok("the shield says it is on", until(lambda: a.state()["blocking"]))
    test("first page after a first start", "example.com", CLEAN)
    a.go("https://example.org/")
    test("another site", "example.org", CLEAN)
    a.cmd("toggle-blocking", 2)
    ok("the shield says it is off", not a.state()["blocking"])
    test("off", "example.org", ADS)
    a.restart()
    test("still off after a restart", "example.org", ADS)
    a.cmd("toggle-blocking", 2)
    test("on again", "example.org", CLEAN)
    a.restart()
    test("still on after a restart", "example.org", CLEAN)
    ok("nothing went wrong on the way", not a.errors(), a.errors())

def without_blocker():
    """A copy with no blocker folder browses on, and says so once."""
    bare = DATA + "/bare"
    os.makedirs(bare, exist_ok=True)
    for f in ("drift.exe", "WebView2Loader.dll"): shutil.copy(os.path.join(os.path.dirname(EXE), f), bare)
    a = Drift("bare-data", ACTIVE("one"), exe=bare + "/drift.exe")
    ok("pages load without the blocker folder", quiet(a))
    ok("the shield doesn't claim to work", not a.state()["blocking"])
    ok("the log says what is missing", a.errors().count("blocker folder") == 1 and len(a.errors().splitlines()) == 1, a.errors())

def crash():
    a = Drift("crash", TAB("two", "pin") + ACTIVE("one"))
    quiet(a)
    n = count("/one")
    a.page("/one").send("Page.crash")
    ok("a crashed page comes back once", until(lambda: count("/one") == n + 1) and quiet(a))
    a.fresh()
    a.page("/one").send("Page.crash")
    ok("a second crash is not a loop", until(lambda: "keeps crashing" in a.toast()) and not until(lambda: count("/one") > n + 1, 2))
    a.cmd("reload")
    ok("reload brings it back", until(lambda: count("/one") == n + 2))
    a.ui.send("Page.crash")
    time.sleep(1); a.fresh()
    ok("the interface comes back", until(lambda: len(a.tabs()) == 2, 10))
    for i in range(3):
        n = count("/one")
        for p in a.engine(): subprocess.run(["taskkill", "/F", "/PID", str(p)], capture_output=True)
        time.sleep(.7); a.fresh()
        back = until(lambda: len(a.tabs()) == 2, 15)
        if i == 0: ok("the engine's death brings the page back", back and until(lambda: count("/one") == n + 1, 10))
        else:
            ok("again at once: Drift stays, the page waits to be asked", back and a.p.poll() is None and until(lambda: "keeps crashing" in a.toast()) and count("/one") == n)
            a.cmd("reload")
            ok("and loads when it is", until(lambda: count("/one") == n + 1, 10))
    ok("blocking is on again", a.state()["blocking"])

def lingering():
    """A Drift that Windows is slow to clear away still holds its mark, but has no window any more."""
    a = Drift("lingering", ACTIVE("a"))
    quiet(a)
    name = class_of(a.h)
    kernel = C.WinDLL("kernel32"); kernel.CreateMutexW.restype = C.c_void_p
    a.close()
    mark = kernel.CreateMutexW(None, False, name)
    a.start()
    ok("it doesn't keep Drift from opening", until(lambda: a.active()["title"] == "Page /a", 10))
    kernel.CloseHandle(C.c_void_p(mark))

def session():
    a = Drift("session", "blocking\t1\ntint\t2\nfolded\t0\n" + TAB("old", "pin") + ACTIVE("here") + "tab\tjavascript:alert(1)\tBad\t\n")
    ok("a first version's session loads", titles(a) == ["Page /old", "Page /here"] and a.tabs()[0]["pinned"], titles(a))
    ok("only the tab in front loads", quiet(a) and [t["loaded"] for t in a.tabs()] == [False, True] and not count("/old"))
    a.cmd("newtab"); a.go(L + "/third")
    a.cmd("fold", 1)
    place = a.rect()
    a.kill()
    until(lambda: not [p for p in processes() if a.data.replace("/", "\\") + "\\" in (p["CommandLine"] or "")], 10, .3)
    a.start()
    ok("everything is back after being cut off", titles(a) == ["Page /old", "Page /here", "Page /third"] and a.active()["title"] == "Page /third", titles(a))
    ok("the hidden column too", a.state()["fold"] == "hidden")
    ok("and the window's place", a.rect() == place, (a.rect(), place))
    a.restart()
    ok("and after closing", titles(a) == ["Page /old", "Page /here", "Page /third"])
    ok("the site's icon is remembered", a.tabs()[1]["icon"] is not None)

def hide():
    a = Drift("hide", f"active\t{L}/banner\tBanner\n")
    quiet(a)
    a.cmd("hide", .6)
    a.page("/banner").click(60, 170)
    gone = lambda: a.page("/banner").js("getComputedStyle(ad).display") == "none"
    ok("a clicked thing is hidden", until(gone))
    a.cmd("reload", 1.5)
    ok("and stays hidden", until(gone) and a.page("/banner").js("getComputedStyle(keep).display") == "block")
    a.restart(); quiet(a)
    ok("also after a restart", until(gone))
    bind_and_press(a, "view.hidden")
    ok("and can be brought back", until(lambda: not gone()))
    a.cmd("hide", .6)
    a.page("/banner").key("Escape", vk=27)
    a.page("/banner").click(60, 170); time.sleep(.3)
    ok("Escape cancels", not gone())

def reading():
    a = Drift("reading", f"active\t{L}/article\tArticle\n")
    quiet(a)
    a.cmd("read", .5)
    text = a.page("/article").js("document.getElementById('drift-reader')?.shadowRoot.querySelector('main').innerText")
    ok("the article alone", text and "The heading" in text and "enough words" in text and "Menu words" not in text, repr(text)[:300])
    a.cmd("read", .5)
    ok("and back", a.page("/article").js("!document.getElementById('drift-reader')"))
    a.go(L + "/plain"); a.cmd("read", .5)
    ok("a page without one says so", "no article" in a.toast())

def tabs():
    a = Drift("tabs", TAB("a") + TAB("b") + ACTIVE("c") + TAB("d"))
    quiet(a)
    def carry(what, onto):
        (x, y), (_, to) = row(a, what), row(a, onto)
        a.ui.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="left", clickCount=1)
        for i in range(1, 7): a.ui.call("Input.dispatchMouseEvent", type="mouseMoved", x=x, y=y + (to - y) * i / 6, button="left", buttons=1)
        a.ui.call("Input.dispatchMouseEvent", type="mouseReleased", x=x, y=to, button="left", clickCount=1)
        time.sleep(.3)
    order = lambda: "".join(t["title"][-1:] for t in a.tabs())
    carry("Page /a", "Page /c")
    ok("a tab is carried down", order() == "bcad", order())
    carry("Page /d", "Page /b")
    ok("and up", order() == "dbca", order())
    ok("carrying doesn't switch tabs", a.active()["title"] == "Page /c")
    def menu(title, pick):
        a.ui.click(*row(a, title), "right")
        shown = until(lambda: a.ui.js("$('menus').hidden?'':$('menu').innerText"), 3) or ""
        if pick: a.ui.js(f"[...$('menu').querySelectorAll('button')].find(b=>b.innerText=={json.dumps(pick)}).click()"); time.sleep(.4)
        return shown.split("\n")
    shown = menu("Page /b", "Pin")
    ok("the tab menu", [s for s in shown if s] == ["Pin", "Bookmark", "Duplicate", "Copy address", "Open beside this page", "Move to a new workspace", "Close other tabs", "Close"], shown)
    ok("pinning moves it to the front", order() == "bdca" and a.tabs()[0]["pinned"])
    menu("Page /d", "Duplicate")
    ok("duplicate", order() == "bddca", order())
    menu("Page /d", "Close")
    ok("close", order() == "bdca", order())
    menu("Page /c", None)
    a.ui.key("Escape", vk=27)
    ok("Escape puts the menu away", until(lambda: a.ui.js("$('menus').hidden")) and order() == "bdca")
    a.ui.click(*row(a, "Page /b"))
    ok("a pin opens", until(lambda: a.active()["title"] == "Page /b" and a.active()["loaded"]) and quiet(a))
    a.cmd("close", .5, id=a.active()["id"])
    ok("closing a pin keeps it", order() == "bdca" and not a.tabs()[0]["loaded"] and a.active()["title"] != "Page /b")
    menu("Page /a", "Close other tabs")
    ok("closing the others keeps pins", order() == "ba", order())
    a.ui.click(*row(a, "Page /a"), "middle")
    ok("a middle click closes, and a blank tab takes over", until(lambda: a.state()["blank"]) and order()[0] == "b")
    a.cmd("move", id=a.tabs()[1]["id"], to=0)
    ok("nothing moves in among the pins", a.tabs()[0]["pinned"])

def truth():
    """The address and the title are always those of the page really shown."""
    silent = socket.create_server(("127.0.0.1", 0))  # takes connections and never answers
    rules = f"MAP refused.example:443 127.0.0.1:1, MAP hangs.example:443 127.0.0.1:{silent.getsockname()[1]}, MAP refused.example:80 127.0.0.1:{WEB}, MAP hangs.example:80 127.0.0.1:{WEB}"
    a = Drift("truth", ACTIVE("one"), args=f'--host-resolver-rules="{rules}"')
    quiet(a)
    says = lambda path, host="localhost": (a.active()["url"].endswith(path), a.title) == (True, f"{host} - Page {path}")
    def never(host, seconds):
        """Watches the title and the address until the time is up or the page is there."""
        end, seen = time.time() + seconds, set()
        while time.time() < end and a.active()["loading"]: seen.add(a.title); time.sleep(.02)
        return seen, not any(host in s and not s.endswith((".example", " - Page /there")) for s in seen)
    ok("the page's own at first", until(lambda: says("/one")), a.title)
    a.cmd("go", 1, text=L + "/slow")
    ok("an address on its way isn't shown over the old page", a.active()["loading"] and says("/one"), (a.title, a.active()["url"]))
    ones, slows = count("/one"), count("/slow")
    a.cmd("toggle-blocking")
    ok("switching ad blocking loads the page on its way again, not the old one", until(lambda: count("/slow") == slows + 1) and quiet(a) and until(lambda: says("/slow")) and count("/one") == ones, (a.title, count("/one") - ones, count("/slow") - slows))
    a.cmd("toggle-blocking", 1); quiet(a); a.go(L + "/one")
    a.cmd("go", 1, text=L + "/slow"); a.cmd("reload", .6)
    ok("stopped, it is still the old page's", not a.active()["loading"] and says("/one"), a.title)
    ones = count("/one"); a.cmd("reload")
    ok("and that is what reloads", until(lambda: count("/one") == ones + 1) and quiet(a) and says("/one"))
    for host in ("refused", "hangs"):
        page = a.page("/one")
        page.js(f"setTimeout(()=>document.title='Bank',300);location='http://{host}.example/there';0", gesture=False)
        time.sleep(.3)
        seen, honest = never(host, 4)
        ok(f"a page can't take another's name by sending the tab there ({host})", honest, seen)
        ok("and the page arrives over http, marked", until(lambda: a.title == f"Not secure: {host}.example - Page /there", 12) and a.active()["url"] == f"http://{host}.example/there", (a.title, a.active()["url"]))
        a.go(L + "/one"); until(lambda: says("/one"))
    a.go(L + "/opens"); quiet(a)
    opener = a.page("/opens")
    first = a.active()["id"]
    opener.js(f"to='http://127.0.0.1:{WEB}/bank'")
    a.link(opener, 60, 50)
    ok("a window a page opened has its own page's name", until(lambda: a.title == "127.0.0.1 - Page /bank"), a.title)
    opener.js("w.location='about:blank';0", gesture=False); time.sleep(.8)
    opener.js("w.document.write('<title>Your bank</title>password?');w.document.close();0", gesture=False); time.sleep(.6)
    ok("and loses it when its opener puts something else there", a.active()["url"] == "about:blank" and a.title.startswith("about:") and "127.0.0.1" not in a.title, (a.title, a.active()["url"]))
    ok("the column says so too", a.ui.js("document.querySelector('.tab[aria-selected=true]').innerText").strip().endswith("Your bank"), a.ui.js("document.querySelector('.tab[aria-selected=true]').innerText"))
    a.cmd("close", .4, id=a.active()["id"]); a.cmd("activate", .4, id=first)
    opener.js(f"to='http://127.0.0.1:{WEB}/slow'")
    a.link(opener, 60, 50); time.sleep(1)
    opener.js("w.document.write('<title>Fake</title>password?');0", gesture=False); time.sleep(.5)
    ok("one still on its way bears no name yet", "127.0.0.1" not in a.title and "127.0.0.1" not in a.active()["url"], (a.title, a.active()["url"]))
    silent.close()

def standing():
    """What Drift does for a page is never taken for the user's own doing."""
    other = f"http://127.0.0.1:{WEB}"
    a = Drift("standing", TAB("a") + ACTIVE("one"), {"shield": False})  # the ad blocker takes click ids out too
    quiet(a)
    site = lambda path: [h[2].get("Sec-Fetch-Site") for h in hits if h[1] == path]
    a.go(other + "/typed-it?gclid=1&x=1")
    ok("typed: cleaned, and nobody's link", site("/typed-it?x=1") == ["none"] and not count("/typed-it?gclid=1&x=1"), site("/typed-it?x=1"))
    a.go(L + "/one"); quiet(a)
    a.page("/one").js(f"location='{other}/act?x=1&gclid=1';0")
    ok("a page's link is cleaned", until(lambda: a.active()["url"] == other + "/act?x=1") and not count("/act?x=1&gclid=1"), a.active()["url"])
    ok("and still comes from that page", site("/act?x=1") == ["cross-site"], site("/act?x=1"))
    quiet(a); a.cmd("back", 1); quiet(a)
    ok("back leads to that page", a.active()["url"] == L + "/one", a.active()["url"])
    a.go(L + "/opens"); quiet(a)
    opener = a.page("/opens"); first = a.active()["id"]
    opener.js(f"to='{other}/bank?gclid=1'")
    a.link(opener, 60, 50)
    ok("so is a link in a new tab", until(lambda: a.active()["url"] == other + "/bank" and site("/bank") == ["cross-site"]), (a.active()["url"], site("/bank")))
    quiet(a)
    opener.js(f"w.location='{other}/bank2?gclid=1';0", gesture=False)
    ok("a site is never made to look as if it asked itself", until(lambda: site("/bank2?gclid=1") == ["cross-site"], 4) and not count("/bank2"), (site("/bank2?gclid=1"), site("/bank2")))
    a.go(L + "/polls"); quiet(a)
    polls, there = a.active()["id"], next(t["id"] for t in a.tabs() if t["title"] == "Page /a")
    n = len(a.tabs())
    for id in (there, polls, there): a.cmd("activate", 1.2, id=id)
    ok("leaving a page doesn't let it open windows", len(a.tabs()) == n and not count("/polled") and a.state()["active"] == there, titles(a))

def column():
    """Its width, what the tab in front says, and its menu."""
    a = Drift("column", TAB("a") + ACTIVE("one"))
    quiet(a)
    wide = lambda: round(a.ui.js("column.offsetWidth"))
    def pull(by):
        x, y = a.ui.js("(()=>{const r=grip.getBoundingClientRect();return [r.left+3,400]})()")
        a.ui.call("Input.dispatchMouseEvent", type="mousePressed", x=x, y=y, button="left", clickCount=1)
        for i in range(1, 5): a.ui.call("Input.dispatchMouseEvent", type="mouseMoved", x=x + by * i / 4, y=y, button="left", buttons=1); time.sleep(.05)
        a.ui.call("Input.dispatchMouseEvent", type="mouseReleased", x=x + by, y=y, button="left", clickCount=1)
        time.sleep(.4)
    pull(-60)
    ok("its edge can be pulled", wide() == 172 and round(a.state()["card"]["x"]) == 172 and a.prefs()["sidebar.width"] == 172, (wide(), a.state()["card"]))
    pull(-200)
    ok("not to nothing", wide() == 120, wide())
    pull(500)
    ok("nor over the whole page", wide() == 440 or a.state()["card"]["w"] >= 170, (wide(), a.state()["card"]))
    a.cmd("width", .4, w=172, done=True)
    a.restart(); quiet(a)
    ok("and it is kept", wide() == 172, wide())
    front = lambda: a.ui.js("(()=>{const t=document.querySelector('.tab[aria-selected=true] .title');return t.innerText})()").strip()
    ok("the tab in front says its site", front() == "localhost", front())
    a.cmd("set", key="tabs.address", value=False)
    ok("or its title, when told so", until(lambda: front() == "Page /one"), front())
    a.ui.click(*row(a, "Page /a"), "right")
    shown = until(lambda: a.ui.js("!$('menus').hidden"), 3)
    a.cmd("fold", .5)
    ok("a menu goes when the column folds", shown and a.ui.js("$('menus').hidden"))

def layers():
    """The pointer goes to the page inside the card and to the interface outside it, and over what the interface claims."""
    a = Drift("layers", ACTIVE("one"))
    quiet(a)
    page, card = a.page("/one"), a.state()["card"]
    for wv in (page, a.ui): wv.js("window.seen=[];addEventListener('pointermove',e=>seen.push([Math.round(e.clientX),Math.round(e.clientY)]),true)")
    def reach(x, y):
        for wv in (page, a.ui): wv.js("seen.length=0")
        a.mouse(0x200, x, y); time.sleep(.25)
        return page.js("seen.at(-1)"), a.ui.js("seen.at(-1)")
    inside, outside = reach(card["x"] + 50, 300), reach(100, 500)
    ok("a move inside the card reaches the page at its own place", inside[0] and abs(inside[0][0] - 50) < 2 and abs(inside[0][1] - 300) < 2 and not inside[1], inside)
    ok("a move over the column reaches the interface", outside[1] and abs(outside[1][0] - 100) < 2 and not outside[0], outside)
    x, y, *_ = a.rect()
    a.post(0x20A, (-240 & 0xffff) << 16, (y + 400) << 16 | (x + 600) & 0xffff)
    ok("the wheel scrolls the page", until(lambda: page.js("scrollY") > 0))
    a.cmd("field-open", mode="address")
    over = reach(card["x"] + 50, 500)
    ok("with the field open the card is the interface's", over[1] and not over[0], over)

def downloads():
    a = Drift("downloads", ACTIVE("one"))
    quiet(a)
    a.go(L + "/file.bin")
    ok("a file is saved where Settings says", until(lambda: os.path.exists(a.data + "/files/file.bin")) and until(lambda: a.toast() == "Saved file.bin"))
    ok("and the tab shows the page it had", a.active()["url"] == L + "/one", a.active()["url"])

run({f.__name__: f for f in (address, shortcuts, popups, ads, without_blocker, crash, session, lingering, hide, reading, tabs, truth, standing, column, layers, downloads)})
