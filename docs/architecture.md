# Architecture

## Choice of technology

| Option | Verdict |
|---|---|
| Keep Python + PyInstaller | Rejected. It produced the `ViGEmClient.dll` loading failure, the bootloader parent/child process confusion and the HidHide path mismatch. It needs a runtime and is about 20× larger. |
| C++ | Viable, but manual memory safety in long-running device code and no single cross-platform build tool. |
| **Rust** | **Chosen.** One ~1 MB static executable per platform, no runtime, no DLLs. Memory-safe concurrency for per-controller threads. Pure-Rust crates cover ViGEmBus (`vigem-client`) and the Windows service API (`windows-service`). Cargo builds and tests on every OS. |

## Layout

```
src/core     platform-independent; fully unit-tested on every OS
  report.rs       raw report parsing (never panics; rejects truncated/oversized input)
  mapping.rs      the verified mapping (single source of truth)
  remap.rs        optional other buttons, turbo and second layout
  stick.rs        stick normalisation, deadzones, optional auto-centre
  trigger.rs      trigger profiles/curves, monotonic, unsigned decoding
  dpad.rs         hat → D-pad bits
  session.rs      per-controller state, change detection, layout validation, rumble/battery
  engine.rs       device lifecycle + supervisor (Daemon) shared by all backends
  protocol.rs     host-command reports (rumble/battery/charger)
  config.rs       TOML configuration with validation
  hidhide.rs      pure HidHide logic (multi-strings, ownership, inverse mode)
  x360_hid.rs     HID descriptor/report for the macOS virtual pad
  control.rs      local control protocol (+ Unix socket transport)
  logging.rs      rotating log files (1 MiB × 6)
  replay.rs       capture parser for tests and `nvidiashieldcontrollerremap replay`
src/linux    hidraw, uinput (+force feedback), netlink hot-plug, udev/systemd helper
src/windows  HID overlapped I/O, ViGEmBus, HidHide IOCTLs, CM notifications, service
src/macos    IOKit HID + seize, IOHIDUserDevice, IOHIDManager hot-plug, LaunchAgent
src/app      the `nvidiashieldcontrollerremap` executable (service + CLI)
src/sim      simulated 2015 and 2017 controllers for tests; not installed (see simulator.md)
tests/       regression (parser/), replay fixtures (fixtures/), lifecycle (integration/)
installers/  Inno Setup (Windows), pkg (macOS), deb/rpm/PKGBUILD/SteamOS (Linux)
```

## The engine: one set of safety rules for every OS

Every backend implements three small traits: `Platform` (enumerate, open, create pad,
preflight), `PhysicalDevice` (read, write, suppress, release) and `VirtualPad` (update, rumble).
The engine, not the backends, owns the order of operations. The guarantees below are therefore
identical everywhere and are covered by `tests/integration`.

```
            ┌──────────── worker thread per physical controller ────────────┐
 hot-plug → │ open physical (not hidden) → create virtual pad ──fail──► release, retry later │
 rescan     │        │ ok                                                     │
            │        ▼                                                         │
            │ send NEUTRAL → hide/grab/seize physical → remap loop            │
            │        │ disconnect / stop / panic / unsupported layout          │
            │        ▼                                                         │
            │ stop rumble → send NEUTRAL → destroy virtual pad → release      │
            └───────────────────────────────────────────────────────────────┘
```

* **The virtual pad is created before hiding.** If it can't be created, the physical controller
  is never hidden.
* **Neutral before removal.** Every exit path, including a panic during unwinding, releases all
  inputs before the virtual pad disappears, so nothing stays pressed.
* **No ghost controllers.** The pad is destroyed when the worker ends. The OS objects are tied to
  the process (uinput fd, ViGEm bus handle, IOHIDUserDevice), so they disappear even after a
  crash.
* **Access is restored on every failure** (`ExitReason::restores_access`). Hiding is kept only
  when the device simply disconnected, and at OS shutdown on
  Windows, where it keeps the controller hidden from the first moment after the next boot.
* **Crash containment.** Worker panics are caught. The device is cleaned up and retried with
  back-off (1 s, 2 s, 5 s, 10 s, 30 s).
* **Layout validation.** A device whose state reports are all shorter than its model's layout (18
  bytes for 2017, 16 for 2015) is released and not retried until it reconnects.
* **Event-driven.** Hot-plug notifications (netlink uevents, `CM_Register_Notification`,
  IOHIDManager callbacks) trigger debounced rescans. A 30 s rescan is only a safety net. Reads
  block in the kernel, so there is no busy polling.
* **Sleep/resume.** Windows uses service power events. Linux compares `CLOCK_BOOTTIME` with
  `CLOCK_MONOTONIC`; macOS compares `CLOCK_MONOTONIC` with `CLOCK_UPTIME_RAW`. On resume every
  pad is reset to neutral, the backend is re-checked and devices are rescanned.

## Platform specifics

### Windows

* The service runs as **LocalSystem**, which HidHide configuration requires. It starts
  automatically and has SCM recovery actions: restart after 2 s, restart after 10 s, then run
  `nvidiashieldcontrollerremap.exe restore-access` (un-hide) on the third failure within 24 h.
