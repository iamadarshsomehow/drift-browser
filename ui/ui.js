"use strict";
// Draws the state the host sends and sends commands back. Page titles and addresses are untrusted: textContent only.
const $ = id => document.getElementById(id);
const root = document.documentElement;
const post = (cmd, data) => chrome.webview.postMessage({ cmd, ...data });
const later = window.setTimeout;

let state = null;
let prefs = { values: {}, implemented: [] };
let keys = [];
const pref = key => prefs.values[key];

/** An element: `el("button.door", { title, onclick }, "text", child)`. */
function el(kind, props = {}, ...kids) {
  const [tag, ...classes] = kind.split(".");
  const node = document.createElement(tag);
  node.className = classes.join(" ");
  for (const [name, value] of Object.entries(props)) {
    if (value == null) continue;
    if (name.startsWith("on") || name in node && !name.includes("-")) node[name] = value;
    else node.setAttribute(name, value);
  }
  node.append(...kids.filter(kid => kid != null));
  return node;
}
const icon = code => el("i", { "aria-hidden": "true" }, String.fromCharCode(parseInt(code, 16)));
const isImage = src => typeof src === "string" && src.startsWith("data:image/");
const bareHost = host => (host || "").replace(/^www\./, "");
const letterOf = host => (bareHost(host)[0] || "•").toUpperCase();

function markOf(src, host) {
  if (isImage(src)) return el("span.mark", {}, el("img", { src, alt: "", draggable: false }));
  return el("span.mark.letter", { "aria-hidden": "true" }, letterOf(host));
}

// ---------- The column ----------

/** Moves the keyboard through a set of elements with the arrows, Home and End. */
function arrows(event, items) {
  const at = items.indexOf(document.activeElement);
  const to = { ArrowDown: at + 1, ArrowRight: at + 1, ArrowUp: at - 1, ArrowLeft: at - 1, Home: 0, End: items.length - 1 }[event.key];
  if (to === undefined || !items.length) return null;
  event.preventDefault();
  const next = items[(to + items.length) % items.length];
  next.focus();
  return next;
}

const doors = {};
function door(place, name, code, label, act, command) {
  const node = el("button.door", { onclick: act, "aria-label": label }, icon(code));
  doors[name] = { node, label, command };
  $(place).append(node);
  return node;
}
door("helm", "fold", "E90C", "Hide sidebar", () => post("fold"), "view.fold");
door("helm", "back", "E72B", "Back", () => post("back"), "tabs.back");
door("helm", "forward", "E72A", "Forward", () => post("forward"), "tabs.forward");
door("helm", "reload", "E72C", "Reload", () => post("reload"), "view.reload");
door("helm", "search", "E721", "Search or enter address", () => post("field-open", { mode: "address" }), "file.openAddress").classList.add("far");
door("foot", "blocking", "EA18", "Block ads and trackers", () => post("toggle-blocking"), "view.blocking");
door("foot", "scripts", "E943", "Scripts on this site", () => post("run", { id: "view.scripts" }), "view.scripts");
door("foot", "float", "EE49", "Float video", () => post("float"), "view.float");
door("foot", "read", "E736", "Reading mode", () => post("read"), "view.reader");
door("foot", "hide", "ED1A", "Hide something on this site", () => post("hide"), "view.hide");
door("foot", "beside", "E8A9", "Open a page beside this one", () => post("run", { id: "tiles.open" }), "tiles.open");
door("foot", "settings", "E713", "Settings", () => post(state?.settings ? "settings-close" : "settings-open"), "app.settings").classList.add("far", "set");
$("newtab").onclick = () => post("newtab");

const withKey = (label, command) => {
  const shown = keys.find(k => k.id === command)?.keys;
  return shown ? `${label} (${shown})` : label;
};
function label(name, text) {
  const { node, command } = doors[name];
  node.setAttribute("aria-label", text);
  node.title = withKey(text, command);
}
function labelDoors() {
  for (const name in doors) label(name, doors[name].label);
  $("newtab").title = withKey("New tab", "file.newTab");
}

const tabNodes = new Map();
const tabTitle = tab => tab.title || bareHost(tab.host) || tab.url || "New tab";

const loopback = host => host === "localhost" || host.endsWith(".localhost") || host === "[::1]" || /^127(\.\d+){3}$/.test(host);
/** What the tab you're on says in place of its title, which the page chooses: its site. Plain http and names that may pass for another say so always. */
function siteLine({ url, host }) {
  if (!host) return "";
  const open = /^http:/i.test(url) && !loopback(host), odd = host.split(".").some(part => part.startsWith("xn--"));
  return pref("tabs.address") === false && !open && !odd ? "" : (open ? "Not secure: " : "") + host;
}

let settled = false;
function makeTab(id, arriving) {
  const ring = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  ring.setAttribute("class", "ring");
  ring.setAttribute("viewBox", "0 0 11 11");
  const circle = document.createElementNS(ring.namespaceURI, "circle");
  for (const [k, v] of [["cx", 5.5], ["cy", 5.5], ["r", 4.7]]) circle.setAttribute(k, v);
  ring.append(circle);
  // The cross is for the pointer: with the keyboard, Delete closes the tab that has focus.
  const sound = el("button.sound", { tabIndex: -1, "aria-hidden": "true" }, icon("E767"));
  const cross = el("button.cross", { tabIndex: -1, "aria-hidden": "true", title: "Close" }, icon("E8BB"));
  const node = el("div.tab" + (arriving ? ".new" : ""), { role: "tab", tabIndex: -1, "aria-keyshortcuts": "Delete" },
    el("span.mark"), el("span.title", {}, el("span.name"), el("span.site")), ring, sound, cross);
  node.dataset.id = id;
  node.onanimationend = () => node.classList.remove("new");
  return node;
}

