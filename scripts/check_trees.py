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
                          "notes-scroll", "note-page", "theme-toggle", "open-settings", "save-status"])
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
check_node(t, "notes", "note-search", role="text-input", label="Search pages")
check_node(t, "notes", "new-note", role="button", label="New page")
check_node(t, "notes", "page-1", role="button", label="Welcome to Sol", state="selected")
check_node(t, "notes", "page-4", role="button", label="Kyoto trip")
check_node(t, "notes", "theme-toggle", role="button", contains="Theme: Dark")
check_node(t, "notes", "open-settings", role="button", label="Settings")
ok(any_a11y_contains(t, "Demo data · nothing is written to disk"), "notes: save status should say demo data")
ok(any_a11y_contains(t, "Welcome to Sol"), "notes: a11y tree should expose the page title")
ok(any_a11y_contains(t, "Why Sol"), "notes: Preview should render the heading text")
ok(any_a11y_contains(t, "A tiny checklist"), "notes: Preview should render the second heading")
ok(not any_a11y_contains(t, "## Why Sol"), "notes: raw Markdown markers must not show in Preview")
ok(any_a11y_contains(t, "Ctrl+Shift+P"), "notes: Preview should show the Edit kbd hint")

# ----- notes edit mode (formatting bar with kbd hints) -------------------------------------
t = load("notes-edit")
fmt_buttons = [("fmt-bold", "Bold", "Ctrl+B"), ("fmt-italic", "Italic", "Ctrl+I"),
               ("fmt-code", "Inline code", "Ctrl+E"), ("fmt-codeblock", "Code block", "Ctrl+Shift+E"),
               ("fmt-h1", "Heading 1", "Ctrl+Shift+1"), ("fmt-h2", "Heading 2", "Ctrl+Shift+2"),
               ("fmt-bullet", "Bullet list", "Ctrl+Shift+8"), ("fmt-numbered", "Numbered list", "Ctrl+Shift+7"),
               ("fmt-checklist", "Checklist", "Ctrl+Shift+9"), ("fmt-quote", "Quote", "Ctrl+Shift+Q")]
require_keys(t, "notes-edit", ["note-format-bar", "note-body", "mode-write", "mode-preview"] + [b[0] for b in fmt_buttons])
check_node(t, "notes-edit", "note-body", role="multiline-text-input", label="Page body", value_contains="## Why Sol")
check_node(t, "notes-edit", "note-format-bar", role="group")
check_node(t, "notes-edit", "mode-write", role="button", label="Edit", state="selected")
check_node(t, "notes-edit", "mode-preview", role="button", label="Preview", not_state="selected")
ok("note-preview" not in el_keys(t), "notes-edit: formatted preview is hidden in Edit mode")
ok("preview-edit-hint" not in el_keys(t), "notes-edit: preview hint is hidden in Edit mode")
for key, label, shortcut in fmt_buttons:
    check_node(t, "notes-edit", key, role="button", label=label)
    node = by_key(t, key)
    ok(node is not None and node.get("shortcut") == shortcut, f"notes-edit: {key} should expose kbd shortcut {shortcut}")
    ok(node is not None and shortcut in (node.get("description") or ""), f"notes-edit: {key} description should name {shortcut}")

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
                           "group-count-18", "group-rename-18", "group-delete-18",
                           "group-new-page-18", "group-19", "group-row-19", "group-toggle-19",
                           "group-up-18", "group-down-18", "group-up-19", "group-down-19",
                           "page-up-2", "page-down-2",
                           "group-name-19", "group-count-19", "page-1", "page-2", "page-3",
                           "page-5"])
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
check_node(t, "groups", "group-up-18", role="button", label="Move group Work up")
check_node(t, "groups", "group-down-18", role="button", label="Move group Work down")
check_node(t, "groups", "group-up-19", role="button", label="Move group Personal up")
check_node(t, "groups", "group-down-19", role="button", label="Move group Personal down")
check_node(t, "groups", "page-up-2", role="button", label="Move page 2 up")
check_node(t, "groups", "page-down-2", role="button", label="Move page 2 down")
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
                             "releases-title", "releases-meta", "release-author", "release-0.5.0",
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
check_node(t, "releases", "nav-releases", role="button", label="What's New (8)", state="selected")
check_node(t, "releases", "nav-notes", role="button", label="Notes (5)", not_state="selected")
check_node(t, "releases", "releases-title", label="What's New")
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
ok(any_a11y_contains(t, "Latest release · v0.5.0"), "releases: meta should show the latest tag")
ok(any_a11y_contains(t, "You're running Sol v0.5.0"), "releases: meta should show the running version")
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
ok(not any_a11y_contains(t, "v0.6.0 is available"), "releases: no update notice when no update is pending")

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
                                 "alarm-time", "alarm-hour-down", "alarm-hour-up", "alarm-minute-down", "alarm-minute-up",
                                 "alarm-label", "alarm-group-options", "alarm-group-option-none",
                                 "priority-low", "priority-medium", "priority-high", "priority-critical",
                                 "test-sound", "day-mon", "day-tue", "day-wed", "day-thu", "day-fri", "day-sat", "day-sun",
                                 "repeat-everyday", "repeat-once", "alarm-editor-delete", "alarm-cancel", "alarm-save",
                                 "alarm-date"])
