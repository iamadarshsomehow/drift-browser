"""Tiles, workspaces, and what else came with version 2. Quiet: see driver.py."""
import re
from driver import *

every = all

TAB = lambda n, extra="": f"tab\t{L}/{n}\tPage /{n}\t{extra}\n"
ACTIVE = lambda n: f"active\t{L}/{n}\tPage /{n}\n"
def quiet(a, seconds=12): return until(lambda: a.state()["blank"] or not a.active()["loading"] and a.active()["loaded"], seconds)

SPACED = lambda n, space, kind="tab": f"{kind}\t{L}/{n}\tPage /{n}\t\t5\t{space}\n"
near = lambda a, b, by=1.6: abs(a - b) <= by
def ids(a): return {t["url"].rsplit("/", 1)[-1] or "blank": t["id"] for t in a.tabs()}
def tiles(a): return a.state()["tiles"]
def tile(a, name):
    i = ids(a)[name]
    return next((t for t in tiles(a) if t["id"] == i), None)
def do(a, what, wait=.35): a.cmd("run", wait, id=what)
def beside(a, name, tab=None):
    """Opens a page in a new tile, as Alt+T and typing does."""
    do(a, "tiles.open")
    a.go(f"{L}/{name}")
    until(lambda: name in ids(a))
def sound(a):
    """Tiles that don't float fill the area without overlapping, with even gaps."""
    s = a.state(); area, all = s["area"], [t for t in s["tiles"] if not t["float"]]
    inside = all and every(t["x"] >= area["x"] - 1 and t["y"] >= area["y"] - 1 and t["x"] + t["w"] <= area["x"] + area["w"] + 1.6 and t["y"] + t["h"] <= area["y"] + area["h"] + 1.6 for t in all)
    apart = every(p["x"] + p["w"] <= q["x"] + .5 or q["x"] + q["w"] <= p["x"] + .5 or p["y"] + p["h"] <= q["y"] + .5 or q["y"] + q["h"] <= p["y"] + .5 for i, p in enumerate(all) for q in all[i + 1:])
    return bool(inside and apart)
def painted(a, t):
    """The page there is given a colour of its own, which must be what the window shows."""
    name = next(x["url"].rsplit("/", 1)[-1] for x in a.tabs() if x["id"] == t["id"]); red, green = sum(map(ord, name)) % 200, t["id"] * 20 % 200
    a.page("/" + name).js(f"document.documentElement.style.background=document.body.style.background='rgb({red},{green},90)';0")
    return until(lambda: a.pixel(t["x"] + t["w"] / 2, t["y"] + t["h"] - 14) == (red, green, 90), 4)
def drag(a, x0, y0, x1, y1, steps=6):
    """With posted messages, which reach Drift's window alone. For borders, which Drift moves itself."""
    a.mouse(0x200, x0, y0); a.mouse(0x201, x0, y0, 1)
    for i in range(1, steps + 1): a.mouse(0x200, x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps, 1)
    a.mouse(0x202, x1, y1); time.sleep(.3)
PRESS = (100, 420)  # A move with the button down. A press would bring the window to the front.
def carry(a, name, x, y):
    """What the interface asks for when a handle is pulled, then the pointer's way there."""
    a.mouse(0x200, *PRESS, 1); time.sleep(.1); a.cmd("tile-grab", id=ids(a)[name]); a.mouse(0x200, x - 5, y, 1); a.mouse(0x200, x, y, 1); time.sleep(.2)
    hint = a.ui.js("(()=>{const n=$('hint');return n.hidden?null:[parseFloat(n.style.left),parseFloat(n.style.top),parseFloat(n.style.width),parseFloat(n.style.height)]})()")
    a.mouse(0x202, x, y); time.sleep(.35)
    return hint
centre = lambda t: (t["x"] + t["w"] / 2, t["y"] + t["h"] / 2)

WIDE = dict(place=seat(1060, 1000))

