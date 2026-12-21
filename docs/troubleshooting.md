# Troubleshooting

Try the [simple fixes](https://github.com/2012ny23/NvidiaShieldControllerRemap#it-doesnt-work) on the main page
first. If they don't help, these commands show what is wrong:

```sh
nvidiashieldcontrollerremap summary       # plain-language status (macOS: open the NvidiaShieldControllerRemap app)
nvidiashieldcontrollerremap status        # service state, backend, each controller, counters, last error
nvidiashieldcontrollerremap diagnose 20   # list controllers and print decoded input for 20 seconds
```

On Linux, put `sudo` in front. On Windows and SteamOS the program is not in your `PATH`, so replace
`nvidiashieldcontrollerremap` with its full path:

* Windows, in Command Prompt: `"C:\Program Files\NvidiaShieldControllerRemap\nvidiashieldcontrollerremap.exe"`
* SteamOS and other systems installed from the `.tar.gz`:
  `/var/lib/nvidiashieldcontrollerremap/bin/nvidiashieldcontrollerremap`

Logs:

* Windows: `%ProgramData%\NvidiaShieldControllerRemap\logs\nvidiashieldcontrollerremap.log`
* Linux: `journalctl -u nvidiashieldcontrollerremap` and `/var/log/nvidiashieldcontrollerremap/`
* macOS: `~/Library/Logs/NvidiaShieldControllerRemap/`

For a detailed log, set `general.diagnostic = true` in the configuration and run
`nvidiashieldcontrollerremap reload`. Decoded reports are then logged, rate-limited.

## No virtual controller appears

| `status` shows | Meaning and fix |
|---|---|
| `backend: UNAVAILABLE - ViGEmBus is not available` | ViGEmBus is missing or broken. Re-run Setup, or install ViGEmBus 1.22.0. The physical controller is deliberately left visible. |
| `backend: UNAVAILABLE - /dev/uinput does not exist` | Load uinput: `sudo modprobe uinput`, then `sudo systemctl restart nvidiashieldcontrollerremap`. |
| `backend: UNAVAILABLE - macOS only lets apps signed with Apple's HID Virtual Device entitlement …` | macOS build without Apple's entitlement. Expected for builds you make yourself; the controller is listed as "connected, left untouched". See [installation.md](installation.md#macos). |
| `phase: detected - left untouched` / `paused - left untouched` | The controller is connected but deliberately not used: no virtual controller backend, or NvidiaShieldControllerRemap is paused. |
| `controllers: none connected` | The controller is not detected. Check the cable (it must be a data cable, not a charge-only one) or re-pair the 2017 controller over Bluetooth. Connect the 2015 controller by USB. Only PIDs 0x7214 (2017) and 0x7210 (2015) are claimed by default. |
| `phase: waiting to retry (…)` | Temporary error; it is retried automatically. The message says why. |
| `note: … released: … not the 2017 (v01.04) report layout` | The controller's data doesn't match the expected layout, or its reports are too short. See [controller-protocol.md](controller-protocol.md). |

## I see two controllers (duplicate input)

* **Windows:** check `physical hidden: yes` in `status`. If it says `no`:
  * HidHide is not installed, or Windows hasn't been restarted since it was installed.
  * HidHide's cloaking is off **and other applications have entries** in it. NvidiaShieldControllerRemap does not
    switch cloaking on in that case, to avoid changing their setup. Either enable cloaking in the
    HidHide Configuration Client, or set `windows.force_enable_hidhide = true`.
  * An application that opened the controller before it was first hidden keeps its handle until
    it is restarted. NvidiaShieldControllerRemap restarts the controller's device nodes the first time to prevent
    this.
* **Linux:** `ls -l /dev/hidraw* /dev/input/event*` should show the SHIELD nodes owned by
  `nvidiashieldcontrollerremap` with mode `crw-------`. If they don't, run
  `sudo systemctl restart nvidiashieldcontrollerremap`, which re-applies the udev rule. Steam must be restarted
  if it had already opened the controller.
* **macOS:** if exclusive access was refused, the log says `exclusive access refused`. Quit apps
  that hold the controller (for example Steam), then restart the agent:
  `launchctl kickstart -k gui/$(id -u)/com.nvidiashieldcontrollerremap.agent`.

## Buttons, sticks or triggers behave wrongly

1. Run `nvidiashieldcontrollerremap diagnose` and press each control. Each line shows the raw bytes and the
   output, for example `b3=0x01 … => buttons=[A]`.
2. Triggers (2017 controller): `LTraw`/`RTraw` should go from about 0 to 65535. `alt19_22=(…)` shows the second
   trigger pair that SDL reads. If only that pair moves on your transport (USB or Bluetooth), set
   `triggers.source = "bytes-19-22"`, then report it.
3. Trigger feels too sensitive or too slow: try `triggers.profile = "legacy-v4"` (the old feel), or
   `custom` with a `curve` below 1 (more sensitive early) or above 1 (less sensitive).
4. Stick drift: raise `sticks.deadzone`, or enable `sticks.auto_center = true`.

On the 2015 controller, the touchpad and the volume buttons are not mapped, so they do nothing while
the program is running.

## A captured log to analyse

`nvidiashieldcontrollerremap replay capture.txt` decodes captures in hex, Python-list or legacy debug format
(`LXraw=… RTraw=-1 …`). To include a capture in the automated tests, save it as
`tests/fixtures/raw_hid_debug_capture.txt`; the replay test picks it up.

## Pause / give the controller back to applications

* Windows and macOS: `nvidiashieldcontrollerremap pause` returns the controller immediately;
  `nvidiashieldcontrollerremap resume` takes it back.
* Linux: `pause` stops remapping, but the controller's device nodes stay reserved. Use
  `sudo systemctl stop nvidiashieldcontrollerremap` to give the controller back (and `start` to resume). To
  disable it permanently: `sudo systemctl disable --now nvidiashieldcontrollerremap`.

## The service keeps restarting or stops (Windows)

After three failures within 24 hours, the service manager runs `nvidiashieldcontrollerremap.exe restore-access`
and stops trying, so the physical controller stays usable. Check the log, fix the cause (usually
ViGEmBus), then run `sc start NvidiaShieldControllerRemap` or reboot.

## Restore everything manually

* Windows (administrator): `"C:\Program Files\NvidiaShieldControllerRemap\nvidiashieldcontrollerremap.exe" restore-access`
  removes only NvidiaShieldControllerRemap's HidHide entries.
* Linux: `sudo systemctl stop nvidiashieldcontrollerremap`, or `sudo nvidiashieldcontrollerremap linux-restore`.
* macOS: `launchctl bootout gui/$(id -u)/com.nvidiashieldcontrollerremap.agent` (exclusive access ends with the
  process).

## macOS

| What you see | Meaning and fix |
|---|---|
| The NvidiaShieldControllerRemap app says "NvidiaShieldControllerRemap isn't running." | Click **Start**, or log out and in again. If it stops again, look at `~/Library/Logs/NvidiaShieldControllerRemap/nvidiashieldcontrollerremap.log`. |
| "Virtual Xbox controller: not available." | The build has no Apple entitlement (see above). Games built on SDL 2.26+ can still use the SHIELD controller directly. |
| "… can't be opened because Apple cannot check it for malicious software" | The disk image or package was built on another Mac and is not notarized. Build it on this Mac, or allow it in System Settings → Privacy & Security → Open Anyway. |
| The SHIELD controller is not listed at all | Re-pair it in System Settings → Bluetooth, or try a USB data cable. `nvidiashieldcontrollerremap diagnose` says whether macOS reports a supported controller (0955:7214 or 0955:7210). |
