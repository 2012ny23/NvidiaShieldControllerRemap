/*
 * NvidiaShieldControllerRemap for Chrome - runs inside every web page (MAIN world, document_start).
 *
 * Replaces the NVIDIA SHIELD controller (2017, 0955:7214), which Chrome on macOS lists as a
 * "non-standard" gamepad, with a standard-mapping Xbox-style gamepad in
 * navigator.getGamepads() and in gamepadconnected/gamepaddisconnected events. Nothing is
 * hidden or changed outside the page.
 *
 * Exact mode: if this site has WebHID access to the controller (granted once through the
 * "Use exact mapping" prompt), reports are decoded with the verified v4 byte layout.
 * Otherwise Chrome's own button/axis numbers are translated (see core.js).
 */
(function () {
  'use strict';
  const core = globalThis.__nvidiaShieldControllerRemapCore;
  if (!core || globalThis.__nvidiaShieldControllerRemapPage) return;
  const NavigatorProto = globalThis.Navigator && Navigator.prototype;
  const originalGetGamepads = NavigatorProto && NavigatorProto.getGamepads;
  if (typeof originalGetGamepads !== 'function') return;
  /**
   * Whether this frame may use the feature. Embedded frames from other sites usually may not, and
   * then Chrome logs an error for every touch of it, listed under Errors on chrome://extensions.
   */
  function allowed(feature) {
    const policy = document.featurePolicy;
    return policy ? policy.allowsFeature(feature) : window.top === window;
  }
  // getGamepads() only throws here. Unpatched, Chrome blames the page for that, not this extension.
  if (document.featurePolicy && !allowed('gamepad')) return;
  Object.defineProperty(globalThis, '__nvidiaShieldControllerRemapPage', {
    value: Object.freeze({
      version: core.VERSION,
      rawGamepads: () => originalGetGamepads.call(navigator), // what Chrome itself reports
      exactDevices: () => hidStates.filter((s) => s.data).map((s) => s.device),
    }),
    enumerable: false,
  });

  const VIRTUAL_ID = 'Xbox 360 Controller (STANDARD GAMEPAD Vendor: 045e Product: 028e)';
  const GamepadProto = typeof Gamepad === 'function' ? Gamepad.prototype : Object.prototype;
  const ButtonProto = typeof GamepadButton === 'function' ? GamepadButton.prototype : Object.prototype;
  // The user's settings, sent by bridge.js. A page could send them too, but it can change what it
  // gets from its own getGamepads() anyway.
  let settings = null; // null: nothing changed
  const held = new Map(); // gamepad index -> what core.customize remembers
  // On `performance`, because document.open() removes the listeners of the document and the window.
  performance.addEventListener('nvidiaShieldControllerRemapSettings', (e) => {
    try {
      const s = core.cleanSettings(JSON.parse(e.detail));
      settings = JSON.stringify(s) === JSON.stringify(core.cleanSettings({})) ? null : s;
      held.clear();
    } catch (_) { /* keep what we have */ }
  });

  const hidStates = []; // [{ device, data: {buttons, axes}, timestamp }]

  function makeButton(b) {
    return Object.create(ButtonProto, {
      pressed: { value: b.pressed, enumerable: true },
      touched: { value: b.touched, enumerable: true },
      value: { value: b.value, enumerable: true },
    });
  }

  function makeGamepad(original, data, timestamp, mode) {
    if (settings) {
      const now = performance.now();
      if (!held.has(original.index)) held.set(original.index, {});
      const memory = held.get(original.index);
      data = core.customize(data, settings, now, memory);
      // Games may skip a state with an old timestamp, but turbo changes without new input.
      if (Object.keys(memory).length) timestamp = now;
    }
    return Object.create(GamepadProto, {
      id: { value: VIRTUAL_ID, enumerable: true },
      index: { value: original.index, enumerable: true },
      connected: { value: original.connected, enumerable: true },
      timestamp: { value: timestamp, enumerable: true },
      mapping: { value: 'standard', enumerable: true },
      axes: { value: Object.freeze(data.axes.slice()), enumerable: true },
      buttons: { value: Object.freeze(data.buttons.map(makeButton)), enumerable: true },
      vibrationActuator: { value: null, enumerable: true },
      nvidiaShieldControllerRemap: { value: mode, enumerable: false }, // "exact" | "chrome-layout"
    });
  }

  const isRemappable = (g) => !!g && core.isShieldGamepadId(g.id) && g.mapping !== 'standard';

  function remap(gamepad, list) {
    if (!isRemappable(gamepad)) return gamepad;
    startHid();
    // Chrome does not say which HID device is which gamepad, so exact mode needs one of each.
    const only = !Array.from(list).some((g) => isRemappable(g) && g.index !== gamepad.index);
    const live = hidStates.filter((s) => s.data && s.device.opened);
    if (only && live.length === 1 && gamepad.connected) {
      return makeGamepad(gamepad, live[0].data, live[0].timestamp, 'exact');
    }
    if (only) noteShieldInUse(gamepad);
    return makeGamepad(gamepad, core.standardFromChrome(gamepad), gamepad.timestamp, 'chrome-layout');
  }

  function getGamepads() {
    const list = originalGetGamepads.call(this === undefined ? navigator : this);
    if (!list) return list;
    const out = Array.from(list);
    let changed = false;
    for (let i = 0; i < out.length; i++) {
      const g = out[i];
      if (g && core.isShieldGamepadId(g.id) && g.mapping !== 'standard') {
        out[i] = remap(g, list);
        changed = true;
      }
    }
    return changed ? out : list;
  }
  Object.defineProperty(NavigatorProto, 'getGamepads', {
    value: getGamepads, writable: true, configurable: true, enumerable: false,
  });

  function patchEvent(event) {
    const g = event && event.gamepad;
    if (!g || !core.isShieldGamepadId(g.id) || g.mapping === 'standard') return;
    try {
      Object.defineProperty(event, 'gamepad', { value: remap(g, originalGetGamepads.call(navigator)), configurable: true });
    } catch (_) { /* leave the event as it is */ }
  }
  // document.open() removes the listeners below, so patch the event's own getter too.
  const eventProto = typeof GamepadEvent === 'function' && GamepadEvent.prototype;
  const native = eventProto && Object.getOwnPropertyDescriptor(eventProto, 'gamepad');
  if (native && native.get && native.configurable) {
    Object.defineProperty(eventProto, 'gamepad', {
      ...native,
      get() { const g = native.get.call(this); return isRemappable(g) ? remap(g, originalGetGamepads.call(navigator)) : g; },
    });
  }
  addEventListener('gamepadconnected', patchEvent, true);
  addEventListener('gamepaddisconnected', patchEvent, true);

  // ---- Exact mode (WebHID) -----------------------------------------------------------------

  const hid = allowed('hid') ? globalThis.navigator && navigator.hid : undefined;
  const isShieldDevice = (d) => d && d.vendorId === core.VENDOR_ID && d.productId === core.PRODUCT_ID;

  function onInputReport(state, event) {
    const view = event.data;
    if (!view) return;
    const bytes = new Uint8Array(view.byteLength + 1);
    bytes[0] = event.reportId;
    bytes.set(new Uint8Array(view.buffer, view.byteOffset, view.byteLength), 1);
    const data = core.standardFromReport(bytes);
    if (data) {
      state.data = data;
      state.timestamp = performance.now();
    }
  }

  /** Resolves to the error if the device could not be opened. */
  async function attach(device) {
    if (!isShieldDevice(device)) return undefined;
    const known = hidStates.find((s) => s.device === device);
    if (known && (known.opening || device.opened)) return undefined;
    if (known) detach(device); // access was taken away and given back
    const state = { device, data: null, timestamp: 0, opening: true };
    hidStates.push(state);
    device.addEventListener('inputreport', (e) => onInputReport(state, e));
    try {
      if (!device.opened) await device.open();
      promptShown = true; // this site has access: never ask again on this page
      return undefined;
    } catch (err) {
      const i = hidStates.indexOf(state); // -1 if it was disconnected meanwhile
      if (i >= 0) hidStates.splice(i, 1);
      console.info('[NvidiaShieldControllerRemap] exact mapping unavailable:', err && err.message);
      return err;
    } finally {
      state.opening = false;
    }
  }

  function detach(device) {
    const i = hidStates.findIndex((s) => s.device === device);
    if (i >= 0) hidStates.splice(i, 1);
  }

  // Only once a SHIELD controller is seen: touching WebHID turns off Chrome's instant Back/Forward
  // (back/forward cache) for the page, and this script runs on every page.
  let hidStarted = false;
  let hidReady = false;
  function startHid() {
    if (hidStarted || !hid || typeof hid.getDevices !== 'function') return;
    hidStarted = true;
    hid.addEventListener('connect', (e) => attach(e.device));
    hid.addEventListener('disconnect', (e) => detach(e.device));
    hid.getDevices().then((ds) => ds.forEach(attach), () => {}).then(() => {
      hidReady = true;
      getGamepads.call(navigator); // offers the prompt if a button is already down
    });
  }

  async function requestExactMapping() {
    startHid();
    const devices = await hid.requestDevice({ filters: [{ vendorId: core.VENDOR_ID, productId: core.PRODUCT_ID }] });
    for (const d of devices) {
      const err = await attach(d);
      if (err) throw err;
    }
    return devices.length;
  }
  Object.defineProperty(globalThis, '__nvidiaShieldControllerRemapRequestExact', { // used by the tester page
    value: () => (hid ? requestExactMapping() : Promise.resolve(0)), enumerable: false,
  });

  // ---- "Use exact mapping" prompt ----------------------------------------------------------
  // Shown at most once per page, only in the top frame, only after a SHIELD controller is
  // actually used on a site that has no WebHID access yet. "Not now" is remembered per site.

  const PROMPT_KEY = 'nvidiaShieldControllerRemap.exactPrompt';
  let promptShown = false;

  function promptDismissed() {
    try { return localStorage.getItem(PROMPT_KEY) === 'dismissed'; } catch (_) { return true; }
  }

  function noteShieldInUse(gamepad) {
    if (promptShown || !hidReady || !hid || typeof hid.requestDevice !== 'function' || window.top !== window) return;
    if (location.protocol === 'chrome-extension:') return; // the tester page has its own button
    if (hidStates.length || !gamepad.buttons || !gamepad.buttons.some((b) => b && b.pressed)) return;
    if (document.fullscreenElement) return; // could not be seen or clicked; asks after leaving fullscreen
    if (promptDismissed()) return;
    promptShown = true;
    if (document.body) showPrompt(); else addEventListener('DOMContentLoaded', showPrompt, { once: true });
  }

  const PROMPT_CSS = `
    .card { font: 13px/1.4 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; color: #eef2ef;
            background: #1d2327; border: 1px solid #3a454c; border-radius: 12px; padding: 12px 14px;
            box-shadow: 0 8px 28px rgba(0,0,0,.35); max-width: 320px; }
    b { color: #fff; display: block; margin-bottom: 2px; }
    .row { display: flex; gap: 8px; justify-content: flex-end; margin-top: 10px; }
    button { font: inherit; border-radius: 8px; padding: 6px 12px; cursor: pointer; border: 1px solid #4a565e;
             background: transparent; color: #dfe6e2; }
    button.go { background: #7cc242; border-color: #7cc242; color: #10140f; font-weight: 600; }`;

  // Built with DOM calls and a constructed style sheet, so sites with Trusted Types or a strict
  // style-src policy cannot block it.
  function showPrompt() {
    try { buildPrompt(); } catch (_) { /* never break the game's getGamepads() call */ }
  }

  function buildPrompt() {
    const el = (tag, props, ...kids) => {
      const n = document.createElement(tag);
      Object.assign(n, props);
      n.append(...kids);
      return n;
    };
    const host = el('div');
    host.setAttribute('data-nvidiashieldcontrollerremap', '');
    host.style.cssText = 'all: initial; position: fixed; z-index: 2147483647; right: 16px; bottom: 16px;';
    const shadow = host.attachShadow({ mode: 'open' });
    try {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(PROMPT_CSS);
      shadow.adoptedStyleSheets = [sheet];
    } catch (_) { /* unstyled, still usable */ }
    const no = el('button', { className: 'no', textContent: 'Not now' });
    const go = el('button', { className: 'go', textContent: 'Use exact mapping' });
    shadow.append(el('div', { className: 'card' },
      el('b', { textContent: 'NvidiaShieldControllerRemap' }),
      'Use your SHIELD controller\'s exact button mapping on this site? Chrome will ask you to pick the controller once.',
      el('div', { className: 'row' }, no, go)));
    shadow.firstChild.setAttribute('role', 'dialog');
    shadow.firstChild.setAttribute('aria-label', 'NvidiaShieldControllerRemap');
    const close = () => host.remove();
    no.addEventListener('click', () => {
      try { localStorage.setItem(PROMPT_KEY, 'dismissed'); } catch (_) {}
      close();
    });
    go.addEventListener('click', () => {
      requestExactMapping().catch((err) => console.info('[NvidiaShieldControllerRemap]', err && err.message)).finally(close);
    });
    document.documentElement.appendChild(host);
    setTimeout(close, 20000);
  }
})();