def split():
    a = Drift("t-split", ACTIVE("one") + TAB("two"))
    quiet(a)
    ok("one page has no tiles", tiles(a) == [])
    beside(a, "three")
    ok("a page opens beside the first", len(tiles(a)) == 2 and sound(a), tiles(a))
    one, three = tile(a, "one"), tile(a, "three")
    ok("the longer side is split in half", near(one["h"], three["h"]) and one["y"] < three["y"] and near(three["y"] - one["y"] - one["h"], 8), (one, three))
    ok("both pages have the size of their tile", until(lambda: near(a.page("/one").js("innerHeight"), one["h"], 2) and near(a.page("/three").js("innerHeight"), three["h"], 2)))
    ok("both are awake and visible", a.page("/one").js("document.visibilityState") == a.page("/three").js("document.visibilityState") == "visible")
    x, y = centre(one)
    ok("both are really drawn", until(lambda: painted(a, one) and painted(a, three)))
    ok("the neon border is round the page you're on", a.ui.js("document.querySelectorAll('.pane.on').length") == 1 and a.state()["active"] == ids(a)["three"])
    px = a.pixel(x, three["y"] - 1)
    ok("and can be seen", px[2] > 180 and px[0] < 90, px)
    a.cmd("activate", id=ids(a)["two"])
    ok("another tab has the window to itself", tiles(a) == [] and until(lambda: a.active()["title"] == "Page /two"))
    a.cmd("activate", id=ids(a)["one"])
    ok("going back brings both", len(tiles(a)) == 2)
    a.cmd("close", id=ids(a)["one"])
    ok("closing one leaves the other, alone and in front", until(lambda: tiles(a) == [] and a.active()["title"] == "Page /three"))
    do(a, "tiles.open"); do(a, "tiles.open")
    ok("an empty tile isn't split again", len(tiles(a)) == 2)
    ok("the empty one asks where to go", a.state()["blank"] and near(a.state()["card"]["h"], tiles(a)[1]["h"]))
    a.cmd("close", id=a.state()["active"])
    ok("no errors were written", a.errors() == "", a.errors())

def moving():
    a = Drift("t-moving", ACTIVE("one"))
    quiet(a)
    beside(a, "two"); beside(a, "three")
    ok("three tiles", len(tiles(a)) == 3 and sound(a), tiles(a))
    do(a, "tiles.up")
    ok("the keys go to the one above", a.active()["title"] != "Page /three", a.active()["title"])
    a.cmd("activate", id=ids(a)["one"])
    was = tile(a, "one"); do(a, "tiles.swapDown")
    ok("a page changes places with the one below", tile(a, "one")["y"] > was["y"] and sound(a))
    do(a, "tiles.swapUp"); h = tile(a, "one")["h"]
    do(a, "tiles.pushDown"); grown = tile(a, "one")["h"]
    ok("the border moves by keys", grown > h + 15 and sound(a), (h, grown))
    do(a, "tiles.even")
    ok("and evens out again", sound(a) and tile(a, "one")["h"] < grown)
    one = tile(a, "one"); x, edge = one["x"] + one["w"] / 2, one["y"] + one["h"] + 4
    drag(a, x, edge, x, edge - 50)
    ok("the border can be pulled with the mouse", near(tile(a, "one")["h"], one["h"] - 50, 4) and sound(a), (one["h"], tile(a, "one")["h"]))
    drag(a, x, tile(a, "one")["h"] + 4, x, -400)
    ok("but not until a page is gone", tile(a, "one")["h"] >= 139 and sound(a), tile(a, "one"))
    a.cmd("reset", key="tiles.gap"); do(a, "tiles.even")
    do(a, "tiles.big")
    ok("one tile can fill the window", len(tiles(a)) == 1 and near(a.state()["card"]["h"], a.state()["area"]["h"]))
    do(a, "tiles.big")
    ok("and go back", len(tiles(a)) == 3)
    do(a, "tiles.lift")
    f = tile(a, "one")
    ok("a page can float above the others", f["float"] and sound(a) and len(tiles(a)) == 3, f)
    ok("and is the topmost", tiles(a)[-1]["id"] == ids(a)["one"])
    carry(a, "one", 400, 300)
    a.mouse(0x200, *PRESS, 1); time.sleep(.1); a.cmd("tile-grab", id=ids(a)["one"]); a.mouse(0x200, 430, 340, 1); a.mouse(0x202, 430, 340); time.sleep(.2)
    g = tile(a, "one")
    ok("it moves with the pointer", (g["x"], g["y"]) != (f["x"], f["y"]) and near(g["w"], f["w"]), (f, g))
    do(a, "tiles.lift")
    ok("and comes down again", not tile(a, "one")["float"] and sound(a))
    do(a, "tiles.leave")
    ok("a page leaves the tiles", tiles(a) == [] and a.active()["title"] == "Page /one")
    a.cmd("activate", id=ids(a)["two"])
    ok("the others stay together", len(tiles(a)) == 2)
    ok("no errors were written", a.errors() == "", a.errors())

