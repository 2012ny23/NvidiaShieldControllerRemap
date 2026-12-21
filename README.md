# NvidiaShieldControllerRemap (beta)

[![CI](https://github.com/2012ny23/NvidiaShieldControllerRemap/actions/workflows/ci.yml/badge.svg)](https://github.com/2012ny23/NvidiaShieldControllerRemap/actions/workflows/ci.yml)
![Status: beta](https://img.shields.io/badge/status-beta-orange)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

Use an **NVIDIA SHIELD controller (2017, model P2920)** as an Xbox-style controller. Install it once,
connect the controller, and games see an Xbox 360 controller. No telemetry and no custom kernel
modules.

> [!WARNING]
> **This is beta software.** Nobody has yet confirmed the buttons with a real controller on any
> system. See [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## Download and install

| System | Download | How good is it? | How tested is it? |
|---|---|---|---|
| **Linux: Ubuntu, Debian, Mint** | [**.deb**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/nvidiashieldcontrollerremap_1.0.3_amd64.deb) ([ARM](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/nvidiashieldcontrollerremap_1.0.3_arm64.deb)) | 🟢 Should work fully | Installed, run and removed; simulated controller works through the real Linux kernel |
| **Linux: Fedora, openSUSE** | [**.rpm**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/nvidiashieldcontrollerremap-1.0.3-1.x86_64.rpm) ([ARM](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/nvidiashieldcontrollerremap-1.0.3-1.aarch64.rpm)) | 🟢 Should work fully | Same program; package installed and removed on Fedora only |
| **Linux: Arch, Manjaro** | [**.pkg.tar.zst**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/nvidiashieldcontrollerremap-1.0.3-1-x86_64.pkg.tar.zst) | 🟢 Should work fully | Same program; package installed and removed on Arch |
| **SteamOS (Steam Deck), other Linux** | [**.tar.gz**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/nvidiashieldcontrollerremap-1.0.3-linux-x86_64.tar.gz) | 🟡 Should work | Installed, run and removed on Ubuntu; never on a Steam Deck |
| **Windows 10 / 11** | [**Setup.exe**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/NvidiaShieldControllerRemap-Setup-1.0.3-x64.exe) | 🟡 Should work | Setup, drivers and service run on Windows; no controller tried, not even a simulated one |
| **Browser: Chrome, Edge, Brave, Arc** | [**.zip**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/NvidiaShieldControllerRemap-Chrome-1.0.3.zip) | 🟡 Web games only | Simulated controller works in Chromium; not tried in the other browsers |
| **macOS 11+** | [**.dmg**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.0.3/NvidiaShieldControllerRemap-1.0.3-macOS-Universal.dmg) | 🔴 **Does not remap** | Installs and runs, but Apple blocks the virtual controller. **Use the browser extension instead** |

🟢 all features expected to work, best tested · 🟡 expected to work, with gaps in testing ·
🔴 main feature does not work. "ARM" packages are built but not install-tested.

**Safari** is not supported. **Firefox**'s source code already includes a layout for this controller, so try it
without any download (not tested).

<details><summary><b>Ubuntu, Debian, Mint</b></summary>

In the folder you downloaded to:

```sh
sudo apt install ./nvidiashieldcontrollerremap_1.0.3_amd64.deb
```
Remove: `sudo apt remove nvidiashieldcontrollerremap`
</details>

<details><summary><b>Fedora, openSUSE</b></summary>

```sh
sudo dnf install ./nvidiashieldcontrollerremap-1.0.3-1.x86_64.rpm      # Fedora
sudo zypper install --allow-unsigned-rpm ./nvidiashieldcontrollerremap-1.0.3-1.x86_64.rpm   # openSUSE
```
Remove: `sudo dnf remove nvidiashieldcontrollerremap` (or `zypper remove`)
</details>

<details><summary><b>Arch, Manjaro</b></summary>

```sh
sudo pacman -U ./nvidiashieldcontrollerremap-1.0.3-1-x86_64.pkg.tar.zst
```
Remove: `sudo pacman -R nvidiashieldcontrollerremap`
</details>

<details><summary><b>SteamOS (Steam Deck), other Linux</b></summary>

In Desktop Mode, open Konsole. If you never set a password, run `passwd` first.

```sh
cd ~/Downloads
tar -xzf nvidiashieldcontrollerremap-1.0.3-linux-x86_64.tar.gz
cd nvidiashieldcontrollerremap-1.0.3-linux-x86_64
sudo ./install.sh
```
Remove: `sudo ./install.sh --uninstall`
</details>

<details><summary><b>Windows 10 / 11</b></summary>

1. Create a restore point, since this has not been tried with a real controller.
2. Run the Setup file. It is not signed, so SmartScreen may warn: **More info → Run anyway**.
3. Restart Windows if asked. The first install adds the ViGEmBus and HidHide drivers.

Remove: Settings → Apps. ViGEmBus and HidHide stay, and can be removed there too.
</details>

<details><summary><b>Chrome, Edge, Brave, Arc</b></summary>

1. Unzip the file and keep the folder.
2. Open `chrome://extensions` and turn on **Developer mode**.
3. Click **Load unpacked** and choose the unzipped folder (the one with `manifest.json` in it).
4. Click the extension's icon → **Open controller tester**, and press some buttons.

Remove: click **Remove** on the same page. It is free; no store account is needed.
</details>

<details><summary><b>macOS</b></summary>

Only useful for testing: it detects the controller but cannot remap it ([why](#macos-note)).

1. Open the disk image and double-click **Install NvidiaShieldControllerRemap**.
2. It is not signed by Apple, so macOS blocks it the first time. Open **System Settings →
   Privacy & Security** and click **Open Anyway**.

Remove: **Uninstall NvidiaShieldControllerRemap** in the disk image.
</details>

Then connect the controller by USB or Bluetooth. To check the installed program, run
`nvidiashieldcontrollerremap summary` (with `sudo` on Linux). More: [installation](docs/installation.md),
[troubleshooting](docs/troubleshooting.md), [all files and checksums](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases).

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
applies the v4 mapping. Safari and Firefox are not covered. Details:
[browser/chrome/README.md](browser/chrome/README.md).

## The mapping

The mapping is the "range-fixed v4" mapping from the original specification, which describes it as
hardware-verified. This program has not reconfirmed that on hardware. It is implemented once in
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
  through the real daemon, including rumble) pass in GitHub Actions.
* **Install tests in GitHub Actions**, on every change: the `.deb` and the SteamOS archive (Ubuntu with
  systemd), the Windows Setup with its drivers and service, and the macOS disk image are installed,
  checked and removed. The `.rpm` (Fedora) and Arch package are installed and removed in containers,
  without starting the service. No controller is attached in these tests.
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
