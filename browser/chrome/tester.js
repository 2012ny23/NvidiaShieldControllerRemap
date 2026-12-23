'use strict';
// Controller tester (extension page). page.js is loaded here too, so navigator.getGamepads()
// returns exactly what web pages get.
const core = globalThis.__nvidiaShieldControllerRemapCore;
const page = globalThis.__nvidiaShieldControllerRemapPage;
const $ = (id) => document.getElementById(id);
// Both models. (core.isShieldGamepadId covers only the one that needs remapping.)
const SHIELD_ID = /Vendor:\s*0955\s+Product:\s*721[04]/i;
const NAMES = [...core.STANDARD_NAMES, 'NVIDIA'];

$('buttons').innerHTML = NAMES.map((n, i) => `<div class="btnc" id="b${i}">${n}</div>`).join('');

const lastHid = new Map(); // device -> last report hex
async function watchHid() {
  if (!navigator.hid) { $('exact').disabled = true; $('hidraw').textContent = 'WebHID is not available in this browser.'; return; }
  const devices = await navigator.hid.getDevices();
  for (const d of devices) {
    if (d.vendorId !== core.VENDOR_ID || d.productId !== core.PRODUCT_ID || lastHid.has(d)) continue;
    lastHid.set(d, '');
    d.addEventListener('inputreport', (e) => {
      const bytes = [e.reportId, ...new Uint8Array(e.data.buffer, e.data.byteOffset, e.data.byteLength)];
      lastHid.set(d, `${d.productName} · ${bytes.length} bytes: ` + bytes.map((b) => b.toString(16).padStart(2, '0')).join(' '));
    });
  }
}
$('exact').addEventListener('click', async () => {
  try {
    const n = await globalThis.__nvidiaShieldControllerRemapRequestExact();
    if (!n) $('hidraw').textContent = 'No controller was picked.';
    await watchHid();
  } catch (err) {
    $('hidraw').textContent = 'Could not open the controller: ' + (err && err.message);
  }
});
watchHid();
if (navigator.hid) navigator.hid.addEventListener('connect', watchHid);

chrome.storage.local.get('settings', (r) => {
  $('custom').hidden = JSON.stringify(core.cleanSettings(r && r.settings)) === JSON.stringify(core.cleanSettings({}));
});

const fmt = (v) => (v >= 0 ? ' ' : '') + v.toFixed(2);

function frame() {
  const list = navigator.getGamepads();
  const pads = Array.from(list).filter((x) => x && x.connected);
  const g = pads.find((x) => x.nvidiaShieldControllerRemap || SHIELD_ID.test(x.id)) || pads[0];
  const raw = Array.from(page.rawGamepads()).find((x) => x && (core.isShieldGamepadId(x.id) || SHIELD_ID.test(x.id)));
  if (!g) {
    $('badge').className = 'badge'; $('badge').textContent = 'Waiting';
    $('status').textContent = 'Connect your SHIELD controller and press any button.';
    $('ids').textContent = $('axes').textContent = '';
    document.querySelectorAll('.btnc.on').forEach((el) => el.classList.remove('on'));
    for (const id of ['ls', 'rs']) $(id).style.left = $(id).style.top = '39px';
    for (const id of ['lt', 'rt']) { $(id).style.width = '0'; $(id + 'v').textContent = '0.00'; }
  } else {
    const mode = g.nvidiaShieldControllerRemap;
    // Chrome on Windows and Linux has its own layout for this controller, so page.js leaves it alone.
    // The 2015 controller (7210) has one on every system.
    const builtIn = !mode && g.mapping === 'standard' && SHIELD_ID.test(g.id);
    // Exact mapping does not replace a layout that Chrome already applies.
    $('exact').disabled = !navigator.hid || builtIn;
    $('exact').textContent = builtIn ? 'Exact mapping is not used here' : 'Use exact mapping here';
    $('badge').className = 'badge ' + (mode === 'exact' ? 'exact' : mode || builtIn ? 'chrome' : '');
    $('badge').textContent = mode === 'exact' ? 'Exact mapping' : mode ? 'Chrome layout'
      : builtIn ? 'Chrome\'s own layout' : 'Not a SHIELD controller';
    $('status').textContent = mode === 'exact'
      ? 'Read directly from the controller.'
      : mode ? 'Remapped from Chrome\'s own numbering. If a button is wrong, try exact mapping below.'
        : builtIn ? 'Chrome uses its own layout for your SHIELD controller here. Home and Start may be in the wrong place on the 2017 model.'
        : 'This controller is passed through unchanged.';
    $('ids').textContent = `Games see: ${g.id}` + (raw ? ` · Chrome reports: ${raw.id}` : '');
    g.buttons.forEach((b, i) => { const el = $('b' + i); if (el) el.classList.toggle('on', b.pressed); });
    const place = (el, x, y) => { el.style.left = 39 + x * 39 + 'px'; el.style.top = 39 + y * 39 + 'px'; };
    place($('ls'), g.axes[0] || 0, g.axes[1] || 0);
    place($('rs'), g.axes[2] || 0, g.axes[3] || 0);
    const lt = g.buttons[6] ? g.buttons[6].value : 0, rt = g.buttons[7] ? g.buttons[7].value : 0;
    $('lt').style.width = lt * 100 + '%'; $('rt').style.width = rt * 100 + '%';
    $('ltv').textContent = lt.toFixed(2); $('rtv').textContent = rt.toFixed(2);
    $('axes').textContent = 'axes: ' + g.axes.map(fmt).join('  ');
  }
  if (raw) {
    const pressed = raw.buttons.map((b, i) => (b.pressed ? i : null)).filter((i) => i !== null);
    $('chromeraw').textContent = `buttons pressed: ${pressed.length ? pressed.join(', ') : 'none'} · axes: ` +
      raw.axes.map((v, i) => `${i}:${v.toFixed(2)}`).join('  ');
  } else {
    $('chromeraw').textContent = 'No SHIELD controller yet.';
  }
  const hidText = [...lastHid.values()].filter(Boolean).join('\n');
  if (hidText) $('hidraw').textContent = hidText;
  requestAnimationFrame(frame);
}
requestAnimationFrame(frame);
