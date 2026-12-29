"""Makes assets/icons-linux.txt: the outlines of the icons the interface uses, one a line, under the codes Windows' own icon
font gives them, 500 units to a side.

Windows brings Segoe Fluent Icons along; Linux has no such font, and that one may not be handed on. These are Microsoft's
Fluent UI System Icons, under the MIT licence. Only needed when the interface starts using another icon:

    npm pack @fluentui/react-icons && tar xzf fluentui-react-icons-*.tgz
    pip install fonttools
    python3 scripts/linux-icons.py package/lib/utils/fonts
"""
import json, os, re, sys
from fontTools.misc.transform import Transform
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICONS = {
    "E706": "weather_sunny", "E708": "weather_moon", "E70D": "chevron_down", "E710": "add", "E711": "dismiss", "E713": "settings",
    "E721": "search", "E727": "glasses", "E728": "bookmark", "E72A": "arrow_right", "E72B": "arrow_left", "E72C": "arrow_clockwise", "E72E": "lock_closed", "E736": "book_open",
    "E737": "window", "E738": "subtract", "E73E": "checkmark", "E74D": "delete", "E74F": "speaker_mute", "E751": "arrow_enter_left", "E752": "keyboard_shift",
    "E765": "keyboard", "E767": "speaker_2", "E76C": "chevron_right", "E771": "paint_brush", "E774": "globe", "E77B": "person", "E786": "video", "E793": "dark_theme",
    "E7A7": "arrow_undo", "E7B3": "eye", "E7C4": "tab_desktop_multiple", "E7E8": "power", "E81C": "history", "E81E": "layer", "E823": "clock",
    "E896": "arrow_download", "E89F": "panel_left_expand", "E8A0": "panel_left_contract", "E8A1": "document", "E8A3": "zoom_in", "E8A7": "open",
    "E8A9": "grid", "E8AC": "rename", "E8B7": "folder", "E8B9": "image", "E8BB": "dismiss", "E8C6": "cut", "E8C8": "copy", "E8D2": "text_font",
    "E8D7": "key", "E8DD": "text_bold", "E8E3": "text_underline", "E8E9": "text_font_size", "E8FD": "text_bullet_list_ltr", "E90C": "panel_left",
    "E916": "timer", "E945": "flash", "E946": "info", "E962": "cursor", "EA18": "shield", "EA86": "puzzle_piece", "ED1A": "eye_off",
    "EDA2": "hard_drive", "EE49": "picture_in_picture",
}

folder = sys.argv[1]
names = json.load(open(f"{folder}/FluentSystemIcons-Regular.json"))
used = set()
for file in os.listdir(f"{ROOT}/ui"):
    text = open(f"{ROOT}/ui/{file}", encoding="utf8").read()
    used |= {c.upper() for c in re.findall(r'"([EF][0-9A-F]{3})"|\\u([EF][0-9A-F]{3})|&#x([EF][0-9A-F]{3});', text) for c in c if c}
missing = used - set(ICONS)
if missing: sys.exit(f"No icon chosen for {sorted(missing)}")

font = TTFont(f"{folder}/FluentSystemIcons-Regular.ttf")
glyphs = font.getBestCmap()
chosen = {}
for code, name in ICONS.items():
    long = name.title().replace("_", "")
    found = next((names[f"{long}{size}Regular"] for size in (16, 20, 24) if f"{long}{size}Regular" in names), None)
    if found is None: sys.exit(f"There is no icon called {name}")
    chosen[int(code, 16)] = glyphs[found]
size, drawn, lines = font["head"].unitsPerEm, font.getGlyphSet(), []
for code, glyph in sorted(chosen.items()):
    # Fonts count upwards from the line of writing, a screen downwards from its top.
    pen = SVGPathPen(drawn, lambda n: f"{n:.0f}")
    drawn[glyph].draw(TransformPen(pen, Transform(500 / size, 0, 0, -500 / size, 0, 500 * font["hhea"].ascent / size)))
    lines.append(f"{code:X} {pen.getCommands()}\n")
out = f"{ROOT}/assets/icons-linux.txt"
open(out, "w").writelines(lines)
print(out, os.path.getsize(out), "bytes,", len(chosen), "icons")
