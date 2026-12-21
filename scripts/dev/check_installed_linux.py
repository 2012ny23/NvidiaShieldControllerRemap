#!/usr/bin/env python3
"""Checks an installed and running NvidiaShieldControllerRemap service on Linux.

Plugs in simulated 2017 and 2015 SHIELD controllers (/dev/uhid) and checks, for each one, that
every button, stick, trigger and D-pad direction arrives on the virtual Xbox 360 controller, that
other programs cannot open the physical controller, that `summary` reports it as working, and that
the virtual controller disappears when the controller is unplugged.

Usage (as root): check_installed_linux.py [path of the installed program]
"""
import glob
import os
import pwd
import stat
import struct
import subprocess
import sys
import time

PROGRAM = sys.argv[1] if len(sys.argv) > 1 else "nvidiashieldcontrollerremap"
SERVICE_USER = "nvidiashieldcontrollerremap"
UHID_DESTROY, UHID_CREATE2, UHID_INPUT2 = 1, 11, 12
EVENT_SIZE = 4 + 128 + 64 + 64 + 2 + 2 + 4 * 4 + 4096
BUS_VIRTUAL = 0x06  # keeps the kernel's own hid-nvidia-shield driver away
EV_KEY, EV_ABS = 1, 3
C = 0x8000  # stick centre

# evdev codes of the Xbox 360 pad (kernel xpad conventions)
KEYS = {"A": 304, "B": 305, "X": 307, "Y": 308, "LB": 310, "RB": 311, "Back": 314, "Start": 315,
        "Guide": 316, "L3": 317, "R3": 318}
DPAD = {"Up": (0, 17, -1), "Right": (2, 16, 1), "Down": (4, 17, 1), "Left": (6, 16, -1)}
FACE = {"A": 0x01, "B": 0x02, "X": 0x04, "Y": 0x08, "LB": 0x10, "RB": 0x20, "L3": 0x40, "R3": 0x80}


def report_2017(main=0, start=0, system=0, hat=128, lx=C, ly=C, rx=C, ry=C, lt=0, rt=0):
    return struct.pack("<BBBBB6HB", 1, 0, hat, main, start, lt, rt, lx, ly, rx, ry, system)


def report_2015(main=0, second=0, hat=128, lx=C, ly=C, rx=C, ry=C, lt=0, rt=0):
    return struct.pack("<BBBB6H", 1, main, second, hat, lx, ly, rx, ry, lt, rt)


MODELS = [
    dict(name="NVIDIA Controller v01.04", pid=0x7214, uniq="00:11:22:33:44:55", report=report_2017,
         descriptor=bytes.fromhex("05010905a101 85010600ff0901 150026ff0075089511 8102"
                                  "8503090295208102 8504090395209102 c0"),
         extra={"Start": dict(start=1), "Back": dict(system=2), "Guide": dict(system=4)}),
    dict(name="NVIDIA Controller v01.03", pid=0x7210, uniq="00:11:22:33:44:66", report=report_2015,
         descriptor=bytes.fromhex("050115000905a101 85010600ff0901 26ff007508950f8102"
                                  "a101090295069102c0 c0 05010902a101 85020600ff090395058102 c0"),
         extra={"Start": dict(second=0x02), "Back": dict(second=0x40), "Guide": dict(second=0x80)}),
]


def wait(what, f, timeout=15):
    end = time.time() + timeout
    while time.time() < end:
        v = f()
        if v:
            return v
        time.sleep(0.05)
    raise SystemExit(f"FAILED: timed out waiting for {what}")


def virtual_pad():
    for p in glob.glob("/sys/class/input/event*/device/phys"):
        try:
            if open(p).read().startswith("nvidiashieldcontrollerremap/"):
                return "/dev/input/" + p.split("/")[4]
        except OSError:
            pass
    return None


def physical_nodes(pid):
    out = []
    for d in glob.glob(f"/sys/bus/hid/devices/*:0955:{pid:04X}.*"):
        out += ["/dev/" + os.path.basename(p) for p in glob.glob(d + "/hidraw/hidraw*")]
        out += ["/dev/input/" + os.path.basename(p) for p in glob.glob(d + "/input/input*/event*")]
    return out


def hidden(node):
    st = os.stat(node)
    acl = subprocess.run(["getfacl", "-cp", node], capture_output=True, text=True).stdout
    return (st.st_uid == pwd.getpwnam(SERVICE_USER).pw_uid and stat.S_IMODE(st.st_mode) & 0o077 == 0
            and not any(l.startswith("user:") and not l.startswith("user::") for l in acl.splitlines()))


