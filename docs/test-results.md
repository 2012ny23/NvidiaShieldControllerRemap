# Test results and known limitations

Run on 24 Nov 2026 with Rust 1.97.0 on Linux x86_64 (Ubuntu 24.04 userland). The raw output is in
[`docs/test-run-1.0.2.log`](test-run-1.0.2.log).

## What was tested, and how

There are several kinds of evidence, listed separately on purpose.

### 1. Executed automated tests (Linux x86_64, glibc and static musl)

**151 tests executed and passed. 4 more skip themselves** because something they need is missing
from the environment: the real capture file, `/dev/uinput`, `/dev/uhid` (two tests). Cargo counts those 4
as "passed", so its total reads 155. The 1.0.2 suite also passed as a static musl binary.

| Suite | Tests | Covers |
|---|---|---|
| `src/app` unit tests | 1 | Telling 2015 and 2017 captures apart in `replay` |
| `src/core` unit tests | 60 | Parser offsets and endianness, counter byte ignored, alternate trigger bytes, rejection of empty/truncated/oversized reports, every D-pad value 0–255, stick centre, end-stops, deadzone edges, monotonic sweeps, radial mode, auto-centre, **every trigger value 0–65535** for four profiles (monotonic, released = 0, full = max), the signed 32767/32768 boundary, legacy profile saturation, config defaults/validation/unknown keys, the shipped default file equal to the built-in defaults, command protocol framing (rumble layout as in SDL and the kernel), battery/charger parsing, rumble refresh and rate limiting, HidHide IOCTL codes (checked against the contract header), multi-string round-trip, preserving other applications' entries, inverse mode, cloaking rules, ownership record, log rotation, timestamps, macOS HID descriptor size (exactly 20 bytes), report encoding, **every button and axis of the macOS virtual pad decoded exactly as SDL's Xbox 360 driver does on macOS**, the plain-language `summary` |
| `src/linux` unit tests | 10 | ioctl numbers and struct sizes against the kernel ABI, xpad axis and button conventions, sysfs discovery on a synthetic tree (only 0955:7214 and 0955:7210 claimed; a Logitech receiver and unvalidated NVIDIA IDs are untouched; the udev rules name the same IDs; a `hid-nvidia-shield`-bound device is detected), uevent parsing, sleep detection, the Unix control socket (mode 0660) |
| `tests/parser` | 50 | The specification's tables restated literally: **every button**, **every pair of buttons**, all 256 byte-3 combinations, undocumented bits, counter byte, opt-in NVIDIA button; **all D-pad directions and diagonals**, alternative neutral values, rotation and release; stick axes and bytes, **full deflection in all 8 directions**, 1800-unit deadzone, direction and monotonicity; **LT = bytes 5–6, RT = bytes 7–8 (not swapped)**, released = 0, **65535 = maximum (1000 repetitions, never releases)**, full travel monotonic, 32767/32768 boundary, partial press, independent and simultaneous triggers, smooth release, legacy and custom profiles; **report 0x03 ignored**, unknown report IDs, 50 000 random reports without a panic, wrong-layout detection; **the 2015 layout**: every button bit, D-pad, axis and trigger, lengths, rumble report; **replay of `synthetic_capture.txt`** (62 reports, each followed by an expectation line) |
| `tests/integration` | 18 | The real engine with a simulated OS backend: virtual pad created before hiding; **disconnect** releases every input, then removes the pad (no ghost); **reconnect** gives a fresh pad; **virtual-pad failure never hides** the controller and recovers automatically; a failing backend preflight leaves everything accessible; **a worker crash (panic) is contained**, cleaned up and recovered; **pause/resume**; service stop restores access, OS shutdown keeps persistent hiding; unsupported layout is released and not retried; **several controllers** are independent; **sleep/wake** releases inputs and resynchronises; rumble only when enabled, and motors stop after a crash or when it is switched off; both controller models at once; hiding can be disabled; config reload applies without reconnecting; start paused; **controllers listed as "left untouched" (never opened) while paused or without a virtual-controller backend**, including hot-plug and unplug |
| `src/sim` | 13 | The simulator, and both controllers through the real engine with it: **every button, stick and trigger direction and all 8 D-pad directions**, nothing else moving; reports restated byte by byte from the protocol document; rumble kept running, refreshed and stopped; invalid output reports refused; battery and charger answers decoded; unplug and replug; both controllers at once; pause; cut, lost and unknown reports; repeatable stick noise; scripts and their error messages; the JSON protocol |