function drawTab(node, tab) {
  const live = tab.id === state.active && !state.settings;
  node.setAttribute("aria-selected", live);
  node.tabIndex = tab.id === state.active ? 0 : -1;
  node.classList.toggle("loading", !!tab.loading);
  node.classList.toggle("asleep", !!tab.asleep);
  node.classList.toggle("private", !!tab.private);
  node.classList.toggle("tiled", !!tab.tiled);
  node.classList.toggle("near", !!tab.tiled && tab.tiled === state.tabs.find(t => t.id === state.active)?.tiled);
  node.classList.toggle("audible", !!tab.audible);
  node.classList.toggle("muted", !!tab.muted);
  if (node.quiet !== !!tab.muted) {
    node.quiet = !!tab.muted;
    node.children[3].replaceChildren(icon(tab.muted ? "E74F" : "E767"));
    node.children[3].title = tab.muted ? "Unmute" : "Mute";
  }
  const title = tabTitle(tab), site = live ? siteLine(tab) : "";
  node.classList.toggle("addressed", !!site);
  node.setAttribute("aria-label", title + (site ? `, ${site}` : "") + (tab.pinned ? ", pinned" : "") + (tab.private ? ", private" : "") + (tab.tiled ? ", tiled" : "") + (tab.muted ? ", muted" : tab.audible ? ", playing sound" : "") + (tab.loading ? ", loading" : tab.asleep ? ", asleep" : ""));
  node.title = tab.host ? `${title}\n${tab.host}` : title;
  node.children[1].children[0].textContent = title;
  node.children[1].children[1].textContent = site;
  const src = pref("glyph") === "letters" ? null : tab.icon;
  const look = tab.private ? "private" : tab.url ? `${isImage(src) ? src : ""}|${tab.host}` : "blank";
  if (node.look !== look) {
    node.look = look;
    node.children[0].replaceWith(tab.private ? el("span.mark", {}, icon("E727")) : tab.url ? markOf(src, tab.host) : el("span.mark", {}, icon("E721")));
  }
}

/** Puts nodes in order inside a parent, touching only what is out of place. */
function arrange(parent, nodes) {
  nodes.forEach((node, i) => { if (parent.children[i] !== node) parent.insertBefore(node, parent.children[i] ?? null); });
  while (parent.children.length > nodes.length) parent.lastChild.remove();
}

function drawTabs() {
  const focused = document.activeElement?.closest?.(".tab");
  const gone = new Set(tabNodes.keys());
  for (const tab of state.tabs) {
    gone.delete(tab.id);
    if (!tabNodes.has(tab.id)) tabNodes.set(tab.id, makeTab(tab.id, settled));
    drawTab(tabNodes.get(tab.id), tab);
  }
  settled = true;
  for (const id of gone) tabNodes.delete(id);
  const pinned = state.tabs.filter(t => t.pinned), loose = state.tabs.filter(t => !t.pinned);
  arrange($("pins"), pinned.map(t => tabNodes.get(t.id)));
  arrange($("rows"), loose.map(t => tabNodes.get(t.id)));
  layPins(pinned.length);
  if (focused && !document.contains(document.activeElement.closest?.(".tab"))) tabNodes.get(state.active)?.focus();
}

/** Pinned squares: up to four a row, each row filling the column; one row of fewer than three keeps three places. */
function layPins(count) {
  const nodes = [...$("pins").children], folded = root.classList.contains("icons");
  if (!count) return;
  const room = folded ? 32 : sideOf() - 20, square = folded ? 32 : root.classList.contains("roomy") ? 44 : 34;
  const lines = Math.ceil(count / (folded ? 1 : 4)), widths = [];
  for (let line = 0; line < lines; line++) {
    const n = Math.floor(count / lines) + (line < count % lines ? 1 : 0);
    const places = lines === 1 && !folded ? Math.max(n, 3) : n;
    for (let i = 0; i < n; i++) widths.push((room - (places - 1) * 4) / places);
  }
  $("pins").style.setProperty("--pin", Math.min(square, ...widths) + "px");
  // Rounded down a hair, so a full row never wraps on a fraction of a pixel.
  nodes.forEach((node, i) => { node.style.width = Math.floor(widths[i] * 100) / 100 + "px"; });
}

