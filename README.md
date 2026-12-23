<p align="center"><img src="docs/images/banner.svg" width="800" alt="A SHIELD controller on the left, an arrow, and an Xbox-style controller on the right: your SHIELD controller becomes what your games see."></p>

# NvidiaShieldControllerRemap (beta)

**Play games with your NVIDIA SHIELD controller. This free program makes it look like an Xbox 360
controller, which most games understand.**

[![CI](https://github.com/2012ny23/NvidiaShieldControllerRemap/actions/workflows/ci.yml/badge.svg)](https://github.com/2012ny23/NvidiaShieldControllerRemap/actions/workflows/ci.yml)
![Status: beta](https://img.shields.io/badge/status-beta-orange)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

> [!WARNING]
> **This is beta software.** Nobody has yet confirmed the buttons with a real controller on any
> system. It may not work for you. See [known issues](KNOWN_ISSUES.md).

**Jump to:** [Download](#download-and-install) · [Windows](#windows-10--11) · [Mac](#mac) ·
[Steam Deck](#steam-deck) · [Linux](#linux) ·
[Chromebook](#chromebook-or-web-games-on-windows-and-linux) · [Does it work?](#how-do-i-know-it-works) ·
[Change buttons](#can-i-change-the-buttons) · [Fix a problem](#it-doesnt-work) · [Remove it](#how-do-i-remove-it)

## Which controller do I have?

Look at how you change the volume on the controller:

| Volume control | Your controller | How to connect it |
|---|---|---|
| A smooth strip that you slide a finger along | **2017** | USB cable or Bluetooth |
| Buttons that you press | **2015** | USB cable only |

On the 2015 controller, the touchpad and the volume buttons do not work in games. Support for it is new and has never been tried with a real controller.

## Download and install

Find your computer in this table and download that one file.

| Your computer | Download this | How good is it? | How tested is it? |
|---|---|---|---|
| **Windows 10 or 11** | [**Setup.exe**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/NvidiaShieldControllerRemap-Setup-1.1.1-x64.exe) | 🟡 Should work | Installs and runs; never tried with any controller |
| **Mac** (games in a browser only) | [**Chrome extension (.zip)**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/NvidiaShieldControllerRemap-Chrome-1.1.1.zip) | 🟡 Web games only | Works with a simulated controller, also on a Mac |
| **Steam Deck** | [**.tar.gz**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap-1.1.1-linux-x86_64.tar.gz) | 🟡 Should work | Works with a simulated controller on Ubuntu; never on a Steam Deck |
| **Linux: Ubuntu, Debian, Mint** | [**.deb**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap_1.1.1_amd64.deb) | 🟢 Should work | Works with a simulated controller on Ubuntu |
| **Linux: Fedora, openSUSE** | [**.rpm**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap-1.1.1-1.x86_64.rpm) | 🟡 Should work | Installed and removed on Fedora and openSUSE; never started there |
| **Linux: Arch, Manjaro** | [**.pkg.tar.zst**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap-1.1.1-1-x86_64.pkg.tar.zst) | 🟡 Should work | Installed and removed on Arch; never started there |
| **Chromebook** | Nothing: [try it in Chrome](#chromebook-or-web-games-on-windows-and-linux) | ⚪ Unknown | Never tried |

🟢 Best tested. 🟡 More gaps in testing or features. None has been confirmed with a real controller.

### Windows 10 / 11

1. Recommended: click Start, type **Create a restore point**, open it and click **Create**. This lets
   you undo the installation if something goes wrong. If that button is grey, click **Configure**, choose
   **Turn on system protection**, click **OK** and try again.
2. Download [**Setup.exe**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/NvidiaShieldControllerRemap-Setup-1.1.1-x64.exe) and double-click it. If your
   browser warns about the file, choose **Keep**.
3. Windows may show a blue "Windows protected your PC" window, because the file is not signed. Click
   **More info**, then **Run anyway**.
4. Click **Yes** when Windows asks for permission, then follow the steps in the Setup window. It also
   installs two drivers that this program needs, ViGEmBus and HidHide.
5. When Setup asks to restart your computer, choose **Yes**. Without the restart, games may see two
   controllers.
6. [Connect your controller](#connect-your-controller).

### Mac

**2017 controller:** use the browser extension. It works in web games and in cloud gaming sites that
support controllers, not in games installed on your Mac.

1. Download the [**Chrome extension**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/NvidiaShieldControllerRemap-Chrome-1.1.1.zip). If you see a
   .zip file in Downloads, double-click it to get a folder. Keep that folder: the extension stops
   working if you delete it.
2. Open Chrome, type `chrome://extensions` in the address bar and press Return.
3. Turn on **Developer mode** in the top right corner.
4. Click **Load unpacked** and choose the folder. If Chrome says "Manifest file is missing", you picked
   the wrong folder: choose the one that has `manifest.json` directly inside.
5. [Connect your controller](#connect-your-controller), open your game and press any button. If the
   game was already open, reload its page.
6. On each new site, click **Use exact mapping** when it appears (it closes after 20 seconds) and choose
   *NVIDIA Controller v01.04*. Without it, the left and right triggers may be swapped.

**To update:** remove the old extension on `chrome://extensions`, then repeat these steps with the new file.

It should also work in Edge, Brave and Arc, but has not been tried there. Safari is not supported.

**2015 controller:** you don't need a download for web games. Chrome has a built-in layout for
this controller (not tested).

> [!NOTE]
> 🔴 There is also a Mac app, but it **does not remap the controller**, because Apple blocks it. It is only useful for testing.
> [Why, and how to install it](docs/installation.md#macos).

### Chromebook, or web games on Windows and Linux

Try the controller in Chrome first, without installing anything. Chrome already has a button layout
for it on Windows and Linux, but on the 2017 controller the Start button may not work. A Chromebook may
work the same way. Nobody has checked any of this with a real controller.

### Steam Deck

1. Hold the power button and choose **Switch to Desktop**.
2. Download the [**.tar.gz file**](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap-1.1.1-linux-x86_64.tar.gz).
3. Open **Konsole** from the application menu. If you never set a password on your Deck, type
   `passwd`, press Enter and choose one. Nothing appears on the screen while you type a password.
4. Copy these lines, right-click in Konsole, choose **Paste** and press Enter:

   ```sh
   cd ~/Downloads
   tar -xzf nvidiashieldcontrollerremap-1.1.1-linux-x86_64.tar.gz
   cd nvidiashieldcontrollerremap-1.1.1-linux-x86_64
   sudo ./install.sh
   ```
5. [Connect your controller](#connect-your-controller) and go back to Gaming Mode.

Keep the folder, because you need it to remove the program. If a SteamOS update makes the program
disappear, run the lines above again.

### Linux

1. Download the file for your system from the [table](#download-and-install).
2. Open a terminal and type `cd ~/Downloads`.
3. Copy only the line for your system, right-click in the terminal, choose **Paste**, press Enter and
   type your password. Nothing appears on the screen while you type it.

   Ubuntu, Debian, Mint:
   ```sh
   sudo apt install ./nvidiashieldcontrollerremap_1.1.1_amd64.deb
   ```
   Fedora:
   ```sh
   sudo dnf install ./nvidiashieldcontrollerremap-1.1.1-1.x86_64.rpm
   ```
   openSUSE:
   ```sh
   sudo zypper install --allow-unsigned-rpm ./nvidiashieldcontrollerremap-1.1.1-1.x86_64.rpm
   ```
   Arch, Manjaro:
   ```sh
   sudo pacman -U ./nvidiashieldcontrollerremap-1.1.1-1-x86_64.pkg.tar.zst
   ```
4. [Connect your controller](#connect-your-controller).

For a computer with an ARM processor, download the ARM [.deb](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap_1.1.1_arm64.deb)
or [.rpm](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases/download/v1.1.1/nvidiashieldcontrollerremap-1.1.1-1.aarch64.rpm) and use its name in the command. These
are built but have never been installed.

### Connect your controller

* **USB:** plug the controller into your computer. Use a cable that can carry data, because some
  cables only charge.
* **Bluetooth (2017 only):** hold the NVIDIA button on the controller for about 3 seconds, until its light flashes, then
  choose the controller in your computer's Bluetooth settings.

The Windows and Linux program starts by itself every time you turn on your computer.

## How do I know it works?

* **Windows:** hold the Windows key and press **R**, type `joy.cpl` and press Enter. The list should
  show **Xbox 360 Controller for Windows**. Click it, click **Properties** and press some buttons.
  The Start menu entry **Test my controller** opens the same list.
* **Browser extension:** click the puzzle piece in Chrome, then **NvidiaShieldControllerRemap** →
  **Open controller tester**, and press some buttons.
* **Linux:** run `sudo nvidiashieldcontrollerremap summary` in a terminal. It should say "working as
  Xbox controller 1".
* **Steam Deck:** run `sudo /var/lib/nvidiashieldcontrollerremap/bin/nvidiashieldcontrollerremap summary`
  in Konsole. It should say the same.

Check the two triggers, **Home** and the **NVIDIA** button in particular. Home and the NVIDIA button
should both act as the Xbox button.

**Please [tell us the result](https://github.com/2012ny23/NvidiaShieldControllerRemap/issues/new/choose),
good or bad.** Reports from people with a real controller are what this project needs most.

## It doesn't work

Try these in order:

1. **Restart your computer.** On Windows this is needed after the first install.
2. **Try another USB cable or port.** With the 2017 controller over Bluetooth, remove it from your
   Bluetooth settings and connect it again.
3. **Close the game (and Steam) and open it again** while the controller is connected.
4. **In a browser, reload the game's page and press a button.** Chrome shows a controller to a game
   only after you press something.
5. **If a game sees two controllers, or none at all after you installed this on Windows,** restart
   once more. If that doesn't help, [remove the program](#how-do-i-remove-it), which gives the
   controller back to Windows.

Still stuck? See [troubleshooting](docs/troubleshooting.md), or
[report the problem](https://github.com/2012ny23/NvidiaShieldControllerRemap/issues/new/choose).

## Can I change the buttons?

Yes. Any button can act as another one, repeat by itself while you hold it (**turbo**), or get a second
function while you hold a button that you choose. You can also swap the sticks or make them less sensitive.

* **Browser extension:** click the puzzle piece in Chrome, then **NvidiaShieldControllerRemap** →
  **Change buttons**. Changes work at once.
* **Windows and Linux:** edit the settings file, as described in
  [Change buttons](docs/installation.md#change-buttons).

Online games may forbid turbo. It cannot type keyboard keys or move the mouse.

## How do I remove it?

* **Windows:** open **Settings → Apps**, find **NvidiaShieldControllerRemap** and click **Uninstall**. The ViGEmBus
  and HidHide drivers stay, because other programs may use them. You can uninstall them in the same list.
* **Browser extension:** open `chrome://extensions`, click **Remove**, then delete the folder.
* **Mac app:** open the disk image again and double-click **Uninstall NvidiaShieldControllerRemap**.
* **Steam Deck:** open Konsole in the folder you installed from and run `sudo ./install.sh --uninstall`.
* **Ubuntu, Debian, Mint:** `sudo apt remove nvidiashieldcontrollerremap`
* **Fedora:** `sudo dnf remove nvidiashieldcontrollerremap`
* **openSUSE:** `sudo zypper remove nvidiashieldcontrollerremap`
* **Arch, Manjaro:** `sudo pacman -R nvidiashieldcontrollerremap`

## Technical details

You don't need any of this to use the program. It has no telemetry and no kernel modules of its own.

Features on each system, settings and the Xbox 360 versus Xbox One question are in
[installation](docs/installation.md#features-on-each-system). Checksums are on the
[releases page](https://github.com/2012ny23/NvidiaShieldControllerRemap/releases). **Firefox**'s source code
already includes a layout for the 2017 controller, so try it without any download (not tested).

<details><summary><b>Supported controllers and button mapping</b></summary>

| Controller | USB ID | Name it reports | Connection |
|---|---|---|---|
| 2017, model P2920 | 0955:7214 | NVIDIA Controller v01.04 | USB, Bluetooth |
| 2015 | 0955:7210 | NVIDIA Controller v01.03 | USB |

The mapping is the "range-fixed v4" mapping from the original specification, which describes it as
hardware-verified. This program has not reconfirmed that on hardware. It is implemented once in
`src/core` and shared by all platforms:

| Xbox | Source (2017 controller) | | Xbox | Source (2017 controller) |
|---|---|---|---|---|
| A / B / X / Y | byte 3 bits 0x01/0x02/0x04/0x08 | | Left stick X / Y | bytes 9–10 / 11–12, u16, Y inverted |
| LB / RB | byte 3 0x10 / 0x20 | | Right stick X / Y | bytes 13–14 / 15–16, u16, Y inverted |
| L3 / R3 | byte 3 0x40 / 0x80 | | LT / RT | bytes 5–6 / 7–8, **unsigned** u16 |
| Start | byte 4 0x01 | | D-pad | byte 2 hat (0–7, 128 = neutral) |
| Back | byte 17 0x02 | | Guide | byte 17 0x01 (Home) and 0x04 (NVIDIA button) |

Triggers are decoded as unsigned values, so the old "fully pressed reads as −1 and releases" bug
cannot happen. The default trigger profile uses the full 0–65535 range. The previous parameters
(deadzone 250, full-scale 8000, curve 0.65) are available as `profile = "legacy-v4"`. Full
details: [docs/controller-protocol.md](docs/controller-protocol.md).

The 2015 controller sends its data in a different order. Its layout comes from SDL's driver and
Syniurge's ShieldControllerWinDriver, which agree. It ends up on the same Xbox buttons.
</details>

<details><summary><b>How it was tested</b></summary>

* **Automated tests** cover every button and button pair, the D-pad, both sticks, all 65 536 trigger
  values, damaged input, disconnecting, crashes, pause and sleep. The expected values come from an
  independent implementation of the specification.
* **Real Linux kernel:** a simulated controller drives the real program, including rumble.
* **Install tests:** each package in the download table is installed, checked and removed
  automatically on every change, except the ARM packages and the browser extension. The extension is
  tested in Chromium with a simulated controller.
* **A real controller** has only been detected, over Bluetooth on one Mac. Its buttons were never
  recorded, so the mapping is unconfirmed on hardware.

Full results: [docs/test-results.md](docs/test-results.md).
</details>

<details><summary><b>Building from source</b></summary>

```sh
cargo test --workspace            # all tests
cargo build --release -p nvidiashieldcontrollerremap
```

No controller at hand? The [simulator](docs/simulator.md) plays either one, from Rust, Python or the
command line.

Packaging scripts are in `scripts/`; CI and release workflows are in `.github/workflows/`. See
[docs/architecture.md](docs/architecture.md) for the code layout.
</details>

## Documentation

[Known issues](KNOWN_ISSUES.md) · [Installation](docs/installation.md) ·
[Troubleshooting](docs/troubleshooting.md) · [Chrome extension](browser/chrome/README.md) ·
[Architecture](docs/architecture.md) · [Controller protocol](docs/controller-protocol.md) ·
[Simulator](docs/simulator.md) · [Test results](docs/test-results.md) · [Dependencies](docs/dependencies.md) ·
[Contributing](CONTRIBUTING.md) · [Changelog](CHANGELOG.md)

## Credits

The facts about the 2015 controller come from [SDL](https://github.com/libsdl-org/SDL) and from
[ShieldControllerWinDriver](https://github.com/Syniurge/ShieldControllerWinDriver) by Syniurge.
The 2017 controller was checked against SDL, NVIDIA's Linux driver, Chromium and the captures of
[shieldless-controller](https://github.com/sirkuttin/shieldless-controller) by sirkuttin. Thank you.

Turbo, the second layout and the choice of settings are ideas found in reWASD, AntiMicroX and JoyToKey.
None of their code was used.

## Trademarks

This is an unofficial project, not affiliated with or endorsed by NVIDIA, Microsoft, Apple, Google
or Valve. NVIDIA, SHIELD, Xbox and other names belong to their owners and are used only to
describe compatibility.

## Licence

MIT, see [LICENSE](LICENSE). Bundled and used third-party components, their licences and their
maintenance status are listed in [docs/dependencies.md](docs/dependencies.md).
