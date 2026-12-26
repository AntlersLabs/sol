#!/usr/bin/env bash
# Build and install Sol for the current Linux user:
#   ~/.local/bin/sol
#   ~/.local/share/applications/sol.desktop
#   ~/.local/share/icons/hicolor/{scalable,64x64,128x128,256x256,512x512}/apps/sol.*
#     (rendered from the original assets/SOL logo.svg)
#   ~/.config/autostart/sol.desktop  (so Sol opens at login; skip with --no-autostart)
# Usage: scripts/install-linux.sh [--no-build] [--no-autostart]
set -euo pipefail
cd "$(dirname "$0")/.."

BUILD=1
AUTOSTART=1
for arg in "$@"; do
  case "$arg" in
    --no-build) BUILD=0 ;;
    --no-autostart) AUTOSTART=0 ;;
    *) echo "unknown option: $arg (supported: --no-build, --no-autostart)" >&2; exit 2 ;;
  esac
done

if [[ "$BUILD" -eq 1 ]]; then
  echo "==> cargo build --release"
  cargo build --release
fi

BIN_DIR="${HOME}/.local/bin"
BIN_PATH="${BIN_DIR}/sol"
APP_DIR="${HOME}/.local/share/applications"
ICON_BASE="${HOME}/.local/share/icons/hicolor"
SCALABLE_DIR="${ICON_BASE}/scalable/apps"
AUTOSTART_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/autostart"
AUTOSTART_FILE="${AUTOSTART_DIR}/sol.desktop"
mkdir -p "$BIN_DIR" "$APP_DIR" "$SCALABLE_DIR"

install -m 0755 target/release/sol "$BIN_PATH"

# App icon: the user's SOL logo (original SVG + pre-rendered PNG sizes for every icon theme).
install -m 0644 "assets/SOL logo.svg" "$SCALABLE_DIR/sol.svg"
for size in 64 128 256 512; do
  mkdir -p "${ICON_BASE}/${size}x${size}/apps"
  install -m 0644 "assets/icons/sol-${size}.png" "${ICON_BASE}/${size}x${size}/apps/sol.png"
done

cat > "$APP_DIR/sol.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Sol
GenericName=Notes, to-dos and alarms
Comment=A Notion-like workspace for notes, to-dos and priority alarms
Exec=sol %u
Icon=sol
Terminal=false
Categories=Office;
StartupNotify=true
StartupWMClass=sol
Keywords=notes;todos;alarms;workspace;notion;
MimeType=x-scheme-handler/sol;
EOF

if [[ "$AUTOSTART" -eq 1 ]]; then
  mkdir -p "$AUTOSTART_DIR"
  # Mirrors Sol's default "Open Sol at startup" setting. Toggle it in Sol Settings,
  # or pass --no-autostart to skip writing this entry.
  cat > "$AUTOSTART_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=Sol
Comment=Notes, to-dos and alarms
Exec="${BIN_PATH}"
Terminal=false
Hidden=false
X-GNOME-Autostart-enabled=true
EOF
fi

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate "$APP_DIR/sol.desktop"
  if [[ "$AUTOSTART" -eq 1 ]]; then
    desktop-file-validate "$AUTOSTART_FILE"
  fi
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$APP_DIR" >/dev/null 2>&1 || true
fi
# Register sol:// for browser sign-in callbacks (sol://auth/callback).
if command -v xdg-mime >/dev/null 2>&1; then
  xdg-mime default sol.desktop x-scheme-handler/sol >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "${HOME}/.local/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed:"
echo "  $BIN_PATH"
echo "  $APP_DIR/sol.desktop"
echo "  $SCALABLE_DIR/sol.svg  (+ PNG icons in 64/128/256/512 px sizes)"
if [[ "$AUTOSTART" -eq 1 ]]; then
  echo "  $AUTOSTART_FILE  (Sol opens at login; toggle in Settings or remove this file)"
fi
echo "Make sure $BIN_DIR is on your PATH, then run: sol"