const column = $("column");
const sideOf = () => state?.side ?? 232;
// The column's inner edge changes its width. Two clicks bring the first one back.
{
  const grip = $("grip");
  let from = null, next = 0;
  const put = (w, done) => { cancelAnimationFrame(next); next = requestAnimationFrame(() => post("width", { w, done })); };
  const at = event => from.w + (event.clientX - from.x) * (root.classList.contains("right") ? -1 : 1);
  grip.addEventListener("pointerdown", event => {
    event.stopPropagation();
    if (event.button) return;
    from = { x: event.clientX, w: sideOf() };
    grip.setPointerCapture(event.pointerId);
  });
  grip.addEventListener("pointermove", event => { if (from) put(at(event), false); });
  const end = event => {
    if (!from) return;
    const w = at(event), moved = event.clientX !== from.x;
    from = null;
    if (moved) put(w, true);
  };
  grip.addEventListener("pointerup", end);
  grip.addEventListener("lostpointercapture", end);
  grip.addEventListener("dblclick", event => { event.stopPropagation(); put(232, true); });
}
const tabAt = event => {
  const node = event.target.closest?.(".tab");
  return node && state.tabs.find(t => String(t.id) === node.dataset.id);
};
let drag = null, dragged = false;

column.addEventListener("pointerdown", event => {
  dragged = false;
  const tab = tabAt(event);
  if (event.button || !tab || event.target.closest(".cross, .sound")) return;
  drag = { tab, node: tabNodes.get(tab.id), x: event.clientX, y: event.clientY, pointer: event.pointerId };
});
column.addEventListener("pointermove", event => {
  if (!drag) return;
  const dx = event.clientX - drag.x, dy = event.clientY - drag.y;
  // Pulled out over the page, the tab becomes a tile there. The host follows the pointer from here.
  const page = state.area ?? state.card, inPage = event.clientX > page.x + 6 && event.clientX < page.x + page.w - 6 && event.clientY > page.y && event.clientY < page.y + page.h;
  if (inPage && !out && state.tiles && !state.settings && drag.tab.url && !column.contains(document.elementFromPoint(event.clientX, event.clientY)) && drag.tab.id !== state.active) {
    const { tab } = drag;
    drop(false);
    dragged = true;
    post("tile-grab", { id: tab.id });
    return;
  }
  if (!drag.rects) {
    if (Math.hypot(dx, dy) < 5) return;
    const list = drag.node.parentNode;
    drag.nodes = [...list.children];
    drag.rects = drag.nodes.map(n => n.getBoundingClientRect());
    drag.from = drag.to = drag.nodes.indexOf(drag.node);
    drag.node.classList.add("held");
    list.classList.add("sliding");
    drag.node.setPointerCapture(drag.pointer);
  }
  const { rects, from, node, nodes } = drag;
  const first = rects[0], last = rects.at(-1), own = rects[from];
  const y = Math.max(first.top - own.top, Math.min(last.top - own.top, dy));
  const x = drag.tab.pinned ? dx : 0;
  node.style.transform = `translate(${x}px, ${y}px)`;
  const far = r => Math.hypot(r.left + r.width / 2 - (own.left + own.width / 2 + x), r.top - (own.top + y));
  drag.to = rects.reduce((best, r, i) => far(r) < far(rects[best]) ? i : best, 0);
  nodes.forEach((other, i) => {
    if (i === from) return;
    const j = i > from && i <= drag.to ? i - 1 : i < from && i >= drag.to ? i + 1 : i;
    other.style.transform = j === i ? "" : `translate(${rects[j].left - rects[i].left}px, ${rects[j].top - rects[i].top}px)`;
  });
});
function drop(keep) {
  if (!drag) return;
  const { tab, node, nodes, from, to } = drag;
  drag = null;
  if (!nodes) return;
  dragged = true;
  node.classList.remove("held");
  node.parentNode?.classList.remove("sliding");
  nodes.forEach(n => { n.style.transform = ""; });
  if (keep && to !== from) moveTab(tab, nodes[to].dataset.id);
  if (waiting) { const next = waiting; waiting = null; take(next); }
}
/** Moves a tab to the place another has now. Shown at once; the host's state follows. */
function moveTab(tab, placeOf) {
  const to = state.tabs.findIndex(t => String(t.id) === String(placeOf));
  if (to < 0) return;
  state.tabs = state.tabs.filter(t => t.id !== tab.id);
  state.tabs.splice(to, 0, tab);
  drawTabs();
  post("move", { id: tab.id, to });
}
column.addEventListener("pointerup", () => drop(true));
column.addEventListener("pointercancel", () => drop(false));
column.addEventListener("click", event => {
  const tab = tabAt(event);
  if (!tab || dragged) return;
  if (event.target.closest(".cross")) post("close", { id: tab.id });
  else if (event.target.closest(".sound")) post("mute", { id: tab.id });
  else if (tab.id === state.active && !state.settings && !state.blank) post("field-open", { mode: "address" });
  else post("activate", { id: tab.id });
});
column.addEventListener("auxclick", event => {
  const tab = tabAt(event);
  if (event.button === 1 && tab) post("close", { id: tab.id });
});
// A click in the column leaves the keys where they were: in the field, on a blank tab.
column.addEventListener("mousedown", event => event.preventDefault());
column.addEventListener("dblclick", event => { if (event.target === column) post("newtab"); });
column.addEventListener("contextmenu", event => {
  const tab = tabAt(event);
  if (!tab) return;
  // From the keyboard the menu opens beside the tab, not at the pointer.
  const box = tabNodes.get(tab.id).getBoundingClientRect(), byKey = event.button !== 2;
  post("tabmenu", { id: tab.id, x: byKey ? box.left + 12 : event.clientX, y: byKey ? box.bottom : event.clientY });
});
column.addEventListener("keydown", event => {
  if (event.key === "Escape" && drag) return drop(false);
  const tab = tabAt(event);
  if (!tab) return;
  const order = state.tabs.map(t => tabNodes.get(t.id));
  if (event.ctrlKey && event.shiftKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
    event.preventDefault();
    const other = state.tabs[state.tabs.indexOf(tab) + (event.key === "ArrowUp" ? -1 : 1)];
    if (other && !!other.pinned === !!tab.pinned) { moveTab(tab, other.id); tabNodes.get(tab.id).focus(); }
  } else if (event.ctrlKey || event.altKey) return;
  else if (event.key === "Enter" || event.key === " ") { event.preventDefault(); post("activate", { id: tab.id }); }
  else if (event.key === "Delete") post("close", { id: tab.id });
  else arrows(event, order);
});

