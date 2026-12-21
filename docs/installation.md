# Installation

You install ShieldAsXbox once. It then starts automatically at every boot or login, and nothing
needs to be run by hand. Once it is installed, connect the SHIELD controller over USB, or pair it
over Bluetooth in your system's Bluetooth settings.

## Windows 10 / 11 (x64)

1. Run `ShieldAsXbox-Setup-<version>-x64.exe` and accept the administrator prompt.
2. Setup installs the driver dependencies **only if they are missing**:
   * **ViGEmBus 1.22.0**: the virtual Xbox 360 controller bus.
   * **HidHide**: hides the physical controller from games.

   Both are the publisher's signed installers. They are pinned by SHA-256 and their signatures
   are verified when Setup is built. Nothing is downloaded on your PC.
3. Setup installs `shieldasxbox.exe` into `C:\Program Files\ShieldAsXbox`, then registers and
   starts the **ShieldAsXbox Controller Service**.
4. If HidHide was installed for the first time, **restart Windows** when Setup asks. HidHide's
   filter attaches to devices at boot.

Result in a controller tester (for example joy.cpl or a web gamepad tester): the NVIDIA SHIELD
controller is not listed, and one "Xbox 360 Controller for Windows" is. Device Manager still
shows the physical controller, which is expected.

**Uninstall:** Settings → Apps → ShieldAsXbox → Uninstall. This removes the service, the
HidHide entries ShieldAsXbox created (and nothing else), and `%ProgramData%\ShieldAsXbox`.
ViGEmBus and HidHide stay installed because other tools may use them. If you want them gone too,
uninstall them separately in Settings → Apps.

Unattended install: `ShieldAsXbox-Setup-<ver>-x64.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART`.

### Signing

The release workflow signs `shieldasxbox.exe` and Setup when a code-signing certificate is
configured (`WINDOWS_CERT_PFX_BASE64`, `WINDOWS_CERT_PASSWORD`). Unsigned builds work, but
SmartScreen will warn when they are first run. No kernel driver of ours is involved: the only
drivers are ViGEmBus and HidHide, which are signed by their publisher. Secure Boot, antivirus
and driver signature enforcement stay as they are.

## Linux

| Distribution | Command |
|---|---|
| Ubuntu / Debian / Pop!_OS / Mint | `sudo apt install ./shieldasxbox_<ver>_amd64.deb` |
| Fedora / openSUSE / RHEL-likes | `sudo dnf install ./shieldasxbox-<ver>-1.x86_64.rpm` (`zypper install` on openSUSE) |
| Arch / Manjaro / EndeavourOS | `sudo pacman -U shieldasxbox-<ver>-1-x86_64.pkg.tar.zst`, or build `installers/linux/arch/PKGBUILD` with `makepkg -si` |
| Other systemd distributions | the SteamOS tarball below |

The package:

* creates the system user `shieldasxbox` (sysusers.d);
* installs `/usr/bin/shieldasxbox`, the systemd unit, the udev rules `69-shieldasxbox.rules` and
  `99-shieldasxbox-late.rules`,
  `modules-load.d/shieldasxbox.conf` (loads `uinput`) and `modprobe.d/shieldasxbox.conf`
  (blacklists `hid_nvidia_shield`, see below);
* enables and starts `shieldasxbox.service`.

The binary is statically linked (musl), so the same build runs on every distribution.

**About `hid_nvidia_shield`.** Linux 6.6 added a driver for this controller. That driver does not
create the raw HID node that ShieldAsXbox reads, so the package keeps it from loading, and the
service unloads it if it has already claimed a controller. Removing the package removes the
blacklist again. While ShieldAsXbox is installed, rumble and battery come from ShieldAsXbox
rather than from that driver.

**Uninstall:** `sudo apt remove shieldasxbox` (or `dnf remove` / `pacman -R`). Stopping the
service restores the distribution's default device permissions straight away.

## SteamOS (Steam Deck) and generic Linux

SteamOS replaces its read-only `/usr` on every OS update, so the installer puts everything under
`/var/lib/shieldasxbox` and `/etc`, which persist across updates. It never disables the read-only
root.

1. Switch to **Desktop Mode** and open **Konsole**.
2. If you have never used `sudo` on the Deck, set a password once with `passwd`.
3. Extract `shieldasxbox-<ver>-linux-x86_64.tar.gz`, then run:
   ```sh
   cd shieldasxbox-<ver>-linux-x86_64
   sudo ./install.sh
   ```
4. Return to Gaming Mode. Steam Input sees an "Xbox 360 Controller".

Uninstall with `sudo ./install.sh --uninstall`. If a major SteamOS update ever removes the
service, run the installer again; your configuration in `/etc/shieldasxbox` is kept.

## macOS

### Build the disk image (on a Mac)