check_node(t, "alarm-editor", "alarm-editor", role="dialog", label="Edit alarm", state="modal")
check_node(t, "alarm-editor", "alarm-time", role="text-input", label="Alarm time, 24-hour HH:MM", value="09:30")
check_node(t, "alarm-editor", "alarm-label", role="text-input", label="Alarm label", value="Team standup")
check_node(t, "alarm-editor", "alarm-group-option-none", role="button", label="Ungrouped", state="selected")
check_node(t, "alarm-editor", "priority-high", role="button", label="High priority", state="selected")
check_node(t, "alarm-editor", "priority-low", role="button", label="Low priority", not_state="selected")
check_node(t, "alarm-editor", "day-mon", role="button", label="Monday on", state="selected")
check_node(t, "alarm-editor", "day-tue", role="button", label="Tuesday on", state="selected")
check_node(t, "alarm-editor", "day-fri", role="button", label="Friday on", state="selected")
check_node(t, "alarm-editor", "day-sat", role="button", label="Saturday off")
check_node(t, "alarm-editor", "alarm-date", role="button", label="Alarm start date: Friday, December 25, 2026. Open calendar")
check_node(t, "alarm-editor", "alarm-save", role="button", label="Save changes")
check_node(t, "alarm-editor", "alarm-cancel", role="button", label="Cancel")
check_node(t, "alarm-editor", "test-sound", role="button", label="Test sound")
check_node(t, "alarm-editor", "alarm-time-error", present=False)
check_node(t, "alarm-editor", "note-title", present=False)  # background is inert behind the modal
ok(any_a11y_contains(t, "Urgent triple beeps"), "alarm-editor: selected sound hint should be visible")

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
                             "theme-system", "theme-dark", "theme-light", "volume-down", "volume-value", "volume-up",
                             "mute-switch", "autostart-switch", "tray-switch", "tray-hint", "data-path"])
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
check_node(t, "settings", "data-path", contains="Demo workspace")
check_node(t, "settings", "settings-done", role="button", label="Done")
check_node(t, "settings", "note-title", present=False)

# ----- update available (sidebar banner) ------------------------------------------------------
t = load("update-available")
require_keys(t, "update-available", ["update-banner", "update-install", "sidebar", "save-status"])
ok(any_a11y_contains(t, "Update v0.6.0 available"), "update-available: banner title should be visible")
ok(any_a11y_contains(t, "Ready to download and install."), "update-available: banner hint should be visible")
check_node(t, "update-available", "update-install", role="button", label="Update to v0.6.0")

# ----- settings showing an available update ---------------------------------------------------
t = load("settings-update")
require_keys(t, "settings-update", ["settings-dialog", "update-status", "update-install-settings"])
check_node(t, "settings-update", "settings-dialog", role="dialog", label="Settings", state="modal")
check_node(t, "settings-update", "update-status", label="Sol v0.6.0 is available.")
check_node(t, "settings-update", "update-install-settings", role="button", label="Update now")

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

if failures:
    print(f"FAILED {len(failures)} of {checks} tree checks:")
    for f in failures:
        print("  -", f)
    sys.exit(1)
print(f"OK: {checks} headless tree assertions passed across 16 scenes")
