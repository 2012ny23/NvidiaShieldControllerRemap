#!/usr/bin/env python3
"""End-to-end test of the unpacked extension in real Chromium, with a simulated SHIELD controller.

    python3 browser/chrome/test/e2e_chromium.py [--shots DIR]

Needs Python Playwright with its Chromium. Loads browser/chrome as an extension, opens a local
page (plus an iframe), installs test/fakes.js before the extension's content scripts, and
checks what navigator.getGamepads() returns in both modes, the event patching, the
"Use exact mapping" prompt, the tester page and the popup.
"""
import argparse
import functools
import hashlib
import http.server
import json
import os
import shutil
import sys
import tempfile
import threading

from playwright.sync_api import sync_playwright

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = os.path.dirname(HERE)
FAKES = os.path.join(HERE, "fakes.js")

PAGE = """<!DOCTYPE html><html><head><meta charset=utf-8><title>game</title></head><body>
<h1>Pretend web game</h1><iframe src="/frame.html"></iframe>
<script>
  window.seen = [];
  addEventListener('gamepadconnected', (e) => seen.push([e.gamepad.mapping, e.gamepad.id]));
</script></body></html>"""
FRAME = "<!DOCTYPE html><html><body>frame</body></html>"
# A site with Trusted Types enforced and no inline styles allowed (meta CSP).
STRICT = """<!DOCTYPE html><html><head><meta charset=utf-8>
<meta http-equiv="Content-Security-Policy" content="require-trusted-types-for 'script'; style-src 'self'; script-src 'self'">
<title>strict</title></head><body><h1>Strict site</h1></body></html>"""


def extension_id(path):
    """Chrome's id for an unpacked extension: sha256 of its absolute path, first 16 bytes, a-p."""
    digest = hashlib.sha256(os.path.realpath(path).encode()).hexdigest()[:32]
    return "".join(chr(ord("a") + int(c, 16)) for c in digest)