// The hidden column: the window's edge brings it out over the page, leaving it sends it back.
let out = false, leaving = 0;
const away = () => state?.fold === "hidden" && !state.fullscreen;
function slide(on) {
  clearTimeout(leaving);
  if (on === out) return;
  out = on;
  root.classList.toggle("out", on);
  report();
}
const mayLeave = () => {
  clearTimeout(leaving);
  leaving = later(() => {
    if (drag || menu || column.matches(":hover") || column.querySelector(":focus-visible")) return;
    slide(false);
  }, 180);
};
$("edge").addEventListener("pointerenter", () => slide(true));
// The pointer may go straight back to the page, without ever crossing the column.
$("edge").addEventListener("pointerleave", mayLeave);
column.addEventListener("pointerenter", () => clearTimeout(leaving));
column.addEventListener("pointerleave", mayLeave);
column.addEventListener("focusin", event => { if (away() && event.target.matches(":focus-visible")) slide(true); });
column.addEventListener("focusout", mayLeave);

// ---------- The field ----------

const input = $("input"), list = $("list");
const asks = { address: "Search or enter address", tabs: "Find an open tab", history: "Search your history", bookmarks: "Search your bookmarks", commands: "What do you want to do?" };
let field = { open: false, mode: "address" }, offers = [], picked = -1, askedFor = null, walked = false;

function takeField(next) {
  field = { open: !!next.open, mode: next.mode in asks ? next.mode : "address", new: !!next.new };
  const { mode } = field;
  $("field").classList.remove("refused");
  drawPrompt();
  showOffers([]);
  askedFor = null;
  if (field.open || state?.blank) input.value = next.text ?? "";
  drawField();
  if (!field.open) return;
  input.focus();
  if (next.select) input.select();
  if (mode !== "address") ask();
}

/** Says where the page will open. */
function drawPrompt() {
  const where = state?.private && !field.new ? "Private: " : field.open && !state?.blank ? (field.new ? "New tab: " : "This tab: ") : "";
  const prompt = field.mode === "address" && where ? where + "search or enter address" : asks[field.mode];
  if (input.placeholder === prompt) return;
  input.placeholder = prompt;
  input.setAttribute("aria-label", prompt);
}

function drawField() {
  const over = field.open && !state?.blank;
  root.classList.toggle("over", over);
  root.classList.toggle("asking", field.open || !!state?.blank && !state.settings);
  $("settings").inert = field.open;
  report();
}

function ask() {
  const query = input.value.trim();
  $("field").classList.remove("refused");
  askedFor = query;
  walked = false;
  if (query || field.mode !== "address") post("suggest", { query, mode: field.mode });
  else showOffers([]);
}

function takeRows({ query, rows, address }) {
  if (askedFor === null || query.trim() !== askedFor) return;
  // The engine's suggestions come after the rest: what the arrows picked meanwhile stays picked.
  const kept = walked && picked < rows.length ? picked : null;
  const place = rows.findIndex(r => r.kind === "history" || r.kind === "tab" || r.kind === "bookmark");
  showOffers(rows, kept !== null ? kept : field.mode !== "address" ? (rows.length ? 0 : -1) : pref("field.top") && !address ? place : -1);
}

function showOffers(rows, pick = -1) {
  offers = rows;
  list.replaceChildren(...rows.map((row, i) => {
    const tab = row.kind === "tab" && state.tabs.find(t => t.id === row.tab);
    const lead = tab ? markOf(tab.icon, tab.host)
      : row.kind === "history" || row.kind === "bookmark" || row.kind === "tab" ? markOf(row.icon, hostOf(row.url))
      : icon(row.kind === "command" ? "E751" : "E721");
    return el("div.offer", { role: "option", id: "offer" + i, onclick: event => choose(i, event.shiftKey), onpointerdown: event => event.preventDefault() },
      lead, el("b", {}, row.title || row.sub || row.url || ""), el("small", {}, row.title ? row.sub || "" : ""),
      row.kind === "bookmark" && field.mode === "address" ? el("em", {}, "Bookmark") : null);
  }));
  list.hidden = !rows.length;
  input.setAttribute("aria-expanded", !!rows.length);
  walk(pick);
  report();
}
const hostOf = url => URL.canParse(url ?? "") ? new URL(url).host : "";

function walk(to) {
  picked = to;
  [...list.children].forEach((node, i) => node.setAttribute("aria-selected", i === to));
  if (to < 0) return input.removeAttribute("aria-activedescendant");
  input.setAttribute("aria-activedescendant", "offer" + to);
  list.children[to].scrollIntoView({ block: "nearest" });
}

