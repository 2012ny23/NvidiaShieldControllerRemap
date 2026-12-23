# NvidiaShieldControllerRemap for Chrome

Makes the NVIDIA SHIELD controller (2017, model P2920) work as a standard Xbox-style controller
in web games: browser games, and cloud gaming sites that use the browser's Gamepad API. Works in
Chrome, Edge, Brave, Arc and other Chromium browsers (version 111 or newer). Made for macOS,
where Chrome has no button layout for this controller.

The 2015 SHIELD controller does not need this extension. Chrome has a built-in layout for it on
Windows, macOS and Linux, and the extension leaves it unchanged.

## Why it's needed

Chrome on macOS recognises the 2017 SHIELD controller, but has no button layout for it there
(it does on Windows and Linux). So web pages get it as a "non-standard" gamepad, and most web
games read the wrong buttons or ignore it. This extension replaces it, inside each web page,
with a standard-layout gamepad. Nothing is installed in macOS, no driver is needed, and the
controller isn't hidden from anything else.

## Install

1. Unzip `NvidiaShieldControllerRemap-Chrome-<version>.zip`. On a Mac, double-click it. On Windows,
   right-click it and choose **Extract All**. You get a folder of the same name.
2. Type this in the address bar and press Enter: `chrome://extensions` (Edge: `edge://extensions`, Brave: `brave://extensions`).
3. Turn on **Developer mode** (top right), click **Load unpacked**, and choose the folder with
   `manifest.json` in it.
4. Optional: pin NvidiaShieldControllerRemap from the puzzle-piece menu.

Keep the folder: Chrome loads the extension from it. To update, replace the folder's contents; don't load a second copy. Then click the reload arrow on the
extension's card, click **Errors** and **Clear all** if that button is there, and reload open game tabs. To remove it, click **Remove** on the
same page, then delete the folder.

## Use

* Open a game, then press any button on the controller. Chrome only shows controllers to a
  page after a button press.
* The game sees an **Xbox 360 Controller (STANDARD GAMEPAD)**.
* **Exact mapping:** the first time you use the controller on a site, a small prompt offers
  **Use exact mapping**. Click it and pick *NVIDIA Controller v01.04* in Chrome's list. From
  then on, that site gets the v4 mapping, read directly from the controller (WebHID).
  Chrome remembers this per site. **Not now** hides the prompt for that site.
* **Controller tester** (extension menu → Open controller tester) shows what web games see,
  which mode is active, and what Chrome reports by itself.

* **Change buttons** (extension menu) lets you give buttons other functions, turbo or a second layout,
  and adjust the sticks. It applies wherever this extension maps the controller, so not on Windows and
  Linux, where Chrome uses its own layout.

## Two modes

| | Exact mapping (WebHID) | Chrome layout (automatic) |
|---|---|---|
| Source | the controller's own report 0x01, decoded exactly like the NvidiaShieldControllerRemap program (v4 byte layout, 1800-unit stick deadzone, linear triggers) | Chrome's own button and axis numbers, translated to the same meanings |
| Setup | one click and a pick from Chrome's list, once per site | none |
| Certainty | same decoder as the program, tested against the shared fixture | numbering derived from Chromium's source, the Linux driver and SDL's mapping, not yet seen on a real Mac |

Button meanings follow the v4 mapping: A, B, X, Y, LB, RB, LT, RT, Back, Start, L3, R3, D-pad,
and **Home → Guide**. The NVIDIA button is Guide too, and also an extra 18th button. Going by Chrome's
numbering rules, Chrome's own Windows/Linux layout for this controller puts Home on Start and
Start on an extra button; this extension keeps the v4 meanings.

## Limits

* Web pages only. Native Mac apps and games are not affected (see the main README).
* No rumble: web pages get no vibration support for this controller.
* Exact mapping is not used with two SHIELD controllers, because Chrome does not say which is which.
* If a game is always fullscreen, press a button before it goes fullscreen, or you won't see the prompt.
* Exact mapping works only in the top-level page of a site, not inside embedded frames from
  other sites. In those, the Chrome-layout mode is used.
* "Not now" is remembered in that site's local storage under `nvidiaShieldControllerRemap.exactPrompt`.
* Safari and Firefox are not supported.

## Privacy

No network requests and no analytics. Your button settings are saved in Chrome on this computer, and the
"Not now" flag above in the site's own storage. The extension runs its script on web pages, which is what
lets it fix the gamepad there, and has the storage permission for the settings. Nothing else.

## Development

* `node --test browser/chrome/test/*.test.js`: decoder tests, including the shared fixture
  `tests/fixtures/synthetic_capture.txt` that the Rust suite also checks.
* `python3 browser/chrome/test/e2e_chromium.py`: loads the unpacked extension in Chromium with a
  simulated controller (`test/fakes.js`) and checks both modes, events, the prompt (including
  on a page with Trusted Types and a strict CSP), the tester page and the popup.
* `python3 browser/chrome/test/errors_chromium.py`: checks that the extension adds nothing to Chrome's
  error list on pages and frames that may not use controllers or WebHID.
* `scripts/build-chrome-extension.sh`: builds `dist/browser/NvidiaShieldControllerRemap-Chrome-<version>.zip`.
