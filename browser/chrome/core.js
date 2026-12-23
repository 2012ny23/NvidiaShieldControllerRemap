/*
 * NvidiaShieldControllerRemap for Chrome - decoder and mapping (no browser APIs here).
 *
 * Exact mode (WebHID): decodes the controller's own report 0x01 with the same rules as the
 * NvidiaShieldControllerRemap program (src/core/src/{report,mapping,stick,trigger,dpad}.rs): the verified v4
 * byte layout, default 1800-unit axial stick deadzone with rescaling, linear trigger profile
 * (deadzone 250, full scale 65535), Home = Guide, NVIDIA button = Guide and an extra button.
 * Tested against tests/fixtures/synthetic_capture.txt (browser/chrome/test/core.test.js).
 *
 * Chrome layout (fallback): Chrome on macOS exposes this controller as a "non-standard"
 * gamepad. Its button/axis numbers follow Chrome's macOS HID rules
 * (device/gamepad/gamepad_device_mac.mm): Button-page usage N -> button N-1; Consumer
 * Search (NVIDIA), Home, Back -> the first free button slots in that order (2, 5, 8);
 * X, Y, Z, Rx (LT), Ry (RT), Rz -> axes 0 to 5; hat -> axis 9. The triggers appear again as Brake
 * and Accelerator on axes 6 and 7. Usages per the Linux driver (drivers/hid/hid-nvidia-shield.c),
 * SDL's mapping for this controller on macOS and Chromium's MapperNvShield2017.
 */
