#!/usr/bin/env bash
# Full local verification for Sol: format, lints, unit + headless integration tests, release-free
# debug build, headless snapshots/scenes, scripted input replays and element-tree assertions.
# Usage: scripts/verify.sh [--no-clippy]
set -euo pipefail
cd "$(dirname "$0")/.."

BIN="target/debug/sol"
SHOTS="docs/screenshots"
TREES="target/verify"
mkdir -p "$SHOTS" "$TREES"
trap 'echo "verify: failed at line $LINENO" >&2' ERR

echo "==> cargo fmt --check"
cargo fmt --check

if [[ "${1:-}" != "--no-clippy" ]]; then
  echo "==> cargo clippy --all-targets -- -D warnings"
  cargo clippy --all-targets -- -D warnings
fi

echo "==> cargo test (unit + headless integration)"
cargo test

echo "==> cargo build"
cargo build

snap() {
  local scene="$1" out="$2"
  "$BIN" --scene "$scene" --snap "$SHOTS/$out" --settle >/dev/null 2>&1
  [[ -s "$SHOTS/$out" ]] || { echo "missing snapshot $out" >&2; exit 1; }
}

echo "==> headless snapshots -> $SHOTS"
snap notes notes-dark.png
snap notes-edit notes-edit.png
snap format-shortcuts format-shortcuts.png
snap links links-dark.png
snap markdown markdown-dark.png
snap markdown-light markdown-light.png
snap preview notes-preview.png
snap light notes-light.png
snap empty notes-empty.png
snap todos todos-dark.png
snap todo-groups todo-groups-dark.png
snap todos-light todos-light.png
snap todos-empty todos-empty.png
snap todos-shared todos-shared-dark.png
snap calendar calendar-dark.png
snap calendar-upcoming calendar-upcoming-dark.png
snap calendar-light calendar-light.png
snap calendar-editor calendar-editor.png
snap alarm-monthly alarm-monthly.png
snap alarms alarms-dark.png
snap alarm-groups alarms-groups-dark.png
snap alarms-light alarms-light.png
snap alarm-editor alarm-editor.png
snap new-alarm alarm-new.png
snap alarm-calendar alarm-calendar.png
snap alarms-shared alarms-shared-dark.png
snap weekdays alarm-weekdays.png
snap snoozed alarms-snoozed.png
snap ring-low ring-low.png
snap ring-medium ring-medium.png
snap ring-high ring-high.png
snap ring-critical ring-critical.png
snap ring-shared ring-shared.png
snap settings settings-dark.png
snap settings-light settings-light.png
snap settings-account settings-account.png
snap account account.png
snap account-signin account-signin.png
snap account-browser account-browser.png
snap sharing sharing-dark.png
snap sharing-search sharing-search-dark.png
snap invitations invitations-dark.png
snap arrange arrange-dark.png
snap drag-reorder drag-reorder-dark.png
snap shared-page shared-page-dark.png
snap shared-readonly shared-readonly-dark.png
snap shared-people shared-people-dark.png
snap shared-edit shared-edit-dark.png
snap share-todo share-todo.png
snap share-alarm share-alarm.png
snap update-available update-available.png
snap update-ready update-ready.png
snap settings-update settings-update.png
snap releases releases-dark.png
snap groups groups-dark.png
snap trash trash-dark.png
snap history history-dark.png
snap todo-due todo-due-dark.png
snap todo-schedule todo-schedule-dark.png
snap image-preview image-preview-dark.png
snap comments comments-dark.png
snap notifications notifications-dark.png
snap command-palette command-palette.png
snap quick-capture quick-capture.png
snap note-find note-find.png
snap search search.png
snap calendar-drag calendar-drag.png
snap calendar-scope calendar-scope.png
snap undo-toast undo-toast.png

echo "==> scripted input replays -> $SHOTS/flow-*.png"
flow() {
  local scene="$1" script="$2" mark="$3" out="$4"
  "$BIN" --scene "$scene" --script "$script" --snap "$SHOTS/$out" --at "mark:$mark" --settle >/dev/null 2>&1
  [[ -s "$SHOTS/$out" ]] || { echo "missing flow snapshot $out" >&2; exit 1; }
}
flow notes scripts/headless/notes.json preview flow-notes.png
flow todos scripts/headless/todos.json done flow-todos.png
flow alarms scripts/headless/alarm.json saved flow-alarm.png
flow ring-high scripts/headless/ring-snooze.json snoozed flow-snoozed.png
flow settings-mcp scripts/headless/mcp.json mcp flow-settings-mcp.png
flow settings-mcp scripts/headless/mcp.json keys flow-settings-mcp-keys.png

echo "==> element trees -> $TREES"
for scene in notes notes-edit format-shortcuts links markdown markdown-light groups todos todo-groups todos-shared calendar calendar-upcoming calendar-light calendar-editor alarm-monthly alarms alarm-groups alarms-shared alarm-editor alarm-calendar settings settings-update settings-account settings-mcp account account-signin account-browser sharing sharing-search invitations arrange drag-reorder shared-page shared-readonly shared-people shared-edit share-todo share-alarm update-available update-ready releases ring-critical ring-shared empty trash history todo-due todo-schedule image-preview comments notifications command-palette quick-capture note-find search calendar-drag calendar-scope undo-toast; do
  "$BIN" --scene "$scene" --tree "$TREES/$scene.json" --settle >/dev/null 2>&1
done
python3 scripts/check_trees.py "$TREES"

echo "==> SEO assets"
python3 scripts/check_seo.py

echo "==> all checks passed"
