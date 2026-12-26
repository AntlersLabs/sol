#!/usr/bin/env bash
# Builds a self-contained Linux AppImage of Sol into dist/Sol-<version>-x86_64.AppImage.
# The bundle contains the release binary, the SOL logo (SVG + PNG sizes) and desktop metadata.
#
# Usage: scripts/build-appimage.sh [--no-build]
# Env:   APPIMAGETOOL=/path/to/appimagetool   use an existing appimagetool instead of downloading it
set -euo pipefail
cd "$(dirname "$0")/.."

BUILD=1
for arg in "$@"; do
  case "$arg" in
    --no-build) BUILD=0 ;;
    *) echo "unknown option: $arg (supported: --no-build)" >&2; exit 2 ;;
  esac
done

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "build-appimage.sh: AppImage can only be built on Linux" >&2
  exit 1
fi
ARCH="$(uname -m)"
if [[ "$ARCH" != "x86_64" ]]; then
  echo "build-appimage.sh: only x86_64 Linux is supported for now (got $ARCH)" >&2
  exit 1
fi

VERSION="$(awk -F'"' '/^version = "/ { print $2; exit }' Cargo.toml)"
VERSION="${VERSION:-0.0.0}"

if [[ "$BUILD" -eq 1 ]]; then
  echo "==> cargo build --release"
  cargo build --release
fi
if [[ ! -x target/release/sol ]]; then
  echo "build-appimage.sh: target/release/sol is missing; build it first" >&2
  exit 1
fi

APPDIR="target/appimage/Sol.AppDir"
DIST="dist"
OUT="${DIST}/Sol-${VERSION}-x86_64.AppImage"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin" "$APPDIR/usr/share/applications" "$APPDIR/usr/share/metainfo" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps"
install -m 0755 target/release/sol "$APPDIR/usr/bin/sol"

# Icons rendered from the supplied SOL logo (assets/SOL logo.svg).
install -m 0644 "assets/SOL logo.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/sol.svg"
install -m 0644 assets/icons/sol-256.png "$APPDIR/sol.png"
install -m 0644 assets/icons/sol-256.png "$APPDIR/.DirIcon"
for size in 64 128 256 512; do
  mkdir -p "${APPDIR}/usr/share/icons/hicolor/${size}x${size}/apps"
  install -m 0644 "assets/icons/sol-${size}.png" "${APPDIR}/usr/share/icons/hicolor/${size}x${size}/apps/sol.png"
done

cat > "$APPDIR/sol.desktop" <<EOF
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
X-AppImage-Version=${VERSION}
EOF
install -m 0644 "$APPDIR/sol.desktop" "$APPDIR/usr/share/applications/sol.desktop"

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/sol" "$@"
EOF
chmod +x "$APPDIR/AppRun"

cat > "$APPDIR/usr/share/metainfo/sol.metainfo.xml" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>sol</id>
  <name>Sol</name>
  <summary>Notes, to-dos and priority alarms</summary>
  <metadata_license>MIT</metadata_license>
  <project_license>MIT</project_license>
  <description>
    <p>Sol is a Notion-like workspace with notes and Markdown preview, to-dos and alarms whose priority you can hear.</p>
  </description>
  <launchable type="desktop-id">sol.desktop</launchable>
  <releases>
    <release version="${VERSION}" date="$(date -u +%Y-%m-%d)"/>
  </releases>
</component>
EOF

# appimagetool: use a provided one, a cached copy, or download the official continuous build.
TOOL="${APPIMAGETOOL:-}"
if [[ -z "$TOOL" ]]; then
  TOOL="target/tools/appimagetool-x86_64.AppImage"
  if [[ ! -x "$TOOL" ]]; then
    mkdir -p target/tools
    echo "==> downloading appimagetool"
    curl -fsSL -o "$TOOL" "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage"
    chmod +x "$TOOL"
  fi
fi

mkdir -p "$DIST"
rm -f "$OUT"
echo "==> packaging $OUT"
# APPIMAGE_EXTRACT_AND_RUN lets appimagetool run without FUSE (containers, GitHub runners).
ARCH=x86_64 VERSION="$VERSION" APPIMAGE_EXTRACT_AND_RUN=1 "$TOOL" "$APPDIR" "$OUT"
chmod +x "$OUT"

if [[ ! -s "$OUT" ]]; then
  echo "build-appimage.sh: $OUT was not created" >&2
  exit 1
fi
if [[ "$(head -c 4 "$OUT" | od -An -tx1 | tr -d ' \n')" != "7f454c46" ]]; then
  echo "build-appimage.sh: $OUT does not look like an AppImage (missing ELF header)" >&2
  exit 1
fi
# Standalone Linux binary asset: used by the in-app updater for non-AppImage installs.
BIN_OUT="${DIST}/Sol-${VERSION}-x86_64-linux"
install -m 0755 target/release/sol "$BIN_OUT"
echo "Built $OUT ($(du -h "$OUT" | cut -f1))"
echo "Staged  $BIN_OUT"
