'use strict';
// node --test browser/chrome/test/*.test.js
// Checks the extension's decoder against tests/fixtures/synthetic_capture.txt, the same
// independent fixture (written from the specification tables) that the Rust suite checks.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const core = require('../core.js');

const XB = core.XB;
const NAMES = [
  [XB.A, 'A'], [XB.B, 'B'], [XB.X, 'X'], [XB.Y, 'Y'], [XB.LEFT_SHOULDER, 'LB'], [XB.RIGHT_SHOULDER, 'RB'],
  [XB.LEFT_THUMB, 'L3'], [XB.RIGHT_THUMB, 'R3'], [XB.START, 'Start'], [XB.BACK, 'Back'], [XB.GUIDE, 'Guide'],
  [XB.DPAD_UP, 'Up'], [XB.DPAD_DOWN, 'Down'], [XB.DPAD_LEFT, 'Left'], [XB.DPAD_RIGHT, 'Right'],
];
const buttonNames = (bits) => NAMES.filter(([m]) => bits & m).map(([, n]) => n).sort().join('+');

/** Same line formats as src/core/src/replay.rs::parse_capture. */
function parseLine(line) {
  const t = line.trim();
  if (!t || t.startsWith('#')) return null;
  if (/LXraw=|LTraw=|RTraw=/.test(t)) {
    const kv = Object.fromEntries(t.split(/\s+/).map((x) => x.split('=')).filter((x) => x.length === 2));
    const u = (v, d) => (v === undefined ? d : (n => (n >= 0 ? Math.min(n, 65535) : Math.max(0, Math.min(65535, n + 65536))))(parseInt(v, 10)));
    const r = new Uint8Array(18);
    r[0] = 1; r[2] = 128;
    const put = (o, v) => { r[o] = v & 0xff; r[o + 1] = v >> 8; };
    put(5, u(kv.LTraw, 0)); put(7, u(kv.RTraw, 0));
    put(9, u(kv.LXraw, 32768)); put(11, u(kv.LYraw, 32768)); put(13, u(kv.RXraw, 32768)); put(15, u(kv.RYraw, 32768));
    return r;
  }
  const a = t.indexOf('['), b = t.lastIndexOf(']');
  if (a >= 0 && b > a) return Uint8Array.from(t.slice(a + 1, b).split(',').map((x) => parseInt(x.trim(), 10)));
  if (/^([0-9a-f]{2}\s+)+[0-9a-f]{2}$/i.test(t)) return Uint8Array.from(t.split(/\s+/).map((x) => parseInt(x, 16)));
  if (/^([0-9a-f]{2})+$/i.test(t)) return Uint8Array.from(t.match(/../g).map((x) => parseInt(x, 16)));
  throw new Error('unparsed fixture line: ' + t);
}

function check(name, actual, spec, lineNo) {
  const [v, tol] = spec.split('~').map(Number);
  if (tol === undefined) assert.equal(actual, v, `line ${lineNo}: ${name}`);
  else assert.ok(Math.abs(actual - v) <= tol, `line ${lineNo}: ${name}=${actual}, expected ${v}±${tol}`);
}

test('decoder matches the independent fixture (same expectations as the Rust suite)', () => {
  const text = fs.readFileSync(path.join(__dirname, '../../../tests/fixtures/synthetic_capture.txt'), 'utf8');
  let current = core.toXInput(core.parseReport(Uint8Array.from([1, 0, 128, 0, 0, 0, 0, 0, 0, 0, 128, 0, 128, 0, 128, 0, 128, 0])));
  let checked = 0;
  text.split('\n').forEach((line, i) => {
    const lineNo = i + 1;
    if (line.startsWith('#expect ')) {
      for (const field of line.slice(8).trim().split(/\s+/)) {
        const [k, v] = field.split('=');
        if (k === 'buttons') assert.equal(buttonNames(current.buttons), v, `line ${lineNo}: buttons`);
        else if (k === 'lt') check(k, current.leftTrigger, v, lineNo);
        else if (k === 'rt') check(k, current.rightTrigger, v, lineNo);
        else check(k, current[k], v, lineNo);
      }
      checked++;
      return;
    }
    const bytes = parseLine(line);
    if (!bytes) return;
    const raw = core.parseReport(bytes);
    if (raw) current = core.toXInput(raw);
  });
  assert.ok(checked > 60, `expected many checks, got ${checked}`);
});

test('standard mapping: every button lands on its W3C index', () => {
  const report = (b3, b4, b17, hat = 128) =>
    Uint8Array.from([1, 0, hat, b3, b4, 0, 0, 0, 0, 0, 128, 0, 128, 0, 128, 0, 128, b17]);
  const cases = [
    [[0x01, 0, 0], 0], [[0x02, 0, 0], 1], [[0x04, 0, 0], 2], [[0x08, 0, 0], 3],
    [[0x10, 0, 0], 4], [[0x20, 0, 0], 5], [[0, 0, 0x02], 8], [[0, 0x01, 0], 9],
    [[0x40, 0, 0], 10], [[0x80, 0, 0], 11], [[0, 0, 0x04], 16], [[0, 0, 0x01], 17],
  ];
  for (const [[b3, b4, b17], idx] of cases) {
    const s = core.standardFromReport(report(b3, b4, b17));
    const pressed = s.buttons.map((b, i) => (b.pressed ? i : -1)).filter((i) => i >= 0);
    assert.deepEqual(pressed, [idx], `bytes ${b3},${b4},${b17}`);
  }
  const dpad = { 0: [12], 1: [12, 15], 2: [15], 3: [13, 15], 4: [13], 5: [13, 14], 6: [14], 7: [12, 14], 8: [], 128: [] };
  for (const [hat, want] of Object.entries(dpad)) {
    const s = core.standardFromReport(report(0, 0, 0, Number(hat)));
    assert.deepEqual(s.buttons.map((b, i) => (b.pressed ? i : -1)).filter((i) => i >= 0), want, `hat ${hat}`);
  }
  assert.equal(core.standardFromReport(report(0, 0, 0)).buttons.length, 18);
});