The replay fixture's expected values come from `scripts/make_synthetic_capture.py`, an independent
Python implementation of the specification's tables. It also contains the capture line from the original bug report
(`… LTraw=0 RTraw=-1 …`), which now decodes to RT = 255. `scripts/check_mapping_against_spec.py`
mechanically compares the tables in `docs/original-specification.txt` with the Rust mapping, the
generator and the test tables: **all 26 entries match**.

### 2. Real-kernel tests (pass in GitHub Actions)

First passed on 21 Dec 2026 on a GitHub Ubuntu runner, as root. They skip themselves where the
kernel has no uinput or uhid. The controller is simulated, so this is not a real-hardware test.

* `src/linux/tests/uinput_live.rs` creates the virtual pad, checks the evdev identity (045E:028E),
  reads back BTN_A, ABS_X, ABS_Y (xpad sign), ABS_Z and HAT0Y, uploads and plays an FF_RUMBLE
  effect as a game would, checks the effect's auto-stop, and checks the pad is removed when dropped.
* `src/linux/tests/uhid_e2e.rs` connects a **simulated SHIELD controller** (`src/sim`; 0955:7214, then 0955:7210) with uhid
  and runs the real daemon against it through hid-generic and hidraw. It checks that every button, stick,
  trigger and main D-pad direction arrives as the right evdev event with nothing else moving, that game
  rumble runs both motors at the right strength until the game stops it, and that unplugging releases all inputs and removes the pad.

### 3. Build, static and packaging checks

