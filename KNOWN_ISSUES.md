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
**Home** and the **NVIDIA** button had each other's names up to 1.1.0. Two other projects agree on the
correction in 1.1.1, and both buttons now act as the Xbox button, but it still needs a real controller.

### 5. Windows has never been tried with a controller
Setup, ViGEmBus, HidHide and the service install, start and uninstall in an automatic test. Hiding
the controller, sending buttons to games and the restart after Setup are untested. Create a restore
point first. If the controller stays hidden, see [troubleshooting](docs/troubleshooting.md).

### 6. Chrome extension: LT and RT are unconfirmed in automatic mode
Chromium's source and SDL's mapping for this controller on a Mac agree with the order used here, so
they should be right. Nobody has seen it in Chrome on a Mac. Check it in the extension's tester page.
Exact mode (WebHID) reads the controller directly, but has not been tried on a real Mac either.

### 7. The macOS disk image is only tested automatically
An automatic test builds it, installs it, checks the agent and uninstalls it, since 1.0.6 on an Apple
Silicon Mac and before that on an Intel one. No person has opened the status and uninstall apps.

### 8. Not tried on a Steam Deck or ARM Linux
The SteamOS archive is tested on Ubuntu, and the `.rpm` is only installed and removed on Fedora and
openSUSE, not started. ARM packages are built but never installed.

### 9. The 2015 controller has never been tried
Support for the 2015 SHIELD controller (0955:7210, USB) is based on facts published by SDL and by
Syniurge's ShieldControllerWinDriver. It has only been tested with simulated data.

## Limitations

- **Windows:** depends on ViGEmBus, which is end-of-life and gets no security fixes. Games see an
  Xbox 360 controller, not Xbox One.
- **Linux:** `pause` keeps the controller reserved. Stop the service to hand it back.
- **Rumble and battery** are experimental and off by default. Rumble is not supported on macOS.
- **Unsigned builds:** Windows and macOS will show security warnings.
- **2015 controller:** USB only. The touchpad and the volume buttons are not mapped. On Linux they do
  nothing while the program runs; on Windows the touchpad may still move the mouse pointer.
- **Chrome extension:** for the 2017 controller only. Chrome has a built-in layout for the 2015 one.
- **Other NVIDIA controllers** are not supported. Only 0955:7214 (2017) and 0955:7210 (2015) are.

## Help fix these

The most useful thing you can send is the output of `nvidiashieldcontrollerremap diagnose 30` while pressing every
button ([how to run it](docs/troubleshooting.md)). Use the [hardware report form](https://github.com/2012ny23/NvidiaShieldControllerRemap/issues/new/choose).
