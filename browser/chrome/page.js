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
  const hidStates = []; // [{ device, data: {buttons, axes}, timestamp }]

  function makeButton(b) {
    return Object.create(ButtonProto, {
      pressed: { value: b.pressed, enumerable: true },
      touched: { value: b.touched, enumerable: true },
      value: { value: b.value, enumerable: true },
    });
  }

  function makeGamepad(original, data, timestamp, mode) {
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

  /** Index of this SHIELD among the SHIELDs in the list (pairs it with the n-th HID device). */
  function shieldOrdinal(list, gamepad) {
    let n = 0;
    for (const g of list) {
      if (g === gamepad) return n;
      if (g && core.isShieldGamepadId(g.id) && g.mapping !== 'standard') n++;
    }
    return n;
  }

  function remap(gamepad, list) {
    if (!gamepad || !core.isShieldGamepadId(gamepad.id) || gamepad.mapping === 'standard') return gamepad;
    const hid = hidStates.filter((s) => s.data)[shieldOrdinal(list || [gamepad], gamepad)];
    if (hid && gamepad.connected) return makeGamepad(gamepad, hid.data, hid.timestamp, 'exact');
    noteShieldInUse(gamepad);
    return makeGamepad(gamepad, core.standardFromChrome(gamepad), gamepad.timestamp, 'chrome-layout');
  }

  function getGamepads() {
    const list = originalGetGamepads.call(this);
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
      Object.defineProperty(event, 'gamepad', { value: remap(g, null), configurable: true });
    } catch (_) { /* leave the event as it is */ }
  }
  addEventListener('gamepadconnected', patchEvent, true);
  addEventListener('gamepaddisconnected', patchEvent, true);

  // ---- Exact mode (WebHID) -----------------------------------------------------------------

  /**
   * Whether this frame may use the feature. Embedded frames from other sites usually may not, and
   * then Chrome logs an error for every touch of it, listed under Errors on chrome://extensions.
   */
  function allowed(feature) {
    const policy = document.featurePolicy;
    return policy ? policy.allowsFeature(feature) : window.top === window;
  }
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

  async function attach(device) {
    if (!isShieldDevice(device) || hidStates.some((s) => s.device === device)) return;
    const state = { device, data: null, timestamp: 0 };
    hidStates.push(state);
    device.addEventListener('inputreport', (e) => onInputReport(state, e));
    try {
      if (!device.opened) await device.open();
    } catch (err) {
      hidStates.splice(hidStates.indexOf(state), 1);
      console.info('[NvidiaShieldControllerRemap] exact mapping unavailable:', err && err.message);
    }
  }

  function detach(device) {
    const i = hidStates.findIndex((s) => s.device === device);
    if (i >= 0) hidStates.splice(i, 1);
  }

  if (hid && typeof hid.getDevices === 'function') {
    hid.addEventListener('connect', (e) => attach(e.device));
    hid.addEventListener('disconnect', (e) => detach(e.device));
    hid.getDevices().then((ds) => ds.forEach(attach), () => {});
  }

  async function requestExactMapping() {
    const devices = await hid.requestDevice({ filters: [{ vendorId: core.VENDOR_ID, productId: core.PRODUCT_ID }] });
    for (const d of devices) await attach(d);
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
    if (promptShown || !hid || typeof hid.requestDevice !== 'function' || window.top !== window) return;
    if (location.protocol === 'chrome-extension:') return; // the tester page has its own button
    if (hidStates.length || !gamepad.buttons || !gamepad.buttons.some((b) => b && b.pressed)) return;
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