def check(model):
    uhid = os.open("/dev/uhid", os.O_RDWR | os.O_NONBLOCK)

    def send(ev):
        os.write(uhid, ev.ljust(EVENT_SIZE, b"\0"))

    def push(**kw):
        r = model["report"](**kw)
        send(struct.pack("=IH", UHID_INPUT2, len(r)) + r)

    d = model["descriptor"]
    send(struct.pack("=I128s64s64sHHIIII", UHID_CREATE2, model["name"].encode(), b"check", model["uniq"].encode(),
                     len(d), BUS_VIRTUAL, 0x0955, model["pid"], 0, 0) + d)
    pad = wait("the virtual Xbox controller", virtual_pad)
    nodes = wait("the physical controller", lambda: physical_nodes(model["pid"]))
    wait("the physical controller to be hidden", lambda: all(hidden(n) for n in nodes))
    fd = wait("access to the virtual controller", lambda: os.open(pad, os.O_RDONLY | os.O_NONBLOCK))
    size = struct.calcsize("llHHi")

    def events_until(label, done):
        """Collects button and axis events until done(events); returns them."""
        seen = []

        def got():
            try:
                data = os.read(fd, size * 64)
            except BlockingIOError:
                return False
            seen.extend(e[2:] for e in struct.iter_unpack("llHHi", data) if e[2] in (EV_KEY, EV_ABS))
            return done(seen)
        try:
            wait(label, got, 3)
        except SystemExit:
            raise SystemExit(f"FAILED: {model['name']}: {label}: got {seen}")
        return seen

    def expect(label, kind, code, ok, **kw):
        """Moves one control and lets go; nothing else may move, and it must return to rest."""
        for step, good, args in [(label, ok, kw), (label + " released", lambda v: abs(v) < 300, {})]:
            push(**args)
            seen = events_until(step, lambda s: any(e[:2] == (kind, code) and good(e[2]) for e in s))
            others = [e for e in seen if e[:2] != (kind, code)]
            if others:
                raise SystemExit(f"FAILED: {model['name']}: {step}: something else moved too: {others}")

    push()
    time.sleep(0.2)
    try:
        os.read(fd, size * 64)
    except BlockingIOError:
        pass
    tests = [(name, EV_KEY, code, lambda v: v == 1, model["extra"].get(name) or dict(main=FACE[name]))
             for name, code in KEYS.items()]
    tests += [("D-pad " + name, EV_ABS, code, lambda v, want=value: v == want, dict(hat=hat))
              for name, (hat, code, value) in DPAD.items()]
    high, low = (lambda v: v >= 32000), (lambda v: v <= -32000)
    # Up is negative on Linux, as with the kernel's xpad driver.
    tests += [("LT", EV_ABS, 2, lambda v: v == 255, dict(lt=0xFFFF)), ("RT", EV_ABS, 5, lambda v: v == 255, dict(rt=0xFFFF)),
              ("left stick right", EV_ABS, 0, high, dict(lx=0xFFFF)), ("left stick left", EV_ABS, 0, low, dict(lx=0)),
              ("right stick right", EV_ABS, 3, high, dict(rx=0xFFFF)), ("right stick left", EV_ABS, 3, low, dict(rx=0)),
              ("left stick up", EV_ABS, 1, low, dict(ly=0)), ("left stick down", EV_ABS, 1, high, dict(ly=0xFFFF)),
              ("right stick up", EV_ABS, 4, low, dict(ry=0)), ("right stick down", EV_ABS, 4, high, dict(ry=0xFFFF))]
    for label, kind, code, ok, kw in tests:
        expect(label, kind, code, ok, **kw)
    n = len(tests)

    text = subprocess.run([PROGRAM, "summary"], capture_output=True, text=True, check=True).stdout
    if "working as Xbox controller 1" not in text:
        raise SystemExit(f"FAILED: summary says:\n{text}")
    send(struct.pack("=I", UHID_DESTROY))
    wait("the virtual controller to disappear", lambda: virtual_pad() is None)
    os.close(fd)
    os.close(uhid)
    print(f"ok: {model['name']}: {n} inputs correct, {len(nodes)} physical nodes hidden, removed on unplug")


for m in MODELS:
    check(m)
