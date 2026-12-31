"use strict";
// Settings, drawn from data/settings.json: only what the host has built, plus the rows needed to place it.
const Settings = (() => {
  const { groups, items } = JSON.parse($("settings-data").textContent);
  const byId = new Map(items.map(i => [i.id, i]));
  const groupOf = new Map(groups.map(g => [g.id, g]));

  // Rail order, in its three blocks: title and icon.
  const pages = [
    { general: ["General", "E713"], appearance: ["Appearance", "E771"], themes: ["Themes", "E8B9"], tabs: ["Tabs", "E7C4"], browsing: ["Browsing", "E774"], spaces: ["Spaces & Pins", "E81E"] },
    { passwords: ["Passwords", "E8D7"], privacy: ["Privacy", "E72E"], extensions: ["Extensions", "EA86"], keyboard: ["Keyboard & Mouse", "E765"] },
    { about: ["About", "E946"] }
  ];
  const pageInfo = Object.assign({}, ...pages);
  const icons = {
    // Groups
    browser: "E774", downloads: "E896", theme: "E793", window: "E737", tablook: "E8D2", motion: "E945", themes: "E8B9",
    newtabs: "E710", closing: "E711", memory: "E708", tabbar: "E8FD", search: "E721", video: "E786", pages: "E8A1", opening: "E751",
    tiles: "E8A9", marks: "E728", blocking: "EA18", clear: "E74D", shortcuts: "E765", mouse: "E962", updates: "E72C",
    // Rows
    "quit.confirm": "E7E8", "downloads.folder": "E8B7", look: "E793", "tabs.layout": "E90C", "sidebar.hides": "E8A0",
    "fold.loadingLine": "E8E3", "layout.cards": "E737", "window.glass": "E8C8", "sidebar.roomy": "E8E9", glyph: "E8A9",
    "tabs.highContrast": "E8DD", "tabs.newPlace": "E89F", "tabs.closeGoesBack": "E7A7", "tabs.lazy": "E823", "tabs.sleep": "E708",
    "tabs.close.after": "E916", "search.shift": "E752", "search.suggest": "E8A3", "field.top": "E751", "search.keywords": "E8AC",
    "float.own": "EE49", pageZoom: "E8A3", "newtab.floating": "E8A7", "field.extras": "E8AC", "start.fresh": "E706",
    "sites.keep": "ED1A", "privacy.clickIDs": "E8C6", "privacy.gpc": "E7B3", "privacy.httpsFirst": "E72E",
    "clear.history": "E81C", "clear.cookies": "E77B", "clear.cache": "EDA2", "tabs.marks": "E8FD", "motion.extras": "E945"
  };
  const iconOf = item => icons[item.id] ?? icons[item.group] ?? "E713";

  // ---------- Values ----------

  const keyOf = item => item.keys[0] ?? item.id;
  function set(key, value) {
    prefs.values[key] = value;
    post("set", { key, value });
    if (state) draw();
    changed();
  }
  const built = id => prefs.implemented.includes(id);
  const linesOf = item => items.filter(i => i.within === item.id && built(i.id));
  const drawn = item => !item.within && !item.find && (built(item.id) || linesOf(item).length > 0);
  /** Whether a dependent row counts just now. */
  const applies = item => {
    switch (item.id) {
      case "window.glass.dark": return !!pref("window.glass");
      case "sidebar.roomy": return !pref("sidebar.icons");
      case "tabs.newAfterCurrent": return pref("tabs.newPlace") === "next";
      default: return true;
    }
  };

  // ---------- Controls: each is { node, update } ----------

  let nextId = 0;
  function toggle(get, put, name) {
    const node = el("button.switch", { role: "switch", "aria-label": name, onclick: () => put(!get()) });
    return { node, update: () => node.setAttribute("aria-checked", !!get()) };
  }
  const pill = (title, act, kind = "") => el("button.pill" + kind, { onclick: act }, title);

  /** Choices side by side, as radios: one Tab stop, the arrows choose. */
  function radios(kind, name, options, get, put, face) {
    const buttons = options.map(([value, title], i) => el("button", {
      role: "radio", "aria-label": title, onclick: () => put(value),
      onkeydown: event => { if (arrows(event, buttons)) document.activeElement.click(); }
    }, ...face(value, title, i)));
    const node = el(kind, { role: "radiogroup", "aria-label": name }, ...buttons);
    return {
      node, buttons,
      update() {
        const at = options.findIndex(([value]) => value === get());
        buttons.forEach((button, i) => {
          button.setAttribute("aria-checked", i === at);
          button.tabIndex = i === Math.max(0, at) ? 0 : -1;
        });
        return buttons[at];
      }
    };
  }
  function segmented(name, options, get, put, wide) {
    const thumb = el("span.thumb");
    const { node, update } = radios("div.seg" + (wide ? ".wide" : ""), name, options, get, put, (_, title) => [title]);
    node.prepend(thumb);
    const place = () => {
      const on = update();
      thumb.hidden = !on;
      if (on) Object.assign(thumb.style, { left: on.offsetLeft + "px", width: on.offsetWidth + "px" });
    };
    new ResizeObserver(place).observe(node);
    return { node, update: place };
  }
  const pictures = (name, options, get, put) =>
    radios("div.pictures", name, options, get, put, (_, title, i) => [el("span.frame", {}, options[i][2]()), el("span", {}, title)]);

  function choice(name, options, get, put) {
    const shown = el("span");
    const node = el("button.pill.choice", {
      "aria-haspopup": "menu",
      onclick() {
        const box = node.getBoundingClientRect();
        openMenu({
          x: box.left, y: box.bottom + 4, width: box.width, pick: i => { if (i !== null) put(options[i][0]); },
          items: options.map(([value, title], i) => ({ id: i, label: title, on: value === get() }))
        });
      }
    }, shown, icon("E70D"));
    return {
      node,
      update() {
        shown.textContent = options.find(([value]) => value === get())?.[1] ?? "";
        node.setAttribute("aria-label", `${name}: ${shown.textContent}`);
      }
    };
  }
  function steps(name, stops, home, say, get, put) {
    const near = by => by < 0 ? stops.findLast(s => s < get() - .001) : stops.find(s => s > get() + .001);
    const step = (code, by, title) => el("button.step", { "aria-label": title, onclick: () => put(near(by)) }, icon(code));
    const less = step("E738", -1, "Less"), more = step("E710", 1, "More");
    const value = el("button.value", { title: `Back to ${say(home)}`, onclick: () => put(home) });
    return {
      node: el("div.steps", { role: "group", "aria-label": name }, less, value, more),
      update() {
        value.textContent = say(get());
        less.disabled = near(-1) === undefined;
        more.disabled = near(1) === undefined;
      }
    };
  }
  function slider(name, max, unit, get, put) {
    const range = el("input", { type: "range", min: 0, max, "aria-label": name });
    const said = el("output");
    range.oninput = () => { said.textContent = range.value + unit; };
    range.onchange = () => put(Number(range.value));
    return {
      node: el("div.slider", {}, range, said),
      update() {
        if (range.matches(":active")) return;
        range.value = Math.round(get());
        said.textContent = range.value + unit;
      }
    };
  }
  function textField(name, hint, get, put) {
    const node = el("input.text", { type: "text", placeholder: hint, "aria-label": name, spellcheck: false, onchange: () => put(node.value.trim()) });
    return { node, update() { if (document.activeElement !== node) node.value = get() ?? ""; } };
  }

  // ---------- Pictures ----------

  const bar = (width, strength, height = 3.5) => {
    const node = el("s");
    Object.assign(node.style, { width: width + "px", height: height + "px", opacity: strength });
    return node;
  };
  const lines = (...bars) => el("span.lines", {}, ...bars);
  const smallPage = () => el("span.page", {}, bar(22, .3, 3), bar(30, .16, 2.5), bar(26, .16, 2.5));
  const layoutPicture = kind => () => el("span.pic." + kind, {},
    kind === "icons" ? el("span.lines.squares", {}, bar(6, .55, 6), bar(6, .22, 6), bar(6, .22, 6)) : lines(bar(16, .55), bar(16, .22), bar(12, .22)), smallPage());
  const cardPicture = card => () => el("span.pic." + (card ? "carded" : "edged"), {}, lines(bar(15, .55), bar(15, .22), bar(11, .22)), el("span.page"));
  const lookPicture = look => () => {
    const half = dark => el("span.pic.look" + (dark ? ".dark" : ""), {}, lines(bar(14, .55), bar(14, .2)), el("span.page", {}, bar(20, .4, 3), bar(28, .18, 2.5)));
    return look === "system" ? el("span.both", {}, half(false), half(true)) : half(look === "dark");
  };

  // ---------- Themes ----------

  const presets = [["Dusk", "#E9B8A0", "#8E86B8", 150], ["Sea", "#BFE0DC", "#5E8FA8", 160], ["Peach", "#FBE0C8", "#F0A58F", 135], ["Mint", "#DDF0DC", "#8FC7AA", 140], ["Mono", "#F1EFEB", "#B9B5AE", 90]];
  const swatches = ["#E8DFD0", "#F3D9CF", "#D9E4D3", "#D3DFEA", "#E4D8EC", "#2B2B2E"];
  function themes(name) {
    const parts = [], add = part => { parts.push(part); return part.node; };
    const theme = () => pref("home.theme") ?? "off";
    const tune = (change, family) => {
      set("home.tuning", JSON.stringify({ ...tuning(), ...change }));
      if (family && theme() !== family) set("home.theme", family);
    };
    const knob = (title, max, unit, get, put) => el("label.knob", {}, el("span", {}, title), add(slider(title, max, unit, get, put)));
    const colour = (title, key, family) => {
      const well = el("input", { type: "color", onchange: () => tune({ [key]: well.value.toUpperCase() }, family) });
      return el("label.well", {}, well, add({ node: el("span", {}, title), update: () => { well.value = tuning()[key]; } }));
    };

    const paint = el("span.paint"), small = el("span.smallfield", {}, "Search or enter address");
    const mock = el("div.mock", { "aria-hidden": "true" }, paint, el("span.side", {}, el("s"), el("s"), el("s"), el("s")), small);
    const dots = swatches.map(hex => el("button.dot", { "aria-label": `Colour ${hex}`, onclick: () => tune({ solid: hex }, "solid") }));
    const cards = radios("div.presets", "Gradients", presets.map(p => [p[0], p[0]]),
      () => { const t = tuning(); return presets.find(p => p[1] === t.gradientA && p[2] === t.gradientB)?.[0]; },
      title => { const [, gradientA, gradientB, angle] = presets.find(p => p[0] === title); tune({ gradientA, gradientB, angle }, "gradient"); },
      (_, title) => [el("span.frame"), el("span", {}, title)]);
    const plain = el("p.quiet", {}, "The blank tab stays plain.");
    const solid = el("div.dots", {}, ...dots, colour("Colour", "solid", "solid"));
    const gradient = el("div.stack", {}, add(cards),
      el("div.dots", {}, colour("From", "gradientA", "gradient"), colour("To", "gradientB", "gradient")),
      knob("Angle", 360, "°", () => tuning().angle, angle => tune({ angle }, "gradient")));
    const common = el("div.stack", {},
      knob("Intensity", 100, "%", () => tuning().intensity * 100, n => tune({ intensity: n / 100 })),
      el("div.knob", {}, el("span", {}, "Field"),
        add(segmented("Field position", [["centre", "Centre"], ["upper", "Upper"]], () => tuning().fieldPosition, fieldPosition => tune({ fieldPosition }))),
        add(segmented("Field size", [["small", "S"], ["medium", "M"], ["large", "L"]], () => tuning().fieldSize, fieldSize => tune({ fieldSize })))),
      knob("Clearness", 100, "%", () => tuning().fieldClarity * 100, n => tune({ fieldClarity: n / 100 })));
    const node = el("div.stack.themes", {}, mock,
      add(segmented(name, [["off", "Off"], ["solid", "Solid colour"], ["gradient", "Gradient"]], theme, value => set("home.theme", value), true)),
      plain, solid, gradient, common);
    return {
      node,
      update() {
        const t = tuning(), now = theme(), k = { small: .85, large: 1.25 }[t.fieldSize] ?? 1;
        Object.assign(paint.style, wall(now, t));
        mock.classList.toggle("right", pref("sidebar.position") === "right");
        Object.assign(small.style, now === "off" ? { top: "", scale: "", background: "" }
          : { top: t.fieldPosition === "upper" ? "24%" : "", scale: k, background: `rgb(from var(--ground) r g b / ${1 - t.fieldClarity * .7})` });
        plain.hidden = now !== "off";
        solid.hidden = now !== "solid";
        gradient.hidden = now !== "gradient";
        common.hidden = now === "off";
        dots.forEach((dot, i) => {
          dot.style.background = swatches[i];
          dot.setAttribute("aria-pressed", t.solid === swatches[i]);
        });
        cards.buttons.forEach((button, i) => {
          const [, gradientA, gradientB, angle] = presets[i];
          Object.assign(button.firstChild.style, wall("gradient", { ...t, gradientA, gradientB, angle, intensity: 1 }));
        });
        parts.forEach(part => part.update());
      }
    };
  }

  // ---------- Searching ----------

  const engines = [["google", "Google"], ["duckduckgo", "DuckDuckGo"], ["bing", "Bing"], ["ecosia", "Ecosia"], ["startpage", "Startpage"], ["kagi", "Kagi"], ["brave", "Brave Search"], ["qwant", "Qwant"], ["custom", "Custom"]];
  const engineName = id => engines.find(e => e[0] === id)?.[1] ?? "Google";
  /** A template as people bring it: with {searchTerms}, or without its https://. */
  const written = text => {
    const template = (text ?? "").trim().replaceAll("{searchTerms}", "%s");
    return template && !template.includes("://") ? "https://" + template : template;
  };
  /** The site a template searches, or null when it isn't one: http or https, with %s somewhere past the host. */
  function siteOf(template) {
    const [a, b] = ["a", "b"].map(word => URL.parse(template.replaceAll("%s", word)));
    return template.includes("%s") && a && b && /^https?:$/.test(a.protocol) && a.host && a.host === b.host && a.href !== b.href && !a.username ? bareHost(a.host) : null;
  }
  const customNote = (key, said) => {
    const site = siteOf(written(pref(key)));
    return site ? said + site : "An http or https address with %s where the words go. Until then, Google";
  };

  function keywords() {
    const all = () => Array.isArray(pref("search.keywords")) ? pref("search.keywords") : [];
    const saved = el("div.under"), word = el("input.text.word", { type: "text", placeholder: "word", "aria-label": "Word", spellcheck: false });
    const address = el("input.text", { type: "text", placeholder: "e.g. https://youtube.com/results?search_query=%s", "aria-label": "Search address", spellcheck: false });
    const editor = el("div.under.pair", {}, word, "→", address);
    const add = pill("Add", () => edit({ keyword: "", template: "" })), cancel = pill("Cancel", () => edit(null)), save = pill("Save", keep, ".filled");
    let draft = null, seen = "";
    const others = () => all().filter(k => k.id !== draft?.id);
    function problem() {
      const typed = word.value.trim();
      if (!typed && !address.value.trim()) return "Type a word, like yt, then the site's search address with %s where the words you type go";
      if (!typed) return "A word to type first, like yt";
      if (/\s/.test(typed)) return "One word, with no spaces in it";
      const taken = others().find(k => k.keyword.toLowerCase() === typed.toLowerCase());
      if (taken) return `${taken.keyword} already goes to ${siteOf(taken.template) ?? taken.template}`;
      const template = written(address.value);
      return siteOf(template) && template.split("%s").length === 2 ? "" : "An http or https address with %s once, where the words go";
    }
    function edit(entry) {
      draft = entry;
      word.value = entry?.keyword ?? "";
      address.value = entry?.template ?? "";
      seen = "";
      changed();
      (entry ? word : add).focus();
    }
    function keep() {
      if (!draft || problem()) return;
      const entry = { id: draft.id ?? `k${Date.now()}`, keyword: word.value.trim(), template: written(address.value) };
      const next = draft.id ? all().map(k => k.id === draft.id ? entry : k) : [...all(), entry];
      edit(null);
      set("search.keywords", next);
    }
    word.oninput = address.oninput = () => changed();
    editor.onkeydown = event => {
      if (event.key === "Enter") keep();
      if (event.key === "Escape") { event.stopPropagation(); edit(null); }
    };
    return {
      node: el("div.pills", {}, add, cancel, save), after: [editor, saved],
      detail: () => draft ? problem() || `${word.value.trim()} will search ${siteOf(written(address.value))}` : null,
      update() {
        add.hidden = !!draft;
        cancel.hidden = save.hidden = editor.hidden = !draft;
        save.disabled = !!draft && !!problem();
        const now = JSON.stringify(others());
        if (now === seen) return;
        seen = now;
        saved.replaceChildren(...others().map(entry => el("div.saved", {},
          el("button.entry", { title: "Change", onclick: () => edit(entry) }, el("b", {}, entry.keyword), "→", el("span", {}, entry.template)),
          el("button.remove", { "aria-label": `Remove ${entry.keyword}`, onclick: () => set("search.keywords", all().filter(k => k.id !== entry.id)) }, icon("E711")))));
      }
    };
  }

  // ---------- Which control a row has ----------

  const paces = [["never", "Never", "Every tab keeps its page, however long you leave it."], ["later", "Later", "After two hours away, a tab rests and wakes when you go back to it."], ["normal", "Normal", "After half an hour away, a tab rests and wakes when you go back to it."], ["sooner", "Sooner", "After ten minutes away, a tab rests and wakes when you go back to it."]];
  const special = {
    look: (key, name) => pictures(name, [["light", "Light", lookPicture("light")], ["dark", "Dark", lookPicture("dark")], ["system", "Auto", lookPicture("system")]], () => pref(key), v => set(key, v)),
    "tabs.layout": (_, name) => pictures(name, [["left", "Left", layoutPicture("left")], ["right", "Right", layoutPicture("right")], ["icons", "Icons only", layoutPicture("icons")]],
      () => pref("sidebar.icons") ? "icons" : pref("sidebar.position") ?? "left",
      v => { if (v !== "icons") set("sidebar.position", v); set("sidebar.icons", v === "icons"); }),
    "layout.cards": (key, name) => pictures(name, [[true, "As a card", cardPicture(true)], [false, "Edge to edge", cardPicture(false)]], () => pref(key) !== false, v => set(key, v)),
    "window.glass.dark": (key, name) => slider(name, 100, "%", () => (pref(key) ?? 0) * 100, v => set(key, v / 100)),
    glyph: (key, name) => segmented(name, [["letters", "Letters"], ["icons", "Site icons"]], () => pref(key), v => set(key, v)),
    "home.theme": (_, name) => themes(name),
    "tabs.newPlace": (key, name) => choice(name, [["next", "After current"], ["top", "Top"], ["end", "Bottom"]], () => pref(key), v => set(key, v)),
    "tabs.sleep": (key, name) => {
      const says = el("p.quiet");
      const now = () => pref(key) === false ? "never" : pref("tabs.sleep.pace") ?? "normal";
      const seg = segmented(name, paces, now, v => { if (v !== "never") set("tabs.sleep.pace", v); set(key, v !== "never"); }, true);
      return { node: el("div.stack.tight", {}, seg.node, says), update() { seg.update(); says.textContent = paces.find(p => p[0] === now())?.[2] ?? ""; } };
    },
    "tabs.close.after": (key, name) => choice(name, [[0, "Never"], [12, "After 12 hours"], [24, "After a day"], [168, "After a week"], [720, "After a month"]], () => pref(key), v => set(key, v)),
    "search.engine": (key, name) => {
      const address = textField("Custom search address", "https://example.com/search?q=%s", () => pref("search.custom"), v => set("search.custom", v));
      const suggest = textField("Suggestions address", "https://example.com/suggest?q=%s", () => pref("search.customSuggest"), v => set("search.customSuggest", v));
      const under = el("div.under", {}, address.node, el("p.quiet", {}, "Suggestions address (optional)"), suggest.node);
      const pick = choice(name, engines, () => pref(key), v => set(key, v));
      return {
        node: pick.node, after: [under], detail: () => pref(key) === "custom" ? customNote("search.custom", "Words go to ") : null,
        update() { pick.update(); address.update(); suggest.update(); under.hidden = pref(key) !== "custom"; }
      };
    },
    "search.shift": (key, name) => {
      const address = textField("Custom search address", "https://example.com/search?q=%s", () => pref("search.shiftCustom"), v => set("search.shiftCustom", v));
      const under = el("div.under", {}, address.node);
      const now = () => pref(key) || "";
      const pick = choice(name, [["", "Off"], ...engines], now, v => set(key, v || null));
      return {
        node: pick.node, after: [under],
        detail: () => !now() ? null : now() === "custom" ? customNote("search.shiftCustom", "Shift+Enter sends what you typed to ") : `Shift+Enter sends what you typed to ${engineName(now())}`,
        update() { pick.update(); address.update(); under.hidden = now() !== "custom"; }
      };
    },
    "search.suggest": (key, name) => ({
      ...toggle(() => pref(key), v => set(key, v), name),
      detail: () => pref("search.engine") !== "custom" ? `What you type is sent to ${engineName(pref("search.engine"))} as you type`
        : !siteOf(written(pref("search.customSuggest"))) ? "A custom engine has no suggestions until you give it an address, so nothing is sent"
        : /^https:/i.test(written(pref("search.customSuggest"))) ? "What you type is sent to the suggestions address as you type"
        : "A custom engine's suggestions need an https address, so nothing is sent"
    }),
    "search.keywords": keywords,
    "float.own": (_, name) => {
      const seg = segmented(name, [["never", "Never"], ["tabs", "Switching tabs"], ["tabsOrApps", "Tabs or apps"]],
        () => pref("float.away") ? "tabsOrApps" : pref("float.leave") ? "tabs" : "never",
        v => { set("float.leave", v !== "never"); set("float.away", v === "tabsOrApps"); }, true);
      return { ...seg, node: el("div.stack.tight", {}, seg.node) };
    },
    "tiles.style": (key, name) => choice(name, [["dwindle", "Dwindle"], ["master", "Main and stack"], ["columns", "Columns"], ["grid", "Grid"]], () => pref(key), v => set(key, v)),
    "tiles.border": (key, name) => segmented(name, [["off", "Off"], ["line", "Line"], ["glow", "Glow"]], () => pref(key), v => set(key, v)),
    "tiles.gap": (key, name) => slider(name, 32, " px", () => pref(key) ?? 8, v => set(key, v)),
    "bookmarks.import": () => ({ node: pill("Choose a file…", () => post("action", { id: "bookmarks.import" })), update() {} }),
    "bookmarks.export": () => ({ node: pill("Save…", () => post("action", { id: "bookmarks.export" })), update() {} }),
    pageZoom: (key, name) => steps(name, Array.from({ length: 51 }, (_, i) => (50 + i * 5) / 100), 1, v => Math.round(v * 100) + "%", () => pref(key) ?? 1, v => set(key, v)),
    "start.fresh": (key, name) => choice(name, [[false, "Continue where you left off"], [true, "Open a New Tab page"]], () => !!pref(key), v => set(key, v)),
    // Kept as "sites keep their sign-ins", which is the other way round.
    "sites.keep": (key, name) => toggle(() => pref(key) === false, v => set(key, !v), name),
    "downloads.folder": (key, name) => {
      const node = pill("Change…", () => post("action", { id: "downloads.folder" }));
      node.setAttribute("aria-label", `${name}: change folder`);
      return { node, detail: () => pref(key) || "Your Downloads folder", update() {} };
    },
    "clear.history": () => ({ node: pill("Clear…", () => post("action", { id: "clear.history" })), update() {} }),
    "clear.cookies": () => ({ node: pill("Sign out of everything", () => post("action", { id: "clear.cookies" })), update() {} }),
    "clear.cache": () => ({ node: pill("Clear", () => post("action", { id: "clear.cache" })), update() {} }),
    "updates.version": () => {
      const node = el("span.quiet");
      return { node, detail: () => `${state?.platform?.engineName ?? "WebView2"} ${state?.platform?.engine ?? ""}`, update: () => { node.textContent = state?.platform?.version ?? ""; } };
    }
  };
  function control(item, name) {
    const key = keyOf(item);
    return special[item.id]?.(key, name) ?? toggle(() => pref(key), v => set(key, v), name);
  }

  // ---------- Rows ----------

  let live = [], page = "general", query = "", lit = null, visible = false, stale = true;
  const opened = new Set(), scrolls = {};

  /** Words that name a shortcut name the one it has now. */
  function rekeyed(text) {
    const moved = new Map(keys.filter(k => k.default && k.keys !== k.default).map(k => [k.default, k.keys || `“${k.title}”`]));
    return text && moved.size ? text.replace(/(?:Ctrl|Alt)\+(?:Shift\+)?(?:[A-Z][a-z]+|[A-Z,])(?![\w+])/g, key => moved.get(key) ?? key) : text;
  }

  function row(item) {
    const own = built(item.id), [title, detail, more] = [item.title, item.detail, item.more].map(rekeyed), id = "s" + nextId++;
    const under = linesOf(item), made = own ? control(item, title) : null;
    const wide = own && item.kind === "wide";
    const says = el("p.detail"), extra = el("p.detail.more", { id, hidden: true }, more);
    // A row that only holds others says nothing of its own: its words cover lines that aren't here.
    const info = own && more ? el("button.info", {
      "aria-label": `More about ${title}`, "aria-expanded": "false", "aria-controls": id, title: more,
      onclick() {
        extra.hidden = !extra.hidden;
        info.setAttribute("aria-expanded", !extra.hidden);
      }
    }, icon("E946")) : null;
    const node = el("div.setting" + (lit === item.id ? ".lit" : ""), { role: "group", "aria-label": title },
      el("div.top", {}, el("span.tile", {}, icon(iconOf(item))),
        el("div.words", {}, el("div.name", {}, el("span", {}, title), info), says, own && more ? extra : null),
        wide ? null : made?.node),
      wide ? el("div.under", {}, made.node) : null, ...(made?.after ?? []));
    node.dataset.id = item.id;
    const inner = under.map(line => {
      const piece = control(line, line.title);
      return { line, piece, node: el("div.line", { title: line.detail }, el("span", {}, line.title), piece.node) };
    });
    const held = el("div.under.lines", {}, ...inner.map(i => i.node));
    node.append(held);
    live.push(() => {
      node.hidden = !applies(item);
      made?.update();
      says.textContent = own ? made.detail?.() ?? detail : "";
      says.hidden = !says.textContent;
      for (const { line, piece, node } of inner) { node.hidden = !applies(line); piece.update(); }
      held.hidden = inner.every(i => i.node.hidden);
    });
    return node;
  }
  const card = nodes => el("div.group", {}, ...nodes);
  const heading = (text, code) => el("h2", {}, icon(code), text);

  function pageBody(name) {
    const mine = items.filter(i => groupOf.get(i.group)?.page === name);
    const parts = [];
    if (name === "about") parts.push(about());
    for (const group of groups.filter(g => g.page === name)) {
      const rows = mine.filter(i => i.group === group.id && !i.adv && drawn(i));
      if (rows.length) parts.push(el("section", {}, heading(group.title, icons[group.id] ?? "E713"), card(rows.map(row))));
    }
    if (name === "keyboard") {
      const single = mine.filter(i => i.find && built(i.id));
      parts.push(el("section", {}, heading("Shortcuts", icons.shortcuts), single.length ? card(single.map(row)) : null, shortcuts()));
    }
    const rare = groups.filter(g => g.page === name).flatMap(g => mine.filter(i => i.group === g.id && i.adv && drawn(i)));
    if (rare.length) {
      const body = card(rare.map(row)), count = el("small");
      body.hidden = !opened.has(name);
      const fold = el("button.advanced", {
        "aria-expanded": opened.has(name),
        onclick() {
          body.hidden = !body.hidden;
          opened[body.hidden ? "delete" : "add"](name);
          fold.setAttribute("aria-expanded", !body.hidden);
        }
      }, icon("E76C"), "Advanced", count);
      live.push(() => { count.textContent = rare.filter(applies).length; });
      parts.push(el("section", {}, fold, body));
    }
    return parts;
  }

  function about() {
    const said = el("p.detail");
    live.push(() => { said.textContent = `version ${state?.platform?.version ?? ""}`; });
    return el("div.about", {}, el("div", {}, el("strong", {}, state?.platform?.name ?? "Drift"), said,
      el("p.detail", {}, "Drift is free software, under the GNU General Public License, version 3 or later. It comes without any warranty. The source is at github.com/iamadarshsomehow/drift-browser."),
      el("p.detail", {}, "Adapted in part from Search by Office Commun, copyright © 2026, under the MIT licence. Drift is a separate project and is not made or endorsed by them."),
      el("p.detail", {}, "Ads are blocked with the lists of uBlock Origin Lite, by Raymond Hill, under GPL-3.0. The full notices are in THIRD-PARTY-NOTICES.md, beside the program.")));
  }

  // ---------- Finding ----------

  const sought = items.map(item => {
    const { title, detail, more } = item, group = groupOf.get(item.group);
    const hay = [title, detail, more, group?.title, pageInfo[group?.page]?.[0]].join(" ").toLowerCase();
    return { item, hay, starts: new Set(hay.split(/[^\p{L}\p{N}]+/u).map(w => w[0])) };
  });
  function hits() {
    const typed = query.toLowerCase().split(/\s+/).filter(Boolean);
    const found = sought.filter(({ item, hay, starts }) => built(item.id) && typed.every(w => w.length === 1 ? starts.has(w) : hay.includes(w))).map(f => f.item);
    // A line whose row was found too is drawn there already; found alone, its row stands for it.
    const rows = found.map(i => i.within ? byId.get(i.within) ?? i : i);
    return [...new Set(rows)].filter(applies);
  }
  function results(found) {
    if (!found.length) return [card([el("p.nothing", {}, "No setting called that. Try other words, like dark, tabs or video")])];
    return groups.filter(g => found.some(i => i.group === g.id)).map(group => {
      const rows = found.filter(i => i.group === group.id);
      return el("section", {}, el("button.goto", {
        title: `Open ${pageInfo[group.page][0]} at ${group.title}`,
        onclick() {
          if (rows[0].adv) opened.add(group.page);
          lit = rows[0].id;
          go(group.page);
          later(() => { lit = null; panel.querySelector(".lit")?.classList.remove("lit"); }, 1400);
        }
      }, icon(icons[group.id] ?? "E713"), `${pageInfo[group.page][0]}  ›  ${group.title}`, icon("E72A")), card(rows.map(row)));
    });
  }

  // ---------- Shortcuts ----------

  const named = { ArrowLeft: "Left", ArrowRight: "Right", ArrowUp: "Up", ArrowDown: "Down", " ": "Space", "=": "+" };
  // What a key types with nothing held, for when Shift is.
  const unshifted = { Minus: "-", Equal: "+", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Backquote: "`" };
  /** The keys held, as src/keys.rs writes them: "Ctrl+Alt+Shift+" and the key. */
  function comboOf(event) {
    if (["Control", "Shift", "Alt", "Meta", "AltGraph", "Dead", "Process", "Unidentified"].includes(event.key)) return null;
    const digit = event.code.match(/^(?:Digit|Numpad)(\d)$/)?.[1];
    let key = digit ?? (event.shiftKey ? unshifted[event.code] : null) ?? named[event.key] ?? event.key;
    if (key.length === 1) key = key.toUpperCase();
    return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && key !== "+" && "Shift", key].filter(Boolean).join("+");
  }
  function refusal(event, combo) {
    if (event.metaKey) return `${state?.platform?.system ?? "Windows"} keeps that one`;
    if (!event.ctrlKey && !event.altKey && !/^F\d+$/.test(event.key)) return "Add Ctrl or Alt";
    if (event.ctrlKey && event.altKey && event.key.length === 1) return "Types a character";
    if (/^Ctrl\+[1-9]$/.test(combo)) return "Picks a tab";
    if (/^Ctrl\+[ACVXYZ]$|Alt\+(Shift\+)?(F4|Space|Tab)$|(Escape|Enter)$/.test(combo)) return "Can't be changed";
    return "";
  }
  const same = (a, b) => (a || "").toLowerCase() === (b || "").toLowerCase();

  let recording = null;
  function keyBox(command) {
    let note = "", taking = null, timer = 0;
    const node = el("button.keybox", { title: "Click, then press the new shortcut. Escape stops" });
    const reset = el("button.remove", { "aria-label": `Reset ${command.title}`, title: `Back to ${command.default || "none"}`, onclick: () => post("bind", { id: command.id, keys: null }) }, icon("E7A7"));
    const now = () => keys.find(k => k.id === command.id) ?? command;
    const listening = () => recording?.node === node;
    function update() {
      const { keys: held } = now();
      node.textContent = taking ? `Used by ${taking.title}: press again` : note || (listening() ? "Type a shortcut" : held || "None");
      node.setAttribute("aria-label", `${command.title}: ${node.textContent}`);
      node.classList.toggle("on", listening());
      node.classList.toggle("own", !same(held, now().default));
      reset.style.visibility = same(held, now().default) ? "hidden" : "";
    }
    function stop() {
      if (!listening()) return;
      recording = null;
      note = "";
      taking = null;
      post("recording", { on: false });
      update();
    }
    function say(text) {
      note = text;
      taking = null;
      clearTimeout(timer);
      timer = later(() => { note = ""; update(); }, 1400);
      update();
    }
    node.onclick = () => {
      if (listening()) return stop();
      recording?.stop();
      recording = { node, stop, take };
      post("recording", { on: true });
      update();
    };
    node.onblur = stop;
    function take(event) {
      const combo = comboOf(event);
      if (!combo) return;
      if (combo === "Escape" || combo === "Tab" || combo === "Shift+Tab") return stop();
      const no = refusal(event, combo);
      if (no) return say(no);
      const owner = keys.find(k => k.id !== command.id && same(k.keys, combo));
      if (owner && taking !== owner) { taking = owner; note = ""; return update(); }
      post("bind", { id: command.id, keys: combo });
      stop();
    }
    live.push(update);
    return el("span.keys", {}, reset, node);
  }
  window.addEventListener("keydown", event => {
    if (!recording) return;
    if (event.key !== "Tab") event.preventDefault();
    event.stopImmediatePropagation();
    if (!event.repeat) recording.take(event);
  }, true);

  function shortcuts() {
    const hunt = el("input", { type: "text", placeholder: "Search commands or keys", "aria-label": "Search commands or keys", spellcheck: false });
    const none = card([el("p.nothing", {}, "No command called that, or on that key")]);
    const kinds = [...new Set(keys.map(k => k.group))].map(kind => {
      const rows = keys.filter(k => k.group === kind).map(command => ({ command, node: el("div.command", {}, el("span", {}, command.title), keyBox(command)) }));
      return { rows, node: el("section.kind", {}, el("h3", {}, kind), card(rows.map(r => r.node))) };
    });
    const all = pill("Reset All to Defaults", () => keys.forEach(k => { if (!same(k.keys, k.default)) post("bind", { id: k.id, keys: null }); }));
    live.push(() => { all.hidden = !!hunt.value || keys.every(k => same(k.keys, k.default)); });
    hunt.oninput = () => {
      const typed = hunt.value.trim().toLowerCase();
      for (const { rows, node } of kinds) {
        for (const r of rows) {
          const now = keys.find(k => k.id === r.command.id)?.keys ?? "";
          r.node.hidden = !`${r.command.title} ${r.command.group}`.toLowerCase().includes(typed) && !now.toLowerCase().includes(typed.replaceAll(" ", ""));
        }
        node.hidden = rows.every(r => r.node.hidden);
      }
      none.hidden = kinds.some(k => !k.node.hidden);
      changed();
    };
    none.hidden = true;
    return el("div.shortcuts", {}, el("label.find.hunt", {}, icon("E721"), hunt), none, ...kinds.map(k => k.node), all);
  }

  // ---------- The panel ----------

  const panel = $("settings");
  const find = el("input", { type: "text", placeholder: "Find a setting", "aria-label": "Find a setting", spellcheck: false });
  const white = el("span.white"), rail = el("div.pages", {}, white);
  const title = el("h1"), body = el("div.body"), scroll = el("div.scroll", { onscroll: () => { if (!query) scrolls[page] = scroll.scrollTop; } }, body);
  const railRows = {};
  pages.forEach((block, i) => {
    if (i) rail.append(el("hr"));
    for (const [name, [text, code]] of Object.entries(block)) {
      const count = el("small");
      railRows[name] = el("button.pagerow", {
        "aria-label": text, onclick: () => go(name), onkeydown: event => arrows(event, Object.values(railRows).filter(n => !n.hidden))
      }, icon(code), el("span", {}, text), count);
      rail.append(railRows[name]);
    }
  });
  const hint = el("kbd", {}, "Ctrl+F");
  panel.append(
    el("div.rail", {}, el("strong", {}, "Settings"), el("label.find", {}, icon("E721"), find, hint), rail),
    el("div.main", {}, el("header", {}, title, el("button.door", { "aria-label": "Close Settings", title: "Done (Esc)", onclick: () => post("settings-close") }, icon("E711"))), scroll));

  const has = name => name === "keyboard" ? keys.length > 0 || items.some(i => groupOf.get(i.group)?.page === name && drawn(i))
    : items.some(i => groupOf.get(i.group)?.page === name && drawn(i));

  function go(name) {
    query = find.value = "";
    page = name;
    render();
    if (lit) panel.querySelector(".lit")?.scrollIntoView({ block: "center" });
  }

  function render() {
    stale = false;
    recording?.stop();
    live = [];
    const searching = !!query.trim(), found = searching ? hits() : [];
    if (!has(page)) page = Object.keys(railRows).find(has) ?? "general";
    let block = 0, before = false;
    for (const node of [...rail.children].slice(1)) {
      if (node.tagName === "HR") { node.hidden = true; if (before) block = node; continue; }
      const name = Object.keys(railRows).find(n => railRows[n] === node);
      const count = found.filter(i => groupOf.get(i.group).page === name).length;
      node.hidden = !has(name);
      if (!node.hidden) { if (block) block.hidden = false; block = 0; before = true; }
      node.toggleAttribute("aria-current", !searching && name === page);
      node.classList.toggle("none", searching && !count);
      node.querySelector("small").textContent = count || "";
      node.setAttribute("aria-label", pageInfo[name][0] + (searching ? `, ${count} found` : ""));
    }
    rail.classList.toggle("searching", searching);
    hint.hidden = !!find.value;
    title.replaceChildren(...searching ? [`Settings matching “${query.trim()}”`] : [icon(pageInfo[page][1]), pageInfo[page][0]]);
    body.replaceChildren(...searching ? results(found) : pageBody(page));
    changed();
    scroll.scrollTop = searching ? 0 : scrolls[page] ?? 0;
    railRows[page].scrollIntoView({ block: "nearest", inline: "nearest" });
    placeWhite();
  }
  /** The white slides to the page's row. */
  function placeWhite() {
    const row = railRows[page];
    Object.assign(white.style, { transform: `translate(${row.offsetLeft}px, ${row.offsetTop}px)`, width: row.offsetWidth + "px", height: row.offsetHeight + "px" });
  }
  new ResizeObserver(placeWhite).observe(rail);

  function changed() {
    if (!visible) { stale = true; return; }
    const now = prefs.implemented.join();
    if (now !== changed.built) { changed.built = now; return render(); }
    live.forEach(update => update());
  }

  let settling = 0;
  find.addEventListener("input", () => {
    clearTimeout(settling);
    settling = later(() => { query = find.value; render(); }, find.value.trim() ? 120 : 0);
  });
  window.addEventListener("keydown", event => {
    if (!visible || field.open || menu || $("ask").open) return;
    if (event.ctrlKey && event.key.toLowerCase() === "f") { find.focus(); find.select(); }
    else if (event.key === "Escape" && (panel.contains(document.activeElement) || document.activeElement === document.body)) {
      if (find.value) { find.value = query = ""; render(); find.focus(); } else post("settings-close");
    }
  });

  return {
    changed,
    focus: () => find.focus(),
    keysChanged() {
      if (visible && page === "keyboard" && !query && body.querySelectorAll(".command").length === keys.length) changed();
      else if (visible) render();
      else stale = true;
    },
    show(on) {
      if (on === visible) return;
      visible = on;
      panel.hidden = !on;
      if (!on) { recording?.stop(); return; }
      if (stale || !live.length) render();
      placeWhite();
      if (document.hasFocus()) find.focus();
    },
    /** The host asks for a page, or for a search, before or after Settings is on screen. */
    open(name, words) {
      if (name && pageInfo[name]) page = name;
      query = find.value = words ?? "";
      stale = true;
      if (visible) render();
      find.focus();
    }
  };
})();
