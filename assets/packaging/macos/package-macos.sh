#!/usr/bin/env bash
set -euo pipefail

VERSION="${1:?version required}"
TARGET="${2:?target triple required}"
ARCH_LABEL="${3:?arch label required}"
BIN_PATH="${4:?binary path required}"
OUT_DIR="${5:-dist}"

mkdir -p "${OUT_DIR}"
STAGING="$(mktemp -d)"
trap 'rm -rf "${STAGING}"' EXIT

APP_BUNDLE="${STAGING}/Podpane.app"
mkdir -p "${APP_BUNDLE}/Contents/MacOS" "${APP_BUNDLE}/Contents/Resources"

cp "${BIN_PATH}" "${APP_BUNDLE}/Contents/MacOS/podpane-app"
chmod +x "${APP_BUNDLE}/Contents/MacOS/podpane-app"
sed "s/0\.1\.0/${VERSION}/g" assets/packaging/macos/Info.plist > "${APP_BUNDLE}/Contents/Info.plist"

if command -v iconutil >/dev/null 2>&1; then
  ICONSET="${STAGING}/Podpane.iconset"
  mkdir -p "${ICONSET}"
  cp assets/packaging/icons/podpane-32.png  "${ICONSET}/icon_16x16@2x.png"
  cp assets/packaging/icons/podpane-32.png  "${ICONSET}/icon_32x32.png"
  cp assets/packaging/icons/podpane-64.png  "${ICONSET}/icon_32x32@2x.png"
  cp assets/packaging/icons/podpane-128.png "${ICONSET}/icon_128x128.png"
  cp assets/packaging/icons/podpane-256.png "${ICONSET}/icon_128x128@2x.png"
  cp assets/packaging/icons/podpane-256.png "${ICONSET}/icon_256x256.png"
  cp assets/packaging/icons/podpane-512.png "${ICONSET}/icon_256x256@2x.png"
  cp assets/packaging/icons/podpane-512.png "${ICONSET}/icon_512x512.png"
  iconutil -c icns "${ICONSET}" -o "${APP_BUNDLE}/Contents/Resources/Podpane.icns"
fi

if [[ -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  codesign --force --deep --options runtime --sign "${APPLE_SIGNING_IDENTITY}" "${APP_BUNDLE}"
fi

TAR_NAME="podpane-${VERSION}-macos-${ARCH_LABEL}.app.tar.gz"
tar -C "${STAGING}" -czf "${OUT_DIR}/${TAR_NAME}" "Podpane.app"

DMG_ROOT="${STAGING}/dmg"
mkdir -p "${DMG_ROOT}"
cp -R "${APP_BUNDLE}" "${DMG_ROOT}/"
ln -s /Applications "${DMG_ROOT}/Applications"

DMG_NAME="podpane-${VERSION}-macos-${ARCH_LABEL}.dmg"
hdiutil create -volname "Podpane" -srcfolder "${DMG_ROOT}" -ov -format UDZO "${OUT_DIR}/${DMG_NAME}"

if [[ -n "${APPLE_NOTARY_PROFILE:-}" && -n "${APPLE_SIGNING_IDENTITY:-}" ]]; then
  codesign --force --sign "${APPLE_SIGNING_IDENTITY}" "${OUT_DIR}/${DMG_NAME}"
  xcrun notarytool submit "${OUT_DIR}/${DMG_NAME}" --keychain-profile "${APPLE_NOTARY_PROFILE}" --wait
  xcrun stapler staple "${OUT_DIR}/${DMG_NAME}"
fi