| Check | Result |
|---|---|
| `cargo fmt --check`; `cargo clippy -D warnings` on Linux | clean |
| Windows x64 and ARM64 (MSVC targets): full type-check + clippy `-D warnings` against the real `windows-sys` bindings | clean, 0 warnings. **Not linked, not run** |
| macOS arm64 and x86_64: type-check + clippy `-D warnings` | clean, 0 warnings (arm64 re-checked after the 1.0.1 changes). Linked and run on a real Mac by the user: see section 4 |
| macOS disk image artwork (`scripts/dev/make_macos_art.py`) | generated; the label panel has 4.58:1 contrast against both black and white text (Finder's light- and dark-mode label colours); previewed |
| Read Me and installer pages | both build variants rendered with the build script's own function; no markers left; HTML parses; Read Me screenshotted in light and dark mode |
| `dmgbuild` settings and dependencies | settings file loaded the way `dmgbuild` loads it; `dmgbuild` 1.6.5, `ds_store` 1.3.1, `mac_alias` 2.2.2 parse with the Python 3.9 grammar; SHA-256 pinned |
| `shellcheck` 0.11 on the macOS build, install and uninstall scripts | clean |
| Mutation check: a deliberate type error in Windows-only and macOS-only code makes those checks fail | confirmed (the checks really compile that code) |
| Windows executable **linked** with MinGW (`x86_64-pc-windows-gnu`) | valid PE32+ executable. Runtime test under Wine impossible here (Wine's own `wineboot` aborts in this sandbox) |
| Static Linux binary (`x86_64-unknown-linux-musl`) | links and runs; full test suite passes on it |
| `udevadm verify` (systemd 255) on both rule files | 2/2 pass. **This caught `OPTIONS+="last_rule"` being invalid in current udev; the design was corrected** |
| `systemd-analyze verify` on the unit; `systemd-analyze security` | passes; exposure 2.6 "OK" |
| `.deb`: build, `apt install` with real dependencies, `apt purge` | user created, rules and conffile installed, everything removed on purge |
| `.rpm`: `rpmbuild` | builds; file list and scriptlets inspected (no RPM system available to install on) |
| Root helper `linux-prepare` / `linux-restore` | creates and removes the udev flags; missing tools only produce warnings |
| Spec mapping cross-check | 26/26 |

### 4. Chrome extension (version 1.0.2)

| Check | Result |
|---|---|
| `node --test browser/chrome/test/*.test.js` (Node 22) | 5/5 pass. The JavaScript decoder meets every `#expect` line of `tests/fixtures/synthetic_capture.txt`, the same independent expectations the Rust suite checks (over 60 checks), plus per-button, D-pad, stick, trigger and Chrome-layout tests. Swapping A/B or changing the deadzone in `core.js` makes the tests fail, as it should |
| `browser/chrome/test/e2e_chromium.py`: the unpacked extension in Chromium 153 (Chrome for Testing, Linux, headless), simulated controller | 36/36 checks: injected into pages and iframes before page scripts; every button, the sticks, triggers and D-pad in automatic mode; standard mapping and Xbox identity; `instanceof Gamepad`; other controllers untouched; `gamepadconnected` events patched; the prompt appears, asks for the device and switches to exact mode; exact mode follows the report, not Chrome's numbers; "Not now" remembered; works on a page that enforces Trusted Types and a strict CSP (checked that the page really blocks `innerHTML` and inline styles); about 11 µs per `getGamepads()` call; tester page and popup with no script errors |
| The same end-to-end run on the packaged zip | 36/36 |

Not tested: Chrome on macOS with a real SHIELD controller. The automatic mode's numbering comes
from Chromium's source (`gamepad_device_mac.mm`, the Windows/Linux `MapperNvShield2017`) and the
HID usages in the Linux driver. The one inference is the order of the two triggers (LT = axis 3,
RT = axis 4, descriptor order). The tester page shows Chrome's raw numbers to confirm it. Exact
mode over WebHID has not run on macOS with the real controller either.

### 5. Run on a real Mac by the user (MacBook Air, Apple M4), version 1.0.0

Observed in the Terminal output the user shared:

| Step | Result |
|---|---|
| `cargo build --release` for `aarch64-apple-darwin` and `x86_64-apple-darwin` (Rust 1.100.0) | both built; `lipo` produced a universal binary (`x86_64 arm64`) |
| `scripts/build-macos-pkg.sh` | built and ad-hoc signed the package (it failed first on a path given without `./`; fixed in 1.0.1) |
| `sudo installer -pkg …` | "The install was successful." |
| `launchctl print gui/501/com.nvidiashieldcontrollerremap.agent` | `state = running`, from `/Library/Application Support/NvidiaShieldControllerRemap/…` |
| `nvidiashieldcontrollerremap status` | answered over the control socket: running, virtual controller backend UNAVAILABLE (no entitlement), as expected. It also said "controllers: none connected" while the controller was paired; fixed in 1.0.1 |
| `nvidiashieldcontrollerremap diagnose` | found `NVIDIA Controller v01.04 (Bluetooth)`, VID 0x0955, PID 0x7214, over Bluetooth |

This confirms that the macOS build, package, install, LaunchAgent, control socket and IOKit
detection over Bluetooth work. The button and stick readout from `diagnose` was not captured, so
input decoding on macOS is still unconfirmed.

### 6. Install tests (GitHub Actions, first run 21 Dec 2026)

These run on every change (`.github/workflows/ci.yml`). No controller is attached.

| Package | System | Checked |
|---|---|---|
| `.deb` | Ubuntu with systemd | install, service active and answering, purge |
| SteamOS / generic archive | Ubuntu with systemd | install, service active and answering, uninstall |
| `.rpm` | Fedora container | install, program runs, service user created, remove |
| Arch package | Arch container | build, install, program runs, remove |
| Windows Setup | Windows Server runner | Setup with ViGEmBus and HidHide, service running, virtual controller backend reported "ok", uninstall |
| macOS disk image | Apple Silicon Mac runner (Intel before 1.0.6) | build, signatures, install, agent answering, uninstall |

## Not tested here

* **Input from a physical SHIELD controller** has not been checked, over USB or over Bluetooth.
  The only hardware result is detection over Bluetooth on one Mac (section 5).
* **The reference bundle is not included** (the v4 script, `raw_hid_debug_capture.txt`, the
  previous package). The real capture is replayed automatically once it is placed in
  `tests/fixtures/`. The `legacy-v4` trigger formula and the exact deadzone algorithm were
  reconstructed from the documented parameters, not compared against v4.
* **Windows with a controller.** The install test (section 6) attaches none, so hiding, remapping and
  the restart after Setup are untested.
* **The macOS disk image on Apple Silicon**, and its status and uninstall apps being opened by hand.
* **No entitled macOS build exists**, so the virtual pad has never been created on macOS. Its
  identity and report format were checked against SDL's source and a decoding test only.
* **A real Steam Deck, openSUSE and ARM Linux.**

## Known limitations

* **macOS:** the virtual controller needs Apple's restricted entitlement
  (`com.apple.developer.hid.virtual.device`): a paid Apple Developer Program membership plus
  Apple's approval. Root does not help; the kernel checks it. Without it, NvidiaShieldControllerRemap lists the
  controller and leaves it untouched. With it, macOS still marks the pad as virtual, and Apple's
  Game Controller framework ignores virtual devices, so only SDL/IOKit games can see it. No
  rumble on macOS.
* **Windows:** the virtual device is an Xbox 360 controller (ViGEmBus has no Xbox One target).
  ViGEmBus is end-of-life and will get no security fixes. HidHide must be cloaking-enabled; it is
  not force-enabled when other applications have entries, unless configured to be.
* **Linux:** `pause` stops remapping but keeps the controller's nodes reserved; stop the service to
  hand them back. Hiding a controller from root processes relies on EVIOCGRAB (event nodes only;
  hidraw has no grab). An application that opened the controller's hidraw node before the service
  started keeps that handle until it is restarted.
* **Rumble and battery** are opt-in and experimental. The rumble framing is confirmed by two
  independent drivers, but neither feature has been checked on hardware. The battery payload
  differs between those drivers; both readings are shown in `status` only.
* **USB vs Bluetooth report layouts** have not been compared on hardware. `diagnose` prints the
  report-length histogram, and an alternate trigger source exists (`bytes-19-22`) in case they
  differ.
* **No tray or menu-bar UI** yet. macOS has a simple status app; elsewhere control is via
  `nvidiashieldcontrollerremap summary|status|pause|resume|reload`.

## Suggested hardware acceptance test (about 10 minutes per OS)

1. Install. Connect over USB, then over Bluetooth. `nvidiashieldcontrollerremap status` → `active`,
   `physical hidden: yes`.
2. `nvidiashieldcontrollerremap diagnose 30` with the service paused (Windows/macOS) or stopped (Linux): press
   every button, roll the D-pad, move both sticks to every end-stop, slowly squeeze each trigger
   to the end and hold for 5 s. Check `LTraw`/`RTraw` reach about 65535 and the output stays at
   1.000. Note whether `alt19_22` moves too.
3. A controller tester (joy.cpl, `evtest`, a web gamepad tester): exactly one Xbox controller.
   The SHIELD controller is absent.
4. Unplug and replug, sleep and wake, two controllers at once, `pause`/`resume`.
5. Optional: `rumble.enabled = true`, `reload`, test rumble in a game.
6. Uninstall → the SHIELD controller is visible again in the tester.

Please [open an issue](https://github.com/2012ny23/NvidiaShieldControllerRemap/issues/new/choose) with `nvidiashieldcontrollerremap diagnose` output from a USB and a Bluetooth session. With that, the
remaining "not tested" items can be closed.
