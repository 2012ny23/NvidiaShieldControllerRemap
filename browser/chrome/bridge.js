'use strict';
// Runs next to page.js, but in the extension's own world, which may read the settings.
(function () {
  function send(settings) {
    // As text: objects do not pass between the two worlds.
    performance.dispatchEvent(new CustomEvent('nvidiaShieldControllerRemapSettings', { detail: JSON.stringify(settings || {}) }));
  }
  // Without storage, such as after the extension was reloaded, the page keeps the settings it has.
  const storage = globalThis.chrome && chrome.storage;
  if (!storage) return;
  storage.local.get('settings', (r) => {
    if (!chrome.runtime.lastError && r && r.settings) send(r.settings);
  });
  storage.onChanged.addListener((changes, area) => {
    if (area === 'local' && changes.settings) send(changes.settings.newValue);
  });
})();