def dropping():
    a = Drift("t-dropping", ACTIVE("one") + TAB("two") + TAB("three"), **WIDE)
    quiet(a)
    c = a.state()["area"]
    hint = carry(a, "two", c["x"] + c["w"] - 30, c["y"] + c["h"] / 2)
    ok("a tab pulled over the page shows where it would land", hint and near(hint[0], c["x"] + c["w"] / 2, 2) and near(hint[2], c["w"] / 2, 2), hint)
    ok("and becomes a tile there", len(tiles(a)) == 2 and tile(a, "two")["x"] > tile(a, "one")["x"] and sound(a), tiles(a))
    t = tile(a, "one")
    carry(a, "three", t["x"] + t["w"] / 2, t["y"] + 20)
    ok("above another, too", len(tiles(a)) == 3 and tile(a, "three")["y"] < tile(a, "one")["y"] and near(tile(a, "three")["x"], tile(a, "one")["x"]) and sound(a), tiles(a))
    two, one = tile(a, "two"), tile(a, "one")
    carry(a, "two", *centre(one))
    ok("dropped on the middle of another they change places", near(tile(a, "two")["y"], one["y"]) and near(tile(a, "one")["x"], two["x"]), tiles(a))
    before = tiles(a)
    carry(a, "one", 40, 300)
    ok("dropped on the column nothing happens", tiles(a) == before)
    a.mouse(0x200, *PRESS, 1); time.sleep(.1); a.cmd("tile-grab", id=ids(a)["one"]); a.mouse(0x200, *centre(tile(a, "three")), 1); a.press(0x1B); a.mouse(0x202, *centre(tile(a, "three"))); time.sleep(.2)
    ok("Escape lets go", tiles(a) == before)
    a.cmd("tile-grab", id=ids(a)["one"]); c = centre(tile(a, "three")); a.mouse(0x200, *c); a.mouse(0x202, *c); time.sleep(.2)
    ok("without a button down nothing is carried", tiles(a) == before or {t["id"]: t["x"] for t in tiles(a)} == {t["id"]: t["x"] for t in before})
    grab = a.ui.js("(()=>{const r=document.querySelector('.pane.on .grab').getBoundingClientRect();return [r.left+r.width/2,r.top+6]})()")
    a.ui.click(*grab); time.sleep(.3)
    ok("a click on a handle opens its menu", "Take out of the tiles" in a.ui.js("$('menu').innerText"), a.ui.js("$('menu').innerText"))
    a.ui.key("Escape", vk=27); time.sleep(.2)

def layouts():
    a = Drift("t-layouts", ACTIVE("one") + "".join(TAB(n) for n in ("two", "three", "four")), place=seat(1000, 1000))
    quiet(a)
    do(a, "tiles.all", .8)
    ok("every tab here is tiled at once", len(tiles(a)) == 4 and sound(a), tiles(a))
    ok("all of them load", until(lambda: every(t["loaded"] and not t["loading"] for t in a.tabs())))
    a.cmd("set", key="tiles.style", value="columns"); time.sleep(.4)
    # Four columns have no room at this size: the pages stay whole and side by side all the same.
    ok("columns", len({t["x"] for t in tiles(a)}) == 4 and len({t["y"] for t in tiles(a)}) == 1, tiles(a))
    a.cmd("set", key="tiles.style", value="master"); time.sleep(.4)
    first = max(tiles(a), key=lambda t: t["h"])
    ok("one large page and a stack", near(first["h"], a.state()["area"]["h"], 2) and len({round(t["x"]) for t in tiles(a)}) == 2 and sound(a), tiles(a))
    a.cmd("set", key="tiles.style", value="grid"); time.sleep(.4)
    ok("a grid", len({round(t["x"]) for t in tiles(a)}) == 2 and len({round(t["y"]) for t in tiles(a)}) == 2 and sound(a), tiles(a))
    do(a, "tiles.style")
    ok("the next layout by key", a.prefs()["tiles.style"] == "dwindle" and "Dwindle" in a.toast(), a.toast())
    a.cmd("set", key="tiles.gap", value=20); time.sleep(.2)
    s = sorted(tiles(a), key=lambda t: (t["x"], t["y"]))
    ok("wider gaps", sound(a) and any(near(q["x"] - p["x"] - p["w"], 20) for p in s for q in s), s)
    a.cmd("set", key="tiles.gap", value=0); time.sleep(.2)
    ok("no gaps", sound(a))
    a.cmd("reset", key="tiles.gap")
    old = {t["title"]: t for t in a.tabs()}; was = [(next(x["title"] for x in a.tabs() if x["id"] == t["id"]), round(t["x"]), round(t["y"]), round(t["w"]), round(t["h"])) for t in tiles(a)]
    a.restart(); quiet(a)
    now = [(next(x["title"] for x in a.tabs() if x["id"] == t["id"]), round(t["x"]), round(t["y"]), round(t["w"]), round(t["h"])) for t in tiles(a)]
    ok("tiles come back after a restart", now == was, (was, now))
    ok("no errors were written", a.errors() == "", a.errors())

