"""Render Rust's synthetic loopback pages without activating a desktop protocol."""
from pathlib import Path
from playwright.sync_api import sync_playwright

out = Path("packaging/out/overnight")
with sync_playwright() as pw:
    browser = pw.chromium.launch(channel="chrome", headless=True)
    page = browser.new_page(reduced_motion="reduce", java_script_enabled=False)
    for state in ("success", "cancel", "expired", "error"):
        html = (out / f"return-{state}.html").read_text(encoding="utf8")
        assert ("decibeat://auth-callback" in html) == (state == "success")
        assert 'http-equiv="refresh"' not in html and 'location.assign' not in html
        page.set_content(html)
        assert page.locator('a').count() == int(state == "success")
        if state == "success":
            assert not page.locator('a').is_visible()
            page.locator("summary").click()
            assert page.locator('a').is_visible()
            assert page.locator('a').get_attribute("href") == "decibeat://auth-callback"
            page.locator("summary").click()
        for w, h in [(1920,880),(1160,740),(820,650),(380,500)]:
            page.set_viewport_size({"width": w, "height": h})
            assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
            assert page.locator("main").bounding_box()["height"] >= h
            if w >= 1100:
                assert page.evaluate("document.documentElement.scrollHeight <= innerHeight"), (state,w)
            page.screenshot(path=out / f"return-{state}-{w}.png", full_page=True)
    print("PASS all four browser results at four viewport sizes")
    browser.close()
