# Known issues

NvidiaShieldControllerRemap is beta software. This page lists what is broken, limited or unproven.
Evidence for each point is in [docs/test-results.md](docs/test-results.md).

## Does not work

### 1. macOS: no virtual Xbox controller without Apple's entitlement
macOS only lets apps signed with `com.apple.developer.hid.virtual.device` create a virtual
controller. That needs a paid Apple Developer account and Apple's approval. Without it the app
installs, runs and detects the controller, but does not remap it. For web games, use the
[Chrome extension](browser/chrome/README.md).

### 2. macOS: Game Controller framework games ignore virtual controllers
Even an entitled build would not be seen by games that use only Apple's Game Controller framework.

### 3. Safari and Firefox are not covered by the browser extension
It supports Chrome, Edge, Brave and Arc only.

## Not proven yet

### 4. Input from a real controller is unconfirmed on every system
The mapping comes from a written specification and is tested against synthetic reports. A real
controller has been detected over Bluetooth on one Mac, but its button data was never captured.
USB and Bluetooth reports may differ.

### 5. Windows has never been run
The code compiles. The service, ViGEmBus, HidHide and the installer are untested. Create a restore
point first. If the controller stays hidden, see [troubleshooting](docs/troubleshooting.md).

### 6. Chrome extension: LT and RT may be swapped in automatic mode
The trigger order was inferred from Chromium's source. Check it in the extension's tester page.
Exact mode (WebHID) reads the controller directly, but has not been tried on a real Mac either.

### 7. The macOS disk image has never been built
`scripts/build-macos-dmg.sh` and its status and uninstall apps are untested. The `.pkg` script did
work on one Mac, in version 1.0.0.

### 8. SteamOS, RPM and Arch installs are untested
Only the `.deb` has been installed and removed.

## Limitations

- **Windows:** depends on ViGEmBus, which is end-of-life and gets no security fixes. Games see an
  Xbox 360 controller, not Xbox One.
- **Linux:** `pause` keeps the controller reserved. Stop the service to hand it back.
- **Rumble and battery** are experimental and off by default. Rumble is not supported on macOS.
- **Unsigned builds:** Windows and macOS will show security warnings.
- **Only the 2017 SHIELD controller** (0955:7214) is supported, not the 2015 model.

## Help fix these

The most useful thing you can send is the output of `nvidiashieldcontrollerremap diagnose 30` while pressing every
button. Use the [hardware report form](https://github.com/yekkarneil-coder/NvidiaShieldControllerRemap/issues/new/choose).
