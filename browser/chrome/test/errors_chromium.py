#!/usr/bin/env python3
"""Checks that the extension adds nothing to Chrome's own error list (the Errors button on
chrome://extensions) on pages and embedded frames that may not use controllers or WebHID.

Usage: errors_chromium.py [--ext FOLDER]
"""
import argparse
import http.server
import os
import shutil
import sys
import tempfile
import threading

from playwright.sync_api import sync_playwright

HERE = os.path.dirname(os.path.abspath(__file__))
HEADERS = {
    "/no-gamepad": ("Permissions-Policy", "gamepad=()"),
    "/no-hid": ("Permissions-Policy", "hid=()"),
    "/strict": ("Content-Security-Policy", "default-src 'none'; script-src 'unsafe-inline'; require-trusted-types-for 'script'"),
    "/sandboxed": ("Content-Security-Policy", "sandbox allow-scripts"),
}
PAGE = """<!DOCTYPE html><title>page</title><body><script>
window.result = null;
addEventListener('gamepadconnected', () => {});
try { navigator.getGamepads(); result = 'ok'; } catch (e) { result = e.name; }
</script>"""
FRAMES = """<iframe src="http://localhost:%(port)d/frame"></iframe>
<iframe src="http://localhost:%(port)d/frame" allow="gamepad"></iframe>
<iframe src="/frame" sandbox="allow-scripts"></iframe><iframe srcdoc="empty"></iframe><iframe></iframe>"""


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        body = PAGE
        if self.path == "/frames":  # localhost and 127.0.0.1 are different sites
            body += FRAMES % {"port": self.server.server_address[1]}
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        if self.path in HEADERS:
            self.send_header(*HEADERS[self.path])
        self.end_headers()
        self.wfile.write(body.encode())


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ext", default=os.path.dirname(HERE), help="extension folder to load (default: browser/chrome)")
    ext = os.path.realpath(ap.parse_args().ext)
    httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    url = f"http://127.0.0.1:{httpd.server_address[1]}"
    profile = tempfile.mkdtemp()
    failed = []
    try:
        with sync_playwright() as p:
            ctx = p.chromium.launch_persistent_context(
                profile, channel="chromium", headless=True,
                args=[f"--disable-extensions-except={ext}", f"--load-extension={ext}"])
            chrome = ctx.new_page()
            chrome.goto("chrome://extensions")

            def info():
                return chrome.evaluate("() => new Promise(r => chrome.developerPrivate.getExtensionsInfo({}, r))")[0]

            # Chrome collects errors only in developer mode, which "Load unpacked" needs too.
            chrome.evaluate("""() => new Promise(r =>
                chrome.developerPrivate.updateProfileConfiguration({inDeveloperMode: true}, r))""")
            ext_id = info()["id"]
            # On by itself for "Load unpacked", but not for --load-extension.
            chrome.evaluate("""(id) => new Promise(r => chrome.developerPrivate.updateExtensionConfiguration(
                {extensionId: id, errorCollection: true}, r))""", ext_id)
            for path in ["/plain", "/frames", *HEADERS]:
                page = ctx.new_page()
                page.goto(url + path)
                page.wait_for_timeout(500)
                result = page.evaluate("() => result")
                want = "SecurityError" if path == "/no-gamepad" else "ok"
                if result != want:
                    failed.append(f"{path}: getGamepads() gave {result}, expected {want}")
                page.close()
            # A page that polls without catching: Chrome must blame the page, not the extension.
            page = ctx.new_page()
            page.goto(url + "/no-gamepad")
            page.evaluate("""() => { const s = document.createElement('script');
                s.textContent = 'setInterval(() => navigator.getGamepads(), 50)'; document.body.append(s); }""")
            page.wait_for_timeout(400)
            page.close()
            for name in ["tester.html", "settings.html", "popup.html"]:
                page = ctx.new_page()
                page.goto(f"chrome-extension://{ext_id}/{name}")
                page.wait_for_timeout(500)
                page.close()
            state = info()
            if not state["errorCollection"]["isActive"]:
                failed.append("Chrome did not collect errors, so this test proves nothing")
            failed += [f"{e['contextUrl']}: {e['message']}" for e in state["runtimeErrors"]]
            failed += [e["message"] for e in state["manifestErrors"]]
            ctx.close()
    finally:
        httpd.shutdown()
        shutil.rmtree(profile, ignore_errors=True)
    print("\n".join("FAIL " + f for f in failed) or "PASS no errors in Chrome's list")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