(function (root) {
  'use strict';

  const VERSION = '1.1.1';
  const VENDOR_ID = 0x0955;
  const PRODUCT_ID = 0x7214;
  const REPORT_ID_STATE = 0x01;
  const MIN_STATE_REPORT_LEN = 18;
  const RAW_CENTER = 32768;
  const STICK_DEADZONE = 1800;
  const TRIGGER = { deadzone: 250, fullScale: 65535 };
  const PRESSED_THRESHOLD = 30 / 255; // Chrome's GamepadButton::kDefaultButtonPressedThreshold

  // XInput button bits (src/core/src/xbox.rs).
  const XB = Object.freeze({
    DPAD_UP: 0x0001, DPAD_DOWN: 0x0002, DPAD_LEFT: 0x0004, DPAD_RIGHT: 0x0008,
    START: 0x0010, BACK: 0x0020, LEFT_THUMB: 0x0040, RIGHT_THUMB: 0x0080,
    LEFT_SHOULDER: 0x0100, RIGHT_SHOULDER: 0x0200, GUIDE: 0x0400,
    A: 0x1000, B: 0x2000, X: 0x4000, Y: 0x8000,
  });

  // Byte 3 of report 0x01 (src/core/src/mapping.rs MAIN_BUTTONS).
  const MAIN_BUTTONS = [
    [0x01, XB.A], [0x02, XB.B], [0x04, XB.X], [0x08, XB.Y],
    [0x10, XB.LEFT_SHOULDER], [0x20, XB.RIGHT_SHOULDER], [0x40, XB.LEFT_THUMB], [0x80, XB.RIGHT_THUMB],
  ];
  const START_MASK = 0x01; // byte 4
  const BACK_MASK = 0x02; // byte 17
  const HOME_MASK = 0x01; // byte 17
  const NVIDIA_MASK = 0x04; // byte 17

  // W3C "standard" gamepad button order.
  const STANDARD_NAMES = Object.freeze([
    'A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'Back', 'Start', 'L3', 'R3',
    'Up', 'Down', 'Left', 'Right', 'Guide',
  ]);
  const STANDARD_BITS = [
    XB.A, XB.B, XB.X, XB.Y, XB.LEFT_SHOULDER, XB.RIGHT_SHOULDER, null, null, XB.BACK, XB.START,
    XB.LEFT_THUMB, XB.RIGHT_THUMB, XB.DPAD_UP, XB.DPAD_DOWN, XB.DPAD_LEFT, XB.DPAD_RIGHT, XB.GUIDE,
  ];

  const le16 = (b, o) => b[o] | (b[o + 1] << 8);
  const clamp01 = (v) => (v < 0 ? 0 : v > 1 ? 1 : v);

  /** Report 0x01 (report ID included) -> raw fields, or null if not a usable state report. */
  function parseReport(bytes) {
    if (!bytes || bytes.length < MIN_STATE_REPORT_LEN || bytes[0] !== REPORT_ID_STATE) return null;
    return {
      counter: bytes[1], hat: bytes[2], buttonsMain: bytes[3], buttonsStart: bytes[4],
      lt: le16(bytes, 5), rt: le16(bytes, 7),
      lx: le16(bytes, 9), ly: le16(bytes, 11), rx: le16(bytes, 13), ry: le16(bytes, 15),
      buttonsSystem: bytes[17], len: bytes.length,
    };
  }

  /** src/core/src/dpad.rs */
  function hatToBits(hat) {
    switch (hat) {
      case 0: return XB.DPAD_UP;
      case 1: return XB.DPAD_UP | XB.DPAD_RIGHT;
      case 2: return XB.DPAD_RIGHT;
      case 3: return XB.DPAD_DOWN | XB.DPAD_RIGHT;
      case 4: return XB.DPAD_DOWN;
      case 5: return XB.DPAD_DOWN | XB.DPAD_LEFT;
      case 6: return XB.DPAD_LEFT;
      case 7: return XB.DPAD_UP | XB.DPAD_LEFT;
      default: return 0;
    }
  }

  /** src/core/src/stick.rs, axial mode with rescale. d is already oriented (+ = right/up). */
  function axial(d, posExtent, negExtent, dz) {
    const mag = Math.abs(d);
    if (mag <= dz) return 0;
    const positive = d > 0;
    const extent = positive ? posExtent : negExtent;
    const f = clamp01((mag - dz) / Math.max(extent - dz, 1));
    return positive ? Math.round(f * 32767) : -Math.round(f * 32768);
  }

  /** Returns [x, y] in XInput convention (Y up = positive), like stick::process. */
  function processStick(rawX, rawY, deadzone = STICK_DEADZONE) {
    const c = RAW_CENTER;
    const x = axial(rawX - c, Math.max(65535 - c, 1), Math.max(c, 1), deadzone);
    const y = axial(c - rawY, Math.max(c, 1), Math.max(65535 - c, 1), deadzone); // Y inverted
    return [x, y];
  }

  /** src/core/src/trigger.rs, linear profile: 0.0 ... 1.0. */
  function triggerValue(raw) {
    if (raw <= TRIGGER.deadzone) return 0;
    return clamp01((raw - TRIGGER.deadzone) / Math.max(TRIGGER.fullScale - TRIGGER.deadzone, 1));
  }

  /** Raw fields -> XInput-style state, identical to Mapper::map with the default config. */
  function toXInput(raw) {
    let buttons = 0;
    for (const [mask, bit] of MAIN_BUTTONS) if (raw.buttonsMain & mask) buttons |= bit;
    if (raw.buttonsStart & START_MASK) buttons |= XB.START;
    if (raw.buttonsSystem & BACK_MASK) buttons |= XB.BACK;
    if (raw.buttonsSystem & (HOME_MASK | NVIDIA_MASK)) buttons |= XB.GUIDE;
    buttons |= hatToBits(raw.hat);
    const [lx, ly] = processStick(raw.lx, raw.ly);
    const [rx, ry] = processStick(raw.rx, raw.ry);
    const ltValue = triggerValue(raw.lt);
    const rtValue = triggerValue(raw.rt);
    return {
      buttons, lx, ly, rx, ry, ltValue, rtValue,
      leftTrigger: Math.round(ltValue * 255), rightTrigger: Math.round(rtValue * 255),
      home: (raw.buttonsSystem & HOME_MASK) !== 0, nvidia: (raw.buttonsSystem & NVIDIA_MASK) !== 0,
    };
  }

  const axisFromI16 = (v) => (v >= 0 ? v / 32767 : v / 32768);
  const button = (value) => ({ pressed: value > PRESSED_THRESHOLD, touched: value > 0, value });
  const digital = (on) => ({ pressed: on, touched: on, value: on ? 1 : 0 });

  /**
   * XInput-style state -> standard-mapping data: 17 buttons (+ NVIDIA as 18th) and 4 axes. `home` is
   * the Home button alone, because the NVIDIA button is Guide as well.
   */
  function standardFromXInput(s) {
    const buttons = STANDARD_BITS.map((bit, i) => {
      if (i === 6) return button(s.ltValue);
      if (i === 7) return button(s.rtValue);
      return digital((s.buttons & bit) !== 0);
    });
    buttons.push(digital(!!s.nvidia));
    const axes = [axisFromI16(s.lx), -axisFromI16(s.ly) || 0, axisFromI16(s.rx), -axisFromI16(s.ry) || 0];
    return { buttons, axes, home: !!s.home };
  }

  /** Exact mode: report bytes (with report ID) -> standard data, or null. */
  function standardFromReport(bytes) {
    const raw = parseReport(bytes);
    return raw ? standardFromXInput(toXInput(raw)) : null;
  }

  // ---- Chrome layout (fallback) ------------------------------------------------------------

  /** Chrome's DpadFromAxis (device/gamepad/gamepad_standard_mappings.cc). */
  function dpadFromAxis(dir) {
    let up = false, right = false, down = false, left = false;
    if (dir !== 0) {
      up = (dir >= -1 && dir < -0.7) || (dir >= 0.95 && dir <= 1);
      right = dir >= -0.75 && dir < -0.1;
      down = dir >= -0.2 && dir < 0.45;
      left = dir >= 0.4 && dir <= 1;
    }
    return { up, right, down, left };
  }

  /** Same deadzone as exact mode, applied to Chrome's -1...1 stick values. */
  function stickAxisFromChrome(v) {
    if (typeof v !== 'number' || !isFinite(v)) return 0;
    const raw = Math.round(((v + 1) / 2) * 65535); // back to raw units (centre 32767.5)
    const x = axial(raw - RAW_CENTER, Math.max(65535 - RAW_CENTER, 1), Math.max(RAW_CENTER, 1), STICK_DEADZONE);
    return axisFromI16(x);
  }

  function triggerFromChromeAxis(v) {
    // Chrome on macOS leaves an axis at exactly 0 until it first moves. A real trigger position is
    // never exactly 0 (the middle of an even number of steps), so 0 means not touched yet.
    if (typeof v !== 'number' || !isFinite(v) || v === 0) return 0;
    return triggerValue(Math.round(clamp01((v + 1) / 2) * 65535));
  }

  // Chrome macOS indices for 0955:7214 (see header).
  const CHROME = Object.freeze({
    A: 0, B: 1, NVIDIA: 2, X: 3, Y: 4, HOME: 5, LB: 6, RB: 7, BACK: 8, START: 11, L3: 13, R3: 14,
    AXIS_LX: 0, AXIS_LY: 1, AXIS_RX: 2, AXIS_LT: 3, AXIS_RT: 4, AXIS_RY: 5, AXIS_HAT: 9,
  });

  /** Non-standard Chrome gamepad (buttons/axes arrays) -> standard data with v4 meanings. */
  function standardFromChrome(g, opts = {}) {
    const b = (i) => {
      const x = g.buttons && g.buttons[i];
      return x ? (typeof x === 'object' ? !!x.pressed : x > 0.5) : false;
    };
    const a = (i) => (g.axes && typeof g.axes[i] === 'number' ? g.axes[i] : 0);
    const [ltAxis, rtAxis] = opts.swapTriggers ? [CHROME.AXIS_RT, CHROME.AXIS_LT] : [CHROME.AXIS_LT, CHROME.AXIS_RT];
    const pad = dpadFromAxis(a(CHROME.AXIS_HAT));
    const buttons = [
      digital(b(CHROME.A)), digital(b(CHROME.B)), digital(b(CHROME.X)), digital(b(CHROME.Y)),
      digital(b(CHROME.LB)), digital(b(CHROME.RB)),
      button(triggerFromChromeAxis(a(ltAxis))), button(triggerFromChromeAxis(a(rtAxis))),
      digital(b(CHROME.BACK)), digital(b(CHROME.START)), digital(b(CHROME.L3)), digital(b(CHROME.R3)),
      digital(pad.up), digital(pad.down), digital(pad.left), digital(pad.right),
      digital(b(CHROME.HOME) || b(CHROME.NVIDIA)), // Guide
      digital(b(CHROME.NVIDIA)),
    ];
    const axes = [
      stickAxisFromChrome(a(CHROME.AXIS_LX)), stickAxisFromChrome(a(CHROME.AXIS_LY)),
      stickAxisFromChrome(a(CHROME.AXIS_RX)), stickAxisFromChrome(a(CHROME.AXIS_RY)),
    ];
    return { buttons, axes, home: b(CHROME.HOME) };
  }

  // ---- Your own settings (src/core/src/remap.rs, stick curve in stick.rs) ---------------------

  // Button names in the order of the standard data. Targets are the same without 'nvidia', plus 'none'.
  const BUTTON_IDS = Object.freeze([
    'a', 'b', 'x', 'y', 'lb', 'rb', 'lt', 'rt', 'back', 'start', 'l3', 'r3',
    'up', 'down', 'left', 'right', 'home', 'nvidia',
  ]);
  const HOME = 16;
  const NVIDIA = 17;
  const DEFAULT_SETTINGS = Object.freeze({
    remap: Object.freeze({}), layerButton: '', layer: Object.freeze({}),
    turbo: Object.freeze([]), turboRate: 10, curve: 1, swapSticks: false,
  });

  /** Anything -> complete, valid settings. What makes no sense is left out. */
  function cleanSettings(value) {
    const s = value && typeof value === 'object' ? value : {};
    const own = (o, k) => (Object.prototype.hasOwnProperty.call(o, k) ? o[k] : undefined);
    const table = (t) => {
      const out = {};
      for (const id of BUTTON_IDS) {
        const to = t && typeof t === 'object' ? own(t, id) : undefined;
        if (to === 'none' || (to !== 'nvidia' && BUTTON_IDS.includes(to))) out[id] = to;
      }
      return out;
    };
    const number = (v, min, max, normal) => (typeof v === 'number' && v >= min && v <= max ? v : normal);
    return {
      remap: table(s.remap), layerButton: BUTTON_IDS.includes(s.layerButton) ? s.layerButton : '', layer: table(s.layer),
      turbo: Array.isArray(s.turbo) ? BUTTON_IDS.filter((id) => s.turbo.includes(id)) : [],
      turboRate: number(s.turboRate, 1, 20, 10), curve: number(s.curve, 0.1, 10, 1), swapSticks: s.swapSticks === true,
    };
  }

  /**
   * Standard data -> standard data with the user's settings. `held` is an object that the caller
   * keeps for each controller: it remembers since when turbo buttons are held.
   */
  function customize(data, settings, now, held) {
    // A trigger counts as pressed above 30 of 255 in whole steps, as in remap.rs.
    const input = data.buttons.map((b, i) => (i === 6 || i === 7 ? { ...b, pressed: Math.round(b.value * 255) > 30 } : b));
    input[HOME] = digital(data.home);
    const layerButton = BUTTON_IDS.indexOf(settings.layerButton);
    const layerOn = layerButton >= 0 && input[layerButton].pressed;
    const value = new Array(NVIDIA + 1).fill(0);
    BUTTON_IDS.forEach((id, i) => {
      const b = input[i];
      if (settings.turbo.includes(id)) {
        if (!b.pressed) delete held[id];
        else if (held[id] === undefined) held[id] = now;
        else if (Math.floor(((now - held[id]) * settings.turboRate * 2) / 1000) % 2 === 1) return;
      }
      if (i === layerButton) return;
      const target = (layerOn && settings.layer[id]) || settings.remap[id] || id;
      if (target === 'nvidia' && b.pressed) value[HOME] = 1; // not changed: Guide and the extra button
      const to = BUTTON_IDS.indexOf(target); // -1: none
      if (to < 0) return;
      const analog = (i === 6 || i === 7) && (to === 6 || to === 7);
      value[to] = Math.max(value[to], analog ? b.value : b.pressed ? 1 : 0);
    });
    const buttons = value.map((v, i) => (i === 6 || i === 7 ? button(v) : digital(v > 0)));
    const stick = (x, y) => {
      if (settings.curve === 1 || (x === 0 && y === 0)) return [x, y];
      const scale = Math.min(Math.hypot(x, y), 1) ** (settings.curve - 1);
      return [x * scale, y * scale];
    };
    const left = stick(data.axes[0], data.axes[1]);
    const right = stick(data.axes[2], data.axes[3]);
    return { buttons, axes: settings.swapSticks ? [...right, ...left] : [...left, ...right] };
  }

  /** True for the 2017 SHIELD controller as Chrome lists it ("… (Vendor: 0955 Product: 7214)"). */
  function isShieldGamepadId(id) {
    return typeof id === 'string' && /Vendor:\s*0955\s+Product:\s*7214/i.test(id);
  }

  const core = Object.freeze({
    VERSION, VENDOR_ID, PRODUCT_ID, XB, STANDARD_NAMES, PRESSED_THRESHOLD, CHROME,
    parseReport, hatToBits, processStick, triggerValue, toXInput, standardFromXInput,
    standardFromReport, dpadFromAxis, standardFromChrome, isShieldGamepadId,
    BUTTON_IDS, DEFAULT_SETTINGS, cleanSettings, customize,
  });

  if (typeof module === 'object' && module.exports) {
    module.exports = core;
  } else if (!root.__nvidiaShieldControllerRemapCore) {
    Object.defineProperty(root, '__nvidiaShieldControllerRemapCore', { value: core, enumerable: false });
  }
})(typeof globalThis !== 'undefined' ? globalThis : this);
