#!/usr/bin/env python3
"""Assertions over Sol's headless element/accessibility trees.

Usage: python3 scripts/check_trees.py [TREE_DIR]   (default: target/verify)
Trees are produced by scripts/verify.sh via `sol --scene NAME --tree DIR/NAME.json --settle`.
"""

import json
import pathlib
import sys

ROOT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else "target/verify")
failures: list[str] = []
checks = 0


def load(name: str) -> dict:
    return json.loads((ROOT / f"{name}.json").read_text())


def a11y_nodes(tree: dict) -> list[dict]:
    out: list[dict] = []
    stack = [tree["accessibility"]]
    while stack:
        node = stack.pop()
        out.append(node)
        stack.extend(node.get("children", []))
    return out


def by_key(tree: dict, key: str):
    for node in a11y_nodes(tree):
        if node.get("key") == key:
            return node
    return None


def ok(cond: bool, msg: str) -> None:
    global checks
    checks += 1
    if not cond:
        failures.append(msg)


def has_state(node, state: str) -> bool:
    return node is not None and state in (node.get("states") or [])


def el_keys(tree: dict) -> set[str]:
    return {e.get("key") for e in tree.get("elements", []) if e.get("key")}


def check_node(tree, name, key, *, role=None, label=None, contains=None, value=None, value_contains=None, state=None, not_state=None, present=True):
    node = by_key(tree, key)
    if not present:
        ok(node is None, f"{name}: {key!r} should not be in the a11y tree")
        return
    ok(node is not None, f"{name}: missing a11y node {key!r}")
    if node is None:
        return
    if role is not None:
        ok(node.get("role") == role, f"{name}: {key} role {node.get('role')!r} != {role!r}")
    if label is not None:
        ok(node.get("name") == label, f"{name}: {key} name {node.get('name')!r} != {label!r}")
    if contains is not None:
        ok(contains in (node.get("name") or ""), f"{name}: {key} name {node.get('name')!r} lacks {contains!r}")
    if value is not None:
        ok(node.get("value") == value, f"{name}: {key} value {node.get('value')!r} != {value!r}")
    if value_contains is not None:
        ok(value_contains in (node.get("value") or ""), f"{name}: {key} value lacks {value_contains!r}")
    if state is not None:
        ok(has_state(node, state), f"{name}: {key} missing state {state!r} (states={node.get('states')})")
    if not_state is not None:
        ok(not has_state(node, not_state), f"{name}: {key} should not have state {not_state!r}")


def require_keys(tree, name, keys):
    present = el_keys(tree)
    for key in keys:
        ok(key in present, f"{name}: element key {key!r} missing from --tree")


def any_a11y_contains(tree, text: str) -> bool:
    return any(text in (n.get("name") or "") for n in a11y_nodes(tree))


# ----- notes (default scene: formatted Preview) --------------------------------------------
t = load("notes")
require_keys(t, "notes", ["root", "shell", "sidebar", "notes-view", "notes-toolbar", "note-title", "note-preview",
                          "preview-edit-hint", "mode-write", "mode-preview", "note-pin", "note-delete",
                          "note-search", "new-note", "page-1", "page-2", "page-3", "page-4", "page-5",
                          "notes-scroll", "note-page", "theme-toggle", "open-settings", "save-status",
                          "account-row"])
ok("note-body" not in el_keys(t), "notes: raw editor is hidden while Preview is selected")
ok("note-format-bar" not in el_keys(t), "notes: formatting bar is Edit-only")
check_node(t, "notes", "nav-notes", role="button", label="Notes (5)", state="selected")
check_node(t, "notes", "nav-todos", role="button", label="To-dos (5)", not_state="selected")
check_node(t, "notes", "note-title", role="text-input", label="Page title", value="Welcome to Sol")
check_node(t, "notes", "note-preview", role="group")
check_node(t, "notes", "preview-edit-hint", role="group")
check_node(t, "notes", "mode-write", role="button", label="Edit", not_state="selected")
check_node(t, "notes", "mode-preview", role="button", label="Preview", state="selected")
check_node(t, "notes", "note-pin", role="button", label="Unpin page")
check_node(t, "notes", "note-delete", role="button", label="Delete page")
check_node(t, "notes", "note-search", role="text-input", label="Search notes, to-dos, events and alarms")
check_node(t, "notes", "new-note", role="button", label="New page")
check_node(t, "notes", "page-1", role="button", label="Welcome to Sol", state="selected")
check_node(t, "notes", "page-4", role="button", label="Kyoto trip")
check_node(t, "notes", "theme-toggle", role="button", contains="Theme: Dark")
check_node(t, "notes", "open-settings", role="button", label="Settings")
check_node(t, "notes", "account-row", role="button", contains="Sign in to sync")
ok(any_a11y_contains(t, "Demo data · nothing is written to disk"), "notes: save status should say demo data")
ok(any_a11y_contains(t, "Welcome to Sol"), "notes: a11y tree should expose the page title")
ok(any_a11y_contains(t, "Why Sol"), "notes: Preview should render the heading text")
ok(any_a11y_contains(t, "A tiny checklist"), "notes: Preview should render the second heading")
ok(not any_a11y_contains(t, "## Why Sol"), "notes: raw Markdown markers must not show in Preview")
ok(any_a11y_contains(t, "Ctrl+Shift+P"), "notes: Preview should show the Edit kbd hint")

# ----- notes edit mode (compact single-row formatting toolbar) ------------------------------
t = load("notes-edit")
fmt_buttons = [("fmt-bold", "Bold", "Ctrl+B"), ("fmt-italic", "Italic", "Ctrl+I"),
               ("fmt-code", "Inline code", "Ctrl+E"), ("fmt-h1", "Heading 1", "Ctrl+Shift+1"),
               ("fmt-h2", "Heading 2", "Ctrl+Shift+2"), ("fmt-h3", "Heading 3", "Ctrl+Shift+3"),
               ("fmt-quote", "Quote", "Ctrl+Shift+Q"), ("fmt-codeblock", "Code block", "Ctrl+Shift+E"),
               ("fmt-bullet", "Bullet list", "Ctrl+Shift+8"), ("fmt-numbered", "Numbered list", "Ctrl+Shift+7"),
               ("fmt-checklist", "Checklist", "Ctrl+Shift+9")]
require_keys(t, "notes-edit", ["note-format-bar", "fmt-shortcuts", "note-body", "mode-write",
                               "mode-preview"] + [b[0] for b in fmt_buttons])
check_node(t, "notes-edit", "note-body", role="multiline-text-input", label="Page body", value_contains="## Why Sol")
check_node(t, "notes-edit", "note-format-bar", role="group")
check_node(t, "notes-edit", "fmt-shortcuts", role="button", label="Formatting shortcuts")
check_node(t, "notes-edit", "mode-write", role="button", label="Edit", state="selected")
check_node(t, "notes-edit", "mode-preview", role="button", label="Preview", not_state="selected")
ok("note-preview" not in el_keys(t), "notes-edit: formatted preview is hidden in Edit mode")
ok("preview-edit-hint" not in el_keys(t), "notes-edit: preview hint is hidden in Edit mode")
for key, label, shortcut in fmt_buttons:
    check_node(t, "notes-edit", key, role="button", label=label)
    node = by_key(t, key)
    ok(node is not None and node.get("shortcut") == shortcut, f"notes-edit: {key} should expose kbd shortcut {shortcut}")
    ok(node is not None and shortcut in (node.get("description") or ""), f"notes-edit: {key} description should name {shortcut}")
ok(not any_a11y_contains(t, "Ctrl+B"), "notes-edit: shortcut chips are not printed on every toolbar button")
ok(not any_a11y_contains(t, "Ctrl+Shift+8"), "notes-edit: list shortcut chips stay out of the toolbar")

# ----- on-demand Formatting shortcuts sheet --------------------------------------------------
t = load("format-shortcuts")
require_keys(t, "format-shortcuts", ["note-format-bar", "fmt-shortcuts", "format-shortcuts-backdrop",
                                     "format-shortcuts-panel", "format-shortcuts-close"] +
             [f"fmt-shortcut-{suffix}" for suffix in ["bold", "italic", "code", "h1", "h2", "h3",
                                                       "quote", "codeblock", "bullet", "numbered",
                                                       "checklist"]])
check_node(t, "format-shortcuts", "format-shortcuts-panel", role="dialog",
           label="Formatting shortcuts")
check_node(t, "format-shortcuts", "format-shortcuts-close", role="button",
           label="Close formatting shortcuts")
ok(any_a11y_contains(t, "Ctrl+B") and any_a11y_contains(t, "Ctrl+Shift+8") and
   any_a11y_contains(t, "Ctrl+Shift+3"), "format-shortcuts: shortcut keys should be listed")
ok(any_a11y_contains(t, "Heading 3") and any_a11y_contains(t, "Numbered list"),
   "format-shortcuts: style names should be readable")
ok(any_a11y_contains(t, "Formatting shortcuts"), "format-shortcuts: sheet title should be present")

# ----- links & selectable preview -----------------------------------------------------------
t = load("links")
require_keys(t, "links", ["note-preview", "note-page", "notes-scroll", "preview-block-0", "preview-block-1",
                          "preview-block-2", "preview-block-3", "preview-block-4",
                          "https://signpath.org/apply", "https://github.com/AntlersLabs/sol",
                          "https://example.com/docs", "https://signpath.org/terms.html"])
check_node(t, "links", "nav-notes", role="button", label="Notes (5)", state="selected")
check_node(t, "links", "mode-preview", role="button", label="Preview", state="selected")
check_node(t, "links", "note-title", role="text-input", label="Page title", value="SignPath apply")
check_node(t, "links", "preview-block-0", role="label", label="SignPath apply")
ok(any_a11y_contains(t, "Apply at https://signpath.org/apply as the project maintainer."), "links: prose with a bare URL should render")
ok(any_a11y_contains(t, "Links open in your browser. Drag to select text and copy it with Ctrl+C."), "links: quote text should render")
check_node(t, "links", "https://signpath.org/apply", role="link", label="https://signpath.org/apply")
check_node(t, "links", "https://github.com/AntlersLabs/sol", role="link", label="https://github.com/AntlersLabs/sol")
check_node(t, "links", "https://example.com/docs", role="link", label="Code signing notes")
check_node(t, "links", "https://signpath.org/terms.html", role="link", label="SignPath terms")
for url in ["https://signpath.org/apply", "https://github.com/AntlersLabs/sol",
            "https://example.com/docs", "https://signpath.org/terms.html"]:
    node = by_key(t, url)
    ok(node is not None and node.get("url") == url, f"links: {url} link node should carry its URL")
ok(not any_a11y_contains(t, "**https://"), "links: bold markers around a bare URL must not show in Preview")
ok(not any_a11y_contains(t, "](https://"), "links: markdown link syntax must not show in Preview")

# ----- page groups (sidebar) ----------------------------------------------------------------
t = load("groups")
require_keys(t, "groups", ["pages-list", "new-group", "new-note", "note-group",
                           "group-18", "group-row-18", "group-toggle-18", "group-name-18",
                           "group-count-18", "group-share-18", "group-rename-18", "group-delete-18",
                           "group-new-page-18", "group-19", "group-row-19", "group-toggle-19",
                           "group-share-19", "group-name-19", "group-count-19", "page-1",
                           "page-2", "page-3", "page-5"])
ok("page-up-2" not in el_keys(t) and "page-down-2" not in el_keys(t),
   "groups: reorder arrows stay hidden until a page is double-clicked")
ok("group-up-18" not in el_keys(t) and "group-down-18" not in el_keys(t)
   and "group-up-19" not in el_keys(t) and "group-down-19" not in el_keys(t),
   "groups: group reorder arrows stay hidden until a group is double-clicked")
