// What Drift Fortress puts in front of every page that may run scripts, before the page's own. It answers the questions trackers
// tell people apart by with the same words for everyone, or not at all. It runs in frames and, through `Worker` below, in workers.
(function shield(c, world, tools) {
  "use strict";
  // Everything comes from the world this is for, which may be that of a frame the page has just made.
  const G = world || globalThis;
  const { document, location, Date, Intl, Temporal, URL, Blob, ImageData, DOMException, HTMLCanvasElement, OffscreenCanvas } = G;
  const page = typeof document !== "undefined";
  // What is needed later, while the page's scripts run, is taken now: a page can put its own in place of any of these, and would be
  // handed what this hides. For the same reason nothing below that runs later uses `.call`, spread lists, `for of` or methods of lists.
  const T = tools || {
    apply: Reflect.apply, construct: Reflect.construct, define: Reflect.defineProperty, own: Reflect.getOwnPropertyDescriptor, above: Reflect.getPrototypeOf, drop: Reflect.deleteProperty,
    exec: RegExp.prototype.exec, trim: String.prototype.trim, write: JSON.stringify, tongues: Intl.getCanonicalLocales, get: Map.prototype.get, set: Map.prototype.set, delete: Map.prototype.delete,
    step: Symbol.iterator, prim: Symbol.toPrimitive, wait: setTimeout, freeze: Object.freeze, Map, text: `(${shield})`, told: JSON.stringify(c),
    ...(page && {
      root: (() => { let at = G; try { while (at.parent !== at && at.parent.document) at = at.parent; } catch { /* that one is another site's */ } return at; })(),
      owner: Reflect.getOwnPropertyDescriptor(G.Node.prototype, "ownerDocument").get, view: Reflect.getOwnPropertyDescriptor(G.Document.prototype, "defaultView").get, take: G.Element.prototype.remove,
    }),
  };
  const { apply, construct, wait } = T;
  const each = (list, act) => { for (let i = 0; i < list.length; i++) act(list[i]); };
  const define = (on, name, how) => T.define(on, name, { __proto__: null, configurable: true, enumerable: true, ...how });
  // Changes a property where it lives, so that nothing older is left underneath.
  const home = (on, name) => { while (on && !T.own(on, name)) on = T.above(on); return on; };
  const say = (on, name, get) => { const at = on && home(on, name); if (at) define(at, name, { get, set: undefined }); };
  const always = (on, name, value) => say(on, name, () => value);
  const put = (on, name, value) => { if (on && name in on) define(on, name, { value, writable: true, enumerable: false }); };
  const gone = (on, names) => each(names, name => { for (let at; (at = on && home(on, name));) if (!T.drop(at, name)) { define(at, name, { value: undefined }); break; } });
  const wrap = (on, name, make) => { const old = on && on[name]; if (typeof old === "function") put(on, name, make(old)); };
  const of = name => G[name] && G[name].prototype;

  // ---------- The machine ----------
  const N = G.navigator;
  always(N, "hardwareConcurrency", c.cores);
  if (c.platform) always(N, "platform", c.platform);
  always(N, "deviceMemory", 8);
  always(N, "language", "en-US");
  const spoken = T.freeze(["en-US", "en"]);
  always(N, "languages", spoken);
  always(N, "maxTouchPoints", c.touch);
  gone(N, ["connection", "getBattery", "bluetooth", "usb", "serial", "hid", "xr", "gpu", "keyboard", "requestMIDIAccess", "mediaDevices", "getUserMedia",
    "webkitGetUserMedia", "userAgentData", "serviceWorker", "storageBuckets", "webkitTemporaryStorage", "webkitPersistentStorage", "getInstalledRelatedApps",
    "mediaCapabilities", "joinAdInterestGroup", "leaveAdInterestGroup", "updateAdInterestGroups", "runAdAuction", "virtualKeyboard", "devicePosture", "vibrate"]);
  if (N && "getGamepads" in N) put(home(N, "getGamepads"), "getGamepads", function getGamepads() { return []; });
  if (N && N.storage) put(home(N.storage, "estimate"), "estimate", async function estimate() { return { quota: 2 ** 31, usage: 0 }; });
  gone(G, ["RTCPeerConnection", "webkitRTCPeerConnection", "RTCDataChannel", "RTCSessionDescription", "RTCIceCandidate", "RTCRtpSender", "RTCRtpReceiver",
    "OfflineAudioContext", "webkitOfflineAudioContext", "AudioWorklet", "AudioWorkletNode", "ScriptProcessorNode", "SharedWorker", "WebAssembly", "queryLocalFonts", "IdleDetector", "getScreenDetails",
    "EyeDropper", "speechSynthesis", "SpeechSynthesisUtterance", "SpeechRecognition", "webkitSpeechRecognition", "PressureObserver", "NavigatorUAData", "ApplePaySession", "GPU", "GPUAdapter",
    "WebGLRenderingContext", "WebGL2RenderingContext", "VideoFrame", "VideoEncoder", "VideoDecoder", "AudioData", "AudioEncoder", "AudioDecoder", "ImageDecoder", "ImageCapture", "MediaRecorder",
    "MediaStreamTrackProcessor", "MediaStreamTrackGenerator", "Accelerometer", "LinearAccelerationSensor", "GravitySensor", "Gyroscope", "Magnetometer", "AbsoluteOrientationSensor",
    "RelativeOrientationSensor", "AmbientLightSensor", "sharedStorage", "fence"]);
  if (G.chrome) gone(G.chrome, ["webview"]);
  // How much a page may use depends on how much there is.
  gone(G.performance, ["memory", "measureUserAgentSpecificMemory"]);
  gone(G.console, ["memory"]);

  // ---------- The clock: everyone is in Greenwich ----------
  const Old = Date, D = Old.prototype;
  each(["FullYear", "Month", "Date", "Day", "Hours", "Minutes", "Seconds", "Milliseconds"], part => {
    put(D, "get" + part, D["getUTC" + part]);
    put(D, "set" + part, D["setUTC" + part]);
  });
  put(D, "getYear", function getYear() { return this.getUTCFullYear() - 1900; });
  put(D, "getTimezoneOffset", function getTimezoneOffset() { return 0 * this.getTime(); });
  const words = D.toUTCString;
  const day = d => { const all = apply(words, d, []).replace(",", "").split(" "); return `${all[0]} ${all[2]} ${all[1]} ${all[3]}`; };
  const hour = d => `${apply(words, d, []).split(" ")[4]} GMT+0000 (Coordinated Universal Time)`;
  const real = (d, say) => isNaN(d.getTime()) ? "Invalid Date" : say(d);
  put(D, "toDateString", function toDateString() { return real(this, day); });
  put(D, "toTimeString", function toTimeString() { return real(this, hour); });
  put(D, "toString", function toString() { return real(this, d => `${day(d)} ${hour(d)}`); });
  // The language of the machine shows wherever none is asked for, and where one is that the engine doesn't know.
  const speak = tongue => {
    if (tongue === undefined) return "en-US";
    const all = apply(T.tongues, undefined, [tongue]);
    define(all, all.length, { value: "en-US", writable: true });
    return all;
  };
  const zoned = how => { const all = { ...how }; const zone = all.timeZone; define(all, "timeZone", { value: zone === undefined ? "UTC" : `${zone}`, writable: true }); return all; };
  each(["toLocaleString", "toLocaleDateString", "toLocaleTimeString"], name => wrap(D, name, old => function (tongue, how) { return apply(old, this, [speak(tongue), zoned(how)]); }));
  // The engine would read a time without a zone as one of this place. So it is told the zone, instead of being corrected afterwards.
  const stated = /(?:^|[^a-z])(?:Z|UTC?|GMT|[ECMP][SD]T)(?![a-z])|:\d\d(?:\.\d+)?\s*[+-]\d/i, dateOnly = /^(?:\d{4}|[+-]\d{6})(?:-\d\d){0,2}$/, exact = /^(?:\d{4}|[+-]\d{6})(?:-\d\d){0,2}T\d\d:\d\d(?::\d\d(?:[.,]\d+)?)?$/i;
  const parse = Old.parse, utc = Old.UTC, fits = (shape, text) => apply(T.exec, shape, [text]) !== null;
  const read = given => {
    const all = `${given}`;
    if (c.utc) return parse(all);
    // What is in brackets is only for people, and one that is never closed goes on to the end.
    let text = "", deep = 0;
    for (let i = 0; i < all.length; i++) {
      if (all[i] === "(") deep++;
      if (!deep) text += all[i];
      if (all[i] === ")" && deep) deep--;
    }
    text = apply(T.trim, text, []);
    return parse(fits(dateOnly, text) || fits(stated, text) ? text : fits(exact, text) ? `${text}Z` : `${text} UTC`);
  };
  const plain = one => {
    if (one === null || typeof one !== "object" && typeof one !== "function") return one;
    const how = one[T.prim];
    if (how) return apply(how, one, ["default"]);
    const value = one.valueOf();
    return value !== null && typeof value === "object" ? `${one}` : value;
  };
  const New = function Date(...all) {
    if (!new.target) return new New().toString();
    if (all.length > 1) all = [apply(utc, Old, all)];
    else if (all.length) {
      const one = all[0] instanceof Old ? all[0].getTime() : plain(all[0]);
      all = [typeof one === "string" ? read(one) : one];
    }
    return construct(Old, all, new.target);
  };
  define(New, "length", { value: 7, enumerable: false });
  T.define(New, "prototype", { __proto__: null, value: D, writable: false });
  put(D, "constructor", New);
  define(New, "now", { value: Old.now, writable: true, enumerable: false });
  define(New, "UTC", { value: utc, writable: true, enumerable: false });
  define(New, "parse", { value: read, writable: true, enumerable: false });
  put(G, "Date", New);
  each(["DateTimeFormat", "NumberFormat", "Collator", "PluralRules", "RelativeTimeFormat", "ListFormat", "Segmenter", "DurationFormat", "DisplayNames"], name => wrap(Intl, name, old => {
    const made = function (tongue, how) { return construct(old, [speak(tongue), name === "DateTimeFormat" ? zoned(how) : how], new.target || made); };
    define(made, "name", { value: name, enumerable: false });
    T.define(made, "prototype", { __proto__: null, value: old.prototype, writable: false });
    define(made, "supportedLocalesOf", { value: old.supportedLocalesOf, writable: true, enumerable: false });
    put(old.prototype, "constructor", made);
    return made;
  }));
  each(["Number", "BigInt"], name => wrap(of(name), "toLocaleString", old => function toLocaleString(tongue, how) { return apply(old, this, [speak(tongue), how]); }));
  wrap(of("String"), "localeCompare", old => function localeCompare(that, tongue, how) { return apply(old, this, [that, speak(tongue), how]); });
  if (Temporal) {
    put(Temporal.Now, "timeZoneId", function timeZoneId() { return "UTC"; });
    each(["zonedDateTimeISO", "plainDateTimeISO", "plainDateISO", "plainTimeISO"], name => wrap(Temporal.Now, name, old => function (zone = "UTC") { return apply(old, this, [zone]); }));
    wrap(Temporal.Instant && Temporal.Instant.prototype, "toLocaleString", old => function toLocaleString(tongue, how) { return apply(old, this, [speak(tongue), zoned(how)]); });
  }

  // ---------- Pictures: pages may draw, and read back an empty one ----------
  // A little noise is not enough: whoever reads often enough can take it out again.
  const size = n => { n = n < 0 ? -n | 0 : n | 0; return n || 1; };
  const create = page && document.createElement;
  const empty = canvas => {
    const other = page ? apply(create, document, ["canvas"]) : new OffscreenCanvas(1, 1);
    other.width = canvas.width;
    other.height = canvas.height;
    return other;
  };
  each(["HTMLCanvasElement", "OffscreenCanvas"], name => wrap(of(name), "getContext", old => function getContext(kind, how) {
    // Made a word once, so that what is looked at is what the engine gets.
    kind = `${kind}`;
    return kind === "2d" || kind === "bitmaprenderer" ? apply(old, this, [kind, how]) : null;
  }));
  each(["CanvasRenderingContext2D", "OffscreenCanvasRenderingContext2D"], name => put(of(name), "getImageData", function getImageData(x, y, width, height) { return new ImageData(size(width), size(height)); }));
  if (HTMLCanvasElement) {
    // The engine itself may refuse, as it does on Windows, even with an empty one.
    wrap(of("HTMLCanvasElement"), "toDataURL", old => function toDataURL(kind, quality) { try { return apply(old, empty(this), [kind, quality]); } catch { return "data:,"; } });
    wrap(of("HTMLCanvasElement"), "toBlob", old => function toBlob(done, kind, quality) { try { return apply(old, empty(this), [done, kind, quality]); } catch { wait(done, 0, null); } });
    gone(of("HTMLCanvasElement"), ["transferControlToOffscreen", "captureStream", "mozGetAsFile"]);
  }
  gone(of("HTMLMediaElement"), ["captureStream", "webkitCaptureStream"]);
  if (OffscreenCanvas) wrap(of("OffscreenCanvas"), "convertToBlob", old => async function convertToBlob(how) {
    try {
      const other = new OffscreenCanvas(size(this.width), size(this.height));
      return await apply(old, other, [how]);
    } catch { throw new DOMException("Tainted canvases may not be exported.", "SecurityError"); }
  });

  // ---------- Sound: pages may play it, and hear silence ----------
  each([["getFloatFrequencyData", -Infinity], ["getFloatTimeDomainData", 0], ["getByteFrequencyData", 0], ["getByteTimeDomainData", 128]], one => {
    const value = one[1];
    wrap(of("AnalyserNode"), one[0], () => function (all) { for (let i = 0; i < all.length; i++) all[i] = value; });
  });
  const Sound = of("BaseAudioContext") || of("AudioContext");
  gone(Sound, ["audioWorklet", "createScriptProcessor"]);
  gone(of("AudioContext"), ["createMediaStreamDestination", "setSinkId", "sinkId"]);
  always(Sound, "sampleRate", 48000);
  each(["baseLatency", "outputLatency"], name => always(of("AudioContext"), name, 0.01));
  always(of("AudioDestinationNode"), "maxChannelCount", 2);
  always(of("DynamicsCompressorNode"), "reduction", 0);

  if (!page) {
    // A worker's own workers would start without all this.
    gone(G, ["Worker"]);
    if (c.base) {
      const full = url => typeof url === "string" || url instanceof URL ? new URL(url, c.base).href : url;
      wrap(G, "importScripts", old => function importScripts(...all) { for (let i = 0; i < all.length; i++) all[i] = full(all[i]); return apply(old, G, all); });
      wrap(G, "fetch", old => function fetch(what, how) { return apply(old, G, [full(what), how]); });
      wrap(of("XMLHttpRequest"), "open", old => function open(how, url, later = true, name, word) { return apply(old, this, [how, full(url), later, name, word]); });
      say(G, "location", () => new URL(c.base));
    }
    return;
  }

  // ---------- The screen ----------
  const wide = c.screen[0], high = c.screen[1];
  each([["width", wide], ["height", high], ["availWidth", wide], ["availHeight", high - c.bar], ["availLeft", 0], ["availTop", 0], ["colorDepth", 24], ["pixelDepth", 24], ["isExtended", false]], one => always(G.screen, one[0], one[1]));
  always(G, "devicePixelRatio", c.ratio);
  say(G, "outerWidth", () => G.innerWidth);
  say(G, "outerHeight", () => G.innerHeight);
  each(["screenX", "screenY", "screenLeft", "screenTop"], name => always(G, name, 0));
  each([["screenX", "clientX"], ["screenY", "clientY"]], one => { const inside = one[1]; say(of("MouseEvent"), one[0], function () { return this[inside]; }); });
  say(document, "lastModified", () => { const two = n => n < 10 ? `0${n}` : `${n}`, d = new Old(); return `${two(d.getUTCMonth() + 1)}/${two(d.getUTCDate())}/${d.getUTCFullYear()} ${two(d.getUTCHours())}:${two(d.getUTCMinutes())}:${two(d.getUTCSeconds())}`; });
  gone(document, ["browsingTopics", "hasPrivateToken", "requestStorageAccess", "requestStorageAccessFor"]);
  // Drift hears these first, and nobody after it.
  each(["devicemotion", "deviceorientation", "deviceorientationabsolute", "gamepadconnected", "gamepaddisconnected"], name => G.addEventListener(name, e => e.stopImmediatePropagation(), true));

  // ---------- Frames ----------
  // Some engines run nothing at the start of a frame a page makes on the spot, and the page may look into it at once.
  const cover = inner => {
    let its;
    try { its = inner.Date.prototype; } catch { return; /* another site's, which has had all this already */ }
    if (its.getHours === its.getUTCHours) return;
    try { shield(c, inner, T); } catch (e) {
      // Better no frame than one that tells.
      const frame = inner.frameElement;
      if (frame) apply(T.take, frame, []); else inner.close();
      throw e;
    }
  };
  // A page may give `length` another value, so the frames are counted by looking.
  const walk = (at, deep) => { for (let i = 0; i < 1000; i++) { let inner; try { inner = at[i]; } catch { return; } if (!inner) return; cover(inner); if (deep < 50) walk(inner, deep + 1); } };
  const reach = () => walk(T.root, 0);
  // What a page puts into a page of another window of its own, with the means of this one.
  const near = it => { let view; try { view = apply(T.view, it.nodeType === 9 ? it : apply(T.owner, it, []), []); } catch { } if (view && view !== G) { cover(view); walk(view, 0); } };
  // A page could see to it that there is no room left for all this, so there is a look at that before anything new is there.
  const room = deep => deep ? room(deep - 1) + 1 : 0;
  const after = (on, names) => each(names, name => wrap(on, name, old => function (...all) { room(300); const said = apply(old, this, all); reach(); near(this); return said; }));
  after(of("Node"), ["appendChild", "insertBefore", "replaceChild"]);
  each(["Element", "Document", "DocumentFragment", "CharacterData", "ShadowRoot"], kind => after(of(kind), ["append", "prepend", "before", "after", "replaceWith", "replaceChildren", "moveBefore", "insertAdjacentElement", "insertAdjacentHTML", "setHTMLUnsafe", "setHTML"]));
  after(of("Document"), ["write", "writeln", "execCommand"]);
  after(of("Range"), ["insertNode", "surroundContents"]);
  each([["Element", "innerHTML"], ["Element", "outerHTML"], ["ShadowRoot", "innerHTML"], ["HTMLIFrameElement", "src"], ["HTMLIFrameElement", "srcdoc"], ["Document", "body"], ["HTMLTableElement", "caption"], ["HTMLTableElement", "tHead"], ["HTMLTableElement", "tFoot"]], one => {
    const on = of(one[0]), how = on && T.own(on, one[1]);
    if (how && how.set) { const { get, set } = how; define(on, one[1], { get, set(to) { room(300); apply(set, this, [to]); reach(); near(this); } }); }
  });
  each(["HTMLIFrameElement", "HTMLFrameElement", "HTMLObjectElement"], kind => each(["contentWindow", "contentDocument"], name => {
    const on = of(kind), how = on && T.own(on, name), get = how && how.get;
    if (get) define(on, name, { get() { const its = apply(get, this, []); if (its) cover(name === "contentWindow" ? its : its.defaultView); return its; }, set: undefined });
  }));
  wrap(G, "open", old => function open(...all) { room(300); const its = apply(old, G, all); if (its) cover(its); return its; });
  // A frame says it has loaded, and an element of the page's own that it is there, before the page's call that put them there returns.
  const listen = G.EventTarget.prototype.addEventListener;
  apply(listen, document, ["load", reach, true]);
  wrap(of("Element"), "attachShadow", old => function attachShadow(how) { const root = apply(old, this, [how]); apply(listen, root, ["load", reach, true]); return root; });
  wrap(of("CustomElementRegistry"), "define", old => function (name, kind, how) {
    const on = kind && kind.prototype, back = [];
    if (on) each(["connectedCallback", "disconnectedCallback", "adoptedCallback", "attributeChangedCallback", "connectedMoveCallback"], one => {
      const its = on[one], was = T.own(on, one);
      if (typeof its !== "function") return;
      define(on, one, { value: function (...all) { reach(); return apply(its, this, all); }, writable: true });
      define(back, back.length, { value: () => was ? define(on, one, was) : T.drop(on, one) });
    });
    try { return apply(old, this, [name, kind, how]); } finally { each(back, undo => undo()); }
  });
  // Frames in the page as it was sent: this is told before any script after them runs.
  new G.MutationObserver(reach).observe(document, { childList: true, subtree: true });

  // ---------- Workers ----------
  const Bare = G.Worker, make = URL.createObjectURL, free = URL.revokeObjectURL, blobs = new T.Map(), slice = Blob.prototype.slice, length = T.own(Blob.prototype, "size").get;
  if (!Bare) return;
  // The engine asks a list for its parts in a way the page could step into, so this list answers for itself.
  const parcel = text => {
    let given = false;
    const parts = { __proto__: null, next: () => { const done = given; given = true; return { __proto__: null, done, value: done ? undefined : text }; } };
    const list = { __proto__: null, [T.step]: () => parts };
    const at = apply(make, URL, [new Blob(list, { __proto__: null, type: "text/javascript" })]);
    wait(() => apply(free, URL, [at]), 60000);
    return at;
  };
  // A page often lets go of an address the moment its worker is asked for, so what was behind it is kept for a while.
  const names = [];
  put(URL, "createObjectURL", function createObjectURL(it) {
    const url = apply(make, URL, [it]);
    if (it instanceof Blob && it.size < 2 ** 23 && !fits(/^(image|video|audio|font)/, `${it.type}`)) {
      apply(T.set, blobs, [url, it]);
      define(names, names.length, { value: url });
      if (names.length > 24) apply(T.delete, blobs, [names[names.length - 25]]);
    }
    return url;
  });
  const Kept = function Worker(url, how) {
    if (!new.target) throw new TypeError("Failed to construct 'Worker': Please use the 'new' operator");
    const full = new URL(url, document.baseURI), href = `${full.href}`, known = apply(T.get, blobs, [href]), own = !fits(/^(blob|data):/, href);
    if (own && full.origin !== location.origin) throw new DOMException(`Script at '${href}' cannot be accessed from origin '${location.origin}'.`, "SecurityError");
    // The page's own part is a script of its own. In one with this, what it declares would be there before this runs.
    let from = href;
    if (known) { from = apply(make, URL, [apply(slice, known, [0, apply(length, known, []), "text/javascript"])]); wait(() => apply(free, URL, [from]), 60000); }
    const start = `${T.text}({...${T.told},"base":${T.write(own ? href : "")}});\n`, module = !!how && `${how.type}` === "module";
    const at = parcel(module ? `import ${T.write(parcel(start))};import ${T.write(from)};` : `${start}importScripts(${T.write(from)});`);
    return construct(Bare, [at, { type: module ? "module" : "classic", name: how && how.name !== undefined ? `${how.name}` : "" }], new.target);
  };
  T.define(Kept, "prototype", { __proto__: null, value: Bare.prototype, writable: false });
  put(Bare.prototype, "constructor", Kept);
  put(G, "Worker", Kept);
})
