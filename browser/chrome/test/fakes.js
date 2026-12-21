// Test-only: a simulated SHIELD controller for Chromium, installed before NvidiaShieldControllerRemap loads.
// Fakes Chrome's own non-standard gamepad (macOS numbering) and a WebHID device.
(() => {
  const pads = [null, null, null, null];
  const mk = (over = {}) => {
    const buttons = Array.from({ length: 15 }, () => ({ pressed: false, touched: false, value: 0 }));
    const axes = Array.from({ length: 10 }, () => 0);
    axes[3] = -1; axes[4] = -1; axes[9] = 8 * 2 / 7 - 1;
    return Object.assign({ id: 'NVIDIA Controller v01.04 (Vendor: 0955 Product: 7214)', index: 0, connected: true,
      timestamp: 1, mapping: '', axes, buttons }, over);
  };
  Object.defineProperty(Navigator.prototype, 'getGamepads', { value: function getGamepads() { return pads.slice(); }, configurable: true, writable: true });
  class FakeDevice extends EventTarget {
    constructor() { super(); this.vendorId = 0x0955; this.productId = 0x7214; this.productName = 'NVIDIA Controller v01.04'; this.opened = false; }
    async open() { this.opened = true; }
  }
  const device = new FakeDevice();
  let granted = [];
  const hid = new EventTarget();
  hid.getDevices = async () => granted.slice();
  hid.requestDevice = async () => { granted = [device]; return [device]; };
  Object.defineProperty(Navigator.prototype, 'hid', { get: () => hid, configurable: true });
  window.__fake = {
    pads, mk, device,
    grant() { granted = [device]; },
    press(over) { pads[0] = mk(over); },
    report(bytes) { // bytes include the report ID
      const e = new Event('inputreport');
      Object.defineProperties(e, { reportId: { value: bytes[0] }, data: { value: new DataView(Uint8Array.from(bytes.slice(1)).buffer) } });
      device.dispatchEvent(e);
    },
  };
})();
