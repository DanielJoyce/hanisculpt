#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
"""The browser's stores of sculpts and of settings, tested in a browser (issue 732).

    scripts/web_store_test.py [web.js]

Runs `crates/hani-app/src/web.js`, the very file the application is built
with, against a real IndexedDB and `localStorage`: the cases are in `scripts/web_store_test.js`.
Another file given is tested in its place, which is how a case is seen to
fail.

It takes a Chrome or a Chromium that is on the machine (`$CHROME`, or the
first of `BROWSERS`), without a window and with a profile thrown away after,
and nothing else: no driver, no package, and nothing is built. A machine with
no browser fails, for a test that ran nothing says nothing. In CI,
`.github/workflows/web-store.yml`, where these files changed.
"""

import http.server
import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(HERE, "..", "crates", "hani-app", "src", "web.js")
CASES = os.path.join(HERE, "web_store_test.js")
BROWSERS = ["google-chrome", "chromium", "chromium-browser", "/opt/pw-browsers/chromium"]
# A script that does not load, and an error in what the browser calls back, say
# so, where the page would say nothing.
PAGE = b"""<!doctype html><title>The store</title>
<script>
const said = (wrong) => fetch("/report", {
  method: "POST", body: JSON.stringify({ uncaught: wrong }),
});
addEventListener("error", (event) => said(event.message || "a script was not found"), true);
</script>
<script type="module" src="/cases.js"></script>"""

# How long the page may say nothing. A run is a second or two.
PATIENCE = 60


def browser():
    chosen = os.environ.get("CHROME")
    return next(filter(None, map(shutil.which, [chosen] if chosen else BROWSERS)), None)


def serving(script, told):
    """A server of the page, the cases and `script`, and of what the page
    reports, which goes to `told`."""
    files = {
        "/": ("text/html", lambda: PAGE),
        "/tab": ("text/html", lambda: PAGE),
        "/cases.js": ("text/javascript", lambda: read(CASES)),
        "/web.js": ("text/javascript", lambda: read(script)),
    }

    class Answers(http.server.BaseHTTPRequestHandler):
        def answer(self, status, kind="text/plain", body=b""):
            self.send_response(status)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

        def do_GET(self):
            if self.path in files:
                kind, body = files[self.path]
                self.answer(200, kind, body())
            else:
                self.answer(404)

        def do_POST(self):
            told.put(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
            self.answer(204)

        def log_message(self, *_):
            pass

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Answers)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server


def read(path):
    with open(path, "rb") as file:
        return file.read()


def heard(told, running):
    """How many cases passed, and how many did not or were not told of."""
    passed = failed = 0
    under_way = "the scripts load"
    quiet = time.monotonic()
    while True:
        # Asked before what it told: a browser that ended says no more.
        ended = running.poll()
        try:
            said = told.get(timeout=1)
            quiet = time.monotonic()
        except queue.Empty:
            if ended is not None:
                print(f"FAILED  {under_way}\n        the browser ended, with {ended}")
                return passed, failed + 1
            if time.monotonic() - quiet > PATIENCE:
                print(f"FAILED  {under_way}\n        nothing was heard of it for {PATIENCE} s")
                return passed, failed + 1
            continue
        if "uncaught" in said:
            print(f"FAILED  {under_way}\n        {said['uncaught']}")
            return passed, failed + 1
        if "begun" in said:
            under_way = said["begun"]
            continue
        if "done" in said:
            missing = said["done"] - passed - failed
            return passed, failed + missing + (said["done"] == 0)
        if said["wrong"]:
            failed += 1
            print(f"FAILED  {said['name']}\n        {said['wrong']}")
        else:
            passed += 1
            print(f"ok      {said['name']}")


def main(script=SCRIPT):
    program = browser()
    if not program:
        print("FAILED  no Chrome or Chromium was found; $CHROME names one", file=sys.stderr)
        return 1
    started = time.monotonic()
    told = queue.Queue()
    server = serving(script, told)
    with tempfile.TemporaryDirectory(prefix="hani-store.", ignore_cleanup_errors=True) as profile:
        with open(os.path.join(profile, "said"), "w+", encoding="utf-8", errors="replace") as said:
            # No sandbox: a container, and CI's machine, may allow none, and
            # the only page is ours.
            running = subprocess.Popen(
                [program, "--headless=new", "--no-sandbox", "--disable-gpu", "--no-first-run"]
                + ["--disable-dev-shm-usage", "--disable-popup-blocking", "--no-proxy-server"]
                + [f"--user-data-dir={profile}/profile", f"http://127.0.0.1:{server.server_port}/"],
                stdout=said,
                stderr=said,
                # What it leaves in the temporary folder goes with the profile.
                env={**os.environ, "TMPDIR": profile},
            )
            try:
                passed, failed = heard(told, running)
            finally:
                running.terminate()
                try:
                    running.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    running.kill()
                    running.wait()
                server.shutdown()
            if not passed:
                said.seek(0)
                print(said.read()[-4000:])
    print(f"{passed} passed, {failed} failed, in {time.monotonic() - started:.1f} s, by {program}")
    return 1 if failed or not passed else 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:2]))
