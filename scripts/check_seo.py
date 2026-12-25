#!/usr/bin/env python3
"""Lightweight SEO checks for the Sol landing page, README and repo metadata files.

Usage: python3 scripts/check_seo.py
"""

import json
import pathlib
import re
import sys
import xml.etree.ElementTree as ET
from html.parser import HTMLParser

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
SITE = "https://antlerslabs.github.io/sol/"
failures: list[str] = []


def ok(cond: bool, msg: str) -> None:
    if not cond:
        failures.append(msg)


class Page(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.ids: set[str] = set()
        self.hrefs: list[str] = []
        self.srcs: list[str] = []
        self.meta: dict[str, str] = {}
        self.title = ""
        self._in_title = False
        self.text_parts: list[str] = []
        self._skip = 0

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            self.ids.add(a["id"])
        if tag in ("a", "link") and "href" in a:
            self.hrefs.append(a["href"])
        if tag in ("img", "script") and "src" in a:
            self.srcs.append(a["src"])
        if tag == "meta":
            key = a.get("name") or a.get("property")
            if key and "content" in a:
                self.meta[key] = a["content"]
        if tag == "title":
            self._in_title = True
        if tag in ("script", "style"):
            self._skip += 1

    def handle_endtag(self, tag):
        if tag == "title":
            self._in_title = False
        if tag in ("script", "style") and self._skip:
            self._skip -= 1

    def handle_data(self, data):
        if self._in_title:
            self.title += data
        if not self._skip:
            self.text_parts.append(data)


html = (DOCS / "index.html").read_text()
page = Page()
page.feed(html)
visible = " ".join(" ".join(page.text_parts).split())

# Core head metadata.
ok(30 <= len(page.title) <= 75, f"title length {len(page.title)} outside 30-75")
desc = page.meta.get("description", "")
ok(80 <= len(desc) <= 180, f"meta description length {len(desc)} outside 80-180")
ok(page.meta.get("robots", "").startswith("index, follow"), "robots meta should allow indexing")
ok(page.meta.get("og:title") and page.meta.get("og:description"), "Open Graph title/description missing")
ok(page.meta.get("og:image", "").startswith(SITE + "screenshots/"), "og:image should be an absolute site screenshot URL")
ok(page.meta.get("twitter:card") == "summary_large_image", "twitter:card should be summary_large_image")
canonical = next((h for h in page.hrefs if h.startswith(SITE)), None)
ok(canonical == SITE, f"canonical link should point to {SITE}")

# Structured data: SoftwareApplication + FAQPage with matching visible FAQ text.
blocks = re.findall(r'<script type="application/ld\+json">(.*?)</script>', html, re.S)
ok(len(blocks) == 1, "expected one JSON-LD block")
graph = {}
if blocks:
    try:
        data = json.loads(blocks[0])
        graph = {n.get("@type"): n for n in data.get("@graph", [])}
    except Exception as exc:  # noqa: BLE001
        failures.append(f"JSON-LD does not parse: {exc}")
app = graph.get("SoftwareApplication", {})
ok(app.get("name") == "Sol", "SoftwareApplication name should be Sol")
ok("Windows" in app.get("operatingSystem", "") and "Linux" in app.get("operatingSystem", ""), "app operatingSystem should list Windows and Linux")
ok(app.get("offers", {}).get("price") == "0", "SoftwareApplication offer should be free")
faq = graph.get("FAQPage", {})
questions = faq.get("mainEntity", [])
ok(len(questions) >= 5, "FAQPage should have at least five questions")
for q in questions:
    name = q.get("name", "")
    answer = q.get("acceptedAnswer", {}).get("text", "")
    ok(name in visible, f"FAQ question not visible on page: {name!r}")
    ok(answer and any(part in visible for part in answer.split(". ")[:1]), f"FAQ answer missing for {name!r}")

# Local references and anchors.
for href in page.hrefs:
    if href.startswith("#"):
        ok(href[1:] in page.ids, f"missing anchor target {href!r}")
    elif href.startswith(SITE):
        continue
    elif not href.startswith(("http://", "https://", "mailto:")):
        ok((DOCS / href).exists(), f"broken local link {href!r}")
for src in page.srcs:
    if src.startswith(SITE):
        ok((DOCS / src[len(SITE):]).exists(), f"broken absolute local asset {src!r}")
    elif not src.startswith(("http://", "https://")):
        ok((DOCS / src).exists(), f"broken local asset {src!r}")

# Site files.
robots = (DOCS / "robots.txt").read_text()
ok("Allow: /" in robots and f"Sitemap: {SITE}sitemap.xml" in robots, "robots.txt should allow crawling and point at sitemap.xml")
sitemap = ET.parse(DOCS / "sitemap.xml").getroot()
ns = {"s": "http://www.sitemaps.org/schemas/sitemap/0.9"}
locs = [e.text for e in sitemap.findall("s:url/s:loc", ns)]
ok(SITE in locs, "sitemap.xml should list the landing page URL")
ok((DOCS / ".nojekyll").exists(), "docs/.nojekyll missing")
ok((DOCS / "icon.png").exists(), "docs/icon.png missing")
llms = (DOCS / "llms.txt").read_text()
ok(llms.startswith("# Sol") and "github.com/AntlersLabs/sol/releases" in llms, "llms.txt should summarise Sol with release links")

# README and Cargo metadata.
readme = (ROOT / "README.md").read_text()
for needle in ["actions/workflows/ci.yml/badge.svg", "Website](https://antlerslabs.github.io/sol/)", "## Download", "## Frequently asked questions (FAQ)", "Notion-style", "open-source", "Windows", "Linux"]:
    ok(needle in readme, f"README missing SEO element {needle!r}")
cargo = (ROOT / "Cargo.toml").read_text()
ok('repository = "https://github.com/AntlersLabs/sol"' in cargo, "Cargo.toml repository missing")
ok('homepage = "https://antlerslabs.github.io/sol/"' in cargo, "Cargo.toml homepage missing")
ok("keywords = [" in cargo, "Cargo.toml keywords missing")

if failures:
    print(f"FAILED {len(failures)} SEO checks:")
    for f in failures:
        print("  -", f)
    sys.exit(1)
print(f"OK: SEO checks passed (landing page, JSON-LD, sitemap, robots, llms.txt, README, Cargo metadata)")
