# Changelog

All versions so far are **beta**; see [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## 1.1.1 – 2026-12-23

Every button, stick, trigger and rumble value was compared with public sources: NVIDIA's Linux driver
and support pages, SDL, Chromium and the captures of the shieldless-controller project. Almost
everything matched.

### Changed
- **2017 controller, Home and NVIDIA button:** they had each other's names. Home did nothing in the program
  and in exact mapping; now both act as the Xbox button. If you changed one of them in the settings of
  1.1.0, check it. `nvidia_button_as_guide = false` leaves only Home. An installed settings file keeps
  the value it has.

### Fixed
- **Windows and Linux program:** a button pressed at the moment the computer wakes up is no longer lost.
- **Chrome extension:** your button settings also work in games that rewrite their page while it loads.
- **Chrome extension:** two open settings pages no longer overwrite each other, and a changed button can be
  itself again in the second layout.
- **`replay`** shows the result with your button settings.
- The example for changing buttons in the installation guide no longer leads to a `duplicate key` error.
- The notes on battery, triggers and the SHIELD remotes in the documents are corrected.

## 1.1.0 – 2026-12-23

Your own button settings, for the Windows and Linux program and for the Chrome extension. The ideas are
common to programs such as reWASD, AntiMicroX and JoyToKey; none of their code was used. Without
settings, everything works as before.

### Added
- **Change buttons:** any button can act as another one, or do nothing. That includes the NVIDIA button.
- **Turbo:** a button presses itself 1 to 20 times a second while you hold it.
- **Second layout:** hold a button of your choice to give the others different functions.
- **Sticks:** swap them, or make them finer or faster near the centre.
- **Chrome extension:** a settings page for all of this (**Change buttons** in its menu). It needs Chrome's
  storage permission to remember them. They stay on your computer.

## 1.0.6 – 2026-12-23

There is no published 1.0.5. Found by testing with simulated controllers and awkward web pages.

### Fixed
- **Chrome extension:** it no longer fills the **Errors** list on `chrome://extensions` on websites whose
  frames may not use controllers or WebHID. Games were not affected.
- **Chrome extension:** Chrome's instant Back and Forward work again on all websites.
- **Chrome extension:** exact mapping survives a quick reconnect, and no button stays pressed when access
  to the controller is lost. With two SHIELD controllers it is not used, because Chrome does not say
  which is which, and the players could be swapped.
- **Chrome extension:** games in more kinds of embedded frames work, and the prompt no longer appears
  unseen behind a fullscreen game.
- **Chrome extension:** the tester says why exact mapping failed, and clears when the controller is gone.
- **Windows:** a controller stayed hidden from every program when it was plugged in while paused, and
  after switching `hide_physical` off.
- **Windows:** one idle program could block **Controller status**.
- **Rumble:** stopping the motors at exit is tried again if it fails.
- **Linux:** without `sudo`, `summary` says so instead of asking whether the service is running.
- **Settings:** `status` and `summary` say when the settings file has a mistake.
- `summary` explains why a connected controller is not used.

### Changed
- New versions are published by themselves when all checks pass.

## 1.0.4 – 2026-12-22

### Added
- **Controller simulator** for developers (`src/sim`, [docs/simulator.md](docs/simulator.md)): plays the
  2015 or 2017 controller, including rumble, battery, touchpad, damaged reports and unplugging. Usable
  from Rust, from Python or any language through JSON, from the command line, and on Linux as a device
  that every program can see. Not part of the installers.

### Changed
- The Linux kernel test uses the simulator and now checks every button, stick, trigger and D-pad
  direction of both controllers, not just A and RT.

### Fixed
Found with the simulator, for both controllers unless noted. None was seen on a real controller.
- **Rumble:** one failed write no longer switches rumble off until the controller is reconnected, or
  leaves the 2015 controller's motors running.
- **Rumble:** very short rumbles were lost while the controller sent no input or the computer was busy.
- **Rumble:** the motors stop when Windows goes to sleep.
- **Rumble:** nothing is sent to the controller any more at exit when rumble is off.
- **Rumble on Linux:** one effect or program that stops no longer stops the others.
- **Settings:** after `reload`, new settings also apply to what is already held, and to running rumble.
- **`auto_center`:** a stick with an off-centre rest position reaches full deflection in every
  direction, and slowly pushing a stick after connecting is no longer taken for its rest position.
- **`rescale = false`:** a stick pushed fully down reaches -32768 instead of -32767.
- **Chrome extension, automatic mode:** LT and RT no longer look half pressed until first used.

Other fixes:
- **Chrome extension:** the tester recognises the 2015 controller, and no longer offers exact mapping
  where it has no effect.
- **openSUSE:** the `.rpm` could not be installed, because it asked for a package that only Fedora has.
- **Linux installer script:** a clear message on systems without systemd.
- **Mac disk image:** the Read Me explains what to do when macOS blocks the installer.
- The published 1.0.3 files were labelled 1.0.0 by mistake. The version now comes from the source, and
  the download links on the front page are updated by the release itself.

## 1.0.3 – 2026-12-21

First public release (beta).

### Added
- **2015 SHIELD controller** (0955:7210, USB): buttons, sticks, triggers and rumble. Never tried with a
  real one. Thanks to Syniurge's ShieldControllerWinDriver and to SDL, whose published facts about
  this controller agree. No code was copied.
- Install tests for every package in CI, and a download table with ratings in the README.
- A front page written for beginners, with steps for each system.
- Windows: Start menu entries **Test my controller** and **Controller status**.

### Changed
- **Renamed** from ShieldAsXbox to **NvidiaShieldControllerRemap**, including the program, service,
  packages, settings folder and extension. An older ShieldAsXbox install is not upgraded: remove
  it first. The original specification and the 1.0.2 test log keep the old name.

### Fixed
- Switching rumble off in the settings while the controller was rumbling left the motors on.
- Chrome extension: the tester said "Not a SHIELD controller" on systems where Chrome supports the
  controller by itself.
- macOS disk image: hiding the uninstaller app's extension broke its code signature.
- Windows Setup hung on new Windows accounts, where HidHide's updater needs a registry key that does
  not exist yet. Setup now creates it.
- CI: find the kernel test programs with newer Cargo versions.
- Kernel test: wait for the correct uhid event when checking rumble.

## 1.0.2 – 2026-11-25

### Added
- **NvidiaShieldControllerRemap for Chrome** (`browser/chrome`): a browser extension for Chrome, Edge, Brave
  and Arc. In every web page, it replaces the SHIELD controller, which Chrome on macOS lists as a
  "non-standard" gamepad, with a standard-mapping Xbox-style gamepad. Nothing outside the browser
  changes, and no driver, hiding or Apple entitlement is needed.
  - Exact mode: with one click per site (WebHID), it decodes report 0x01 with the same rules as
    the program, so the v4 mapping applies.
  - Automatic mode: it translates Chrome's own button and axis numbers, derived from Chromium's
    macOS HID rules and the usages in the Linux driver, to the same v4 meanings (Home → Guide).
  - Controller tester page, popup, and `scripts/build-chrome-extension.sh`.
  - Tests: Node decoder tests against the shared fixture, and a Chromium end-to-end test with a
    simulated controller (36 checks); both are run in CI.

## 1.0.1 – 2026-11-24

### Added
- **macOS disk image:** `scripts/build-macos-dmg.sh` builds everything on a Mac with one command
  and produces a styled disk image with **Install NvidiaShieldControllerRemap**, **Read Me** and **Uninstall
  NvidiaShieldControllerRemap**. The window layout uses `dmgbuild` 1.6.5, pinned by hash.
- **macOS status app:** the installer adds **NvidiaShieldControllerRemap** to Applications. It shows the
  status in plain language and can pause, resume or start the agent and open the logs.
- **macOS uninstaller app** with an administrator prompt; the installer gets a conclusion page.
- `nvidiashieldcontrollerremap summary` (all platforms): the status in plain language.
- CI job that builds the disk image on a macOS runner, installs the package, checks that the agent
  answers, and uninstalls it again.

### Changed
- `status` now lists controllers that are connected but deliberately not used (paused, or no
  virtual controller backend) as "left untouched", instead of "none connected". Read-only
  enumeration; they are never opened.
- macOS virtual pad identity: Xbox 360 wired with **version 0**. On macOS, SDL's Xbox 360 driver
  accepts a non-kext 045e:028e device only with this version, so with 0x0114 SDL games would have
  ignored the pad even in an entitled build.
- macOS: with a provisioning profile, the build reads the team and App ID from the profile, checks
  the entitlement, and signs with `application-identifier` and `team-identifier`.
- macOS pkg: bundles are installed non-relocatable; the build script accepts a relative binary
  path; the agent bundle has an icon.
- Clearer macOS backend message. It no longer claims Steam support, which was not verified.

### Not changed
- On macOS, the virtual controller still requires Apple's `com.apple.developer.hid.virtual.device`
  entitlement (paid Apple Developer Program + Apple's approval). There is no way around this with
  SIP enabled; see docs/installation.md.

## 1.0.0 – 2026-11-24

First release of the cross-platform rewrite. It replaces the Python, PyInstaller and Task
Scheduler implementation.

### Added
- Native Rust implementation: one ~1 MB executable per platform, with no runtime and no DLLs to
  bundle.
- A shared core with the verified v4 mapping, unsigned trigger decoding, configurable deadzones
  (axial or radial, rescaled or hard), trigger profiles (`linear`, `legacy-v4`, `custom` curve),
  and opt-in automatic stick centring.
- A device lifecycle engine shared by all platforms: virtual pad before hiding, neutral state
  before removal, crash containment with back-off, sleep/resume resynchronisation, report-layout
  validation, and several controllers at once.
- **Windows:** a native service (LocalSystem) with SCM recovery actions and a final
  `restore-access` step; HidHide integration over IOCTLs with ownership tracking and the
  self-whitelisting of the exact running path; ViGEmBus via pure-Rust `vigem-client`;
  `CM_Register_Notification` hot-plug; power events; a named-pipe control channel; and an Inno
  Setup installer with pinned, signature-verified dependencies and rollback.
- **Linux:** hidraw input; an xpad-compatible uinput Xbox 360 pad with FF_RUMBLE; a sandboxed
  systemd service running as an unprivileged user; udev rules that reserve the controller for the
  service; `EVIOCGRAB` and an ACL watchdog; DEB, RPM and Arch packages; and a SteamOS installer
  that survives OS updates.
- **macOS:** IOKit input with exclusive access, an IOHIDUserDevice virtual pad (needs Apple's
  entitlement), a LaunchAgent, and a pkg with signing and notarization hooks.
- CLI: `status`, `pause`, `resume`, `reload`, `diagnose`, `replay`, `check-config`, and the
  service-management commands.
- Tests: regression tests from the specification tables, a replay of a synthetic capture against
  an independent Python implementation, lifecycle tests with a simulated backend, and a real-kernel
  uinput test that runs in CI.
- Experimental, opt-in: rumble (Windows, Linux) and battery/charger status.

### Fixed (compared with the previous implementation)
- A fully pressed trigger (raw `0xFFFF`) no longer reads as −1 and releases: the bytes are decoded
  as unsigned.
- HidHide always whitelists the path of the executable that is actually running.
- No separate DLL loading, and no bootloader parent/child process pair.

### Known limitations
- No physical hardware test has been performed; see `docs/test-results.md`.
- macOS needs Apple's `com.apple.developer.hid.virtual.device` entitlement for the virtual
  controller.
- Linux: `pause` does not hand the device nodes back; stop the service for that.
- Windows exposes an Xbox 360 (not Xbox One) controller, because ViGEmBus has no Xbox One target.

### Future work
- System-tray / menu-bar UI.
- Battery level reported to games (needs hardware verification of the battery payload).
- Hardware-verified rumble defaults.
- Windows ARM64 installer (the binary already builds; it needs HidHide's ARM64 MSI).