def auto():
    a = Drift("t-auto", ACTIVE("one"), {"tiles.auto": True})
    quiet(a)
    a.cmd("newtab", .4); a.go(L + "/two")
    ok("a new tab becomes a tile", len(tiles(a)) == 2 and sound(a))
    p = a.page("/two"); p.js("document.body.innerHTML='<a id=k target=_blank href=/three style=\"position:fixed;left:0;top:0;width:200px;height:90px\">go</a>';0")
    a.link(p, 50, 40)
    ok("a link that opens a tab, too", until(lambda: len(tiles(a)) == 3), tiles(a))
    for n in range(12):
        a.cmd("newtab", .25); a.go(f"{L}/more{n}")
    s = a.state()
    ok("a tab without room opens alone", len(s["tabs"]) == 15 and len(s["tiles"]) < 15 and (not s["tiles"] or sound(a)), (len(s["tabs"]), len(s["tiles"])))
    ok("no errors were written", a.errors() == "", a.errors())

def spaces():
    a = Drift("t-spaces", SPACED("one", 1, "active") + SPACED("two", 1) + SPACED("three", 3) + SPACED("four", 3))
    quiet(a)
    s = a.state()
    ok("a workspace shows only its own tabs", [t["title"] for t in s["tabs"]] == ["Page /one", "Page /two"] and s["spaces"] == [1, 3], s["spaces"])
    ok("they are in the column", a.ui.js("[...document.querySelectorAll('.space')].map(n=>n.textContent).join()") == "1,3,+")
    a.cmd("space", .4, n=3); quiet(a)
    ok("another one", [t["title"] for t in a.tabs()] == ["Page /three", "Page /four"] and a.active()["title"] in ("Page /three", "Page /four"))
    a.cmd("move", id=ids(a)["three"], to=1)
    ok("tabs move within it", [t["title"] for t in a.tabs()] == ["Page /four", "Page /three"])
    do(a, "tabs.next"); first = a.active()["title"]; do(a, "tabs.next")
    ok("Ctrl+Tab stays in it", first != a.active()["title"] and a.state()["space"] == 3)
    do(a, "space.next")
    ok("the next one comes round to the first", a.state()["space"] == 1 and a.active()["title"] == "Page /one", a.state()["space"])
    do(a, "space.new")
    ok("a new one starts empty", a.state()["space"] == 2 and a.state()["blank"] and len(a.tabs()) == 1)
    a.cmd("space", n=1)
    ok("and goes when left empty", a.state()["spaces"] == [1, 3], a.state()["spaces"])
    a.cmd("tabmenu", id=ids(a)["two"], x=50, y=100); time.sleep(.2)
    a.ui.js("[...$('menu').children].find(n=>n.textContent=='Move to workspace 3').click()"); time.sleep(.3)
    ok("a tab moves to another", [t["title"] for t in a.tabs()] == ["Page /one"])
    a.cmd("field-open", mode="tabs"); a.cmd("suggest", query="three", mode="tabs"); a.ui.js("input.value='three';ask()"); time.sleep(.3)
    ok("search finds tabs in all of them", a.ui.js("offers.map(o=>o.sub).join()").startswith("Workspace 3"), a.ui.js("JSON.stringify(offers)"))
    a.ui.js("choose(0)"); time.sleep(.3)
    ok("and goes there", a.state()["space"] == 3 and a.active()["title"] == "Page /three")
    a.restart(); quiet(a)
    ok("workspaces come back after a restart", a.state()["space"] == 3 and a.state()["spaces"] == [1, 3] and len(a.tabs()) == 3, a.state()["spaces"])
    for t in a.tabs(): a.cmd("close", id=t["id"])
    a.cmd("close", .3, id=a.state()["active"])
    ok("closing the last tab of one goes to another", a.p.poll() is None and a.state()["space"] == 1 and a.state()["spaces"] == [1], a.state()["spaces"])
    ok("no errors were written", a.errors() == "", a.errors())

