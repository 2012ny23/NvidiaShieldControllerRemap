# Controller simulator

`src/sim` simulates the 2015 and the 2017 SHIELD controller, so the driver, or any other program, can
be tested without one. It sends the same bytes as the controller, and understands what a driver sends
back: rumble on both, and battery, charger, LED, firmware and board requests on the 2017 one.

**The simulator is only as right as [controller-protocol.md](controller-protocol.md).** It has not
been compared with a real controller; see [What is assumed](#what-is-assumed).

## Choose how to use it

| You want to | Use |
|---|---|
| test the driver in Rust, on any system | [`Host`](#rust) |
| test from Python or another language | [`shield_sim.py`](#python) or the [JSON protocol](#json-protocol) |
| look at the bytes, or make a capture | [`shield-sim run`](#command-line) |
| have Steam, a game or the installed driver see a controller | [`--device`](#a-device-that-every-program-can-see) (Linux) |

The simulator is a developer tool and is not part of the installers. Build the program with
`cargo build --release -p nvidiashieldcontrollerremap-sim`; it ends up at `target/release/shield-sim`.

## Rust

```rust
use shield_sim::{Button, Host, Model, Side};
use std::time::Duration;

let host = Host::start(Default::default());          // the real driver engine, in memory
let mut pad = host.connect(Model::Shield2015)?;      // or Shield2017
pad.press(Button::A)?;
pad.stick(Side::Left, 0.0, 1.0)?;                    // up
let xbox = host.wait_for(&mut pad, Duration::from_secs(5), |s| s.ly == 32767)?;

host.rumble(&pad, 0xFFFF, 0);                        // a game rumbles (needs rumble.enabled)
pad.wait(Duration::from_millis(50))?;
pad.controller().rumble();                           // what the motors do now
pad.problems();                                      // output reports a controller would not accept
```

A `Device` handles rumble and other output reports only inside calls such as `wait`, so nothing
happens behind a test's back. Below `Host` there are `Device` with any `Link`, and `Controller`, which
does no I/O at all. `src/sim/tests/simulator.rs` has an example of everything.

## Python

```python
from shield_sim import Simulator          # src/sim/python/shield_sim.py, no other packages needed

with Simulator() as sim:
    pad = sim.connect(2017)
    result = pad.do("press A & trigger right 1; wait 100ms; neutral")
    for report in result["reports"]:
        print(report["at_ms"], report["hex"])
```

## Scripts

One command per line, or several separated by `;`. `&` joins changes that happen at the same moment
and arrive in one report. `#` starts a comment.

| Command | Meaning |
|---|---|
| `press A B`, `release A` | Buttons: `A B X Y LB RB L3 R3 Start Back Home Nvidia`, and on the 2015 controller `volume-up volume-down` |
| `tap A 100ms` | Press, wait, release (50 ms if no time is given) |
| `dpad up-right`, `dpad off` | D-pad |
| `stick left X Y` | −1 to 1 each; positive Y is up |
| `trigger right V` | 0 to 1 |
| `stick-raw left X Y`, `trigger-raw right V` | 0 to 65535 as in the report: centre 32768, larger Y is **down** |
| `neutral` | Let go of everything |
| `wait 1.5s`, `wait 20ms` | Let time pass |
| `repeat 3` … `end` | Repeat what is between |
| `touch X Y`, `touch off`, `touch-click on` | Touchpad, 0 to 1 from the top left (2015) |
| `battery 40`, `charger on` | What the controller answers when asked (2017) |
| `unplug`, `plug` | Lose and restore the connection |
| `noise 500`, `noise off` | Random stick movement of up to this many raw units, the same on every run |
| `drop 3` | Lose the next 3 state reports |
| `truncate 5`, `truncate off` | Cut state reports to 5 bytes |
| `raw 01 ff …` | Send exactly these bytes |

A mistake in a script is reported with its line before anything is sent.
`src/sim/scripts/all-inputs.sim` uses every control that both controllers have.

## Command line

```sh
shield-sim run src/sim/scripts/all-inputs.sim --model 2015    # prints every report
shield-sim type --model 2017                                  # type commands yourself
```

A report is sent on every change. `--interval 8` also repeats the current state every 8 ms, and
`--short` makes the 2017 controller send 18 bytes instead of 33. The output for the 2017 controller
can be read by `nvidiashieldcontrollerremap replay`. Without `--device`, waits take no real time.

### A device that every program can see

On Linux, as root, `--device` creates the controller in the kernel (`/dev/uhid`). The installed driver
picks it up like a real one, and rumble from games is printed as it arrives:

```sh
sudo modprobe uhid
sudo target/release/shield-sim type --model 2015 --device
```

Linux lists it on a virtual bus instead of USB, which keeps the kernel's own SHIELD driver away.
Programs that only look at USB and Bluetooth controllers do not see it directly. With this driver
running they see the virtual Xbox controller. There is no equivalent on Windows and macOS, where a
simulated system device needs a signed driver or Apple's approval.

## JSON protocol

`shield-sim serve` reads one JSON object per line and answers each with one line, in order. `id` is
optional and comes back unchanged. Every answer has `ok`; if it is `false`, `error` says why.

| Request | Answer |
|---|---|
| `{"cmd":"connect","model":"2015"}`, optional `"device":true`, `"interval_ms":8`, `"short_reports":true` | `controller` (its number), `name`, `vendor_id`, `product_id`, `descriptor` |
| `{"cmd":"do","controller":1,"script":"tap A"}` | `reports` (each with `at_ms` and `hex`) and the state |
| `{"cmd":"output","controller":1,"hex":"01ffff00800000"}` | the state, and the controller's answers in `reports` |
| `{"cmd":"state","controller":1}` | the state |
| `{"cmd":"disconnect","controller":1}` | |

The state is `at_ms`, `plugged`, `rumble` (`left` and `right`, 0 to 1), `problems` (new driver mistakes
since the last answer) and `xbox`: what this driver makes of the reports with its default settings, or
`null` while unplugged.

## What is assumed

Known from the project's specification, or from SDL's and the Linux kernel's drivers: the report
layouts, IDs, rumble formats, and the layout of the 2017 controller's answers.

Not known, so chosen:

- **Report timing.** Whether and how often a controller repeats an unchanged state. Default: it does not.
- **Length of the 2017 state report.** 33 bytes here. SDL needs at least 23, the specification 18.
- **When the motors stop by themselves.** After 1 second on the 2017 controller, never on the 2015
  one. SDL refreshes rumble every 500 ms, so the real time is probably a little longer than that.
- **The 2017 battery answer.** It contains both the percentage the kernel reads and the 0–5 level
  SDL reads, like the answer captured by the shieldless-controller project.
- **Trigger bytes 5–8 and 19–22** of the 2017 report always carry the same values.
- **Wrong output reports** are listed as problems and otherwise ignored.
- **The HID descriptor** has the right report IDs and sizes, but is not a copy of the real one.
- **Firmware version, serial number and battery voltages** are made up.

A capture from a real controller settles most of these: see the hardware report form on GitHub.