function choose(i, shift) {
  const row = offers[i];
  if (row.kind === "command") post("run", { id: row.id });
  else if (row.kind === "tab") { post("field-close"); post("activate", { id: row.tab }); }
  else if (row.url) post("go-url", { url: row.url });
  else post("go", { text: row.title, shift });
}

input.addEventListener("input", ask);
input.addEventListener("keydown", event => {
  if (event.isComposing) return;
  if (event.key === "Enter") {
    event.preventDefault();
    const text = input.value.trim();
    if (picked >= 0) choose(picked, event.shiftKey);
    else if (text && field.mode === "address") post("go", { text, shift: event.shiftKey });
    else if (text) {
      $("field").classList.remove("refused");
      void $("field").offsetWidth; // starts the shiver again
      $("field").classList.add("refused");
    }
  } else if (event.key === "Escape") {
    event.preventDefault();
    if (state?.blank) { input.value = ""; ask(); }
    post("field-close");
  } else if ((event.key === "ArrowDown" || event.key === "ArrowUp") && offers.length) {
    event.preventDefault();
    const n = offers.length + 1;
    walked = true;
    walk((picked + 1 + (event.key === "ArrowDown" ? 1 : n - 1)) % n - 1);
  }
});
$("box").addEventListener("pointerdown", event => { if (event.target !== input) { event.preventDefault(); input.focus(); } });
$("cover").addEventListener("click", () => post("field-close"));
$("home").addEventListener("pointerdown", event => { event.preventDefault(); input.focus(); });

/** Keys pressed while the engine was still starting. */
function takeTyped({ text }) {
  input.focus();
  for (const c of text) {
    if (c === "\b") input.value = [...input.value].slice(0, -1).join("");
    else if (c === "\r") return input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", cancelable: true }));
    else input.value += c;
  }
  ask();
}

/** Asked before the engine is let go: where the caret stands, once the window is at rest. Nothing if it isn't. */
async function resting() {
  const calm = () => state?.blank && !input.value && !$("ask").open && !menu && !drag && !$("toast").classList.contains("on");
  if (!calm()) return null;
  // The program draws the caret from here on, so it is not in the picture.
  input.style.caretColor = "transparent";
  setTimeout(() => { input.style.caretColor = ""; }, 3000);
  await new Promise(done => setTimeout(done, 300));
  const box = input.getBoundingClientRect(), look = getComputedStyle(input), h = Math.round(parseFloat(look.fontSize) * 1.25);
  return calm() ? [box.left + parseFloat(look.paddingLeft) + parseFloat(look.borderLeftWidth), box.top + (box.height - h) / 2, h] : null;
}

// ---------- The blank tab's background ----------

const channels = hex => /^#[0-9a-f]{6}$/i.test(hex) ? [1, 3, 5].map(i => parseInt(hex.slice(i, i + 2), 16)) : [136, 136, 136];
const tuningDefault = { intensity: 1, solid: "#E8DFD0", gradientA: "#E9B8A0", gradientB: "#8E86B8", angle: 150, fieldPosition: "centre", fieldSize: "medium", fieldClarity: 0 };
/** Kept as one line of JSON, so a new knob never needs a new key. */
function tuning() {
  try { return { ...tuningDefault, ...JSON.parse(pref("home.tuning") || "{}") }; } catch { return { ...tuningDefault }; }
}
/** The background as CSS. A dark window takes the same colours down. */
function wall(theme, t) {
  const pen = hex => `rgb(${channels(hex).map(c => Math.round(c * (state?.dark ? .42 : 1))).join(" ")})`;
  const paint = theme === "solid" ? `linear-gradient(${pen(t.solid)}, ${pen(t.solid)})`
    // The angle is measured clockwise from the right, as the stops are; CSS measures from the top.
    : theme === "gradient" ? `linear-gradient(${Number(t.angle) + 90}deg, ${pen(t.gradientA)}, ${pen(t.gradientB)})` : "none";
  return { background: paint, opacity: theme === "off" ? 1 : t.intensity };
}
function drawHome() {
  const theme = pref("home.theme") ?? "off", t = tuning(), themed = theme !== "off" && state.blank;
  Object.assign($("home").style, wall(theme, t));
  $("field").style.setProperty("--k", themed ? { small: .85, large: 1.25 }[t.fieldSize] ?? 1 : 1);
  $("field").style.setProperty("--clear", themed ? t.fieldClarity : 0);
  root.classList.toggle("high", !!pref("newtab.high") || themed && t.fieldPosition === "upper");
}

// ---------- The loading line ----------

let lineFor = null;
function drawLine() {
  const line = $("line"), tab = state.tabs.find(t => t.id === state.active);
  const on = pref("fold.loadingLine") !== false && tab?.loading && !state.blank && !state.settings;
  if (on && lineFor !== tab.id) {
    line.className = "";
    line.style.width = "";
    void line.offsetWidth; // starts again from the left
    line.className = "run";
    lineFor = tab.id;
  } else if (!on && lineFor !== null) {
    // There: runs to the end and fades. Another tab, or none: gone at once.
    const there = lineFor === tab?.id && !state.settings;
    line.style.width = there ? getComputedStyle(line).width : "";
    line.className = "";
    void line.offsetWidth;
    line.className = there ? "done" : "";
    lineFor = null;
  }
}

// ---------- What is said ----------