def private():
    a = Drift("t-private", ACTIVE("one"))
    quiet(a)
    do(a, "file.newPrivate"); a.go(L + "/secret"); until(lambda: "secret" in ids(a))
    ok("a private tab says so", a.active()["private"] and "(private)" in a.title and a.ui.js("document.querySelectorAll('.tab.private').length") == 1, a.title)
    a.page("/secret").js("localStorage.x='kept';document.cookie='s=1;max-age=9999';0")
    ok("it doesn't share with the others", a.page("/one").js("localStorage.x||''") == "" and "s=1" not in a.page("/one").js("document.cookie"))
    p = a.page("/secret"); p.js("document.body.innerHTML='<a target=_blank href=/child style=\"position:fixed;left:0;top:0;width:200px;height:90px\">go</a>';0")
    a.link(p, 50, 40)
    ok("what it opens is private too", until(lambda: a.active()["title"] == "Child") and a.active()["private"], a.active())
    print("     ads blocked in private tabs:", a.state()["blocking"])
    a.cmd("close", id=a.state()["active"])
    a.cmd("activate", id=ids(a)["secret"]); a.cmd("close", .4, id=ids(a)["secret"])
    do(a, "file.reopen")
    ok("a closed one doesn't come back", every("secret" not in t["title"] for t in a.tabs()))
    do(a, "file.newPrivate"); a.go(L + "/secret2"); time.sleep(.6)
    a.close()
    kept = "".join(open(f"{a.data}/{f}", encoding="utf8", errors="replace").read() for f in os.listdir(a.data) if f.endswith((".txt", ".json", ".log")))
    ok("nothing of it is written down", "secret" not in kept and "child" not in kept, re.findall(".*(?:secret|child).*", kept))
    a.start(); quiet(a)
    ok("and it is gone after a restart", [t["title"] for t in a.tabs()] == ["Page /one"], [t["title"] for t in a.tabs()])

def corners():
    """What a review found."""
    a = Drift("t-corners", SPACED("one", 1, "active") + SPACED("two", 1) + SPACED("three", 2) + SPACED("four", 2), {"tabs.newAfterCurrent": True}, **WIDE)
    quiet(a)
    a.cmd("tabmenu", id=ids(a)["two"], x=50, y=100); time.sleep(.2)
    a.cmd("space", .4, n=2)
    ok("a menu goes with its workspace", a.ui.js("$('menus').hidden") and len(a.tabs()) == 2)
    a.cmd("space", .3, n=1); quiet(a)
    for n in ("one", "two"): a.cmd("close", .3, id=ids(a)[n])
    ok("an emptied workspace keeps its new tab to itself", len(a.tabs()) == 1 and a.state()["space"] == 1 and a.state()["blank"], a.tabs())
    a.cmd("space", .4, n=2)
    ok("and the other is whole", [t["title"] for t in a.tabs()] == ["Page /three", "Page /four"], a.tabs())
    do(a, "tiles.all"); do(a, "tiles.lift")
    f = next(t for t in tiles(a) if t["float"]); under = next(t for t in tiles(a) if not t["float"])
    a.cmd("activate", id=under["id"]); do(a, "tiles.open"); time.sleep(.3)
    s = a.state(); blank = next(t for t in s["tiles"] if t["blank"])
    x, y = max(blank["x"], f["x"]) + 40, max(blank["y"], f["y"]) + 40
    hit = x < min(blank["x"] + blank["w"], f["x"] + f["w"]) and y < min(blank["y"] + blank["h"], f["y"] + f["h"])
    ok("a floating page stays above an empty tile", hit and a.pixel(x, y) == (255, 255, 255), (hit, a.pixel(x, y)))
    ok("and the pointer", not a.ui.js(f"JSON.parse(reported).some(r=>{x}>r.x&&{x}<r.x+r.w&&{y}>r.y&&{y}<r.y+r.h)"), a.ui.js("reported"))
    a.cmd("activate", id=blank["id"]); a.press(0x70); time.sleep(.3)
    r = a.ui.js("(()=>{const l=$('list').getBoundingClientRect(),c=$('card').getBoundingClientRect();return [l.bottom,c.bottom,l.height]})()")
    ok("a long list fits in a low tile", r[0] <= r[1] and r[2] > 70, r)
    a.cmd("field-close")
    a.cmd("activate", id=ids(a)["three"]); do(a, "tiles.big"); a.restart(); quiet(a); do(a, "tiles.big")
    ok("tiles that were hidden load when they show", until(lambda: every(t["loaded"] for t in a.tabs() if t["url"])), a.tabs())
    do(a, "file.newPrivate")
    ok("an empty private tab says so", until(lambda: a.ui.js("input.placeholder").startswith("Private"), 3), a.ui.js("input.placeholder"))
    a.go(L + "/secret"); until(lambda: "secret" in ids(a))
    a.cmd("toggle-blocking", 1.5); off = a.state()["blocking"]; a.cmd("toggle-blocking", 2)
    ok("blocking goes off and on in private tabs", not off and until(lambda: a.state()["blocking"]))
    for t in [t for t in a.tabs() if t["private"]]: a.cmd("close", .3, id=t["id"])
    do(a, "file.newPrivate", .1); a.cmd("go", 0, text=L + "/quick"); a.cmd("close", 0, id=a.state()["active"]); time.sleep(.8)
    do(a, "file.newPrivate"); a.go(L + "/again"); until(lambda: "again" in ids(a) and not a.active()["loading"])
    ok("a private tab closed at once leaves the next one its blocker", until(lambda: a.state()["blocking"]) and a.active()["private"])
    a.cmd("newtab", .3)
    ok("an ordinary one doesn't", not a.ui.js("input.placeholder").startswith("Private"), a.ui.js("input.placeholder"))
    ok("no errors were written", a.errors() == "", a.errors())