class QuietHandler(http.server.SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def serve(root):
    handler = functools.partial(QuietHandler, directory=root)
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    return httpd


results = []


def check(name, ok, detail=""):
    results.append((name, bool(ok)))
    print(("PASS " if ok else "FAIL ") + name + (f"  [{detail}]" if detail and not ok else ""))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shots", help="write screenshots of the tester page, popup and prompt here")
    ap.add_argument("--ext", default=EXT, help="extension folder to load (default: browser/chrome)")
    args = ap.parse_args()
    ext = os.path.realpath(args.ext)
    with open(os.path.join(ext, "manifest.json")) as f:
        version = json.load(f)["version"]
    site = tempfile.mkdtemp()
    with open(os.path.join(site, "index.html"), "w") as f:
        f.write(PAGE)
    with open(os.path.join(site, "frame.html"), "w") as f:
        f.write(FRAME)
    with open(os.path.join(site, "strict.html"), "w") as f:
        f.write(STRICT)
    httpd = serve(site)
    url = f"http://127.0.0.1:{httpd.server_address[1]}"
    profile = tempfile.mkdtemp()
    errors = []
    try:
        with sync_playwright() as p:
            ctx = p.chromium.launch_persistent_context(
                profile, channel="chromium", headless=True,
                args=[f"--disable-extensions-except={ext}", f"--load-extension={ext}"],
                viewport={"width": 820, "height": 1000}, color_scheme="dark",
            )
            ctx.add_init_script(path=FAKES)
            page = ctx.new_page()
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.goto(url + "/index.html")
            page.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")

            check("content script runs in the page (MAIN world)", page.evaluate("() => window.__nvidiaShieldControllerRemapPage.version") == version)
            frame = page.frames[1]
            frame.wait_for_load_state()
            check("content script runs in iframes", frame.evaluate("() => !!window.__nvidiaShieldControllerRemapPage"))
            check("installed before NvidiaShieldControllerRemap (test harness order)",
                  page.evaluate("() => typeof __fake === 'object' && navigator.getGamepads.toString().includes('remap')"))

            # Chrome layout (no WebHID access yet): raw button 11 = Start, 5 = Home, 2 = NVIDIA.
            r = page.evaluate("""() => {
              const b = (on) => Array.from({length: 15}, (_, i) => ({pressed: on.includes(i), touched: on.includes(i), value: on.includes(i) ? 1 : 0}));
              const pressed = (g) => g.buttons.map((x, i) => x.pressed ? i : -1).filter(i => i >= 0);
              const out = {};
              for (const [name, raw] of Object.entries({A: 0, B: 1, X: 3, Y: 4, LB: 6, RB: 7, Back: 8, Start: 11, L3: 13, R3: 14, Home: 5, NVIDIA: 2})) {
                __fake.press({buttons: b([raw])});
                out[name] = pressed(navigator.getGamepads()[0]);
              }
              const axes = __fake.mk().axes; axes[0] = 1; axes[1] = -1; axes[3] = 1; axes[9] = -1;
              __fake.press({axes});
              const g = navigator.getGamepads()[0];
              out.axes = g.axes; out.lt = g.buttons[6].value; out.up = g.buttons[12].pressed;
              out.mapping = g.mapping; out.id = g.id; out.len = g.buttons.length; out.mode = g.nvidiaShieldControllerRemap;
              out.isGamepad = g instanceof Gamepad; out.isButton = g.buttons[0] instanceof GamepadButton;
              out.frozen = Object.isFrozen(g.axes);
              const other = {id: 'Some Pad (Vendor: 1234 Product: 5678)', index: 1, connected: true, mapping: '', axes: [], buttons: []};
              __fake.pads[1] = other;
              out.passthrough = navigator.getGamepads()[1] === other;
              __fake.pads[1] = null;
              return out;
            }""")
            want = {"A": [0], "B": [1], "X": [2], "Y": [3], "LB": [4], "RB": [5], "Back": [8], "Start": [9],
                    "L3": [10], "R3": [11], "Home": [16], "NVIDIA": [16, 17]}
            for k, v in want.items():
                check(f"Chrome layout: {k} -> standard button {v[0]}", r[k] == v, r[k])
            check("Chrome layout: sticks, trigger and D-pad", r["axes"] == [1, -1, 0, 0] and r["lt"] == 1 and r["up"], r)
            check("standard mapping with Xbox identity", r["mapping"] == "standard" and r["id"].startswith("Xbox 360 Controller (STANDARD GAMEPAD"), r["id"])
            check("18 buttons (17 standard + NVIDIA)", r["len"] == 18)
            check("objects pass instanceof Gamepad / GamepadButton", r["isGamepad"] and r["isButton"])
            check("mode reported as chrome-layout", r["mode"] == "chrome-layout")
            check("other controllers are passed through untouched", r["passthrough"])

            # Events: listeners added by the page see the remapped gamepad.
            seen = page.evaluate("""() => {
              const e = new Event('gamepadconnected');
              Object.defineProperty(e, 'gamepad', {value: __nvidiaShieldControllerRemapPage.rawGamepads()[0], configurable: true});
              dispatchEvent(e);
              return window.seen;
            }""")
            check("gamepadconnected events carry the remapped gamepad", seen and seen[-1][0] == "standard", seen)

            # Prompt: appears once a SHIELD button is pressed and the site has no WebHID access.
            page.evaluate("""() => { const b = Array.from({length: 15}, (_, i) => ({pressed: i === 0, touched: i === 0, value: i === 0 ? 1 : 0})); __fake.press({buttons: b}); navigator.getGamepads(); }""")
            page.wait_for_selector("[data-nvidiashieldcontrollerremap]", timeout=3000)
            check("exact-mapping prompt appears after a button press", True)
            if args.shots:
                page.screenshot(path=os.path.join(args.shots, "prompt.png"))
            page.click("[data-nvidiashieldcontrollerremap] >> text=Use exact mapping")
            page.wait_for_function("() => __fake.device.opened")
            check("prompt asks Chrome for the controller and opens it", True)

            # Exact mode: decoded from the controller's report; Chrome's own numbers are ignored.
            r = page.evaluate("""() => {
              const b = Array.from({length: 15}, (_, i) => ({pressed: i === 1, touched: i === 1, value: i === 1 ? 1 : 0}));
              __fake.press({buttons: b});            // Chrome says raw button 1 (B)...
              const rep = [1, 0, 128, 0x01, 0, 0xff, 0xff, 0, 0, 0, 128, 0, 0, 0, 128, 0, 128, 0x01];
              __fake.report(rep);                     // ...the controller says A + LT full + LY up + Home
              const g = navigator.getGamepads()[0];
              return {mode: g.nvidiaShieldControllerRemap, pressed: g.buttons.map((x, i) => x.pressed ? i : -1).filter(i => i >= 0),
                      lt: g.buttons[6].value, axes: g.axes, ts: g.timestamp > 1};
            }""")
            check("exact mode takes over once the controller reports", r["mode"] == "exact", r)
            check("exact mode: A, LT and Guide(Home) from the report", r["pressed"] == [0, 6, 16] and r["lt"] == 1, r)
            check("exact mode: left stick up = -1", r["axes"] == [0, -1, 0, 0], r)
            check("exact mode: timestamp from the report", r["ts"])

            # "Not now" is remembered for the site.
            page2 = ctx.new_page()
            page2.goto(url + "/index.html")
            page2.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")
            page2.evaluate("() => { localStorage.removeItem('nvidiaShieldControllerRemap.exactPrompt'); }")
            page2.reload()
            page2.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")
            page2.evaluate("""() => { const b = Array.from({length: 15}, (_, i) => ({pressed: i === 0, touched: i === 0, value: i === 0 ? 1 : 0})); __fake.press({buttons: b}); navigator.getGamepads(); }""")
            page2.wait_for_selector("[data-nvidiashieldcontrollerremap]", timeout=3000)
            page2.click("[data-nvidiashieldcontrollerremap] >> text=Not now")
            page2.reload()
            page2.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")
            page2.evaluate("""() => { const b = Array.from({length: 15}, (_, i) => ({pressed: i === 0, touched: i === 0, value: i === 0 ? 1 : 0})); __fake.press({buttons: b}); navigator.getGamepads(); }""")
            page2.wait_for_timeout(600)
            check("'Not now' is remembered for the site", page2.query_selector("[data-nvidiashieldcontrollerremap]") is None)

            # Strict site: Trusted Types + strict CSP must not break the prompt or the remap.
            strict = ctx.new_page()
            strict.on("pageerror", lambda e: errors.append("strict: " + str(e)))
            strict.goto(url + "/strict.html")
            strict.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")
            strict.evaluate("() => localStorage.removeItem('nvidiaShieldControllerRemap.exactPrompt')")  # same origin as the 'Not now' test
            strict.reload()
            strict.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")
            ok = strict.evaluate("""() => { const b = Array.from({length: 15}, (_, i) => ({pressed: i === 11, touched: i === 11, value: i === 11 ? 1 : 0})); __fake.press({buttons: b}); return navigator.getGamepads()[0].buttons[9].pressed; }""")
            strict.wait_for_selector("[data-nvidiashieldcontrollerremap]", timeout=3000)
            styled = strict.evaluate("() => getComputedStyle(document.querySelector('[data-nvidiashieldcontrollerremap]').shadowRoot.querySelector('.go')).backgroundColor")
            check("strict site (Trusted Types, strict CSP): remap and styled prompt work", ok and styled == "rgb(124, 194, 66)", styled)

            # Cost per call (games poll every frame).
            ms = page.evaluate("""() => { const t = performance.now(); for (let i = 0; i < 20000; i++) navigator.getGamepads(); return (performance.now() - t) / 20000; }""")
            check(f"getGamepads() cost per call is small ({ms*1000:.1f} µs)", ms < 0.2, ms)

            # Tester page and popup (extension pages).
            ext_id = extension_id(ext)
            tester = ctx.new_page()
            tester.on("pageerror", lambda e: errors.append("tester: " + str(e)))
            tester.goto(f"chrome-extension://{ext_id}/tester.html")
            tester.wait_for_function("() => !!window.__nvidiaShieldControllerRemapPage")
            tester.evaluate("""() => {
              const b = Array.from({length: 15}, (_, i) => ({pressed: [0, 7].includes(i), touched: false, value: [0, 7].includes(i) ? 1 : 0}));
              const axes = __fake.mk().axes; axes[0] = 0.6; axes[1] = -0.5; axes[5] = 0.4; axes[4] = 0.3;
              __fake.press({buttons: b, axes});
            }""")
            tester.wait_for_timeout(300)
            check("no site prompt on the tester page", tester.query_selector("[data-nvidiashieldcontrollerremap]") is None)
            badge = tester.inner_text("#badge")
            check("tester page shows the remapped controller", badge == "Chrome layout", badge)
            lit = tester.eval_on_selector_all(".btnc.on", "els => els.map(e => e.textContent)")
            check("tester page lights A, RB and the half-pressed RT", lit == ["A", "RB", "RT"], lit)
            if args.shots:
                tester.screenshot(path=os.path.join(args.shots, "tester.png"), full_page=True)
            popup = ctx.new_page()
            popup.set_viewport_size({"width": 352, "height": 420})
            popup.on("pageerror", lambda e: errors.append("popup: " + str(e)))
            popup.goto(f"chrome-extension://{ext_id}/popup.html")
            check("popup shows the version", popup.inner_text("#v") == version)
            if args.shots:
                popup.screenshot(path=os.path.join(args.shots, "popup.png"))

            # Settings page: a change must reach a page that is already open, and its frames.
            game = ctx.new_page()
            game.goto(url + "/index.html")
            hold = """() => {
              const b = Array.from({length: 15}, (_, i) => ({pressed: i === 0, touched: i === 0, value: i === 0 ? 1 : 0}));
              const axes = __fake.mk().axes; axes[0] = 1;
              __fake.press({buttons: b, axes});
              const g = navigator.getGamepads()[0];
              return [g.buttons.map((x, i) => x.pressed ? i : -1).filter(i => i >= 0), g.axes.map(Math.round)];
            }"""
            check("without settings A is A", game.evaluate(hold) == [[0], [1, 0, 0, 0]], game.evaluate(hold))
            opts = ctx.new_page()
            opts.on("pageerror", lambda e: errors.append("settings: " + str(e)))
            opts.goto(f"chrome-extension://{ext_id}/settings.html")
            opts.select_option('select[data-table="remap"][data-id="a"]', "b")
            opts.check("#swapSticks")
            opts.wait_for_function("() => document.getElementById('saved').textContent === 'Saved.'")
            game.wait_for_timeout(300)
            check("settings reach an open page", game.evaluate(hold) == [[1], [0, 0, 1, 0]], game.evaluate(hold))
            check("settings reach its frames", game.frames[1].evaluate(hold)[0] == [1])
            game.reload()
            game.wait_for_timeout(300)
            check("settings are kept after a reload", game.evaluate(hold)[0] == [1])
            opts.select_option("#layerButton", "nvidia")
            opts.select_option('select[data-table="layer"][data-id="b"]', "up")
            opts.check('[data-turbo="a"]')
            game.bring_to_front()  # Chrome slows down the timers of a page in the background
            # A slow computer needs a while for this. Until then the button is held all the time.
            game.wait_for_function("() => !navigator.getGamepads()[0].buttons[1].pressed", polling=5, timeout=10000)
            presses = game.evaluate("""async () => {
              let presses = 0, last = false, stamp = 0, older = 0, reads = 0;
              const end = performance.now() + 1000;
              while (performance.now() < end) {
                const g = navigator.getGamepads()[0];
                reads++;
                if (g.timestamp < stamp) older++;
                stamp = g.timestamp;
                if (g.buttons[1].pressed && !last) presses++;
                last = g.buttons[1].pressed;
                await new Promise((r) => setTimeout(r, 5));
              }
              return [presses, older, reads];
            }""")
            check("turbo repeats about 10 times a second", 8 <= presses[0] <= 12 and presses[1] == 0, presses)
            if args.shots:
                opts.set_viewport_size({"width": 820, "height": 1300})
                opts.screenshot(path=os.path.join(args.shots, "settings.png"), full_page=True)
                opts.emulate_media(color_scheme="light")
                opts.set_viewport_size({"width": 420, "height": 900})
                opts.screenshot(path=os.path.join(args.shots, "settings-small.png"), full_page=True)
            opts.reload()
            opts.wait_for_timeout(200)
            check("settings page shows what was saved",
                  opts.input_value("#layerButton") == "nvidia" and opts.is_checked('[data-turbo="a"]'))
            opts.click("#reset")
            game.wait_for_timeout(300)
            check("reset brings the normal buttons back", game.evaluate(hold) == [[0], [1, 0, 0, 0]])
            check("no JavaScript errors in pages, tester or popup", not errors, errors)
            ctx.close()
    finally:
        httpd.shutdown()
        shutil.rmtree(profile, ignore_errors=True)
        shutil.rmtree(site, ignore_errors=True)
    failed = [n for n, ok in results if not ok]
    print(f"\n{len(results) - len(failed)}/{len(results)} checks passed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
