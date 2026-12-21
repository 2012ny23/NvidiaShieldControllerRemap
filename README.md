# NvidiaShieldControllerRemap (beta)

[![CI](https://github.com/yekkarneil-coder/NvidiaShieldControllerRemap/actions/workflows/ci.yml/badge.svg)](https://github.com/yekkarneil-coder/NvidiaShieldControllerRemap/actions/workflows/ci.yml)
![Status: beta](https://img.shields.io/badge/status-beta-orange)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

> [!WARNING]
> **This is beta software.** The automated tests pass, but button input has not been confirmed
> with a physical controller on any system, and the Windows version has never been run. On macOS
> the virtual controller does not work without an entitlement from Apple. Read
> [KNOWN_ISSUES.md](KNOWN_ISSUES.md) before installing.

| Part | State |
|---|---|
| Linux / SteamOS | Beta: tested in software, not with a real controller |
| Windows | Experimental: compiles, never run |
| macOS app | Installs, runs and detects the controller; **cannot create the Xbox controller** without Apple's entitlement |
| Chrome extension | Beta: tested in Chromium with a simulated controller, not with a real one |

Use an **NVIDIA SHIELD controller (2017, model P2920, "NVIDIA Controller v01.04")** as an
Xbox-compatible controller on Windows, Linux (including SteamOS) and macOS.

The goal: install once. After that you just connect the controller (USB or Bluetooth). Games see one
Xbox-compatible controller. The physical SHIELD controller is hidden wherever the operating
system allows it. You don't need a terminal, prompts or any manual setup.

NvidiaShieldControllerRemap is a small native Rust program (about 1 MB) that runs as a background service. It uses no
Python, no runtime and no custom kernel modules. It sends no telemetry and makes no network
connections.

---

## Quick start

Ready-made files, once published, are on the
[Releases page](https://github.com/yekkarneil-coder/NvidiaShieldControllerRemap/releases). Until then, build from
source (below). The Chrome extension needs no build: download this repository and load the
`browser/chrome` folder.

| System | Download | Install |
|---|---|---|
| Windows 10/11 x64 | `NvidiaShieldControllerRemap-Setup-<ver>-x64.exe` | Run it. It installs ViGEmBus and HidHide if they are missing, then registers and starts the service. Restart Windows if asked (needed the first time HidHide is installed). |
| Ubuntu / Debian | `nvidiashieldcontrollerremap_<ver>_amd64.deb` (or `arm64`) | `sudo apt install ./nvidiashieldcontrollerremap_<ver>_amd64.deb` |
| Fedora / openSUSE | `nvidiashieldcontrollerremap-<ver>-1.x86_64.rpm` | `sudo dnf install ./nvidiashieldcontrollerremap-<ver>-1.x86_64.rpm` |
| Arch Linux | `nvidiashieldcontrollerremap-<ver>-1-x86_64.pkg.tar.zst` or the `PKGBUILD` | `sudo pacman -U nvidiashieldcontrollerremap-*.pkg.tar.zst` |
| SteamOS (Steam Deck) / other | `nvidiashieldcontrollerremap-<ver>-linux-x86_64.tar.gz` | Desktop Mode → Konsole: extract, then `sudo ./install.sh` |
| macOS 11+ (Apple Silicon & Intel) | `NvidiaShieldControllerRemap-<ver>-macOS-AppleSilicon.dmg` (build it on a Mac with `scripts/build-macos-dmg.sh`) | Open the disk image and double-click **Install NvidiaShieldControllerRemap**, then open **NvidiaShieldControllerRemap** in Applications to see the status. Read the [macOS note](#macos-note) first. |
| Web games in Chrome, Edge, Brave or Arc (macOS) | `NvidiaShieldControllerRemap-Chrome-<ver>.zip` | Unzip, open `chrome://extensions`, turn on Developer mode, **Load unpacked**, pick the folder. See [Web browsers](#web-browsers). |

Then connect the controller. To check what is happening, run `nvidiashieldcontrollerremap status` (or
`nvidiashieldcontrollerremap summary` for plain language; on macOS, open the NvidiaShieldControllerRemap app).

Full instructions: [docs/installation.md](docs/installation.md). Help:
[docs/troubleshooting.md](docs/troubleshooting.md).

## What you get

| | Windows | Linux / SteamOS | macOS |
|---|---|---|---|
| Virtual controller | Xbox 360 controller via **ViGEmBus** (XInput, Windows.Gaming.Input, DirectInput) | Xbox 360 pad via **uinput**, identical to the kernel `xpad` driver (SDL, Steam, Proton/Wine, native games) | HID game pad with the Xbox 360 report layout via **IOHIDUserDevice**, **only with Apple's restricted entitlement** |
| Physical controller hidden | **HidHide** (only the SHIELD controller's own entries; the service whitelists its exact installed path itself) | udev hands the nodes to the service user only, clears joystick classification before `70-uaccess`, plus `EVIOCGRAB` and an ACL watchdog | Exclusive access (`kIOHIDOptionsTypeSeizeDevice`) |
| Starts automatically | Windows service (automatic, crash recovery) | systemd service (sandboxed, unprivileged user) | launchd LaunchAgent (per user, no root); **NvidiaShieldControllerRemap** status app in Applications |
| Hot-plug, reconnect, USB + Bluetooth | ✔ | ✔ | ✔ |
| Sleep / wake recovery | ✔ (service power events) | ✔ | ✔ |
| Several controllers at once | ✔ independent virtual controllers | ✔ | ✔ |
| Rumble | opt-in, experimental | opt-in, experimental | not supported (see protocol notes) |
| Battery level | experimental, status output only | experimental, status output only | — |
| Pause / resume | ✔ (controller returned to apps) | ✔ remapping; returning the controller needs `systemctl stop` | ✔ |
| Settings | `config.toml`: deadzones, trigger profiles and curves, optional auto-centre | same | same |

**Not included (future work):** a system-tray / menu-bar UI (macOS has a simple status app), verified battery reporting to
games, and an Xbox One (rather than Xbox 360) virtual identity on Windows. See
[CHANGELOG.md](CHANGELOG.md).

### Xbox 360 vs Xbox One

On Windows the only signed, redistributable virtual XInput bus is ViGEmBus, and it emulates an
**Xbox 360** controller. It cannot emulate an Xbox One controller. To games using XInput or
Windows.Gaming.Input this makes no practical difference: same buttons, same axes, same two rumble
motors. XInput does not expose Xbox One impulse triggers anyway. NvidiaShieldControllerRemap never presents
itself as Xbox One hardware.

### macOS note

**On a stock Mac, the virtual Xbox controller is off unless the build carries an entitlement that
only Apple can grant.** macOS only lets an app create a virtual HID controller if it is signed
with **`com.apple.developer.hid.virtual.device`**. Getting it requires a paid Apple Developer
Program membership and Apple's approval of a capability request. Running as root does not help:
the kernel checks the entitlement itself (`IOHIDResourceDeviceUserClient::initWithTask` in
Apple's IOHIDFamily source).

* **Without the entitlement** (any build you make yourself without Apple's approval), NvidiaShieldControllerRemap
  lists the SHIELD controller as "connected, left untouched" and does not touch it. Games built on
  SDL 2.26+ support the SHIELD controller directly.
* **With the entitlement**, the virtual pad is built to be accepted by SDL as an Xbox 360
  controller (same identity as Steam's own virtual gamepad on macOS; checked against SDL's source,
  not yet run with an entitled build). macOS marks it as a virtual device, and Apple's Game Controller framework ignores virtual
  devices, so games that use only that framework still won't see it.

Details and the signing steps: [docs/installation.md](docs/installation.md#macos).

### Web browsers

For web games and cloud gaming in the browser, the remap can happen inside the browser. That
needs no driver, no hiding and no Apple approval. Chrome on macOS has no button layout for the
2017 SHIELD controller (it has one on Windows and Linux), so pages get a "non-standard" gamepad.
**NvidiaShieldControllerRemap for Chrome** (`browser/chrome`) replaces it in every page with a standard
Xbox-style gamepad. With one click per site it reads the controller directly (WebHID) and
applies the exact v4 mapping. Safari and Firefox are not covered. Details:
[browser/chrome/README.md](browser/chrome/README.md).

## The mapping

The mapping is the hardware-verified "range-fixed v4" mapping, implemented once in
`src/core` and shared by all platforms:

| Xbox | Source | | Xbox | Source |
|---|---|---|---|---|
| A / B / X / Y | byte 3 bits 0x01/0x02/0x04/0x08 | | Left stick X / Y | bytes 9–10 / 11–12, u16, Y inverted |
| LB / RB | byte 3 0x10 / 0x20 | | Right stick X / Y | bytes 13–14 / 15–16, u16, Y inverted |
| L3 / R3 | byte 3 0x40 / 0x80 | | LT / RT | bytes 5–6 / 7–8, **unsigned** u16 |
| Start | byte 4 0x01 | | D-pad | byte 2 hat (0–7, 128 = neutral) |
| Back | byte 17 0x02 | | Guide | byte 17 0x04 (Home) |

Triggers are decoded as unsigned values, so the old "fully pressed reads as −1 and releases" bug
cannot happen. The default trigger profile uses the full 0–65535 range. The previous parameters
(deadzone 250, full-scale 8000, curve 0.65) are available as `profile = "legacy-v4"`. Full
details: [docs/controller-protocol.md](docs/controller-protocol.md).

## How it was verified

Honest status, see [docs/test-results.md](docs/test-results.md):

* **Automated tests: 125 run and pass** on Linux, both as a normal build and as a static musl
  build. They cover every button, all button pairs, every D-pad direction, both sticks, all
  65 536 trigger values with monotonicity, the 32767/32768 boundary, malformed, truncated and
  random input, report 0x03, and a replay of a synthetic capture whose expected values come from
  an *independent* Python implementation of the spec. The device lifecycle is tested end to end
  against a simulated OS backend: disconnect and reconnect, worker crash and recovery, virtual-pad
  failure, pause, sleep/wake, several controllers, rumble and configuration reload. A script also
  checks the spec's mapping tables against the code: 26/26 entries match.
* **Real-kernel Linux tests** (uinput round-trip; a software SHIELD controller via uhid driven
  through the real daemon) are written and run in CI. They skip themselves here because this
  environment's kernel has neither interface.
* **Windows (x64, ARM64) and macOS (arm64, x86_64):** all code type-checks and lints cleanly
  against the real platform bindings. The Windows executable also links, built with MinGW.
  **Not run** on those systems here; the CI workflows build, test and package natively on each
  OS.
* **Linux packaging:** the `.deb` was installed and purged with real dependencies; the udev rules
  pass `udevadm verify` and the unit passes `systemd-analyze verify`.
* **Input from a physical SHIELD controller is unconfirmed.** On one Mac (Apple M4), version 1.0.0
  installed, ran and detected the controller over Bluetooth, but no button data was captured. The mapping comes from the specification's
  verified tables; the reference bundle (v4 script and raw capture) was not supplied. When
  `tests/fixtures/raw_hid_debug_capture.txt` is added, it is replayed automatically.

## Building from source

```sh
cargo test --workspace            # all tests
cargo build --release -p nvidiashieldcontrollerremap
```

Packaging scripts are in `scripts/`; CI and release workflows are in `.github/workflows/`. See
[docs/architecture.md](docs/architecture.md) for the code layout.

## Documentation

[Known issues](KNOWN_ISSUES.md) · [Installation](docs/installation.md) ·
[Troubleshooting](docs/troubleshooting.md) · [Chrome extension](browser/chrome/README.md) ·
[Architecture](docs/architecture.md) · [Controller protocol](docs/controller-protocol.md) ·
[Test results](docs/test-results.md) · [Dependencies](docs/dependencies.md) ·
[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

## Trademarks

This is an unofficial project, not affiliated with or endorsed by NVIDIA, Microsoft, Apple, Google
or Valve. NVIDIA, SHIELD, Xbox and other names belong to their owners and are used only to
describe compatibility.

## Licence

MIT, see [LICENSE](LICENSE). Bundled and used third-party components, their licences and their
maintenance status are listed in [docs/dependencies.md](docs/dependencies.md).