Needs the Xcode Command Line Tools (`xcode-select --install`) and Rust (<https://rustup.rs>).
From the project folder:

```sh
scripts/build-macos-dmg.sh               # Apple Silicon
scripts/build-macos-dmg.sh --universal   # Apple Silicon + Intel
```

The result is `dist/macos/ShieldAsXbox-<ver>-macOS-AppleSilicon.dmg` (or `-Universal`). The
script builds the program, the installer package, the status app and the uninstaller, then lays
out the disk image window with `dmgbuild` 1.6.5. `dmgbuild` is installed into a temporary Python
environment, pinned by hash (`installers/macos/dmg/requirements.txt`). Without Python 3 or
internet access you get a plain disk image with the same contents. The release workflow builds
the universal version.

### Install

1. Open the disk image and double-click **Install ShieldAsXbox**. It installs:
   * the background agent in `/Library/Application Support/ShieldAsXbox`, started at every login by
     `/Library/LaunchAgents/com.shieldasxbox.agent.plist`. It runs as you, not as root;
   * **ShieldAsXbox** in Applications. Open it to see what the agent is doing, pause or resume it,
     or open the logs;
   * the `shieldasxbox` command in `/usr/local/bin`.
2. Connect the controller (USB, or pair it in System Settings → Bluetooth).

**Uninstall:** double-click **Uninstall ShieldAsXbox** in the disk image, or run
`sudo sh "/Library/Application Support/ShieldAsXbox/uninstall.sh"`. Settings and logs in
`~/Library` are kept.

A disk image built on one Mac and opened on another is blocked by Gatekeeper unless it is signed
with a Developer ID and notarized (variables below). On the Mac that built it, it opens normally.

### Entitlement requirement

macOS only lets an app create a virtual HID controller if it is signed with
**`com.apple.developer.hid.virtual.device`**. The kernel enforces this
(`IOHIDResourceDeviceUserClient::initWithTask` in Apple's IOHIDFamily source); running as root does
not get around it, and neither does ad-hoc or self-signing.

| Requirement | Who provides it |
|---|---|
| Apple Developer Program membership (paid) | whoever builds and signs the app |
| Capability request "HID Virtual Device" for an explicit App ID (Certificates, Identifiers & Profiles). Apple reviews it; there is no development-only variant | the same |
| A signing certificate (Developer ID Application, or Apple Development for your own Mac) and a provisioning profile for that App ID that includes the capability | the same |
| Notarization (only to share the build) | the same |
| User consent | macOS may ask to allow the app in Privacy & Security |

To build with it:

```sh
MACOS_PROVISIONING_PROFILE=/path/to/profile.provisionprofile \
MACOS_SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)" \
scripts/build-macos-dmg.sh
```

The script reads the team and App ID from the profile, checks that it grants the entitlement,
uses the App ID as the agent's bundle identifier, embeds the profile and signs the agent with the
entitlement. Optional: `MACOS_INSTALLER_IDENTITY` (Developer ID Installer) signs the package and
`MACOS_NOTARY_PROFILE` (a `notarytool` keychain profile) notarizes the package and the disk image.

Without the entitlement, the agent cannot create the virtual controller. It then lists the SHIELD
controller as "connected, left untouched", leaves it alone, and says why in the ShieldAsXbox app
and in `shieldasxbox status`. Games built on SDL 2.26+ support the SHIELD controller directly. No
kernel extension is installed, and SIP and other protections stay on.

Even with the entitlement, these limits apply:

* **Virtual, not "real".** macOS reports the device's transport as `Virtual` for any app without
  Apple's private entitlement, and Apple's Game Controller framework ignores virtual devices.
  Games that use only that framework won't see it.
* **SDL identity.** The virtual pad presents as an Xbox 360 wired controller (045e:028e) with
  version 0, the identity of Steam's own macOS virtual gamepad. On macOS, SDL's Xbox 360 driver
  only accepts that identity (or a pad driven by the old 360Controller kext). This was checked
  against SDL's source and a decoding test, not yet with an entitled build.
* **No rumble.** Output reports to this controller hang on macOS (documented by SDL), so rumble
  is not sent.

## Chrome, Edge, Brave, Arc (web games on macOS)

`ShieldAsXbox-Chrome-<ver>.zip` (built by `scripts/build-chrome-extension.sh`) is a browser
extension. It works on its own, without the program above.

1. Unzip it and keep the folder.
2. `chrome://extensions` (or `edge://`, `brave://`, Arc: `arc://extensions`) → turn on
   **Developer mode** → **Load unpacked** → choose the folder.
3. Open a web game and press a button on the controller. The first time on each site, click
   **Use exact mapping** and pick *NVIDIA Controller v01.04* to get the verified v4 mapping.

Check it with **Open controller tester** in the extension's menu. Full description, modes and
limits: [browser/chrome/README.md](../browser/chrome/README.md).

## Configuration (optional)

The defaults are the verified mapping, so you don't need a configuration file. To adjust
deadzones, trigger response or rumble, edit:

* Windows: `%ProgramData%\ShieldAsXbox\config.toml`
* Linux / SteamOS: `/etc/shieldasxbox/config.toml`
* macOS: `~/Library/Application Support/ShieldAsXbox/config.toml` (copy from
  `/Library/Application Support/ShieldAsXbox/config.toml`)

Then run `shieldasxbox reload`. To validate a file first, use `shieldasxbox check-config <file>`.
Print the documented defaults with `shieldasxbox print-default-config`.