let toastTimer = 0;
function toast(text) {
  $("toast").textContent = text;
  $("toast").classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = later(() => $("toast").classList.remove("on"), 2400);
}

// ---------- Menus ----------

let menu = null;
/** One list for the host's menus and Settings' choices. `pick` gets the id, or null when it is put away. */
function openMenu({ x, y, items, width = 0, pick }) {
  closeMenu(null);
  const ticks = items.some(item => item.on !== undefined);
  $("menu").replaceChildren(...items.map(item => item.sep ? el("hr") : el("button" + (item.danger ? ".danger" : ""), {
    role: ticks ? "menuitemradio" : "menuitem", "aria-checked": ticks ? !!item.on : null, tabIndex: -1,
    onclick: () => closeMenu(item.id), onpointermove: event => event.currentTarget.focus({ preventScroll: true })
  }, ticks ? el("i", { "aria-hidden": "true" }, item.on ? "\uE73E" : "") : null, item.label)));
  menu = { pick, back: document.activeElement, width };
  $("menus").hidden = false;
  const node = $("menu");
  node.style.minWidth = Math.max(160, width) + "px";
  node.style.left = Math.max(6, Math.min(x, innerWidth - node.offsetWidth - 6)) + "px";
  node.style.top = Math.max(6, Math.min(y, innerHeight - node.offsetHeight - 6)) + "px";
  (node.querySelector("[aria-checked=true]") ?? node).focus({ preventScroll: false });
  report();
}
function closeMenu(id) {
  if (!menu) return;
  const { pick, back } = menu;
  menu = null;
  $("menus").hidden = true;
  if (back?.isConnected) back.focus({ focusVisible: false });
  pick(id);
  if (out) mayLeave();
  report();
}
$("menus").addEventListener("pointerdown", event => { if (event.target === $("menus")) { event.preventDefault(); closeMenu(null); } });
$("menus").addEventListener("keydown", event => {
  event.stopPropagation();
  const items = [...$("menu").querySelectorAll("button")];
  if (event.key === "Escape" || event.key === "Tab") { event.preventDefault(); closeMenu(null); }
  else if (event.key === "ArrowUp" && document.activeElement === $("menu")) { event.preventDefault(); items.at(-1)?.focus(); }
  else if (!arrows(event, items) && event.key.length === 1 && event.key !== " ") {
    const at = items.indexOf(document.activeElement), letter = event.key.toLowerCase();
    [...items.slice(at + 1), ...items.slice(0, at + 1)].find(n => n.lastChild.textContent.toLowerCase().startsWith(letter))?.focus();
  }
});
window.addEventListener("blur", () => closeMenu(null));
// The host hands the keys over, before or after it says what is on screen.
window.addEventListener("focus", () => {
  if ($("ask").open) return;
  if (document.activeElement !== document.body || !state) return;
  if (state.settings) Settings.focus();
  else if (state.blank || field.open) input.focus();
});

// ---------- Questions ----------

/** Asks before something that can't be undone. Escape is no. */
function question({ token, title, detail, yes }) {
  closeMenu(null);
  const box = $("ask");
  $("ask-title").textContent = title;
  $("ask-detail").textContent = detail;
  $("ask-yes").textContent = yes;
  box.returnValue = "";
  box.onclose = () => {
    report();
    post("answer", { token, yes: box.returnValue === "yes" });
  };
  if (!box.open) box.showModal();
  report();
}

// ---------- Tiles ----------

