"""Pictures of Drift for docs/images, 1200 x 780 as pages count, light and dark. The window starts with one column of pixels
on the screen, which Windows asks for, and is moved wholly off it at once. It is never activated. Neutral pages only."""
from driver import *
OUT = ROOT + "/docs/images"
WIDE, HIGH = 1200, 780
TEXT = """<!doctype html><title>Notes on tides</title><style>body{font:18px/1.6 Georgia,serif;max-width:640px;margin:64px auto;padding:0 28px;color-scheme:light dark}
h1{font-size:38px;line-height:1.2}@media(prefers-color-scheme:dark){body{background:#1c1c1c;color:#ddd}}</style><h1>Notes on tides</h1>
<p>Twice a day the sea comes in, and twice a day it goes out again. The moon does most of the work: it pulls a little harder on the water nearest to it, and the earth turns underneath.</p>
<p>The sun helps or hinders. When it lines up with the moon the tides are at their highest, and a week later, with the two at right angles, they are at their lowest.</p>
<p>On a flat shore the difference is easy to see. The water leaves ripples in the sand, a line of shells, and a wide wet mirror that lasts until the wind has dried it.</p>"""

def off_screen(a):
    s = a.scale
    x = u.GetSystemMetrics(76) + u.GetSystemMetrics(78) + 200  # past every screen
    u.SetWindowPos(W.HWND(a.h), None, x, 0, int(WIDE * s) + 18, int(HIGH * s), 0x4 | 0x10)  # no z-order, no activation
    time.sleep(.5)
    u.MonitorFromWindow.restype = C.c_void_p
    assert not u.MonitorFromWindow(W.HWND(a.h), 0), "the window is still on a screen"

def trimmed(a, file, sees):
    """The window without the invisible borders Windows keeps for resizing. `sees`: what the interface must be showing."""
    assert until(lambda: a.ui.js(sees)), file
    a.shot()  # the first one after a change may still be the old picture
    time.sleep(.5)
    w, h, px = a.shot()
    l, t, *_ = a.rect()
    r = W.RECT()
    C.WinDLL("dwmapi").DwmGetWindowAttribute(W.HWND(a.h), 9, C.byref(r), 16)
    edge = 2  # Windows draws the outline outside what it hands over
    x, y, w2, h2 = r.left - l + edge, r.top - t + edge, r.right - r.left - 2 * edge, r.bottom - r.top - 2 * edge
    rows = b"".join(px[(row * w + x) * 4:(row * w + x + w2) * 4] for row in range(y, y + h2))
    open(f"{OUT}/{file}.png", "wb").write(png(w2, h2, rows))
    print(file, w2, h2)

GARDEN = TEXT.split("<h1>")[0].replace("Notes on tides", "What to plant in spring") + """<h1>What to plant in spring</h1><p>Peas and broad beans go in first, as soon as the soil no longer sticks to your boots.</p>
<p>Lettuce likes a cool week. Sow a short row every fortnight and there is always some to pick.</p><p>Keep the tomatoes inside until the nights are mild.</p>"""
BREAD = TEXT.split("<h1>")[0].replace("Notes on tides", "A slow loaf") + """<h1>A slow loaf</h1><p>Flour, water, salt and a night of patience.</p><p>Fold the dough four times in the evening, then leave it somewhere cool.</p>"""

def tiled(look):
    """Three pages in tiles, and two workspaces."""
    hosts = [("example.com", TEXT, "Notes on tides"), ("example.org", GARDEN, "What to plant in spring"), ("example.net", BREAD, "A slow loaf")]
    area = W.RECT()
    u.SystemParametersInfoW(0x30, 0, C.byref(area), 0)
    pins = "".join(f"tab\thttps://{name}.example/\t{name.title()}\tpin\t9\t1\n" for name in ("mail", "calendar", "notes"))
    rows = "".join(f"{'active' if i == 0 else 'tab'}\thttps://{h}/\t{title}\t\t9\t1\n" for i, (h, _, title) in enumerate(hosts))
    a = Drift("pictures", pins + rows + "tab\thttps://walks.example/\tFive walks by the river\t\t9\t2\n", {"look": look, "glyph": "letters"},
              place=f"window\t{area.right - 1}\t0\t{WIDE}\t{HIGH}\t0\n")
    off_screen(a)
    a.cmd("run", .5, id="tiles.all")
    until(lambda: sum(t["loaded"] and not t["loading"] for t in a.tabs()) == 3, 20)
    for h, text, title in hosts:
        a.page(h).js(f"document.open();document.write({json.dumps(text)});document.close();0")
        assert until(lambda: any(t["title"] == title for t in a.tabs())), title
    trimmed(a, "tiles-" + look, "state.tiles.length===3")
    ok("never in front", not a.forward)
    a.close()

def pictures(look):
    area = W.RECT()
    u.SystemParametersInfoW(0x30, 0, C.byref(area), 0)
    pins = "".join(f"tab\thttps://{name}.example/\t{name.title()}\tpin\n" for name in ("mail", "calendar", "notes", "weather"))
    rows = "".join(f"tab\thttps://{name}.example/\t{title}\n" for name, title in [("garden", "What to plant in spring"), ("bread", "A slow loaf"), ("walks", "Five walks by the river")])
    a = Drift("pictures", pins + rows + "active\thttps://example.com/\tNotes on tides\n",
              {"look": look, "glyph": "letters", "home.theme": "gradient", "home.tuning": '{"gradientA":"#BFE0DC","gradientB":"#5E8FA8","angle":160}'},
              place=f"window\t{area.right - 1}\t0\t{WIDE}\t{HIGH}\t0\n")
    off_screen(a)
    until(lambda: not a.active()["loading"] and a.active()["loaded"], 15)
    # The page's own text would do, but this one shows more.
    page = a.page("example.com")
    page.js(f"document.open();document.write({json.dumps(TEXT)});document.close();0")
    until(lambda: a.active()["title"] == "Notes on tides")
    trimmed(a, "page-" + look, "!state.blank&&!state.settings")
    a.cmd("newtab"); trimmed(a, "home-" + look, "state.blank&&getComputedStyle($('field')).visibility==='visible'")
    a.cmd("settings-open", page="appearance"); trimmed(a, "settings-" + look, "state.settings&&!$('settings').hidden")
    ok("never in front", not a.forward)
    a.close()

for look in sys.argv[1:] or ["light", "dark"]:
    tiled(look)
    pictures(look)
