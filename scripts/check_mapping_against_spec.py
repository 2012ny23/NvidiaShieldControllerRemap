#!/usr/bin/env python3
"""Checks the mapping tables in docs/original-specification.txt against the Rust mapping, the
Python fixture generator and the Rust test tables. Exit status 1 on any mismatch."""
import re, sys
spec = open(sys.argv[1] if len(sys.argv) > 1 else 'docs/original-specification.txt', encoding='utf-8').read()
btn = {}
for m in re.finditer(r'^(A|B|X|Y|LB|RB|L3|R3|Start|Back|Home)(?:[ /][^|\n]*)?\| (\d+)\| (0x[0-9A-Fa-f]+)\s*$', spec, re.M):
    k = {'Home': 'Guide'}.get(m.group(1), m.group(1))
    assert k not in btn, ("duplicate", k)
    btn[k] = (int(m.group(2)), int(m.group(3), 16))
axes = {}
for m in re.finditer(r'^(Left stick X|Left stick Y|Right stick X|Right stick Y|Left analog trigger \(LT\)|Right analog trigger \(RT\))\| (\d+)–(\d+)\| (.*)$', spec, re.M):
    axes[m.group(1)] = (int(m.group(2)), int(m.group(3)), 'inverted' in m.group(4))
hat = {int(m.group(1)): m.group(2) for m in re.finditer(r'^(\d+)\| (Up|Up-right|Right|Down-right|Down|Down-left|Left|Up-left|Neutral)\s*$', spec, re.M)}
assert len(btn) == 11, btn; assert len(axes) == 6, axes; assert len(hat) == 9, hat
print("parsed from spec:", len(btn), "buttons,", len(axes), "axes,", len(hat), "hat values")
rs = open('src/core/src/mapping.rs').read()
code = {v: (3, int(k,16)) for k,v in re.findall(r'\((0x[0-9a-fA-F]{2}), xb::([A-Z_]+)\)', rs)}
code['START'] = (4, int(re.search(r'START_MASK: u8 = (0x\w+)', rs).group(1),16))
code['BACK'] = (17, int(re.search(r'BACK_MASK: u8 = (0x\w+)', rs).group(1),16))
# The specification calls this bit Home; it is the NVIDIA button, which is Guide by default.
assert 'nvidia_button_as_guide: true' in open('src/core/src/config.rs').read()
code['GUIDE'] = (17, int(re.search(r'NVIDIA_MASK: u8 = (0x\w+)', rs).group(1),16))
names = {'A':'A','B':'B','X':'X','Y':'Y','LB':'LEFT_SHOULDER','RB':'RIGHT_SHOULDER','L3':'LEFT_THUMB','R3':'RIGHT_THUMB','Start':'START','Back':'BACK','Guide':'GUIDE'}
gen = {n:(int(b),int(m,16)) for n,b,m in re.findall(r'\("(\w+)", (\d+), (0x\w+)\)', open('scripts/make_synthetic_capture.py').read())}
tst = {n:(int(b),int(m,16)) for n,b,m in re.findall(r'\("(\w+)", (\d+), (0x\w+), xi::', open('tests/lib.rs').read())}
bad = 0
for k, v in btn.items():
    row = (code.get(names[k]), gen.get(k), tst.get(k)); good = all(r == v for r in row); bad += not good
    print(f"  {k:6} spec byte {v[0]:2} mask {v[1]:#04x} | rust {row[0]} generator {row[1]} tests {row[2]}  {'OK' if good else 'MISMATCH'}")
off = {k:int(v) for k,v in re.findall(r'(lt|rt|lx|ly|rx|ry): le16\(buf, (\d+)\)', open('src/core/src/report.rs').read())}
cfg = open('src/core/src/config.rs').read()
inv = {'ly': 'invert_left_y: true' in cfg, 'ry': 'invert_right_y: true' in cfg}
for name, key in [('Left stick X','lx'),('Left stick Y','ly'),('Right stick X','rx'),('Right stick Y','ry'),('Left analog trigger (LT)','lt'),('Right analog trigger (RT)','rt')]:
    s0, s1, sinv = axes[name]; good = off[key] == s0 and s1 == s0 + 1 and sinv == inv.get(key, False); bad += not good
    print(f"  {name:26} spec {s0}-{s1}{' inverted' if sinv else '':9} | rust offset {off[key]}{' inverted' if inv.get(key) else ''}  {'OK' if good else 'MISMATCH'}")
dp = open('src/core/src/dpad.rs').read()
exp = {0:'U',1:'U | R',2:'R',3:'D | R',4:'D',5:'D | L',6:'L',7:'U | L'}
for k,v in exp.items():
    good = re.search(rf'\n\s*{k} => {re.escape(v)},', dp) is not None; bad += not good
    print(f"  hat {k} spec {hat[k]:10} | rust {v:6}  {'OK' if good else 'MISMATCH'}")
good = '_ => 0' in dp and hat[128] == 'Neutral'; bad += not good
print(f"  hat 128 spec Neutral    | rust default arm => 0  {'OK' if good else 'MISMATCH'}")
print("RESULT:", "ALL 26 SPEC ENTRIES MATCH" if bad == 0 else f"{bad} MISMATCH(ES)")
sys.exit(1 if bad else 0)
