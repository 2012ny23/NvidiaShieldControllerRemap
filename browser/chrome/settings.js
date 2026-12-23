'use strict';
// Settings page. Stores { settings } in chrome.storage.local; bridge.js hands it to the pages.
const core = globalThis.__nvidiaShieldControllerRemapCore;
const $ = (id) => document.getElementById(id);
const LABELS = {
  a: 'A', b: 'B', x: 'X', y: 'Y', lb: 'LB (left shoulder)', rb: 'RB (right shoulder)', lt: 'LT (left trigger)',
  rt: 'RT (right trigger)', back: 'Back', start: 'Start', l3: 'Left stick click', r3: 'Right stick click',
  up: 'D-pad up', down: 'D-pad down', left: 'D-pad left', right: 'D-pad right', home: 'Home', nvidia: 'NVIDIA button',
};
const TARGETS = core.BUTTON_IDS.filter((id) => id !== 'nvidia');
const label = (id) => (id === 'home' ? 'Xbox button (Home)' : LABELS[id]);

let settings = core.cleanSettings({});
let saving = 0; // own changes that are not stored yet

function options(select, first, ids, name) {
  for (const [value, text] of [...first, ...ids.map((id) => [id, name(id)])]) select.add(new Option(text, value));
}

function save() {
  settings = core.cleanSettings(settings);
  saving++;
  chrome.storage.local.set({ settings }, () => {
    saving--;
    $('saved').textContent = chrome.runtime.lastError ? 'Could not save.' : 'Saved.';
  });
  show();
}

function tableSelect(id, table, sameText) {
  const select = document.createElement('select');
  options(select, [['', sameText], ['none', 'Nothing']], TARGETS.filter((t) => t !== id || table === 'layer'), label);
  select.dataset.table = table;
  select.dataset.id = id;
  select.setAttribute('aria-label', `${LABELS[id]}: ${table === 'remap' ? 'works as' : 'in the second layout'}`);
  select.addEventListener('change', () => {
    if (select.value) settings[table][id] = select.value; else delete settings[table][id];
    save();
  });
  return select;
}

for (const id of core.BUTTON_IDS) {
  const row = $('rows').insertRow();
  row.insertCell().textContent = LABELS[id];
  row.insertCell().append(tableSelect(id, 'remap', id === 'nvidia' ? 'Xbox button (Home)' : 'Itself'));
  const turbo = document.createElement('input');
  turbo.type = 'checkbox';
  turbo.dataset.turbo = id;
  turbo.setAttribute('aria-label', `Turbo for ${LABELS[id]}`);
  turbo.addEventListener('change', () => {
    settings.turbo = settings.turbo.filter((t) => t !== id).concat(turbo.checked ? [id] : []);
    save();
  });
  row.insertCell().append(turbo);
  const layer = row.insertCell();
  layer.className = 'layer';
  layer.append(tableSelect(id, 'layer', 'As usual'));
}
options($('layerButton'), [['', 'Off']], core.BUTTON_IDS, (id) => LABELS[id]);

$('layerButton').addEventListener('change', (e) => { settings.layerButton = e.target.value; save(); });
$('turboRate').addEventListener('input', (e) => { settings.turboRate = Number(e.target.value); save(); });
$('curve').addEventListener('change', (e) => { settings.curve = Number(e.target.value); save(); });
$('swapSticks').addEventListener('change', (e) => { settings.swapSticks = e.target.checked; save(); });
$('reset').addEventListener('click', () => { settings = core.cleanSettings({}); save(); });

function show() {
  document.querySelectorAll('select[data-id]').forEach((s) => {
    s.value = settings[s.dataset.table][s.dataset.id] || '';
    s.classList.toggle('changed', !!s.value);
    if (s.dataset.table === 'layer') s.disabled = s.dataset.id === settings.layerButton;
  });
  document.querySelectorAll('[data-turbo]').forEach((c) => { c.checked = settings.turbo.includes(c.dataset.turbo); });
  document.querySelector('table').classList.toggle('with-layer', !!settings.layerButton);
  $('layername').textContent = settings.layerButton ? LABELS[settings.layerButton] : '';
  $('layerButton').value = settings.layerButton;
  $('turboRate').value = settings.turboRate;
  $('turboRateText').textContent = `${settings.turboRate} per second`;
  $('curve').value = String(settings.curve);
  $('swapSticks').checked = settings.swapSticks;
}

// Another settings page may be open.
chrome.storage.onChanged.addListener((changes, area) => {
  if (area !== 'local' || !changes.settings || saving) return;
  settings = core.cleanSettings(changes.settings.newValue);
  show();
});
chrome.storage.local.get('settings', (r) => { settings = core.cleanSettings(r && r.settings); show(); });
show();
