# Controller protocol

The NVIDIA SHIELD controller, second generation (2017, model P2920, FCC ID VOB-P2920). It
reports itself as "NVIDIA Controller v01.04"; the Linux kernel driver calls it "Thunderstrike". Vendor ID `0x0955`, product ID `0x7214`, over USB (micro-USB) and Bluetooth.
The first generation is described under [The 2015 controller](#the-2015-controller).

## Sources and confidence

| Source | What it contributes | Confidence |
|---|---|---|
| The user's specification ("range-fixed v4" mapping, hardware-verified on Windows) | Input report layout and mapping | **Authoritative.** Implemented unchanged |
| SDL `SDL_hidapi_shield.c` (zlib) | Independent input parser for v01.04, command protocol | Cross-check |
| Linux `drivers/hid/hid-nvidia-shield.c` (GPL-2.0, written by an NVIDIA engineer) | Command protocol structures | Cross-check |
| [shieldless-controller](https://github.com/sirkuttin/shieldless-controller) by sirkuttin | Notes from reports captured from a real 2017 controller | Cross-check |
| [Chromium](https://chromium.googlesource.com/chromium/src/+/main/device/gamepad/) (BSD) | Button and axis numbers in browsers | Cross-check |

No code was copied from these projects; they were read to verify facts.

## Input report 0x01 (controller state)

Offsets are zero-based and include the report ID. The minimum length is 18 bytes; Bluetooth and
USB reports may be longer.

| Offset | Field | Encoding |
|---|---|---|
| 0 | Report ID `0x01` | |
| 1 | Changing counter, **not input** | ignored |
| 2 | D-pad hat | 0 Up, 1 Up-Right, 2 Right, 3 Down-Right, 4 Down, 5 Down-Left, 6 Left, 7 Up-Left, 128 neutral (also 0x08, 0x0F, 0xFF and any other value) |
| 3 | A 0x01, B 0x02, X 0x04, Y 0x08, LB 0x10, RB 0x20, L3 0x40, R3 0x80 | bits |
| 4 | Start 0x01 | bits |
| 5–6 | Left trigger | **unsigned** 16-bit LE, 0–65535 |
| 7–8 | Right trigger | **unsigned** 16-bit LE |
| 9–10 | Left stick X | unsigned 16-bit LE, centre 32768 |
| 11–12 | Left stick Y | unsigned 16-bit LE, inverted for Xbox |
| 13–14 | Right stick X | unsigned 16-bit LE |
| 15–16 | Right stick Y | unsigned 16-bit LE, inverted for Xbox |
| 17 | Home 0x01 → Guide, Back 0x02, NVIDIA logo button 0x04 → Guide | bits |
| 18 | Volume up 0x01, volume down 0x02 | not mapped |
| 19–22 | Second trigger pair (only in reports ≥ 23 bytes) | diagnostic only, see below |

### The trigger bug and its fix

The earlier implementation read bytes 5–8 as **signed** 16-bit values. A fully pressed trigger
(`FF FF`) became −1 and counted as released. NvidiaShieldControllerRemap reads these bytes directly as
`u16::from_le_bytes`, so no signed value ever exists. The legacy conversion
(`raw + 65536` for negatives) remains as a tested helper, used only to replay old debug logs such
as `LXraw=32768 … LTraw=0 RTraw=-1`.

### Findings from the cross-check

The cross-check turned up three differences between the original specification and other projects.
**Everything the specification maps still works the same way.**

1. **Trigger bytes.** SDL reads the analogue triggers from bytes **19–22** and requires reports of
   at least 23 bytes. The specification uses bytes **5–8**. The shieldless-controller captures show
   the triggers in both places. `nvidiashieldcontrollerremap diagnose` prints both pairs (`alt19_22=(…)`), and
   `triggers.source = "bytes-19-22"` switches to SDL's location (falling back to 5–8 on short
   reports).
2. **Guide button.** The specification calls byte 17 bit 2 (`0x04`) "Home/Guide". SDL and the
   shieldless-controller captures agree that bit 2 is the **NVIDIA logo** button and that **Home** is
   bit 0 (`0x01`). Up to 1.1.0 this project had the two names the wrong way round. Since 1.1.1 both
   buttons are Guide, so Guide works whichever is right. `buttons.nvidia_button_as_guide = false`
   leaves only Home.
3. **Product IDs 0x7212 and 0x7213** are the SHIELD remotes of 2015 and 2017, not game controllers,
   and are never claimed by default. If you add another ID through
   `general.extra_product_ids`, the engine treats it as a 2017 controller, checks the report layout
   and releases the device (unhidden) when its state reports are shorter than 18 bytes.

The shieldless-controller captures show the same reports over USB and Bluetooth. That could not be
compared on hardware here. `nvidiashieldcontrollerremap diagnose`
prints a histogram of (report ID, length) so each transport can be verified quickly.

## The 2015 controller

The first generation (2015) reports itself as "NVIDIA Controller v01.03", vendor ID `0x0955`,
product ID `0x7210`, over USB. It uses a different layout. **No real 2015 controller has been tried.**
The facts come from two independent sources that agree with each other:

* SDL's driver (`SDL_hidapi_shield.c`, the V103 functions), and
* [ShieldControllerWinDriver](https://github.com/Syniurge/ShieldControllerWinDriver) by Syniurge, a
  Windows driver for this controller, which documents its HID report descriptor and rumble report.
  It has no licence, so none of its code is used here, only the facts below.

Input report `0x01`, 16 bytes:

| Offset | Field | Encoding |
|---|---|---|
| 0 | Report ID `0x01` | |
| 1 | A 0x01, B 0x02, X 0x04, Y 0x08, LB 0x10, RB 0x20, L3 0x40, R3 0x80 | bits |
| 2 | Start 0x02, Volume+ 0x08, Volume− 0x10, NVIDIA 0x20, Back 0x40, Home 0x80 → Guide | bits |
| 3 | D-pad hat | 0–7 as above, anything else is neutral |
| 4–5, 6–7 | Left stick X, Y | unsigned 16-bit LE, centre 32768 |
| 8–9, 10–11 | Right stick X, Y | unsigned 16-bit LE |
| 12–13, 14–15 | Left, right trigger | unsigned 16-bit LE |

The state is translated to the 2017 bit positions and then follows the same mapping. Two things
have no Xbox equivalent and are not mapped: the volume buttons, and the touchpad (report `0x02`).
On Linux they do nothing while the controller is hidden. On Windows the touchpad is not hidden, so
it may still move the mouse pointer.

**Rumble** is output report `0x01`, 7 bytes: left motor and right motor as unsigned 16-bit LE, then two
zero bytes. The 2017 host commands (`0x04`), including battery queries, are never sent to it.

**Finding it on Linux.** Its descriptor has another item between the "Generic Desktop" usage page
and the "Game Pad" usage, so the descriptor is walked item by item instead of matching fixed bytes.

## Output mapping

* **Buttons** use the XInput `wButtons` bits.
* **Sticks:** `x = raw − 32768`, `y = 32768 − raw` (Y inverted), each half scaled by its own
  extent, so the centre is exactly 0 and the end-stops reach exactly +32767 and −32768.
* **Deadzone:** 1800 raw units by default, applied per axis. The output ramps from 0 at the
  deadzone edge, so there is no jump; `rescale = false` gives a hard cut-off instead. A radial
  mode is also available. The v4 script wasn't available, so its exact deadzone algorithm could
  not be compared. The per-axis raw-unit threshold matches the specification.
* **Triggers:** `t = clamp((raw − deadzone) / (full_scale − deadzone), 0, 1) ^ curve`, computed in
  floating point on the full 16-bit value and quantised once, to 0–255 (XInput/evdev) and
  0–65535. Every stage is monotonic.

| Profile | Deadzone | Full scale | Curve | Notes |
|---|---|---|---|---|
| `linear` (default) | 250 | 65535 | 1.0 | Calibrated to the observed 0–65535 travel |
| `legacy-v4` | 250 | 8000 | 0.65 | The earlier parameters; saturates at about 12 % of travel |
| `custom` | any | any > deadzone | 0.1–10 | |

The `legacy-v4` formula is reconstructed from the three documented parameters. It is pinned by
tests (8000 → 255, curve shape) and can be compared with the v4 script once it is supplied.

## Host commands (report 0x04 → response 0x03)

Both SDL and the kernel driver agree on this framing: a 33-byte output report
`[0x04, command, byte2, payload…]`, answered by input report `[0x03, command, …]`. Report 0x03
**never** changes the controller state (this is tested).

| Command | Purpose | Payload | Status in NvidiaShieldControllerRemap |
|---|---|---|---|
| `0x39` | Haptics (rumble) | `[0x01, left 0–32, right 0–32]` | Implemented; **opt-in** (`rumble.enabled`). Re-sent every 400 ms while active, because the controller stops its motors on its own (SDL does the same every 500 ms) |
| `0x07` | Battery | see below | Status output only, **opt-in**, experimental |
| `0x3A` | Charger | byte 3 connected, 4 type, 5 state | Status output only |

Byte 2: SDL puts a sequence number here, the kernel driver puts 0. NvidiaShieldControllerRemap sends 0, as the
NVIDIA-authored driver does.

**Battery.** SDL reads report byte 5 as a level from 0 to 5 (×20 %). The kernel driver calls byte 5
reserved and reads a percentage at report byte 14. An answer captured by shieldless-controller holds
both: 88 % at byte 14 and level 5 at byte 5. This project has not seen it on a real controller, so
`nvidiashieldcontrollerremap status` shows both, labelled experimental. Nothing is reported to games.

**macOS:** SDL notes that output reports to this controller hang for several seconds on macOS, so
the macOS backend never sends commands. That means no rumble on macOS.

## Virtual controller identities

| Platform | Identity | Notes |
|---|---|---|
| Windows | ViGEmBus Xbox 360 wired target (045E:028E) | XInput user index assigned by Windows |
| Linux | uinput, BUS_USB 045E:028E version 0x0114, name "NvidiaShieldControllerRemap Virtual X-Box 360 Pad" | Same key codes (BTN_A, BTN_B, BTN_X=0x133, BTN_Y=0x134, …), axis ranges (sticks ±32768, triggers 0–255, hat ±1) and Y convention (up = negative) as `xpad`, so stock SDL, Steam and Wine mappings apply. FF_RUMBLE is supported |
| macOS | IOHIDUserDevice 045E:028E **version 0**, Xbox 360 20-byte report layout, Y up = negative | Descriptor written for this project from the HID Usage Tables (see `src/core/src/x360_hid.rs`). Version 0 is the identity SDL's Xbox 360 driver accepts on macOS (the one Steam's virtual gamepad uses); macOS forces the transport to `Virtual` |

The Microsoft vendor and product IDs are used only because games recognise the controller *type*
by them. Every user-visible name identifies the device as a NvidiaShieldControllerRemap virtual controller.