const tileNodes = new Map();
/** Whether a floating page lies over this one's handle. */
const covered = (tile, all) => all.slice(all.indexOf(tile) + 1).some(o => o.float && o.x < tile.x + tile.w / 2 + 28 && o.x + o.w > tile.x + tile.w / 2 - 28 && o.y < tile.y + 13 && o.y + o.h > tile.y);
function makeTile(id) {
  const grab = el("div.grab", { title: "Drag to move, click for more" });
  let from = null;
  grab.onpointerdown = event => { if (!event.button) { event.preventDefault(); from = { x: event.clientX, y: event.clientY }; grab.setPointerCapture(event.pointerId); } };
  grab.onpointermove = event => {
    if (!from || Math.hypot(event.clientX - from.x, event.clientY - from.y) < 5) return;
    from = null;
    post("tile-grab", { id });
  };
  grab.onpointerup = event => {
    if (!from) return;
    from = null;
    const box = grab.getBoundingClientRect();
    post("tile-focus", { id });
    post("tabmenu", { id, x: box.left, y: box.bottom + 2 });
  };
  grab.onlostpointercapture = () => { from = null; };
  const empty = el("div.empty", { onclick: () => post("tile-focus", { id }) }, "New page");
  return el("div.pane", {}, empty, grab);
}
/** What of a tile still shows under the pages that float above it, so its border never lies across them. */
const near = (tile, above) => above.filter(o => o.x < tile.x + tile.w + 3 && o.x + o.w > tile.x - 3 && o.y < tile.y + tile.h + 3 && o.y + o.h > tile.y - 3);
/** The floating tiles above one. */
function above(id) { const all = state.tiles ?? [], i = all.findIndex(t => t.id === id); return i < 0 ? [] : near(all[i], all.slice(i + 1).filter(o => o.float)); }
/** The pieces of it that no tile above lies on. */
function pieces(tile, room = 0) {
  const over = above(tile.id), out = [];
  const cuts = (from, to, edges) => [from, ...edges.filter(e => e > from && e < to).sort((a, b) => a - b), to];
  const xs = cuts(tile.x - room, tile.x + tile.w + room, over.flatMap(o => [o.x, o.x + o.w])), ys = cuts(tile.y - room, tile.y + tile.h + room, over.flatMap(o => [o.y, o.y + o.h]));
  for (let i = 0; i + 1 < xs.length; i++) for (let j = 0; j + 1 < ys.length; j++) {
    const x = (xs[i] + xs[i + 1]) / 2, y = (ys[j] + ys[j + 1]) / 2;
    if (!over.some(o => x > o.x && x < o.x + o.w && y > o.y && y < o.y + o.h)) out.push({ x: xs[i], y: ys[j], w: xs[i + 1] - xs[i], h: ys[j + 1] - ys[j] });
  }
  return out;
}
function bared(tile) {
  if (!above(tile.id).length) return "";
  // With some room round it, for its border.
  return `path("M-99 -99z${pieces(tile, 60).map(r => `M${r.x - tile.x} ${r.y - tile.y}h${r.w}v${r.h}h${-r.w}z`).join("")}")`;
}
function drawTiles() {
  const tiles = state.settings ? [] : state.tiles ?? [];
  $("tiles").hidden = !tiles.length;
  const gone = new Set(tileNodes.keys());
  const nodes = tiles.map(tile => {
    gone.delete(tile.id);
    if (!tileNodes.has(tile.id)) tileNodes.set(tile.id, makeTile(tile.id));
    const node = tileNodes.get(tile.id), on = tile.id === state.active;
    Object.assign(node.style, { left: tile.x + "px", top: tile.y + "px", width: tile.w + "px", height: tile.h + "px", clipPath: bared(tile) });
    node.classList.toggle("on", on && tiles.length > 1);
    // Above the topmost tiles there is only the title bar.
    if (tile.y < 2) node.style.setProperty("--top", "0px"); else node.style.removeProperty("--top");
    node.classList.toggle("float", !!tile.float);
    node.children[0].hidden = !tile.blank || on;
    return node;
  });
  for (const id of gone) tileNodes.delete(id);
  arrange($("tiles"), nodes);
}
function drawHint({ at }) {
  const node = $("hint"), was = node.hidden;
  node.hidden = !at;
  if (!at) return;
  if (was) node.style.transition = "none";
  Object.assign(node.style, { left: at.x + "px", top: at.y + "px", width: at.w + "px", height: at.h + "px" });
  if (was) { void node.offsetWidth; node.style.transition = ""; }
}

function drawSpaces() {
  const all = state.spaces ?? [];
  $("spaces").hidden = all.length < 2;
  const key = all.join() + "|" + state.space;
  if ($("spaces").key === key) return;
  $("spaces").key = key;
  $("spaces").replaceChildren(...all.map(n => el("button.space", { "aria-pressed": n === state.space, "aria-label": `Workspace ${n}`, title: `Workspace ${n} (Alt+${n})`, onclick: () => post("space", { n }) }, String(n))),
    all.length < 9 ? el("button.space", { "aria-label": "New workspace", title: withKey("New workspace", "space.new"), onclick: () => post("run", { id: "space.new" }) }, "+") : "");
}

// ---------- The host ----------

/** The parts of the card that take the pointer here rather than on the page. */
let reported = "";
function report() {
  const card = state?.card;
  if (!card) return;
  let rects = [];
  const all = state.area ?? card, tiles = state.tiles ?? [];
  if (state.settings || menu || $("ask").open) { rects = [all]; if (state.settings) $("card").style.clipPath = ""; }
  else {
    // An empty tile has its face here, over every page: what floats above it is cut out.
    const mine = tiles.find(t => t.id === state.active);
    const cut = state.blank && mine && !offers.length && above(mine.id).length;
    $("card").style.clipPath = cut ? bared(mine) : "";
    if (cut) rects.push(...pieces(mine)); else if (state.blank || field.open) rects.push(card);
    for (const t of tiles) if (t.blank && t.id !== state.active) rects.push(...pieces(t));
    if (away()) {
      const width = out ? column.offsetWidth : 8;
      const left = root.classList.contains("right") ? innerWidth - width : 0;
      const x = Math.max(all.x, left), right = Math.min(all.x + all.w, left + width);
      if (right > x) rects.push({ x, y: all.y, w: right - x, h: all.h });
    }
    if (pref("tiles.handles") !== false) rects.push(...tiles.filter(t => !covered(t, tiles)).map(t => ({ x: t.x + t.w / 2 - 28, y: t.y, w: 56, h: 13 })));
  }
  const said = JSON.stringify(rects.map(({ x, y, w, h }) => ({ x, y, w, h })));
  if (said === reported) return;
  reported = said;
  post("regions", { rects: JSON.parse(said) });
}

const calm = matchMedia("(prefers-reduced-motion: reduce)");
let waiting = null;
function take(next) {
  // A tab being carried keeps its place in the hand; the news is drawn when it is let go.
  if (drag?.rects) { waiting = next; return; }
  const was = state;
  state = next;
  // The tab a menu came from is out of sight now.
  if (was && (was.fold !== state.fold || was.space !== state.space)) closeMenu(null);
  draw();
  drawPrompt();
  if (state.blank && !state.settings && !field.open && (was?.active !== state.active || was?.settings)) {
    input.value = "";
    askedFor = null;
    showOffers([]);
    if (document.hasFocus()) input.focus();
  }
  if (was?.active !== state.active || was?.tabs.length !== state.tabs.length) tabNodes.get(state.active)?.scrollIntoView({ block: "nearest" });
}