def bookmarks():
    a = Drift("t-bookmarks", ACTIVE("one") + TAB("two"))
    quiet(a)
    do(a, "bookmarks.add")
    ok("a page is bookmarked", a.toast() == "Bookmarked" and a.state()["marked"])
    a.cmd("activate", id=ids(a)["two"]); quiet(a)
    a.cmd("field-open", mode="address"); a.ui.js("input.value='one';ask()"); time.sleep(.3)
    ok("it comes first when you type", a.ui.js("offers[0].kind") == "bookmark", a.ui.js("JSON.stringify(offers)"))
    a.cmd("field-close"); do(a, "bookmarks.show"); time.sleep(.2)
    ok("the list shows it", a.ui.js("offers.map(o=>o.title).join()") == "Page /one")
    a.ui.js("choose(0)"); quiet(a)
    ok("and opens it", until(lambda: a.active()["url"] == L + "/one"))
    a.restart(); quiet(a)
    ok("it is kept", a.state()["marked"])
    do(a, "bookmarks.add")
    ok("and can be taken away", not a.state()["marked"])

def commands():
    a = Drift("t-commands", ACTIVE("one"))
    quiet(a)
    a.press(0x70); time.sleep(.2)
    r = a.ui.js("(()=>{walk(offers.length-1);const l=$('list').getBoundingClientRect(),c=$('card').getBoundingClientRect(),o=list.lastChild.getBoundingClientRect();return [l.bottom,c.bottom,o.bottom]})()")
    ok("its last row can be reached", r[0] <= r[1] and r[2] <= r[0] + 1, r)
    ok("F1 lists every command", a.ui.js("field.mode") == "commands" and a.ui.js("offers.length") > 50, a.ui.js("offers.length"))
    a.ui.js("input.value='private';ask()"); time.sleep(.3)
    ok("typing narrows it", a.ui.js("offers.map(o=>o.title).join()") == "New private tab", a.ui.js("offers.map(o=>o.title).join()"))
    a.ui.js("choose(0)"); time.sleep(.4)
    ok("and Enter does it", a.state()["private"] and len(a.tabs()) == 2)
    a.cmd("close", id=a.state()["active"])
    do(a, "page.picture"); 
    saved = until(lambda: [f for f in os.listdir(a.data + "/files") if f.endswith(".png")])
    time.sleep(.3)
    data = open(f"{a.data}/files/{saved[0]}", "rb").read() if saved else b""
    w, h = struct.unpack(">II", data[16:24]) if data else (0, 0)
    ok("a picture of the whole page is saved", data[:4] == b"\x89PNG" and h > 2900, (saved, w, h))
    do(a, "tabs.mute")
    ok("a tab can be muted", until(lambda: a.active()["muted"]) and a.ui.js("document.querySelectorAll('.tab.muted').length") == 1)
    do(a, "tabs.mute")
    ok("and heard again", until(lambda: not a.active()["muted"]))
    ok("no errors were written", a.errors() == "", a.errors())

if __name__ == "__main__":
    run({f.__name__: f for f in [split, moving, dropping, layouts, auto, spaces, private, corners, bookmarks, commands]})