ok("page-4" not in el_keys(t), "groups: pages inside a collapsed group are hidden")
ok("group-new-page-19" not in el_keys(t), "groups: collapsed groups hide the New page action")
ok("group-empty-18" not in el_keys(t), "groups: non-empty groups show no empty hint")
check_node(t, "groups", "new-group", role="button", label="New group")
check_node(t, "groups", "note-group", role="button", label="Move page to group")
check_node(t, "groups", "group-row-18", role="group", label="Group Work")
check_node(t, "groups", "group-toggle-18", role="button", label="Collapse group Work")
check_node(t, "groups", "group-name-18", label="Work")
check_node(t, "groups", "group-count-18", label="2")
check_node(t, "groups", "group-rename-18", role="button", label="Rename group Work")
check_node(t, "groups", "group-delete-18", role="button", label="Delete group Work")
check_node(t, "groups", "group-share-18", role="button", label="Share group Work")
check_node(t, "groups", "group-share-19", role="button", label="Share group Personal")
check_node(t, "groups", "group-new-page-18", role="button", label="New page in Work")
check_node(t, "groups", "group-row-19", role="group", label="Group Personal")
check_node(t, "groups", "group-toggle-19", role="button", label="Expand group Personal")
check_node(t, "groups", "group-count-19", label="1")
check_node(t, "groups", "page-1", role="button", label="Welcome to Sol", state="selected")
check_node(t, "groups", "page-2", role="button", label="Product sync — Dec 18")
check_node(t, "groups", "page-3", role="button", label="Reading list")

# ----- what's new / release notes ----------------------------------------------------------
t = load("releases")
require_keys(t, "releases", ["releases-view", "releases-toolbar", "releases-scroll", "releases-page",
                             "releases-title", "releases-meta", "release-author", "release-0.7.3",
                             "release-tag-0.7.3", "release-title-0.7.3", "release-author-line-0.7.3",
                             "release-0.7.2",
                             "release-tag-0.7.2", "release-title-0.7.2", "release-author-line-0.7.2",
                             "release-0.7.1",
                             "release-tag-0.7.1", "release-title-0.7.1", "release-author-line-0.7.1",
                             "release-0.7.0",
                             "release-tag-0.7.0", "release-title-0.7.0", "release-author-line-0.7.0",
                             "release-0.6.9",
                             "release-tag-0.6.9", "release-title-0.6.9", "release-author-line-0.6.9",
                             "release-0.6.8",
                             "release-tag-0.6.8", "release-title-0.6.8", "release-author-line-0.6.8",
                             "release-0.6.7",
                             "release-tag-0.6.7", "release-title-0.6.7", "release-author-line-0.6.7",
                             "release-0.6.6",
                             "release-tag-0.6.6", "release-title-0.6.6", "release-author-line-0.6.6",
                             "release-0.6.5",
                             "release-tag-0.6.5", "release-title-0.6.5", "release-author-line-0.6.5",
                             "release-0.6.4",
                             "release-tag-0.6.4", "release-title-0.6.4", "release-author-line-0.6.4",
                             "release-0.6.3",
                             "release-tag-0.6.3", "release-title-0.6.3", "release-author-line-0.6.3",
                             "release-0.6.2",
                             "release-tag-0.6.2", "release-title-0.6.2", "release-author-line-0.6.2",
                             "release-0.6.1", "release-tag-0.6.1", "release-title-0.6.1",
                             "release-author-line-0.6.1",
                             "release-0.6.0", "release-tag-0.6.0", "release-title-0.6.0",
                             "release-author-line-0.6.0", "release-0.5.0",
                             "release-tag-0.5.0", "release-title-0.5.0", "release-author-line-0.5.0",
                             "release-0.4.2",
                             "release-tag-0.4.2", "release-title-0.4.2", "release-author-line-0.4.2",
                             "release-0.4.1",
                             "release-tag-0.4.1", "release-title-0.4.1", "release-author-line-0.4.1",
                             "release-0.4.0", "release-tag-0.4.0", "release-title-0.4.0",
                             "release-0.3.1", "release-tag-0.3.1", "release-title-0.3.1",
                             "release-0.3.0", "release-0.2.0", "release-tag-0.1.0",
                             "release-title-0.1.0", "release-author-line-0.1.0", "release-credits",
                             "nav-releases", "nav-notes", "nav-todos", "nav-alarms"])