function draw() {
  const { card } = state, set = (name, on) => root.classList.toggle(name, !!on);
  root.dataset.theme = state.dark ? "dark" : "light";
  if (typeof state.tint === "string" && CSS.supports("color", state.tint)) root.style.setProperty("--frame", state.tint);
  else root.style.removeProperty("--frame");
  set("icons", state.fold === "icons" || state.fold === "hidden" && pref("sidebar.icons"));
  set("away", away());
  set("full", state.fullscreen);
  set("blank", state.blank && !state.settings);
  set("tuning", state.settings);
  set("right", pref("sidebar.position") === "right");
  set("flat", pref("layout.cards") === false);
  set("roomy", pref("sidebar.roomy"));
  set("glass", pref("window.glass"));
  set("contrast", pref("tabs.highContrast"));
  set("dim", pref("tabs.sleep.dim"));
  set("newtop", pref("column.newTab.top") || pref("tabs.newPlace") === "top");
  set("still", pref("motion.instant") || calm.matches);
  if (!away() && out) { out = false; set("out", false); }
  if (root.classList.contains("icons")) root.style.removeProperty("--side");
  else root.style.setProperty("--side", sideOf() + "px");
  set("glide", state.glide);
  set("neon-off", pref("tiles.border") === "off");
  set("neon-glow", pref("tiles.border") === "glow");
  set("no-handles", pref("tiles.handles") === false);
  Object.assign($("card").style, { left: card.x + "px", top: card.y + "px", width: card.w + "px", height: card.h + "px" });
  $("card").style.setProperty("--radius", pref("layout.cards") === false ? "0px" : (card.r ?? 10) + "px");
  root.style.setProperty("--radius", pref("layout.cards") === false ? "0px" : (card.r ?? 10) + "px");
  // With no room between the tiles the border lies on the page's edge.
  root.style.setProperty("--out", (pref("tiles.gap") ?? 8) >= 4 ? "2px" : "0px");

  const tab = state.tabs.find(t => t.id === state.active);
  doors.back.node.disabled = !state.canBack;
  doors.forward.node.disabled = !state.canForward;
  doors.reload.node.disabled = !!state.blank;
  if (doors.reload.stops !== !!tab?.loading) {
    doors.reload.stops = !!tab?.loading;
    doors.reload.label = tab?.loading ? "Stop" : "Reload";
    doors.reload.node.replaceChildren(icon(tab?.loading ? "E711" : "E72C"));
    label("reload", doors.reload.label);
  }
  doors.fold.label = state.fold === "open" ? "Hide sidebar" : "Show sidebar";
  label("fold", doors.fold.label);
  for (const name in doors) doors[name].node.hidden = !!state.platform?.missing?.includes(name);
  for (const name of ["float", "read", "hide", "scripts"]) doors[name].node.disabled = !!(state.blank || state.settings);
  doors.blocking.label = `Block ads and trackers: ${state.blocking ? "on" : "off"}`;
  label("blocking", doors.blocking.label);
  doors.blocking.node.setAttribute("aria-pressed", !!state.blocking);
  doors.scripts.label = `Scripts on this site: ${state.scripts ? "allowed" : "blocked"}`;
  label("scripts", doors.scripts.label);
  doors.scripts.node.setAttribute("aria-pressed", !!state.scripts);
  doors.settings.node.setAttribute("aria-pressed", !!state.settings);
  doors.beside.node.disabled = !!(state.blank || state.settings);
  drawTabs();
  drawSpaces();
  drawTiles();
  drawHome();
  drawLine();
  Settings.show(!!state.settings);
  drawField();
}

const heard = {
  state: take,
  prefs(message) { prefs = message; if (state) draw(); Settings.changed(); },
  field: takeField,
  rows: takeRows,
  typed: takeTyped,
  hint: drawHint,
  toast: message => toast(message.text),
  ask: question,
  shortcuts(message) { keys = message.items; labelDoors(); Settings.keysChanged(); },
  "open-settings": message => Settings.open(message.page, message.find),
  menu: message => openMenu({ ...message, pick: id => post("menu-pick", { token: message.token, id }) })
};
chrome.webview.addEventListener("message", ({ data }) => heard[data?.type]?.(data));

calm.addEventListener("change", () => state && draw());
window.addEventListener("resize", () => { closeMenu(null); report(); });
// This page must never be replaced: nothing dropped on it opens, and reload, find and print are the host's.
for (const kind of ["dragover", "drop"]) window.addEventListener(kind, event => { if (!event.target.closest?.("input")) event.preventDefault(); });
window.addEventListener("contextmenu", event => { if (!event.target.closest("input")) event.preventDefault(); });
window.addEventListener("keydown", event => {
  if (event.key === "F5" || event.ctrlKey && "rpfg".includes(event.key.toLowerCase())) event.preventDefault();
}, true);
document.addEventListener("DOMContentLoaded", () => { labelDoors(); takeField({}); post("ready"); });