test('standard mapping: sticks up = -1, triggers 0..1, unsigned trigger fix', () => {
  const r = new Uint8Array(18);
  r[0] = 1; r[2] = 128;
  const put = (o, v) => { r[o] = v & 0xff; r[o + 1] = v >> 8; };
  put(5, 65535); put(7, 0); put(9, 65535); put(11, 0); put(13, 0); put(15, 65535);
  const s = core.standardFromReport(r);
  assert.deepEqual(s.axes, [1, -1, -1, 1]);
  assert.equal(s.buttons[6].value, 1); assert.equal(s.buttons[6].pressed, true);
  assert.equal(s.buttons[7].value, 0); assert.equal(s.buttons[7].pressed, false);
  put(5, 32768); put(9, 32768); put(11, 32768); put(13, 32768); put(15, 32768);
  const half = core.standardFromReport(r);
  assert.deepEqual(half.axes, [0, 0, 0, 0]);
  assert.ok(Math.abs(half.buttons[6].value - 0.5) < 0.01);
  assert.equal(core.standardFromReport(Uint8Array.from([1, 2, 3])), null, 'truncated report');
  assert.equal(core.standardFromReport(Uint8Array.from([3, ...new Array(20).fill(0)])), null, 'report 0x03 ignored');
});

/** A non-standard gamepad as Chrome on macOS reports it (indices from core.CHROME). */
function chromePad({ buttons = [], axes = {} } = {}) {
  const b = Array.from({ length: 15 }, (_, i) => ({ pressed: buttons.includes(i), value: buttons.includes(i) ? 1 : 0 }));
  const a = Array.from({ length: 10 }, () => 0);
  a[3] = -1; a[4] = -1; a[9] = 8 * 2 / 7 - 1; // triggers released, hat neutral (logical 0..7, null 8)
  Object.assign(a, axes);
  return { id: 'NVIDIA Controller v01.04 (Vendor: 0955 Product: 7214)', mapping: '', buttons: b, axes: a };
}

test('Chrome layout fallback: v4 meanings for Chrome macOS indices', () => {
  const C = core.CHROME;
  const cases = [[C.A, 0], [C.B, 1], [C.X, 2], [C.Y, 3], [C.LB, 4], [C.RB, 5], [C.BACK, 8], [C.START, 9],
    [C.L3, 10], [C.R3, 11], [C.HOME, 16], [C.NVIDIA, 17]];
  for (const [raw, idx] of cases) {
    const s = core.standardFromChrome(chromePad({ buttons: [raw] }));
    assert.deepEqual(s.buttons.map((b, i) => (b.pressed ? i : -1)).filter((i) => i >= 0), [idx], `chrome button ${raw}`);
  }
  const hat = (h) => core.standardFromChrome(chromePad({ axes: { 9: (2 * h) / 7 - 1 } }));
  const dirs = { 0: [12], 1: [12, 15], 2: [15], 3: [13, 15], 4: [13], 5: [13, 14], 6: [14], 7: [12, 14] };
  for (const [h, want] of Object.entries(dirs)) {
    assert.deepEqual(hat(Number(h)).buttons.map((b, i) => (b.pressed ? i : -1)).filter((i) => i >= 0), want, `hat ${h}`);
  }
  const neutral = core.standardFromChrome(chromePad());
  assert.ok(neutral.buttons.every((b) => !b.pressed));
  assert.deepEqual(neutral.axes, [0, 0, 0, 0]);
  const moved = core.standardFromChrome(chromePad({ axes: { 0: 1, 1: -1, 2: -1, 5: 1, 3: 1, 4: 1 / 65535 } }));
  assert.deepEqual(moved.axes, [1, -1, -1, 1]);
  assert.equal(moved.buttons[6].value, 1);
  assert.ok(Math.abs(moved.buttons[7].value - 0.5) < 0.01);
  // Before the first pull of a trigger Chrome reports 0, which must not be a half-pressed trigger.
  const untouched = core.standardFromChrome(chromePad({ buttons: [C.A], axes: { 3: 0, 4: 0 } }));
  assert.deepEqual(untouched.buttons.map((b, i) => (b.touched ? i : -1)).filter((i) => i >= 0), [0]);
  const swapped = core.standardFromChrome(chromePad({ axes: { 3: 1 } }), { swapTriggers: true });
  assert.equal(swapped.buttons[7].value, 1);
  // Small stick noise sits inside the same deadzone as exact mode (1800 raw units).
  assert.deepEqual(core.standardFromChrome(chromePad({ axes: { 0: 0.04, 1: -0.05 } })).axes.slice(0, 2), [0, 0]);
});

test('recognises the 2017 SHIELD controller only', () => {
  assert.ok(core.isShieldGamepadId('NVIDIA Controller v01.04 (Vendor: 0955 Product: 7214)'));
  assert.ok(!core.isShieldGamepadId('NVIDIA Controller (Vendor: 0955 Product: 7210)'));
  assert.ok(!core.isShieldGamepadId('Xbox Wireless Controller (STANDARD GAMEPAD)'));
  assert.ok(!core.isShieldGamepadId(undefined));
});
