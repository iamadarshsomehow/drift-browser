"""With no page open Drift lets the engine go and shows a picture of itself. Usage: python tests/test_rest.py [group...]"""
from driver import *

TABS = "".join(f"{'pin' if 0 else 'tab'}\t{L}/{n}\tPage /{n}\t{'pin' if n == 'one' else ''}\n" for n in ("one", "two"))

def gone(a, seconds=30): return until(lambda: not a.engine(), seconds, .3)
def awake(a):
    a._ui, a.sessions = None, {}
    def there():
        try: return a.state()["tabs"] is not None
        except Exception: a._ui, a.sessions = None, {}
    return until(there, 15)
def typed(a, text):
    for c in text: a.post(0x102, ord(c), 1)
def value(a): return a.ui.js("input.value")
def differ(one, two):
    """How many of a hundred pixels look different."""
    (w, h, p), (w2, h2, q) = one, two
    if (w, h) != (w2, h2): return 100
    n = sum(max(abs(p[i + k] - q[i + k]) for k in (0, 1, 2)) > 24 for i in range(0, len(p), 4 * 7))
    return 100 * n / (len(p) / 28)

def resting():
    a = Drift("resting", TABS + "active\t\t\n")
    time.sleep(3)
    ok("a blank tab is in front", a.state()["blank"] and len(a.tabs()) == 3, a.tabs())
    before = a.shot(DATA + "/awake.png")
    ok("the engine goes when nothing is done for a while", gone(a))
    time.sleep(.5)
    off = differ(before, a.shot(DATA + "/still.png"))
    ok("and the window looks the same", off < .3, off)
    ok("Drift is still there", a.p.poll() is None and u.IsWindow(a.h))
    typed(a, "one tew\bo")
    t = time.time()
    ok("typing brings it back", awake(a), "")
    print(f"NOTE  back after {time.time() - t:.2f} s", flush=True)
    ok("with everything that was typed", until(lambda: value(a) == "one teo", 5), value(a))
    ok("the sidebar is as it was", [t["title"] for t in a.tabs()] == ["Page /one", "Page /two", ""], a.tabs())
    time.sleep(16)
    ok("it stays while something is typed", bool(a.engine()) and value(a) == "one teo")
    ok("nothing went wrong", not a.errors(), a.errors())

def rest_start():
    a = Drift("rest-start", "")
    ok("it rests", gone(a))
    a.rests = True
    a.restart()
    time.sleep(2)
    ok("the next start needs no engine", not a.engine() and a.p.poll() is None)
    a.shot(DATA + "/start.png")
    typed(a, L + "/two\r")
    ok("an address and Return open the page", awake(a) and until(lambda: a.active()["title"] == "Page /two", 15), a.active())
    ok("ads are blocked", a.state()["blocking"])
    n = a.active()["id"]
    a.cmd("close", id=n)
    ok("closing the last page leaves a blank tab", until(lambda: a.state()["blank"]))
    ok("and the engine goes again", gone(a))
    typed(a, "x")
    ok("a key right after that still counts", awake(a) and until(lambda: value(a) == "x", 5), value(a))
    ok("nothing went wrong", not a.errors(), a.errors())

def rest_changes():
    a = Drift("rest-changes", "")
    gone(a)
    l, t, r, b = a.rect()
    u.SetWindowPos(a.h, None, l + 60, t, r - l - 60, b - t, 0x14)
    ok("a new size brings the engine back", awake(a))
    ok("and it rests again", gone(a))
    ok("closing works at rest", (a.post(0x10, 0), until(lambda: a.p.poll() is not None, 5))[1])
    a.start_again = True
    a.close(); a.rests = True; a.start(); time.sleep(1.5)
    ok("the new size starts without it too", not a.engine())
    names = os.listdir(a.data + "/Resting")
    ok("only a few pictures are kept", 1 <= len(names) <= 3, names)
    for n in names: open(f"{a.data}/Resting/{n}", "wb").write(b"broken")
    a.rests = False
    a.restart()
    ok("a broken picture does no harm", a.state()["blank"])
    # A press would bring Drift to the front, so only when nobody is at the PC.
    if idle() > 45:
        gone(a)
        a.mouse(0x201, 300, 300); a.mouse(0x202, 300, 300)
        ok("a click brings it back", awake(a))
    else: print("NOTE  the click was not tried: someone is using the PC", flush=True)
    ok("nothing went wrong", not a.errors(), a.errors())

def rest_early():
    """Return pressed before the interface is there, and a page made ready that nobody asks for."""
    a = Drift("rest-early", "")
    ok("it rests", gone(a))
    typed(a, L + "/onx\be?early\r")
    ok("the page asked for is the one that was meant", until(lambda: count("/one?early") == 1, 10), hits[-3:])
    ok("once", awake(a) and until(lambda: a.active()["title"] == "Page /one", 10) and count("/one?early") == 1 and len(a.tabs()) == 1, a.tabs())
    ok("nothing typed is left behind", value(a) == "", value(a))
    a.cmd("close", id=a.active()["id"])
    ok("it rests again", until(lambda: a.state()["blank"]) and gone(a))
    typed(a, "ab")
    ok("typing brings it back", awake(a) and until(lambda: value(a) == "ab", 5), value(a))
    ok("a page is made ready meanwhile", until(lambda: any(t["type"] == "page" and t["url"] == "about:blank" for t in a.targets()), 5), [t["url"][:30] for t in a.targets()])
    a.ui.js("input.value='';input.dispatchEvent(new Event('input'));0")
    ok("and goes with the engine when nothing comes of it", gone(a))
    typed(a, "\r" + L + "/two\r")
    ok("Return with nothing typed does no harm", awake(a) and until(lambda: a.active()["title"] == "Page /two", 10), a.active())
    ok("nothing went wrong", not a.errors(), a.errors())

run({f.__name__: f for f in (resting, rest_start, rest_changes, rest_early)})
