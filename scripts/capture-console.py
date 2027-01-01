#!/usr/bin/env python3
# Copyright 2027 Zyvor AI Labs · https://zyvor.dev
# SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

"""Capture docs/img/console-*.jpg from the web console running on sample data.

Needs `pip install playwright` and `npm --prefix console ci`. In two other shells:

    node console/dev/mock-api.mjs
    GUESTKIT_API=http://127.0.0.1:8099 npm --prefix console run dev

The data shown comes from console/dev/mock-api.mjs, not from a live deployment.
GK_BROWSER_CHANNEL picks the browser (default "chrome"; set it empty for
Playwright's own Chromium, after `playwright install chromium`).
"""
import os
from pathlib import Path

from playwright.sync_api import sync_playwright

out = Path(__file__).resolve().parent.parent / "docs" / "img"
base = os.environ.get("GK_CONSOLE_URL", "http://localhost:5173/")
vm = "11111111-1111-4111-8111-111111111111"


def shot(page, name, full=False):
    page.wait_for_timeout(1200)
    page.add_style_tag(content=".toasts { display: none }")
    path = out / f"{name}.jpg"
    page.screenshot(path=str(path), type="jpeg", quality=85, full_page=full)
    print(f"wrote {path}")


def tab(page, name):
    page.get_by_role("tab", name=name, exact=True).click()


with sync_playwright() as p:
    browser = p.chromium.launch(channel=os.environ.get("GK_BROWSER_CHANNEL", "chrome") or None)
    page = browser.new_page(viewport={"width": 1440, "height": 900}, color_scheme="dark")
    page.goto(base)
    page.wait_for_selector("nav")
    shot(page, "console-01-overview")
    page.goto(base + "#/machines")
    shot(page, "console-02-machines")
    page.goto(f"{base}#/machines/{vm}")
    for action, done, name, full in (
        ("Inspect", "812", "console-03-inspect", False),
        ("Doctor", "virtio drivers missing", "console-04-doctor", True),
        ("Migration plan", "Install virtio drivers", "console-05-plan", True),
    ):
        page.get_by_role("button", name=action, exact=True).click()
        page.get_by_text(done).first.wait_for(timeout=30000)
        shot(page, name, full)
    tab(page, "Repair")
    page.get_by_role("button", name="Preview").first.click()
    page.get_by_text("Rebuild initramfs").first.wait_for(timeout=30000)
    shot(page, "console-06-repair")
    page.get_by_role("button", name="Passport", exact=True).first.click()
    page.wait_for_timeout(6000)
    shot(page, "console-07-passport")
    page.goto(base + "#/kubevirt")
    page.get_by_text("web-1").first.wait_for()
    shot(page, "console-08-cluster")
    page.goto(base + "#/compare")
    page.select_option("#Before", vm)
    page.select_option("#After", "22222222-2222-4222-8222-222222222222")
    page.get_by_role("button", name="Compare", exact=True).click()
    page.get_by_text("Differences").wait_for(timeout=30000)
    shot(page, "console-09-compare", True)
    browser.close()
