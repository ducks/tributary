"""Run against the production files. Optional REFERENCE points at the design bundle."""

import os
import threading
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from PIL import Image, ImageChops
from playwright.sync_api import expect, sync_playwright

out = Path("target/site-proofs")
out.mkdir(parents=True, exist_ok=True)
reference = os.getenv("REFERENCE")
commands = "git clone https://github.com/ducks/tributary.git\ncd tributary\nmake demo"


class Quiet(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass


def layout(t, browser):
    for w in (
        1280,
        390,
        320,
        375,
        760,
        761,
        768,
        820,
        950,
        951,
        1024,
        1050,
        1051,
        1150,
        1440,
    ):
        t.set_viewport_size({"width": w, "height": 960})
        for mode in ("Day", "Night"):
            assert t.evaluate("document.documentElement.scrollWidth <= innerWidth"), (
                browser,
                w,
                mode,
            )
            assert t.locator("h1").evaluate(
                "h => Math.round(h.offsetHeight/parseFloat(getComputedStyle(h).lineHeight)) === 2"
            ), w
            assert t.locator(".intro").evaluate(
                "e => e.children[0].offsetTop + e.children[0].offsetHeight >= e.children[1].offsetTop"
            ), w
            assert t.locator("#land").evaluate(
                "e => Math.abs(e.getBoundingClientRect().bottom - document.querySelector('section').getBoundingClientRect().top) < 1"
            ), w
            if w in (390, 1280):
                name = f"{browser}-{mode}-{w}"
                t.screenshot(path=out / f"{name}-full.png", full_page=True)
                if w == 1280:
                    shot = out / f"{name}.png"
                    t.screenshot(path=shot)
                    if reference:
                        original = Path(reference) / f"reference/Tributary-{mode}.png"
                        diff = ImageChops.difference(
                            Image.open(shot).convert("RGB"),
                            Image.open(original).convert("RGB"),
                        )
                        print(name, "changed bounds", diff.getbbox())
                        diff.save(out / f"{name}-diff.png")
            t.click("#theme")


def check(b, name, url):
    errors = []
    t = b.new_page(color_scheme="light", device_scale_factor=1)
    t.on("pageerror", lambda e: errors.append(str(e)))
    t.on("console", lambda m: errors.append(m.text) if m.type == "error" else None)
    t.on(
        "request", lambda r: errors.append(r.url) if not r.url.startswith(url) else None
    )
    t.on("response", lambda r: errors.append(r.url) if r.status >= 400 else None)
    t.goto(url)
    toggle = t.locator("#theme")
    t.emulate_media(color_scheme="dark")
    expect(toggle).to_have_accessible_name("Switch to Day theme")
    t.emulate_media(color_scheme="light")
    expect(toggle).to_have_accessible_name("Switch to Night theme")
    layout(t, name)
    toggle.press("Enter")
    t.reload()
    expect(toggle).to_have_accessible_name("Switch to Day theme")
    t.emulate_media(color_scheme="dark")
    t.emulate_media(color_scheme="light")
    expect(toggle).to_have_accessible_name("Switch to Day theme")
    for selector, route in (
        ('header a[href="/shortcuts/"]', "shortcuts/"),
        ('header a[href="/docs/"]', "docs/"),
        (".cta", "get-started/"),
        ('a[href="/privacy/"]', "privacy/"),
    ):
        t.locator(selector).press("Enter")
        expect(t).to_have_url(url + route)
        t.reload()
        expect(t.locator("main h1")).to_have_count(1)
        expect(toggle).to_have_accessible_name("Switch to Day theme")
        expect(t.locator("link[rel=canonical]")).to_have_attribute(
            "href", "https://tributary.getmoist.dev/" + route
        )
        if route == "get-started/":
            expect(t.locator(".install code")).to_have_text(commands)
        if route == "shortcuts/":
            expect(t.get_by_text("e", exact=True)).to_have_count(1)
            expect(t.locator("main")).to_contain_text("Ctrl-U")
        if route == "privacy/":
            expect(t.locator("main")).to_contain_text("tributary --allow-reactions")
        for width in (320, 390, 1280):
            t.set_viewport_size({"width": width, "height": 960})
            assert t.evaluate("document.documentElement.scrollWidth <= innerWidth")
            if width != 320:
                t.screenshot(
                    path=out / f"{name}-{route[:-1]}-{width}.png", full_page=True
                )
        t.locator(".brand").press("Enter")
        expect(t).to_have_url(url)
    expect(t.locator("a[href*='#']")).to_have_count(0)
    for i, word in enumerate(["river tui", "meetup", "still there"]):
        room = t.locator(".rooms button").nth(i)
        room.press("Space")
        expect(room).to_have_attribute("aria-pressed", "true")
        expect(t.locator(".chat")).to_contain_text(word)
    t.set_viewport_size({"width": 320, "height": 750})
    replay = t.locator("#replay")
    shown = t.locator(".chat div:visible:not(.pending)")
    replay.click()
    replay.click()
    expect(shown).to_have_count(1)
    expect(shown).to_have_count(2)
    expect(shown).to_have_count(3)
    replay.click()
    t.locator(".rooms button").first.click()
    t.wait_for_timeout(900)
    expect(shown).to_have_count(3)
    expect(t.locator(".chat")).to_contain_text("river tui")
    t.emulate_media(reduced_motion="reduce")
    replay.click()
    assert shown.count() == 3
    t.evaluate("()=>{navigator.clipboard.writeText=async s=>{window.copied=s}}")
    t.locator("#copy").press("Enter")
    expect(t.locator("#status")).to_have_text("Commands copied")
    assert t.evaluate("window.copied") == commands
    expect(t.locator("#copy")).to_have_text("Copy commands ⧉")
    t.evaluate("()=>{navigator.clipboard.writeText=async ()=>{throw Error()}}")
    t.click("#copy")
    assert t.evaluate("getSelection().toString()") == commands
    t.add_init_script(
        "Object.defineProperty(window,'localStorage',{get(){throw Error()}})"
    )
    t.reload()
    expect(toggle).to_have_accessible_name("Switch to Night theme")
    toggle.click()
    expect(toggle).to_have_accessible_name("Switch to Day theme")
    # Model a 1280x960 display at 200% browser zoom using CSS viewport and DPR.
    zoom = b.new_page(viewport={"width": 640, "height": 480}, device_scale_factor=2)
    zoom.goto(url)
    assert zoom.evaluate("document.documentElement.scrollWidth <= innerWidth")
    t.set_viewport_size({"width": 320, "height": 740})
    t.evaluate("""() => {
        document.querySelector('.cta').textContent='Erste Schritte →'
        document.querySelector('.box').firstChild.data='GitHub '
        document.querySelector('#copy').textContent='Befehle kopieren'
    }""")
    t.add_style_tag(content="body, a, button {font-family:DejaVu Sans,sans-serif}")
    assert t.evaluate("document.documentElement.scrollWidth <= innerWidth")
    assert not errors, errors
    plain = b.new_page(java_script_enabled=False)
    plain.goto(url)
    expect(plain.locator(".chat")).to_contain_text("sent from tributary.")
    expect(plain.locator("code")).to_have_text(commands)
    print(name, "passed")


with (
    ThreadingHTTPServer(
        ("127.0.0.1", 0), partial(Quiet, directory="dist/site")
    ) as server,
    sync_playwright() as p,
):
    threading.Thread(target=server.serve_forever, daemon=True).start()
    for name, exe in (("firefox", "FIREFOX"), ("chromium", "CHROME")):
        with getattr(p, name).launch(executable_path=os.getenv(exe)) as browser:
            check(browser, name, f"http://127.0.0.1:{server.server_port}/")
    server.shutdown()