check_node(t, "releases", "nav-releases", role="button", label="What's New (22)", state="selected")
check_node(t, "releases", "nav-notes", role="button", label="Notes (5)", not_state="selected")
check_node(t, "releases", "releases-title", label="What's New")
check_node(t, "releases", "release-tag-0.7.3", label="v0.7.3")
check_node(t, "releases", "release-title-0.7.3", label="MCP access & personal keys")
check_node(t, "releases", "release-author-line-0.7.3", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.7.2", label="v0.7.2")
check_node(t, "releases", "release-title-0.7.2", label="Shared to-dos & alarms")
check_node(t, "releases", "release-author-line-0.7.2", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.7.1", label="v0.7.1")
check_node(t, "releases", "release-title-0.7.1", label="Monthly-repeat alarms")
check_node(t, "releases", "release-author-line-0.7.1", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.7.0", label="v0.7.0")
check_node(t, "releases", "release-title-0.7.0", label="Command palette, Quick Capture & calendar polish")
check_node(t, "releases", "release-author-line-0.7.0", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.9", label="v0.6.9")
check_node(t, "releases", "release-title-0.6.9", label="Rock-solid Windows CI")
check_node(t, "releases", "release-author-line-0.6.9", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.8", label="v0.6.8")
check_node(t, "releases", "release-title-0.6.8", label="Calm shared-page permissions")
check_node(t, "releases", "release-author-line-0.6.8", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.7", label="v0.6.7")
check_node(t, "releases", "release-title-0.6.7", label="Steady shared-page header")
check_node(t, "releases", "release-author-line-0.6.7", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.6", label="v0.6.6")
check_node(t, "releases", "release-title-0.6.6", label="High-resolution Ocean avatars")
check_node(t, "releases", "release-author-line-0.6.6", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.5", label="v0.6.5")
check_node(t, "releases", "release-title-0.6.5", label="Native calendar, realtime push & fresh icons")
check_node(t, "releases", "release-author-line-0.6.5", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.4", label="v0.6.4")
check_node(t, "releases", "release-title-0.6.4", label="Guarded time inputs & tactile alarm dials")
check_node(t, "releases", "release-author-line-0.6.4", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.3", label="v0.6.3")
check_node(t, "releases", "release-title-0.6.3", label="Undo, reminders, comments, Markdown & auto-updates")
check_node(t, "releases", "release-author-line-0.6.3", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.2", label="v0.6.2")
check_node(t, "releases", "release-title-0.6.2", label="Drag-and-drop rearranging & sharing permissions")
check_node(t, "releases", "release-author-line-0.6.2", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.1", label="v0.6.1")
check_node(t, "releases", "release-title-0.6.1", label="Production sync built in")
check_node(t, "releases", "release-author-line-0.6.1", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.6.0", label="v0.6.0")
check_node(t, "releases", "release-title-0.6.0", label="Ocean accounts, sync, sharing & invitations")
check_node(t, "releases", "release-author-line-0.6.0", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.5.0", label="v0.5.0")
check_node(t, "releases", "release-title-0.5.0", label="Groups for to-dos & alarms, and motion polish")
check_node(t, "releases", "release-author-line-0.5.0", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.4.2", label="v0.4.2")
check_node(t, "releases", "release-title-0.4.2", label="Clickable links & scrollable editor")
check_node(t, "releases", "release-author-line-0.4.2", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.4.1", label="v0.4.1")
check_node(t, "releases", "release-title-0.4.1", label="Windows update fix & page reordering")
check_node(t, "releases", "release-author-line-0.4.1", label="By Fahad Bhuiyan")
check_node(t, "releases", "release-tag-0.4.0", label="v0.4.0")
check_node(t, "releases", "release-title-0.4.0", label="Page groups")
check_node(t, "releases", "release-tag-0.3.1", label="v0.3.1")
check_node(t, "releases", "release-title-0.3.1", label="SOL icon, clean title bar & alarm notifications")
check_node(t, "releases", "release-tag-0.3.0", label="v0.3.0")
check_node(t, "releases", "release-title-0.3.0", label="Windows installer & a cleaner start")
check_node(t, "releases", "release-tag-0.1.0", label="v0.1.0")
check_node(t, "releases", "release-title-0.1.0", label="First release")
check_node(t, "releases", "release-author-line-0.1.0", label="By Fahad Bhuiyan")
ok(any_a11y_contains(t, "Latest release · v0.7.3"), "releases: meta should show the latest tag")
ok(any_a11y_contains(t, "You're running Sol v0.7.3"), "releases: meta should show the running version")
ok(any_a11y_contains(t, "Connect AI clients like OpenCode or Claude to your Sol account"), "releases: v0.7.3 summary should be listed")
ok(any_a11y_contains(t, "Turn on Enable MCP in Settings to show your Sol MCP address"), "releases: v0.7.3 MCP highlight should be listed")
ok(any_a11y_contains(t, "The Sol backend now exposes an authenticated MCP server over Streamable HTTP"), "releases: v0.7.3 remote MCP highlight should be listed")
ok(any_a11y_contains(t, "Share to-dos and to-do groups with permissions"), "releases: v0.7.2 summary should be listed")
ok(any_a11y_contains(t, "Every to-do and to-do group now has a Share button"), "releases: v0.7.2 sharing highlight should be listed")
ok(any_a11y_contains(t, "Alarms can now repeat on a chosen day of every month"), "releases: v0.7.1 summary should be listed")
ok(any_a11y_contains(t, "Choose Monthly in the alarm editor"), "releases: v0.7.1 monthly alarm highlight should be listed")
ok(any_a11y_contains(t, "Sol now has a Ctrl/Cmd+K command palette"), "releases: v0.7.0 summary should be listed")
ok(any_a11y_contains(t, "Press Ctrl/Cmd+K for a calm command palette"), "releases: v0.7.0 palette highlight should be listed")
ok(any_a11y_contains(t, "Windows CI updater tests no longer flake on fresh connections"), "releases: v0.6.9 CI summary should be listed")
ok(any_a11y_contains(t, "The updater mock server now switches accepted sockets back to blocking mode"), "releases: v0.6.9 CI highlight should be listed")
ok(any_a11y_contains(t, "Shared-page edit and delete permissions now stay consistent"), "releases: v0.6.8 permissions summary should be listed")
ok(any_a11y_contains(t, "Pushed collaborative page snapshots now preserve your own effective access"), "releases: v0.6.8 permissions highlight should be listed")
ok(any_a11y_contains(t, "Live permission changes on a shared page no longer slide"), "releases: v0.6.7 header summary should be listed")
ok(any_a11y_contains(t, "The shared-page header reserves the Delete button's footprint"), "releases: v0.6.7 header highlight should be listed")
ok(any_a11y_contains(t, "Sol now accepts larger Ocean profile photos"), "releases: v0.6.6 avatar summary should be listed")
ok(any_a11y_contains(t, "Raised the avatar download limit from 2 MiB to 10 MiB"), "releases: v0.6.6 avatar highlight should be listed")
ok(any_a11y_contains(t, "Sol now has a Month and Upcoming calendar for events"), "releases: v0.6.5 calendar summary should be listed")
ok(any_a11y_contains(t, "A new Calendar section (Ctrl/Cmd+3) combines personal events"), "releases: v0.6.5 calendar highlight should be listed")
ok(any_a11y_contains(t, "Signed-in Sol clients keep an authenticated WebSocket open"), "releases: v0.6.5 realtime highlight should be listed")
ok(any_a11y_contains(t, "All app icons now use the two-tone Keyline Icons duotone set"), "releases: v0.6.5 icons highlight should be listed")
ok(any_a11y_contains(t, "Alarm and to-do time fields now guard typed input"), "releases: v0.6.4 summary should be listed")
ok(any_a11y_contains(t, "Typed time fields keep only digits and a colon"), "releases: v0.6.4 guardrail highlight should be listed")
ok(any_a11y_contains(t, "The alarm editor replaces the old Hour / 5 min steppers"), "releases: v0.6.4 dial highlight should be listed")
ok(any_a11y_contains(t, "Sol gains undo/redo, Trash and page history"), "releases: v0.6.3 summary should be listed")
ok(any_a11y_contains(t, "Sol now downloads new releases automatically in the background"), "releases: v0.6.3 auto-update highlight should be listed")
ok(any_a11y_contains(t, "Preview now renders GFM tables with aligned columns"), "releases: v0.6.3 Markdown highlight should be listed")
ok(any_a11y_contains(t, "Deleting a page moves it to Trash for 30 days"), "releases: v0.6.3 Trash highlight should be listed")
ok(any_a11y_contains(t, "Drag any sidebar page onto another page to place it before or after"), "releases: v0.6.2 drag highlight should be listed")
ok(any_a11y_contains(t, "Double-click still opens inline up/down/done controls"), "releases: v0.6.2 double-click highlight should be listed")
ok(any_a11y_contains(t, "Each invitation now has a permission: View only, Can edit, or Can edit & delete"), "releases: v0.6.2 permissions highlight should be listed")
ok(any_a11y_contains(t, "Can edit is the default, so delete stays off"), "releases: v0.6.2 default delete-off highlight should be listed")
ok(any_a11y_contains(t, "Official Sol builds now connect to the production Sol backend automatically"), "releases: v0.6.1 baked backend highlight should be listed")
ok(any_a11y_contains(t, "Sign in with Ocean from the Account window"), "releases: v0.6.0 sync highlight should be listed")
ok(any_a11y_contains(t, "Only internal Sol accounts can be invited"), "releases: v0.6.0 internal invitations highlight should be listed")
ok(any_a11y_contains(t, "Invitations appear in the recipient's sidebar with Accept and Decline"), "releases: v0.6.0 accept/decline highlight should be listed")
ok(any_a11y_contains(t, "Edit mode now has a compact single-row formatting toolbar"), "releases: v0.6.0 formatting toolbar highlight should be listed")
ok(any_a11y_contains(t, "Double-click any page or group row in the sidebar"), "releases: v0.6.0 rearrange highlight should be listed")
ok(any_a11y_contains(t, "Fahad Bhuiyan"), "releases: author card should name the author")
ok(any_a11y_contains(t, "@eXeis-ixt"), "releases: author card should show the handle")
ok(any_a11y_contains(t, "Author & maintainer"), "releases: author card should show the role")
ok(any_a11y_contains(t, "AntlersLabs"), "releases: author card should show the organisation")
ok(any_a11y_contains(t, "github.com/AntlersLabs/sol"), "releases: author card should show the repository")
ok(any_a11y_contains(t, "Pages can be reordered up or down inside their group"), "releases: v0.4.1 page reorder highlight should be listed")
ok(any_a11y_contains(t, "Groups can be moved up or down among the other groups"), "releases: v0.4.1 group reorder highlight should be listed")
ok(any_a11y_contains(t, "To-dos can be grouped: create groups from the To-dos toolbar"), "releases: v0.5.0 to-do groups highlight should be listed")
ok(any_a11y_contains(t, "Alarms can be grouped too: create alarm groups from the Alarms toolbar"), "releases: v0.5.0 alarm groups highlight should be listed")
ok(any_a11y_contains(t, "Dialogs, backdrops and toasts spring in with fade and scale"), "releases: v0.5.0 motion highlight should be listed")
ok(any_a11y_contains(t, "The ringing alarm pulses with a priority-coloured glow"), "releases: v0.5.0 ring glow highlight should be listed")
ok(any_a11y_contains(t, "Bare https:// and http:// URLs plus Markdown [label](url) and mailto: links are now clickable"), "releases: v0.4.2 link highlight should be listed")
ok(any_a11y_contains(t, "Preview text is selectable: drag across paragraphs"), "releases: v0.4.2 selection highlight should be listed")
ok(any_a11y_contains(t, "The Edit body grows with the note and the page scrolls with the mouse wheel"), "releases: v0.4.2 scroll fix should be listed")
ok(any_a11y_contains(t, "The Windows release pipeline is wired for SignPath Foundation signing"), "releases: v0.4.2 signing wiring should be listed")
ok(any_a11y_contains(t, "Windows builds now explicitly attach the native Schannel TLS connector"), "releases: v0.4.1 TLS fix should be listed")
ok(any_a11y_contains(t, "If you are on v0.3.1 or v0.4.0 on Windows"), "releases: v0.4.1 reinstall hint should be listed")
ok(any_a11y_contains(t, "New group button next to Pages creates a named group"), "releases: v0.4.0 groups highlight should be listed")
ok(any_a11y_contains(t, "Alarm rings now pop up a system notification with buttons"), "releases: v0.3.1 notifications highlight should be listed")
ok(any_a11y_contains(t, "Download Sol-0.3.0-Windows-x64-Setup.exe"), "releases: v0.3.0 installer highlight should be listed")
ok(any_a11y_contains(t, "Closing the window hides Sol in the system tray instead of quitting"), "releases: v0.2.0 highlight should be listed")
ok(any_a11y_contains(t, "Formatted Preview opens by default"), "releases: v0.1.0 history should be listed")
ok(not any_a11y_contains(t, "v0.7.0 is available"), "releases: no update notice when no update is pending")

# ----- to-dos ------------------------------------------------------------------------------
t = load("todos")
require_keys(t, "todos", ["todos-view", "todo-add-row", "todo-input", "todo-add", "todo-priority-add",
                          "todo-group-target", "new-todo-group", "todo-move-6", "todo-move-7",
                          "todo-filters", "filter-active", "filter-completed", "sort-priority", "sort-manual",
                          "clear-completed", "todo-list", "todo-progress-pct", "todo-priority-6", "todo-priority-7",
                          "todo-priority-9", "todo-check-6", "todo-edit-btn-6", "todo-delete-6", "todo-row-6",
                          "todo-title-6", "todo-row-7", "todo-row-9", "todo-row-10", "todo-row-12"])
for hidden in ["todo-row-8", "todo-row-11", "todo-check-8", "todo-check-11", "todo-priority-8"]:
    ok(hidden not in el_keys(t), f"todos: completed row key {hidden!r} should not be mounted in Active")
ok(by_key(t, "todo-check-8") is None, "todos: completed row should be absent from the a11y tree")
check_node(t, "todos", "nav-todos", role="button", label="To-dos (5)", state="selected")
check_node(t, "todos", "todo-input", role="text-input", label="Add a to-do")
check_node(t, "todos", "todo-add", role="button", label="Add")
check_node(t, "todos", "todo-priority-add", role="button", label="New to-do priority: Medium. Click to change")
check_node(t, "todos", "todo-group-target", role="button", label="Group for new to-dos: Ungrouped. Click to change")
check_node(t, "todos", "new-todo-group", role="button", label="New group")
check_node(t, "todos", "todo-move-6", role="button", label="Move to-do to group")
check_node(t, "todos", "filter-active", role="button", label="Active (5)", state="selected")
check_node(t, "todos", "filter-completed", role="button", label="Completed (2)", not_state="selected")
check_node(t, "todos", "sort-priority", role="button", label="Priority", state="selected")
check_node(t, "todos", "sort-manual", role="button", label="Manual", not_state="selected")
check_node(t, "todos", "clear-completed", role="button", label="Clear completed")
check_node(t, "todos", "todo-priority-6", role="button", label="Priority: Critical. Click to change")
check_node(t, "todos", "todo-priority-7", role="button", label="Priority: High. Click to change")
check_node(t, "todos", "todo-priority-9", role="button", label="Priority: Low. Click to change")
check_node(t, "todos", "todo-check-6", role="check-box", label='Mark "Review launch checklist for Sol" as done', state="unchecked")
check_node(t, "todos", "todo-delete-6", role="button", label="Delete to-do")
check_node(t, "todos", "todo-edit-btn-6", role="button", label="Edit to-do")
pct = by_key(t, "todo-progress-pct")
ok(pct is not None and pct.get("name") == "29%", "todos: progress should read 29%")
row_order = [e.get("key") for e in t["elements"] if isinstance(e.get("key"), str) and e.get("key").startswith("todo-row-")]
ok(row_order == ["todo-row-6", "todo-row-7", "todo-row-10", "todo-row-12", "todo-row-9"],
   f"todos: Active rows should be priority-sorted (6,7,10,12,9), got {row_order}")
ok(not any(k.startswith(("todo-up-", "todo-down-")) for k in el_keys(t)),
   "todos: manual reorder buttons are hidden while Priority sort is selected")

# ----- to-do groups -------------------------------------------------------------------------
t = load("todo-groups")
require_keys(t, "todo-groups", ["todos-view", "todo-list", "new-todo-group", "todo-group-target",
                                "todo-group-18", "todo-group-row-18", "todo-group-toggle-18",
                                "todo-group-name-18", "todo-group-count-18", "todo-group-up-18",
                                "todo-group-down-18", "todo-group-rename-18", "todo-group-delete-18",
                                "todo-group-new-18", "todo-group-19", "todo-group-row-19",
                                "todo-group-toggle-19", "todo-group-name-19", "todo-group-count-19",
                                "todo-group-new-19", "todo-row-6", "todo-row-7", "todo-row-10",
                                "todo-row-12", "todo-move-6", "todo-move-10"])
check_node(t, "todo-groups", "nav-todos", role="button", label="To-dos (5)", state="selected")
check_node(t, "todo-groups", "todo-group-target", role="button", label="Group for new to-dos: Work. Click to change")
check_node(t, "todo-groups", "todo-group-18", role="group", label="To-do group Work")
check_node(t, "todo-groups", "todo-group-toggle-18", role="button", label="Collapse group Work")
check_node(t, "todo-groups", "todo-group-name-18", label="Work")
check_node(t, "todo-groups", "todo-group-count-18", label="2")
check_node(t, "todo-groups", "todo-group-up-18", role="button", label="Move group Work up")
check_node(t, "todo-groups", "todo-group-down-18", role="button", label="Move group Work down")
check_node(t, "todo-groups", "todo-group-rename-18", role="button", label="Rename group Work")
check_node(t, "todo-groups", "todo-group-delete-18", role="button", label="Delete group Work")
check_node(t, "todo-groups", "todo-group-new-18", role="button", label="New to-do in Work")
check_node(t, "todo-groups", "todo-group-19", role="group", label="To-do group Errands")
check_node(t, "todo-groups", "todo-group-toggle-19", role="button", label="Collapse group Errands")
check_node(t, "todo-groups", "todo-group-name-19", label="Errands")
check_node(t, "todo-groups", "todo-group-count-19", label="1")
check_node(t, "todo-groups", "todo-group-new-19", role="button", label="New to-do in Errands")
check_node(t, "todo-groups", "todo-move-6", role="button", label="Move to-do to group")
ok("todo-group-empty-18" not in el_keys(t), "todo-groups: non-empty group shows no empty hint")
ok("todo-group-empty-19" not in el_keys(t), "todo-groups: non-empty Errands group shows no empty hint")

# ----- calendar (native month/upcoming views + event editor) ------------------------------
t = load("calendar")
require_keys(t, "calendar", ["nav-calendar", "section-calendar", "calendar-view", "calendar-toolbar",
                             "calendar-import", "calendar-export", "calendar-new-event", "calendar-today",
                             "calendar-prev", "calendar-next", "calendar-month-title", "calendar-view-month",
                             "calendar-view-upcoming", "calendar-month-grid", "calendar-day-2026-12-25",
                             "calendar-day-open-2026-12-25", "calendar-day-add-2026-12-25",
                             "calendar-day-2026-12-31", "calendar-day-open-2026-12-31"])
check_node(t, "calendar", "nav-calendar", role="button", label="Calendar (5)", state="selected")
check_node(t, "calendar", "calendar-month-title", label="Dec 2026")
check_node(t, "calendar", "calendar-view-month", role="button", label="Month", state="selected")
check_node(t, "calendar", "calendar-view-upcoming", role="button", label="Upcoming", not_state="selected")
ok(any(k.startswith("calendar-chip-2026-12-25-event-") for k in el_keys(t)),
   "calendar: seeded event should appear on Dec 25")
ok(any(k.startswith("calendar-chip-2026-12-31-event-") for k in el_keys(t)),
   "calendar: multi-day all-day event should appear on Dec 31")
ok("calendar-chip-2026-12-25-todo-6" in el_keys(t),
   "calendar: a to-do with a due date should appear on its day")
ok(any(k.startswith("calendar-chip-") and "-alarm-" in k for k in el_keys(t)),
   "calendar: enabled alarms should appear on their scheduled days")
ok("calendar-day-more-2026-12-25" in el_keys(t),
   "calendar: busy days show a +N more affordance")
check_node(t, "calendar", "calendar-day-2026-12-25", role="group")
ok(any_a11y_contains(t, "Events, dated to-dos and alarms"), "calendar: heading explains the combined timeline")

t = load("calendar-upcoming")
require_keys(t, "calendar-upcoming", ["calendar-view", "calendar-upcoming-title", "calendar-upcoming",
                                      "calendar-upcoming-day-2026-12-25", "calendar-upcoming-item-0",
                                      "calendar-view-month", "calendar-view-upcoming"])
check_node(t, "calendar-upcoming", "calendar-upcoming-title", label="Next up")
check_node(t, "calendar-upcoming", "calendar-view-upcoming", role="button", label="Upcoming", state="selected")
check_node(t, "calendar-upcoming", "calendar-view-month", role="button", label="Month", not_state="selected")
ok(any_a11y_contains(t, "Today · Friday, December 25, 2026"), "calendar-upcoming: groups start with Today")
ok(any_a11y_contains(t, "Team planning"), "calendar-upcoming: seeded event listed")
ok(any_a11y_contains(t, "Review launch checklist for Sol"), "calendar-upcoming: dated to-do listed")
ok(any_a11y_contains(t, "Flight check-in opens"), "calendar-upcoming: dated alarm listed")

t = load("calendar-light")
require_keys(t, "calendar-light", ["calendar-view", "calendar-toolbar", "calendar-month-grid", "theme-toggle"])
check_node(t, "calendar-light", "theme-toggle", role="button", contains="Theme: Light")

t = load("calendar-editor")
require_keys(t, "calendar-editor", ["event-editor-backdrop", "event-editor", "event-editor-heading",
                                    "event-editor-close", "event-title", "event-all-day", "event-start-date",
                                    "event-start-time", "event-end-date", "event-end-time", "event-repeat",
                                    "event-reminder", "event-color-blue", "event-color-green", "event-color-amber",
                                    "event-color-rose", "event-color-violet", "event-location", "event-notes",
                                    "event-delete", "event-share", "event-cancel", "event-save"])
check_node(t, "calendar-editor", "event-editor", role="dialog", label="Edit event", state="modal")
check_node(t, "calendar-editor", "event-title", role="text-input", label="Event title", value="Team planning")
check_node(t, "calendar-editor", "event-all-day", role="switch", label="All day", state="unchecked")
check_node(t, "calendar-editor", "event-start-date", role="button", label="Fri, Dec 25, 2026 — change date")
check_node(t, "calendar-editor", "event-start-time", role="text-input", label="Start time", value="10:00")
check_node(t, "calendar-editor", "event-end-time", role="text-input", label="End time", value="11:00")
check_node(t, "calendar-editor", "event-repeat", role="button", label="Every week")
check_node(t, "calendar-editor", "event-reminder", role="button", label="10 min before")
check_node(t, "calendar-editor", "event-color-blue", role="button", label="Blue event color", state="selected")
check_node(t, "calendar-editor", "event-color-rose", role="button", label="Rose event color", state="unselected")
check_node(t, "calendar-editor", "event-location", role="text-input", label="Location", value="Studio room")
check_node(t, "calendar-editor", "event-notes", role="multiline-text-input", label="Event notes",
           value="Review the week and unblock the launch checklist.")
check_node(t, "calendar-editor", "event-delete", role="button", label="Delete")
check_node(t, "calendar-editor", "event-share", role="button", label="Share…")
check_node(t, "calendar-editor", "event-save", role="button", label="Save event")


# ----- alarms ------------------------------------------------------------------------------
t = load("alarms")
require_keys(t, "alarms", ["alarms-view", "alarms-clock", "next-alarm", "alarm-list", "new-alarm",
                           "new-alarm-group", "next-countdown", "alarm-move-14",
                           "alarm-row-13", "alarm-row-14", "alarm-row-15", "alarm-row-16", "alarm-row-17",
                           "alarm-switch-13", "alarm-switch-14", "alarm-switch-15", "alarm-switch-16", "alarm-switch-17",
                           "alarm-edit-14", "alarm-delete-14", "alarm-detail-14", "alarm-label-14", "alarm-detail-17"])
check_node(t, "alarms", "nav-alarms", role="button", label="Alarms (4)", state="selected")
check_node(t, "alarms", "alarms-clock", label="08:30")
ok(any_a11y_contains(t, "Team standup"), "alarms: next-alarm should name Team standup")
ok(any_a11y_contains(t, "Today, 09:30"), "alarms: next-alarm should show Today, 09:30")
check_node(t, "alarms", "new-alarm", role="button", label="New alarm")
check_node(t, "alarms", "new-alarm-group", role="button", label="New group")
check_node(t, "alarms", "alarm-move-14", role="button", label="Move alarm to group")
check_node(t, "alarms", "alarm-row-14", role="group", label="Alarm 09:30: Team standup")
check_node(t, "alarms", "alarm-row-16", role="group", label="Alarm 14:15: Flight check-in opens")
check_node(t, "alarms", "alarm-switch-14", role="switch", label="Enable alarm Team standup", state="checked")
check_node(t, "alarms", "alarm-switch-17", role="switch", label="Enable alarm Call mom", state="unchecked")
check_node(t, "alarms", "alarm-edit-14", role="button", label="Edit alarm")
check_node(t, "alarms", "alarm-delete-14", role="button", label="Delete alarm")
ok(any_a11y_contains(t, "in 59m 30s"), "alarms: live countdown should read 'in 59m 30s' from the fixture clock")
ok(any_a11y_contains(t, "High"), "alarms: priority text should be exposed (not colour-only)")
ok(any_a11y_contains(t, "Critical"), "alarms: critical priority text should be exposed")

# ----- alarm groups -------------------------------------------------------------------------
t = load("alarm-groups")
require_keys(t, "alarm-groups", ["alarms-view", "alarm-list", "new-alarm-group", "next-countdown",
                                 "alarm-group-18", "alarm-group-row-18", "alarm-group-toggle-18",
                                 "alarm-group-name-18", "alarm-group-count-18", "alarm-group-up-18",
                                 "alarm-group-down-18", "alarm-group-rename-18", "alarm-group-delete-18",
                                 "alarm-group-new-18", "alarm-group-19", "alarm-group-row-19",
                                 "alarm-group-toggle-19", "alarm-group-name-19", "alarm-group-count-19",
                                 "alarm-group-new-19", "alarm-row-13", "alarm-row-14", "alarm-row-15",
                                 "alarm-row-16", "alarm-row-17", "alarm-move-14", "alarm-move-15"])
check_node(t, "alarm-groups", "nav-alarms", role="button", label="Alarms (4)", state="selected")
check_node(t, "alarm-groups", "alarm-group-18", role="group", label="Alarm group Mornings")
check_node(t, "alarm-groups", "alarm-group-toggle-18", role="button", label="Collapse group Mornings")
check_node(t, "alarm-groups", "alarm-group-name-18", label="Mornings")
check_node(t, "alarm-groups", "alarm-group-count-18", label="2")
check_node(t, "alarm-groups", "alarm-group-up-18", role="button", label="Move group Mornings up")
check_node(t, "alarm-groups", "alarm-group-down-18", role="button", label="Move group Mornings down")
check_node(t, "alarm-groups", "alarm-group-rename-18", role="button", label="Rename group Mornings")
check_node(t, "alarm-groups", "alarm-group-delete-18", role="button", label="Delete group Mornings")
check_node(t, "alarm-groups", "alarm-group-new-18", role="button", label="New alarm in Mornings")
check_node(t, "alarm-groups", "alarm-group-19", role="group", label="Alarm group Evenings")
check_node(t, "alarm-groups", "alarm-group-count-19", label="1")
check_node(t, "alarm-groups", "alarm-group-new-19", role="button", label="New alarm in Evenings")
check_node(t, "alarm-groups", "alarm-move-14", role="button", label="Move alarm to group")
ok("alarm-group-empty-18" not in el_keys(t), "alarm-groups: non-empty group shows no empty hint")
ok(any_a11y_contains(t, "Team standup"), "alarm-groups: grouped next alarm should still name Team standup")

# ----- alarm editor (edit modal) ------------------------------------------------------------
t = load("alarm-editor")
require_keys(t, "alarm-editor", ["alarm-editor", "alarm-editor-backdrop", "alarm-editor-title", "alarm-editor-close",
                                 "alarm-time", "alarm-time-wheel", "alarm-time-wheel-hour",
                                 "alarm-time-wheel-minute",
                                 "alarm-label", "alarm-group-options", "alarm-group-option-none",
                                 "priority-low", "priority-medium", "priority-high", "priority-critical",
                                 "test-sound", "day-mon", "day-tue", "day-wed", "day-thu", "day-fri", "day-sat", "day-sun",
                                 "repeat-everyday", "repeat-weekly", "repeat-monthly", "repeat-once", "alarm-editor-delete", "alarm-cancel", "alarm-save",
                                 "alarm-date", "alarm-preview", "alarm-preview-0"])
check_node(t, "alarm-editor", "alarm-editor", role="dialog", label="Edit alarm", state="modal")
check_node(t, "alarm-editor", "alarm-time", role="text-input", label="Alarm time, 24-hour HH:MM", value="09:30")
check_node(t, "alarm-editor", "alarm-time-wheel", role="group", label="Alarm time dials")
check_node(t, "alarm-editor", "alarm-time-wheel-hour", role="spin-button", label="Hour", value="09")
check_node(t, "alarm-editor", "alarm-time-wheel-minute", role="spin-button", label="Minute", value="30")
check_node(t, "alarm-editor", "alarm-label", role="text-input", label="Alarm label", value="Team standup")
check_node(t, "alarm-editor", "alarm-group-option-none", role="button", label="Ungrouped", state="selected")
check_node(t, "alarm-editor", "priority-high", role="button", label="High priority", state="selected")
check_node(t, "alarm-editor", "priority-low", role="button", label="Low priority", not_state="selected")
check_node(t, "alarm-editor", "day-mon", role="button", label="Monday on", state="selected")
check_node(t, "alarm-editor", "day-tue", role="button", label="Tuesday on", state="selected")
check_node(t, "alarm-editor", "day-fri", role="button", label="Friday on", state="selected")
check_node(t, "alarm-editor", "day-sat", role="button", label="Saturday off")
check_node(t, "alarm-editor", "alarm-date", role="button", label="Alarm start date: Friday, December 25, 2026. Open calendar")
check_node(t, "alarm-editor", "repeat-weekly", role="button", label="Weekly", state="selected")
check_node(t, "alarm-editor", "repeat-monthly", role="button", label="Monthly", not_state="selected")
check_node(t, "alarm-editor", "alarm-preview", role="group", label="Next ring preview")
check_node(t, "alarm-editor", "alarm-save", role="button", label="Save changes")
check_node(t, "alarm-editor", "alarm-cancel", role="button", label="Cancel")
check_node(t, "alarm-editor", "test-sound", role="button", label="Test sound")
check_node(t, "alarm-editor", "alarm-time-error", present=False)
check_node(t, "alarm-editor", "note-title", present=False)  # background is inert behind the modal
ok(any_a11y_contains(t, "Urgent triple beeps"), "alarm-editor: selected sound hint should be visible")

# ----- alarm monthly repeat editor ----------------------------------------------------------
t = load("alarm-monthly")
require_keys(t, "alarm-monthly", ["alarm-editor", "alarm-monthly", "alarm-monthly-prev",
                                  "alarm-monthly-next", "alarm-monthly-day", "repeat-monthly",
                                  "repeat-last-day", "repeat-once", "alarm-date", "alarm-save",
                                  "alarm-cancel", "alarm-preview", "alarm-preview-0",
                                  "alarm-preview-1", "alarm-preview-2"])
check_node(t, "alarm-monthly", "alarm-monthly", role="group", label="Monthly repeat day")
check_node(t, "alarm-monthly", "alarm-monthly-day", role="group", label="Day of month: 31")
check_node(t, "alarm-monthly", "repeat-monthly", role="button", label="Monthly", state="selected")
check_node(t, "alarm-monthly", "repeat-once", role="button", label="Once", not_state="selected")
check_node(t, "alarm-monthly", "repeat-weekly", role="button", label="Weekly", not_state="selected")
check_node(t, "alarm-monthly", "alarm-preview", role="group", label="Next ring preview")
check_node(t, "alarm-monthly", "repeat-last-day", role="button", label="Last day")
check_node(t, "alarm-monthly", "alarm-date", role="button", label="Alarm start date: Friday, December 25, 2026. Open calendar")
ok("day-mon" not in el_keys(t), "alarm-monthly: weekday chips are hidden in monthly mode")
ok(any_a11y_contains(t, "Repeats monthly on the 31st"), "alarm-monthly: monthly repeat hint is visible")
ok(any_a11y_contains(t, "shorter months ring on their last day"), "alarm-monthly: clamp hint is visible")

# ----- alarm calendar (date picker for one-shot alarms) ------------------------------------
t = load("alarm-calendar")
require_keys(t, "alarm-calendar", ["alarm-calendar", "calendar-backdrop", "alarm-editor", "alarm-date",
                                   "calendar-prev", "calendar-next", "calendar-close", "calendar-month",
                                   "calendar-grid", "calendar-today", "calendar-day-2026-12-25",
                                   "calendar-day-2026-12-28"])
check_node(t, "alarm-calendar", "alarm-calendar", role="dialog", contains="Choose alarm date. Showing December 2026.", state="modal")
check_node(t, "alarm-calendar", "calendar-month", label="December 2026")
check_node(t, "alarm-calendar", "calendar-day-2026-12-28", role="button", label="Pick Monday, December 28, 2026", state="selected")
check_node(t, "alarm-calendar", "calendar-day-2026-12-25", role="button", label="Pick Friday, December 25, 2026", not_state="selected")
check_node(t, "alarm-calendar", "calendar-day-2026-12-24", present=False)
check_node(t, "alarm-calendar", "calendar-day-2027-01-01", present=False)
check_node(t, "alarm-calendar", "calendar-prev", role="button", label="Previous month")
check_node(t, "alarm-calendar", "calendar-next", role="button", label="Next month")
check_node(t, "alarm-calendar", "calendar-close", role="button", label="Close calendar")
check_node(t, "alarm-calendar", "calendar-today", role="button", label="Today")
check_node(t, "alarm-calendar", "alarm-editor", present=False)
ok(any_a11y_contains(t, "December 2026"), "alarm-calendar: month heading should be visible")

# ----- settings ----------------------------------------------------------------------------
t = load("settings")
require_keys(t, "settings", ["settings-dialog", "settings-backdrop", "settings-done", "settings-close",
                               "account-block", "account-summary", "account-open", "settings-body",
                             "theme-system", "theme-dark", "theme-light", "volume-down", "volume-value", "volume-up",
                             "mute-switch", "autostart-switch", "tray-switch", "tray-hint", "data-path",
                             "mcp-section", "mcp-switch"])
check_node(t, "settings", "settings-dialog", role="dialog", label="Settings", state="modal")
check_node(t, "settings", "theme-dark", role="button", label="Dark", state="selected")
check_node(t, "settings", "theme-light", role="button", label="Light", not_state="selected")
check_node(t, "settings", "volume-value", label="70%")
check_node(t, "settings", "volume-down", role="button", label="Lower volume")
check_node(t, "settings", "volume-up", role="button", label="Raise volume")
check_node(t, "settings", "mute-switch", role="switch", label="Mute alarm sounds", state="unchecked")
check_node(t, "settings", "autostart-switch", role="switch", label="Open Sol at startup", state="checked")
check_node(t, "settings", "tray-switch", role="switch", label="Keep alarms running when closed", state="checked")
ok(any_a11y_contains(t, "Closing the window hides Sol in the tray so alarms keep ringing."), "settings: tray hint should explain closing to tray")
check_node(t, "settings", "update-status", label="Not checked yet.")
check_node(t, "settings", "update-check", role="button", label="Check for updates")
check_node(t, "settings", "auto-update-switch", role="switch",
           label="Install updates automatically", state="checked")
check_node(t, "settings", "data-path", contains="Demo workspace")
check_node(t, "settings", "mcp-switch", role="switch", label="Enable MCP", state="unchecked")
ok("mcp-url" not in el_keys(t), "settings: MCP details should stay hidden until enabled")
check_node(t, "settings", "account-open", role="button", label="Sign in")
check_node(t, "settings", "settings-done", role="button", label="Done")
check_node(t, "settings", "note-title", present=False)
ok("sign-in-ocean" not in el_keys(t), "settings: auth flow lives in its own Account window")
for banned in ["Sync server", "local-first", "30 seconds", "127.0.0.1"]:
    ok(not any_a11y_contains(t, banned), f"settings: technical copy should not appear: {banned}")

# ----- update available (sidebar banner) ------------------------------------------------------
t = load("update-available")
require_keys(t, "update-available", ["update-banner", "update-install", "sidebar", "save-status"])
ok(any_a11y_contains(t, "Update v0.7.4 available"), "update-available: banner title should be visible")
ok(any_a11y_contains(t, "Ready to download and install."), "update-available: banner hint should be visible")
check_node(t, "update-available", "update-install", role="button", label="Update to v0.7.4")

# ----- update ready for automatic install on quit/restart -------------------------------------
t = load("update-ready")
require_keys(t, "update-ready", ["update-banner", "update-restart-banner", "sidebar", "save-status"])
ok(any_a11y_contains(t, "Update v0.7.4 ready"), "update-ready: quiet ready title should be visible")
ok(any_a11y_contains(t, "Installs when Sol quits or restarts."),
   "update-ready: automatic install hint should be visible")
check_node(t, "update-ready", "update-restart-banner", role="button", label="Restart now")
ok(not any_a11y_contains(t, "Restart & update"),
   "update-ready: automatic mode does not require a manual Restart & update click")

# ----- settings showing an available update ---------------------------------------------------
t = load("settings-update")
require_keys(t, "settings-update", ["settings-dialog", "update-status", "update-install-settings",
                                     "auto-update-switch"])
check_node(t, "settings-update", "settings-dialog", role="dialog", label="Settings", state="modal")
check_node(t, "settings-update", "update-status", label="Sol v0.7.4 is available.")
check_node(t, "settings-update", "update-install-settings", role="button", label="Update now")

# ----- settings with a signed-in Ocean account (compact account card) ----------------------
t = load("settings-account")
require_keys(t, "settings-account", ["account-block", "account-summary", "account-name", "account-email",
                                     "account-open", "settings-done"])
check_node(t, "settings-account", "settings-dialog", role="dialog", label="Settings", state="modal")
check_node(t, "settings-account", "account-name", label="Jane Doe")
check_node(t, "settings-account", "account-email", label="jane@example.com")
check_node(t, "settings-account", "account-open", role="button", label="Manage")
for key in ["sign-in-ocean", "sync-now", "sign-out", "sync-backend", "sync-status-text"]:
    ok(key not in el_keys(t), f"settings-account: {key} should not live in Settings")
ok(not any_a11y_contains(t, "Sync server"), "settings-account: no server URL in Settings")

# ----- settings with MCP enabled and keys -----------------------------------------------------
t = load("settings-mcp")
require_keys(t, "settings-mcp", ["mcp-section", "mcp-switch", "mcp-url", "mcp-copy-url",
                                 "mcp-generate", "mcp-new-key", "mcp-new-key-token", "mcp-copy-key",
                                 "mcp-key-1", "mcp-key-2", "mcp-key-3", "mcp-revoke-1", "mcp-revoke-2", "mcp-revoke-3"])
check_node(t, "settings-mcp", "mcp-switch", role="switch", label="Enable MCP", state="checked")
check_node(t, "settings-mcp", "mcp-url", label="https://sol-backend.kprsoftware.com/api/mcp")
check_node(t, "settings-mcp", "mcp-copy-url", role="button", label="Copy address")
check_node(t, "settings-mcp", "mcp-generate", role="button", label="Generate key")
check_node(t, "settings-mcp", "mcp-new-key", role="group", label="New MCP key")
check_node(t, "settings-mcp", "mcp-copy-key", role="button", label="Copy key")
check_node(t, "settings-mcp", "mcp-key-1", role="group", label="MCP key 1")
check_node(t, "settings-mcp", "mcp-key-2", role="group", label="MCP key 2")
check_node(t, "settings-mcp", "mcp-revoke-2", role="button", label="Revoke")
ok(any_a11y_contains(t, "sol_mcp_demo"), "settings-mcp: new key should be visible once")
ok(any_a11y_contains(t, "Read & write access"), "settings-mcp: keys should show their access level")

# ----- dedicated Account window: profile, sync status and devices ----------------------------
t = load("account")
require_keys(t, "account", ["account-dialog", "account-backdrop", "account-signed-in", "account-profile",
                            "account-name", "account-email", "account-provider", "sync-card",
                            "sync-status-text", "sync-status-detail", "sync-now", "devices-section",
                            "session-row-1", "session-row-2", "sign-out-others", "sign-out", "account-done"])
check_node(t, "account", "account-dialog", role="dialog", label="Account", state="modal")
check_node(t, "account", "account-name", label="Jane Doe")
check_node(t, "account", "account-email", label="jane@example.com")
check_node(t, "account", "account-provider", label="Ocean")
check_node(t, "account", "sync-status-text", label="All caught up")
check_node(t, "account", "sync-status-detail", label="Synced 4 min ago")
check_node(t, "account", "sync-now", role="button", label="Sync now")
check_node(t, "account", "sign-out-others", role="button", label="Sign out other devices")
check_node(t, "account", "sign-out", role="button", label="Sign out")
check_node(t, "account", "account-done", role="button", label="Done")
ok(any_a11y_contains(t, "This device"), "account: current device should be labelled")
ok(any_a11y_contains(t, "Sol on Work Laptop"), "account: other signed-in device should be listed")
for banned in ["Sync server", "local-first", "30 seconds", "127.0.0.1"]:
    ok(not any_a11y_contains(t, banned), f"account: technical copy should not appear: {banned}")

# ----- Account window: friendly Ocean sign-in ------------------------------------------------
t = load("account-signin")
require_keys(t, "account-signin", ["account-dialog", "account-backdrop", "account-welcome", "account-welcome-title",
                                  "account-welcome-copy", "sign-in-ocean", "account-cancel"])
check_node(t, "account-signin", "account-dialog", role="dialog", label="Account", state="modal")
check_node(t, "account-signin", "account-welcome-title", label="Sync with Ocean")
check_node(t, "account-signin", "sign-in-ocean", role="button", label="Continue with Ocean")
check_node(t, "account-signin", "account-cancel", role="button", label="Not now")
for banned in ["Sync server", "local-first", "30 seconds", "127.0.0.1"]:
    ok(not any_a11y_contains(t, banned), f"account-signin: technical copy should not appear: {banned}")

# ----- Account window: waiting for the browser -----------------------------------------------
t = load("account-browser")
require_keys(t, "account-browser", ["account-dialog", "account-browser", "account-status-text",
                                    "open-auth-browser", "cancel-sign-in"])
check_node(t, "account-browser", "account-status-text", label="Check your browser")
check_node(t, "account-browser", "open-auth-browser", role="button", label="Open browser again")
check_node(t, "account-browser", "cancel-sign-in", role="button", label="Cancel")
ok(any_a11y_contains(t, "Finish signing in with Ocean, then come back to Sol."), "account-browser: short guidance should be visible")
ok(not any_a11y_contains(t, "Sync server"), "account-browser: no server URL")

# ----- sharing dialog: internal invitations, suggestions, pending vs accepted status --------
t = load("sharing")
require_keys(t, "sharing", ["pages-list", "group-share-18", "note-share", "share-backdrop",
                            "share-dialog", "share-heading", "share-description", "share-form",
                            "share-email", "share-submit", "share-done", "share-close",
                            "share-people", "share-count", "share-row-1", "share-row-2",
                            "share-row-3", "share-remove-1", "share-remove-2", "share-remove-3",
                            "share-permission-picker", "share-perm-read", "share-perm-edit",
                            "share-perm-delete", "share-permission-1", "share-permission-2",
                            "share-permission-3"])
check_node(t, "sharing", "share-dialog", role="dialog", label="Share group", state="modal")
check_node(t, "sharing", "share-heading", role="heading", label="Share group")
check_node(t, "sharing", "share-submit", role="button", label="Send invite")
check_node(t, "sharing", "share-done", role="button", label="Done")
check_node(t, "sharing", "share-close", role="button", label="Close sharing")
check_node(t, "sharing", "share-count", label="3")
check_node(t, "sharing", "share-email", role="text-input", label="Search people")
check_node(t, "sharing", "share-remove-1", role="button", label="Revoke access for sam@example.com")
check_node(t, "sharing", "share-remove-2", role="button", label="Cancel invitation for jordan@example.com")
check_node(t, "sharing", "share-perm-read", role="button", label="View only", not_state="selected")
check_node(t, "sharing", "share-perm-edit", role="button", label="Can edit", state="selected")
check_node(t, "sharing", "share-perm-delete", role="button", label="Can edit & delete", not_state="selected")
check_node(t, "sharing", "share-permission-1", role="button", label="Permission for sam@example.com: Can edit. Click to change.")
check_node(t, "sharing", "share-permission-2", role="button", label="Permission for jordan@example.com: View only. Click to change.")
check_node(t, "sharing", "share-permission-3", role="button", label="Permission for riley@example.com: Can edit & delete. Click to change.")
ok(any_a11y_contains(t, "Invited people can"), "sharing: dialog should explain the permission options")
ok(any_a11y_contains(t, "including pages added later"),
   "sharing: group dialog should explain every page is included automatically")
ok(any_a11y_contains(t, "Only people you give delete access can delete its pages"),
   "sharing: group dialog should state the delete rule")
ok(any_a11y_contains(t, "Only people with Sol accounts can be invited"),
   "sharing: dialog should explain that only Sol accounts can be invited")
ok(any_a11y_contains(t, "Sam Rivera") and any_a11y_contains(t, "Jordan Lee")
   and any_a11y_contains(t, "Riley Chen"), "sharing: recipient names should be listed")
ok(any_a11y_contains(t, "Invitation pending"), "sharing: pending invitations should be labelled")
ok(any_a11y_contains(t, "Has access"), "sharing: accepted people should be labelled as having access")
ok(not any_a11y_contains(t, "Waiting for first sign-in"),
   "sharing: old pending-email copy should be gone")
for banned in ["Sync server", "127.0.0.1", "localhost", "HTTP"]:
    ok(not any_a11y_contains(t, banned), f"sharing: technical copy should not appear: {banned}")

# ----- share dialog with name/email search suggestions ---------------------------------------
t = load("sharing-search")
require_keys(t, "sharing-search", ["share-dialog", "share-email", "share-submit", "share-suggestions",
                                   "share-suggestion-9", "share-suggestion-12", "share-count",
                                   "share-done", "share-row-1", "share-row-2", "share-row-3"])
check_node(t, "sharing-search", "share-dialog", role="dialog", label="Share group", state="modal")
check_node(t, "sharing-search", "share-email", role="text-input", label="Search people", value="sam")
check_node(t, "sharing-search", "share-suggestion-9", role="button",
           label="Invite Sam Patel (sam.patel@example.com)")
check_node(t, "sharing-search", "share-suggestion-12", role="button",
           label="Invite Samantha Ortiz (samantha@example.com)")
ok(any_a11y_contains(t, "Sam Patel") and any_a11y_contains(t, "Samantha Ortiz"),
   "sharing-search: suggestions should list matching people")
ok("share-error" not in el_keys(t), "sharing-search: suggestions should show without an error")

# ----- pending invitations in the sidebar ---------------------------------------------------
t = load("invitations")
require_keys(t, "invitations", ["invitations", "invitation-count", "invitation-21", "invitation-22",
                                 "invitation-accept-21", "invitation-decline-21",
                                 "invitation-accept-22", "invitation-decline-22"])
check_node(t, "invitations", "invitations", role="group")
check_node(t, "invitations", "invitation-count", label="2")
check_node(t, "invitations", "invitation-21", role="group",
           label="Launch — invitation from Alex Morgan")
check_node(t, "invitations", "invitation-accept-21", role="button", label="Accept")
check_node(t, "invitations", "invitation-decline-21", role="button", label="Decline")
check_node(t, "invitations", "invitation-22", role="group",
           label="Roadmap notes — invitation from Sam Rivera")
check_node(t, "invitations", "invitation-accept-22", role="button", label="Accept")
check_node(t, "invitations", "invitation-decline-22", role="button", label="Decline")
ok(any_a11y_contains(t, "INVITATIONS"), "invitations: sidebar should show an Invitations section")
ok(any_a11y_contains(t, "Alex Morgan · Group · 3 pages · Can edit"),
   "invitations: group invitation should say it covers the whole group and its permission")
ok(any_a11y_contains(t, "Sam Rivera · Page · View only"),
   "invitations: page invitation should name the sender and View only permission")
ok("shared-pages" not in el_keys(t),
   "invitations: pending invitations do not appear under Shared with me yet")

# ----- double-click rearranging in the sidebar -----------------------------------------------
t = load("arrange")
require_keys(t, "arrange", ["page-2", "page-up-2", "page-down-2", "page-arrange-done-2",
                             "group-row-18", "group-share-18"])
check_node(t, "arrange", "page-up-2", role="button", label="Move page 2 up")
check_node(t, "arrange", "page-down-2", role="button", label="Move page 2 down")
check_node(t, "arrange", "page-arrange-done-2", role="button",
           contains="Done rearranging")
ok("page-up-3" not in el_keys(t), "arrange: other pages keep their normal rows without arrows")
ok("page-up-1" not in el_keys(t) and "group-up-18" not in el_keys(t),
   "arrange: reorder controls only appear on the double-clicked row")

# ----- drag-and-drop rearrange feedback in the sidebar ------------------------------------------
t = load("drag-reorder")
require_keys(t, "drag-reorder", ["pages-list", "page-2", "page-3", "group-row-18", "group-share-18"])
check_node(t, "drag-reorder", "page-2", role="button", label="Product sync — Dec 18")
check_node(t, "drag-reorder", "page-3", role="button", label="Reading list")
ok("page-up-2" not in el_keys(t), "drag-reorder: inline arrow controls stay out of drag mode")
ok("page-up-3" not in el_keys(t), "drag-reorder: target rows keep their normal controls")

# ----- shared page opened by a recipient: compact live cluster + inline collaborator flags ---
t = load("shared-page")
require_keys(t, "shared-page", ["notes-toolbar", "presence-cluster", "shared-owner", "shared-page",
                                "shared-delete-rule", "preview-cursor-7-alex-laptop",
                                "field-flags-title", "field-flag-title-9-sam-desktop",
                                "preview-block-1-item-2", "note-title", "note-preview",
                                "shared-with-me",
                                "shared-group-row-7-44444444-4444-4444-8444-444444444444",
                                "shared-group-toggle-7-44444444-4444-4444-8444-444444444444",
                                "shared-page-7-55555555-5555-4555-8555-555555555555",
                                "shared-page-7-66666666-6666-4666-8666-666666666666"])
check_node(t, "shared-page", "shared-page", role="group")
check_node(t, "shared-page", "presence-cluster", role="button",
           contains="Live — 2 other people")
check_node(t, "shared-page", "shared-page-7-55555555-5555-4555-8555-555555555555", role="button",
           label="Launch checklist — shared by Alex Morgan", state="selected")
check_node(t, "shared-page", "note-title", role="text-input", label="Page title", value="Launch checklist")
check_node(t, "shared-page", "shared-delete-rule", label="Only Alex Morgan can delete this page")
check_node(t, "shared-page", "shared-owner", role="group", contains="Shared by Alex Morgan")
check_node(t, "shared-page", "shared-permission", label="Can edit")
check_node(t, "shared-page", "note-delete", present=False)
check_node(t, "shared-page", "note-pin", present=False)
check_node(t, "shared-page", "note-share", present=False)
ok("collab-strip" not in el_keys(t), "shared-page: the old verbose presence strip is gone")
ok(any_a11y_contains(t, "Alex Morgan"), "shared-page: inline cursor flag should name Alex")
ok(any_a11y_contains(t, "Sam Rivera"), "shared-page: title flag should name Sam")
ok(any_a11y_contains(t, "SHARED WITH ME"), "shared-page: sidebar should list shared pages")
for banned in ["Sync server", "127.0.0.1", "localhost", "Changes save live", "other people here"]:
    ok(not any_a11y_contains(t, banned), f"shared-page: noisy/technical copy should not appear: {banned}")

# ----- shared page with view-only permission ------------------------------------------------
t = load("shared-readonly")
require_keys(t, "shared-readonly", ["notes-toolbar", "presence-cluster", "shared-page", "shared-owner",
                                   "shared-permission", "shared-view-only", "shared-delete-rule",
                                   "note-preview-pane", "note-title", "shared-with-me"])
check_node(t, "shared-readonly", "shared-view-only", role="group", label="View only")
check_node(t, "shared-readonly", "shared-permission", label="View only")
check_node(t, "shared-readonly", "shared-delete-rule",
           label="Only Alex Morgan can edit or delete this page")
check_node(t, "shared-readonly", "note-title", role="heading", label="Launch checklist")
check_node(t, "shared-readonly", "note-delete", present=False)
ok("mode-write" not in el_keys(t) and "note-body" not in el_keys(t),
   "shared-readonly: view-only pages hide Edit mode and the body editor")
ok("preview-cursor-7-alex-laptop" in el_keys(t),
   "shared-readonly: live presence still shows inline collaborator cursors")
ok(any_a11y_contains(t, "Only Alex Morgan can edit or delete this page"),
   "shared-readonly: delete/edit rule should be stated")

# ----- Who's here popover anchored under the avatar cluster ---------------------------------
t = load("shared-people")
require_keys(t, "shared-people", ["people-backdrop", "people-popover", "people-close",
                                  "people-list", "people-row-7-alex-laptop",
                                  "people-row-9-sam-desktop", "presence-cluster"])
check_node(t, "shared-people", "people-popover", role="dialog", label="Who's here")
check_node(t, "shared-people", "people-close", role="button", label="Close who's here")
ok(any_a11y_contains(t, "Typing in the body — “Review notes”"),
   "shared-people: Alex row should explain typing and quoted selection")
ok(any_a11y_contains(t, "Editing the title — “Launch checklist”"),
   "shared-people: Sam row should explain title editing without pipe syntax")
ok(not any_a11y_contains(t, "|"), "shared-people: raw cursor pipe syntax should not appear")
ok(not any_a11y_contains(t, "Changes save live"), "shared-people: no redundant save-live caption")

# ----- shared page in Edit mode: inline field flags and highlighted selections --------------
t = load("shared-edit")
require_keys(t, "shared-edit", ["presence-cluster", "field-flags-title",
                                 "field-flag-title-9-sam-desktop", "field-flags-body",
                                 "field-flag-body-7-alex-laptop", "note-title", "note-body",
                                 "note-format-bar"])
check_node(t, "shared-edit", "note-body", role="multiline-text-input", label="Page body",
           value_contains="Review notes together")
ok("note-preview" not in el_keys(t), "shared-edit: preview pane is hidden while editing")
ok(any_a11y_contains(t, "Alex Morgan"), "shared-edit: body field flag should name Alex")
ok(any_a11y_contains(t, "Sam Rivera"), "shared-edit: title field flag should name Sam")
ok("preview-cursor-7-alex-laptop" not in el_keys(t),
   "shared-edit: preview block flags are replaced by inline field markers while editing")

# ----- ringing overlay (critical) ----------------------------------------------------------
t = load("ring-critical")
require_keys(t, "ring-critical", ["ring-backdrop", "ring-overlay", "ring-time", "ring-label", "ring-snooze", "ring-dismiss"])
check_node(t, "ring-critical", "ring-overlay", role="dialog",
           label="Alarm ringing: Flight check-in opens at 14:15, Critical priority", state="modal")
check_node(t, "ring-critical", "ring-time", label="14:15")
check_node(t, "ring-critical", "ring-label", label="Flight check-in opens")
check_node(t, "ring-critical", "ring-snooze", role="button", label="Snooze 5 min")
check_node(t, "ring-critical", "ring-dismiss", role="button", label="Dismiss")
check_node(t, "ring-critical", "ring-audio-error", present=False)
check_node(t, "ring-critical", "nav-notes", present=False)  # background pruned behind the modal
ok(len(a11y_nodes(t)) < 20, "ring-critical: a11y tree should be limited to the modal")

# ----- empty workspace ---------------------------------------------------------------------
t = load("empty")
require_keys(t, "empty", ["notes-empty", "new-note-empty", "nav-notes", "pages-list"])
ok("note-title" not in el_keys(t), "empty: no editor should be mounted")
check_node(t, "empty", "nav-notes", role="button", label="Notes (0)", state="selected")
check_node(t, "empty", "nav-todos", role="button", label="To-dos (0)")
check_node(t, "empty", "nav-alarms", role="button", label="Alarms (0)")
check_node(t, "empty", "new-note-empty", role="button", label="New page")
ok(any_a11y_contains(t, "No pages yet"), "empty: empty-state copy should be present")
ok(by_key(t, "page-1") is None, "empty: no pages should be listed")

# ----- Trash view ---------------------------------------------------------------------------
t = load("trash")
require_keys(t, "trash", ["trash-view", "trash-scroll", "trash-row", "trash-list", "trash-back",
                          "trash-empty", "trash-page-2", "trash-restore-2", "trash-delete-2"])
check_node(t, "trash", "trash-row", role="button", label="Trash (1)", state="selected")
check_node(t, "trash", "nav-notes", role="button", label="Notes (4)")
check_node(t, "trash", "trash-restore-2", role="button", label="Restore")
check_node(t, "trash", "trash-delete-2", role="button", label="Delete forever")
check_node(t, "trash", "trash-empty", role="button", label="Empty trash")
ok(any_a11y_contains(t, "Deleted Dec 25"), "trash: row should show when the page was deleted")
ok(any_a11y_contains(t, "pages are permanently removed after 30 days"),
   "trash: retention hint should be visible")
ok("page-2" not in el_keys(t), "trash: trashed pages disappear from the active sidebar list")

# ----- Page history drawer ------------------------------------------------------------------
t = load("history")
require_keys(t, "history", ["history-layer", "history-panel", "history-list", "history-preview",
                            "history-restore", "history-close", "history-rev-0", "history-rev-1",
                            "history-rev-2"])
check_node(t, "history", "history-panel", role="dialog", label="Page history")
check_node(t, "history", "history-close", role="button", label="Close page history")
check_node(t, "history", "history-restore", role="button", label="Restore this version")
ok(any_a11y_contains(t, "Auto save"), "history: revision source labels should render")
ok(any_a11y_contains(t, "Imported"), "history: imported snapshot should be labelled")
ok(any_a11y_contains(t, "20 min ago"), "history: relative timestamps should render")
ok(any_a11y_contains(t, "Alarms with their own sounds"),
   "history: selected revision preview should show its body")

# ----- To-dos with due dates, reminders and repeat pills -------------------------------------
t = load("todo-due")
require_keys(t, "todo-due", ["todo-page", "todo-list", "todo-row-6", "todo-row-7", "todo-row-10",
                             "todo-schedule-6", "todo-schedule-7", "todo-schedule-9",
                             "todo-schedule-add"])
check_node(t, "todo-due", "todo-schedule-6", role="button", contains="Overdue")
check_node(t, "todo-due", "todo-schedule-7", role="button", contains="Today")
check_node(t, "todo-due", "todo-schedule-9", role="button", contains="Tomorrow")
ok(any_a11y_contains(t, "Every day"), "todo-due: repeating task should expose its daily repeat")
ok(any_a11y_contains(t, "Weekdays"), "todo-due: weekday repeat should be visible in schedule labels")
ok(any_a11y_contains(t, "reminder"), "todo-due: reminder time should be in the schedule label")
ok(by_key(t, "todo-schedule-add") is not None, "todo-due: add row offers a schedule button")

# ----- Schedule to-do dialog ----------------------------------------------------------------
t = load("todo-schedule")
require_keys(t, "todo-schedule", ["todo-schedule-dialog", "schedule-close", "schedule-cal-label",
                                  "schedule-cal-prev", "schedule-cal-next", "schedule-today",
                                  "schedule-tomorrow", "schedule-next-week", "schedule-time",
                                  "schedule-remind-none", "schedule-remind-0", "schedule-remind-10",
                                  "schedule-remind-60", "schedule-remind-1440",
                                  "schedule-repeat-none", "schedule-repeat-daily",
                                  "schedule-repeat-weekdays", "schedule-repeat-weekly",
                                  "schedule-repeat-monthly", "schedule-repeat-yearly",
                                  "schedule-weekday-0", "schedule-weekday-4", "schedule-clear",
                                  "schedule-cancel", "schedule-save"])
check_node(t, "todo-schedule", "todo-schedule-dialog", role="dialog", label="Schedule to-do")
check_node(t, "todo-schedule", "schedule-time", role="text-input", label="Due time", value="14:30")
check_node(t, "todo-schedule", "schedule-save", role="button", label="Save schedule")
check_node(t, "todo-schedule", "schedule-remind-10", role="button", label="10 min before", state="selected")
check_node(t, "todo-schedule", "schedule-repeat-weekly", role="button", label="Weekly", state="selected")
check_node(t, "todo-schedule", "schedule-weekday-0", role="button", label="Repeat on M", state="selected")
ok("schedule-remind-0" in el_keys(t) and "schedule-repeat-daily" in el_keys(t),
   "todo-schedule: all reminder and repeat choices are present")
ok(any_a11y_contains(t, "Dec 2026"), "todo-schedule: calendar should show the selected month")

# ----- Image attachment preview -------------------------------------------------------------
t = load("image-preview")
require_keys(t, "image-preview", ["note-preview", "notes-toolbar",
                                  "note-image-11111111-2222-4333-8444-555555555555"])
check_node(t, "image-preview", "note-image-11111111-2222-4333-8444-555555555555",
           role="image", label="Sol mark")
ok(any_a11y_contains(t, "A local image stays inside the page"), "image-preview: surrounding text renders")
ok(any_a11y_contains(t, "Files and screenshots dropped"), "image-preview: following paragraph renders")

# ----- Comments drawer with reply thread and mention-capable composer ------------------------
t = load("comments")
require_keys(t, "comments", ["comments-layer", "comments-panel", "comments-body", "comments-list",
                             "comments-filters", "comments-filter-open", "comments-filter-resolved",
                             "comment-thread-1", "comment-thread-3", "comment-replies-1",
                             "comment-reply-2", "comment-body-1", "comment-input", "comment-submit",
                             "comments-close", "note-comments"])
check_node(t, "comments", "comments-panel", role="dialog", label="Comments")
check_node(t, "comments", "comments-close", role="button", label="Close comments")
check_node(t, "comments", "comments-filter-open", role="button", label="Open (2)")
check_node(t, "comments", "comments-filter-resolved", role="button", label="Resolved (1)")
check_node(t, "comments", "comment-reply-1", role="button", label="Reply")
check_node(t, "comments", "comment-edit-2", role="button", label="Edit")
check_node(t, "comments", "comment-delete-2", role="button", label="Delete")
ok(any_a11y_contains(t, "Can we move the launch review to Thursday?"),
   "comments: first thread body should render")
ok(any_a11y_contains(t, "Thursday works for me"), "comments: reply body should render")
ok(any_a11y_contains(t, "Review notes together"), "comments: quoted anchor should render")
ok(any_a11y_contains(t, "Sam Rivera"), "comments: second thread author should render")
check_node(t, "comments", "comment-input", role="multiline-text-input", label="Write a comment",
           value_contains="Thursday works")
ok("comment-resolve-1" not in el_keys(t),
   "comments: a recipient who isn't the owner has no resolve control")
ok(by_key(t, "comment-thread-4") is None, "comments: resolved threads are hidden under the Open filter")

# ----- Notifications inbox popover -----------------------------------------------------------
t = load("notifications")
require_keys(t, "notifications", ["notifications-backdrop", "notifications-popover",
                                  "notifications-close", "notifications-unread",
                                  "notifications-filter-all", "notifications-filter-unread",
                                  "notifications-list", "notifications-read-all",
                                  "notification-5", "notification-4", "notification-3",
                                  "notification-2", "notification-1", "notifications-open"])
check_node(t, "notifications", "notifications-popover", role="dialog", label="Notifications")
check_node(t, "notifications", "notifications-close", role="button", label="Close notifications")
check_node(t, "notifications", "notifications-read-all", role="button", label="Mark all read")
check_node(t, "notifications", "notifications-open", role="button", label="Notifications (3 unread)")
ok(any_a11y_contains(t, "3 unread"), "notifications: unread count should be visible")
ok(any_a11y_contains(t, "Alex Morgan mentioned you"), "notifications: mention row should render")
ok(any_a11y_contains(t, "Alex Morgan invited you to Team Plan"), "notifications: invite row should render")
ok(any_a11y_contains(t, "Jordan Lee accepted your invitation"), "notifications: accepted row should render")

# ----- Markdown tables, nested lists, strikethrough and highlighted code --------------------
t = load("markdown")
require_keys(t, "markdown", ["note-preview", "preview-block-0", "preview-block-5",
                              "preview-block-6", "preview-block-7", "table-5-row-0",
                              "table-5-row-1", "table-5-cell-0-0", "table-5-cell-1-2",
                              "list-4-item-0", "list-4-item-1", "list-4-item-2",
                              "list-4-text-0", "list-4-text-1", "code-lang-6", "code-lang-7",
                              "code-copy-6", "code-copy-7", "code-6-line-0", "code-6-line-4",
                              "code-7-line-0"])
check_node(t, "markdown", "preview-block-5", role="table", label="Table with 3 columns")
check_node(t, "markdown", "table-5-cell-0-2", role="column-header", label="Ready")
check_node(t, "markdown", "table-5-cell-1-2", role="cell", label="1")
check_node(t, "markdown", "preview-block-6", role="group", label="Rust code snippet")
check_node(t, "markdown", "code-copy-6", role="button", label="Copy code")
check_node(t, "markdown", "preview-block-7", role="group", label="SQL code snippet")
check_node(t, "markdown", "code-copy-7", role="button", label="Copy code")
ok(any_a11y_contains(t, "Notes that stay out of your way"), "markdown: heading renders")
ok(any_a11y_contains(t, "Write bold, italic, cut and inline code beside links."),
   "markdown: bold, italic, strikethrough, inline code and links render as text")
ok(not any_a11y_contains(t, "**bold**") and not any_a11y_contains(t, "~~cut~~")
   and not any_a11y_contains(t, "## Notes"), "markdown: raw Markdown markers stay hidden")
ok(any_a11y_contains(t, "fn main() {"), "markdown: Rust code text renders")
ok(any_a11y_contains(t, "SELECT id, title FROM pages WHERE pinned ORDER BY updated;"),
   "markdown: SQL code text renders")
ok(any_a11y_contains(t, "Stage Owner Ready") and any_a11y_contains(t, "Draft Maya 1"),
   "markdown: table headers and aligned row cells expose readable text")

# nested bullet text is indented deeper than its parent in the rendered element tree
def el_rect(tree, key):
    for e in tree.get("elements", []):
        if e.get("key") == key:
            return e.get("rect")
    return None

parent_rect = el_rect(t, "list-4-text-0")
child_rect = el_rect(t, "list-4-text-1")
ok(parent_rect is not None and child_rect is not None and child_rect[0] > parent_rect[0] + 10,
   f"markdown: nested list item should be indented (parent={parent_rect}, child={child_rect})")

t = load("markdown-light")
require_keys(t, "markdown-light", ["theme-toggle", "preview-block-5", "preview-block-6",
                                   "preview-block-7", "code-copy-6", "code-copy-7"])
check_node(t, "markdown-light", "theme-toggle", role="button", contains="Theme: Light")
check_node(t, "markdown-light", "preview-block-5", role="table", label="Table with 3 columns")
check_node(t, "markdown-light", "preview-block-6", role="group", label="Rust code snippet")
check_node(t, "markdown-light", "code-copy-6", role="button", label="Copy code")
ok(any_a11y_contains(t, "SELECT id, title FROM pages WHERE pinned ORDER BY updated;"),
   "markdown-light: code blocks render in light mode too")

# ----- command palette ---------------------------------------------------------------
t = load("command-palette")
require_keys(t, "command-palette", ["command-palette", "command-palette-results",
                                     "command-palette-input", "palette-event-21",
                                     "palette-todo-6", "palette-event-18"])
check_node(t, "command-palette", "command-palette", role="dialog", label="Command palette", state="modal")
check_node(t, "command-palette", "command-palette-input", role="text-input", value="review")
check_node(t, "command-palette", "command-palette-results", role="list-box", label="Results")
check_node(t, "command-palette", "palette-event-21", role="button", label="Monthly review")
check_node(t, "command-palette", "palette-todo-6", role="button", label="Review launch checklist for Sol")
check_node(t, "command-palette", "palette-action-new-note", present=False)
ok(any_a11y_contains(t, "3 results"), "command-palette: result count is shown")

# ----- quick capture -----------------------------------------------------------------
t = load("quick-capture")
require_keys(t, "quick-capture", ["quick-capture", "quick-capture-input",
                                   "quick-capture-mode-note", "quick-capture-mode-todo",
                                   "quick-capture-mode-event", "quick-capture-preview",
                                   "quick-capture-cancel", "quick-capture-save"])
check_node(t, "quick-capture", "quick-capture", role="dialog", label="Quick capture", state="modal")
check_node(t, "quick-capture", "quick-capture-mode-event", role="button", label="Event", state="selected")
check_node(t, "quick-capture", "quick-capture-mode-todo", role="button", label="To-do", state="unselected")
check_node(t, "quick-capture", "quick-capture-input", role="text-input", label="Quick capture",
           value="Dentist appointment tomorrow 3pm")
check_node(t, "quick-capture", "quick-capture-save", role="button", label="Add event")
check_node(t, "quick-capture", "quick-capture-cancel", role="button", label="Cancel")
ok(any_a11y_contains(t, "Sat, Dec 26, 2026") and any_a11y_contains(t, "15:00"),
   "quick-capture: natural date preview parses tomorrow 3pm")

# ----- in-page find ------------------------------------------------------------------
t = load("note-find")
require_keys(t, "note-find", ["note-find", "note-find-input", "note-find-count",
                               "note-find-prev", "note-find-next", "note-find-close",
                               "note-preview"])
check_node(t, "note-find", "note-find", role="search", label="Find in page")
check_node(t, "note-find", "note-find-input", role="text-input", label="Find in page", value="Sol")
check_node(t, "note-find", "note-find-count", role="label", label="1 of 2")
check_node(t, "note-find", "note-find-prev", role="button", label="Previous match")
check_node(t, "note-find", "note-find-next", role="button", label="Next match")
check_node(t, "note-find", "note-find-close", role="button", label="Close find")
check_node(t, "note-find", "note-preview", role="group")
ok(any_a11y_contains(t, "Welcome to Sol"), "note-find: page still renders in Preview")

# ----- richer sidebar search ---------------------------------------------------------
t = load("search")
require_keys(t, "search", ["note-search", "search-section-pages", "search-section-todos",
                            "search-section-events", "page-1", "page-2",
                            "search-todo-6", "search-event-21", "search-event-18"])
check_node(t, "search", "note-search", role="text-input",
           label="Search notes, to-dos, events and alarms", value="review")
check_node(t, "search", "search-todo-6", role="button", contains="Review launch checklist")
check_node(t, "search", "search-event-21", role="button", contains="Monthly review")
check_node(t, "search", "search-event-18", role="button", contains="Team planning")
check_node(t, "search", "page-1", role="button", label="Welcome to Sol")
check_node(t, "search", "page-4", present=False)
ok(any_a11y_contains(t, "SEARCH"), "search: sidebar header reflects active search")

# ----- calendar drag highlight and repeat scope prompt -------------------------------
t = load("calendar-drag")
require_keys(t, "calendar-drag", ["calendar-month-grid", "calendar-day-2026-12-27",
                                   "calendar-day-2026-12-25"])
check_node(t, "calendar-drag", "calendar-day-2026-12-27", role="group")
ok(by_key(t, "event-scope") is None, "calendar-drag: dragging alone does not open the scope prompt")

t = load("calendar-scope")
require_keys(t, "calendar-scope", ["event-editor", "event-scope", "event-scope-heading",
                                    "event-scope-description", "event-scope-occurrence",
                                    "event-scope-all", "event-scope-cancel",
                                    "event-scope-close"])
check_node(t, "calendar-scope", "event-scope", role="dialog", label="Edit repeating event", state="modal")
check_node(t, "calendar-scope", "event-scope-occurrence", role="button", label="This occurrence")
check_node(t, "calendar-scope", "event-scope-all", role="button", label="All events")
check_node(t, "calendar-scope", "event-scope-cancel", role="button", label="Cancel")
check_node(t, "calendar-scope", "event-scope-close", role="button", label="Close repeat options")
ok(any_a11y_contains(t, "Apply your changes to this occurrence only"),
   "calendar-scope: repeat scope explains the choice")

# ----- undo toast --------------------------------------------------------------------
t = load("undo-toast")
require_keys(t, "undo-toast", ["toast", "toast-undo", "nav-todos"])
check_node(t, "undo-toast", "toast", role="status", contains="To-do deleted")
check_node(t, "undo-toast", "toast-undo", role="button", label="Undo")

# ----- shared to-dos and alarms -------------------------------------------------------------
t = load("todos-shared")
require_keys(t, "todos-shared", [
    "shared-todo-section", "shared-todo-list", "shared-todo-group-row-9-11111111-1111-4111-8111-111111111111",
    "shared-todo-group-toggle-9-11111111-1111-4111-8111-111111111111",
    "shared-todo-group-new-9-11111111-1111-4111-8111-111111111111",
    "shared-todo-row-9-22222222-2222-4222-8222-222222222222",
    "shared-todo-check-9-22222222-2222-4222-8222-222222222222",
    "shared-todo-edit-btn-9-22222222-2222-4222-8222-222222222222",
    "shared-todo-row-9-33333333-3333-4333-8333-333333333333",
    "shared-todo-check-9-33333333-3333-4333-8333-333333333333",
    "shared-with-me", "shared-todo-sidebar-9-22222222-2222-4222-8222-222222222222",
    "shared-alarm-sidebar-9-55555555-5555-4555-8555-555555555555",
])
check_node(t, "todos-shared", "shared-todo-section", role="group")
check_node(t, "todos-shared", "shared-todo-check-9-22222222-2222-4222-8222-222222222222",
           role="check-box", state="unchecked")
ok(by_key(t, "shared-todo-edit-btn-9-33333333-3333-4333-8333-333333333333") is None,
   "todos-shared: read-only shared to-dos hide the edit button")
ok(any_a11y_contains(t, "From Alex Morgan"), "todos-shared: owner badge should name the sharer")
ok(any_a11y_contains(t, "View only"), "todos-shared: read-only shared to-dos show a View only badge")
ok(any_a11y_contains(t, "remind 11:20"), "todos-shared: shared schedule badge names the reminder time")

t = load("alarms-shared")
require_keys(t, "alarms-shared", [
    "shared-alarm-section", "shared-alarm-list",
    "shared-alarm-group-row-9-44444444-4444-4444-8444-444444444444",
    "shared-alarm-group-toggle-9-44444444-4444-4444-8444-444444444444",
    "shared-alarm-group-new-9-44444444-4444-4444-8444-444444444444",
    "shared-alarm-row-9-55555555-5555-4555-8555-555555555555",
    "shared-alarm-switch-9-55555555-5555-4555-8555-555555555555",
    "shared-alarm-edit-9-55555555-5555-4555-8555-555555555555",
    "shared-alarm-delete-9-55555555-5555-4555-8555-555555555555",
    "shared-alarm-row-9-66666666-6666-4666-8666-666666666666",
])
check_node(t, "alarms-shared", "shared-alarm-row-9-55555555-5555-4555-8555-555555555555",
           role="group", label="Shared alarm 07:00: Wake up")
check_node(t, "alarms-shared", "shared-alarm-switch-9-55555555-5555-4555-8555-555555555555",
           role="switch", label="Enable shared alarm Wake up", state="checked")
ok(any_a11y_contains(t, "From Alex Morgan"), "alarms-shared: shared alarms show their owner badge")
ok(any_a11y_contains(t, "New alarm in Morning"), "alarms-shared: shared group offers adding an alarm")

t = load("share-todo")
require_keys(t, "share-todo", ["share-dialog", "share-permission-picker", "share-perm-read",
                               "share-perm-edit", "share-perm-delete", "share-row-1", "share-row-2"])
check_node(t, "share-todo", "share-dialog", role="dialog", label="Share to-do")
ok(any_a11y_contains(t, "Share to-do"), "share-todo: dialog heading names the target")
ok(by_key(t, "share-permission-alarm") is None, "share-todo: to-do sharing keeps permission choices")

t = load("share-alarm")
require_keys(t, "share-alarm", ["share-dialog", "share-permission-alarm", "share-row-1", "share-row-2"])
check_node(t, "share-alarm", "share-dialog", role="dialog", label="Share alarm")
ok(by_key(t, "share-permission-picker") is None, "share-alarm: alarms have no permission picker")
ok(any_a11y_contains(t, "Collaborative"), "share-alarm: alarm access shows Collaborative")

t = load("ring-shared")
require_keys(t, "ring-shared", ["ring-overlay", "ring-time", "ring-label", "ring-snooze", "ring-dismiss"])
check_node(t, "ring-shared", "ring-time", label="07:00")
check_node(t, "ring-shared", "ring-label", label="Wake up")
ok(any_a11y_contains(t, "Shared by Alex Morgan"), "ring-shared: ringing overlay names the sharer")

if failures:
    print(f"FAILED {len(failures)} of {checks} tree checks:")
    for f in failures:
        print("  -", f)
    sys.exit(1)
print(f"OK: {checks} headless tree assertions passed across 57 scenes")