* At every start the service converts **its own running image** to an NT path
  (`GetFinalPathNameByHandle(VOLUME_NAME_NT)`, the form HidHide's driver compares against) and
  whitelists it. A stale or build-directory path is impossible.
* HidHide entries are read-modify-written. Only entries NvidiaShieldControllerRemap added are ever removed; they
  are tracked in `%ProgramData%\NvidiaShieldControllerRemap\hidhide-ownership.toml`. In HidHide's *inverse*
  mode, NvidiaShieldControllerRemap makes sure it is **not** on the application list. Cloaking is switched on
  only if no other application has device entries, unless `windows.force_enable_hidhide = true`.
* All collections of the controller (grouped by parent device node) are hidden. Only the game-pad
  collection is read. The first time a controller is hidden, its device nodes are restarted so
  applications that already had it open lose their handles. HidHide itself only blocks new opens.
* **Single instance:** a global named mutex. A Rust executable is a single process, so the
  PyInstaller bootloader parent/child issue does not exist.
* Control pipe `\\.\pipe\NvidiaShieldControllerRemap`: SYSTEM and Administrators have full access, interactive
  users can read and write, remote clients are rejected.

### Linux

* The service runs as the unprivileged `nvidiashieldcontrollerremap` user inside a systemd sandbox: no
  capabilities, read-only system, no network, device allow-list.
* Two short privileged steps run as root through systemd's `+` prefix:
  * `linux-prepare` grants the service user an ACL on `/dev/uinput`, unloads
    `hid_nvidia_shield` if it has claimed a controller (that driver creates no hidraw node), raises
    `/run/nvidiashieldcontrollerremap/{active,hide-physical}` and re-triggers udev for the controller's nodes
    only.
  * `linux-restore` reverses this after every stop, crash or failed start.
* Two udev rule files:
  * `69-nvidiashieldcontrollerremap.rules` runs before `70-uaccess.rules`. It makes the service user the owner
    and clears `ID_INPUT_JOYSTICK` and related properties, so `70-uaccess` never tags the input
    nodes for the desktop user and SDL no longer classifies them as joysticks. It also sets
    `LIBINPUT_IGNORE_DEVICE`.
  * `99-nvidiashieldcontrollerremap-late.rules` runs after `73-seat-late.rules` and removes any ACL that the
    uaccess machinery still applied. This matters for the hidraw node, which Steam's
    `60-steam-input.rules` tags `uaccess`; tags are sticky on systemd ≥ 247, so `TAG-=` cannot be
    relied on, and the old `last_rule` option no longer exists in current udev.

  Both files pass `udevadm verify` (systemd 255). While hiding, the daemon also `EVIOCGRAB`s the
  event nodes and removes any ACL that logind re-applies on session changes (it watches the nodes
  with inotify).
* If uinput stays unavailable for 10 s, the service exits with status 78. systemd then runs the
  restore step and does not restart in a loop.
* **Pause** stops remapping and releases the grab. The nodes stay reserved until the service is
  stopped, because an unprivileged process cannot hand them back.

### macOS

* A per-user LaunchAgent in the Aqua session, so no root is needed. Each worker owns a CFRunLoop
  and receives raw input reports from IOKit.
* After the virtual pad exists, the controller is re-opened with
  `kIOHIDOptionsTypeSeizeDevice`.
* The virtual pad needs Apple's restricted entitlement. The preflight checks for it with
  `SecTaskCopyValueForEntitlement` before touching anything. Without it, controllers are only
  enumerated (listed as "left untouched" in the status), never opened.
* The virtual pad is an `IOHIDUserDevice` with the identity 045e:028e, version 0, and the Xbox 360
  USB report layout with the Y axes in SDL's macOS convention (up = negative). On macOS, SDL's
  Xbox 360 driver accepts only this identity for a non-kext device, and macOS forces its transport
  to `Virtual`, which Apple's Game Controller framework ignores.
* The installer adds `/Applications/NvidiaShieldControllerRemap.app`, a small AppleScript status window that
  calls `nvidiashieldcontrollerremap summary|pause|resume` (no extra privileges). The disk image adds an
  AppleScript uninstaller that runs `uninstall.sh` with an administrator prompt.

## Configuration, logs, control

| | Windows | Linux | macOS |
|---|---|---|---|
| Config | `%ProgramData%\NvidiaShieldControllerRemap\config.toml` | `/etc/nvidiashieldcontrollerremap/config.toml` | `~/Library/Application Support/NvidiaShieldControllerRemap/config.toml`, else `/Library/Application Support/NvidiaShieldControllerRemap/config.toml` |
| Logs (rotating) | `%ProgramData%\NvidiaShieldControllerRemap\logs\` | journal + `/var/log/nvidiashieldcontrollerremap/` | `~/Library/Logs/NvidiaShieldControllerRemap/` |
| Control | named pipe | `/run/nvidiashieldcontrollerremap/control.sock` (mode 0660, group nvidiashieldcontrollerremap) | socket in the user's Application Support folder |

An invalid configuration never stops the driver. It logs the error and falls back to defaults,
and `reload` refuses to apply an invalid file.

## Browser extension (`browser/chrome`)

A separate, self-contained Manifest V3 extension for Chromium browsers. It doesn't use the
program or any driver. `core.js` holds the decoder: a line-by-line port of the Rust
report/mapping/stick/trigger/D-pad rules, tested against the same fixture. It also holds the
translation from Chrome's macOS numbering for this controller. `page.js` runs in each page's
own JavaScript world at `document_start`. It wraps `Navigator.prototype.getGamepads` and patches
`gamepadconnected`/`gamepaddisconnected` events, so the SHIELD entry is replaced by a
standard-mapping gamepad (`Gamepad`/`GamepadButton` prototypes, Xbox 360 identity). With WebHID
access to the controller, granted per site through a small prompt built with DOM calls and a
constructed style sheet (safe under Trusted Types and strict CSP), the values come from report
0x01; otherwise from Chrome's numbers. Other controllers are returned untouched.
