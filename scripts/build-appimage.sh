#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

APP_NAME="OrbitCreative"
VERSION="0.1.0"
ARCH="x86_64"
BUILD_DIR="${ROOT_DIR}/build"
APPDIR="${BUILD_DIR}/${APP_NAME}.AppDir"
OUT_APPIMAGE="${BUILD_DIR}/Orbit-Creative-${VERSION}-${ARCH}.AppImage"
ICON_SRC="${ROOT_DIR}/web/public/orbit-logo.png"

echo "==> [1/5] Compilando frontend Wasm con Trunk (release)..."
(cd "${ROOT_DIR}/web" && trunk build --release --config "${ROOT_DIR}/web/Trunk.toml")

echo "==> [2/5] Compilando workspace Rust (release)..."
cargo build --manifest-path "${ROOT_DIR}/Cargo.toml" --workspace --release

echo "==> [3/5] Preparando estructura ${APPDIR}..."
rm -rf "${APPDIR}"
mkdir -p \
  "${APPDIR}/usr/bin" \
  "${APPDIR}/usr/share/applications" \
  "${APPDIR}/usr/share/orbit-creative/dist" \
  "${APPDIR}/usr/share/icons/hicolor/256x256/apps" \
  "${APPDIR}/usr/share/metainfo"

cp "${ROOT_DIR}/target/release/server" "${APPDIR}/usr/bin/orbit-creative-server"
chmod +x "${APPDIR}/usr/bin/orbit-creative-server"

cp "${ROOT_DIR}/target/release/desktop" "${APPDIR}/usr/bin/orbit-creative-desktop"
chmod +x "${APPDIR}/usr/bin/orbit-creative-desktop"

cp -a "${ROOT_DIR}/dist/." "${APPDIR}/usr/share/orbit-creative/dist/"

if [[ -f "${ICON_SRC}" ]]; then
  cp "${ICON_SRC}" "${APPDIR}/orbit-creative.png"
  cp "${ICON_SRC}" "${APPDIR}/usr/share/icons/hicolor/256x256/apps/orbit-creative.png"
else
  echo "ADVERTENCIA: No se encontró ${ICON_SRC}; el AppImage se creará sin icono." >&2
fi

echo "==> [4/5] Creando OrbitCreative.desktop y AppRun..."
cat > "${APPDIR}/OrbitCreative.desktop" <<'EOF'
[Desktop Entry]
Type=Application
Name=Orbit Creative
Comment=Estudio local de planificación, guiones y métricas para creadores
Exec=AppRun
Icon=orbit-creative
Categories=AudioVideo;
Terminal=false
EOF
cp "${APPDIR}/OrbitCreative.desktop" "${APPDIR}/usr/share/applications/OrbitCreative.desktop"

cat > "${APPDIR}/usr/share/metainfo/com.orbitcreative.app.metainfo.xml" <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>com.orbitcreative.app</id>
  <name>Orbit Creative</name>
  <summary>Estudio local de planificación, guiones y métricas para creadores</summary>
  <metadata_license>CC0-1.0</metadata_license>
  <project_license>MIT</project_license>
  <developer id="com.orbitcreative">
    <name>Orbit Creative</name>
  </developer>
  <url type="homepage">https://github.com/orbit-creative</url>
  <description>
    <p>Orbit Creative es una aplicación local-first hecha en Rust para gestionar ideas, planificación de videos, títulos, guiones, checklists y métricas de YouTube.</p>
  </description>
  <launchable type="desktop-id">OrbitCreative.desktop</launchable>
  <content_rating type="oars-1.1" />
  <releases>
    <release version="0.1.0" date="2026-12-27" />
  </releases>
</component>
EOF

cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

HERE="$(dirname "$(readlink -f "$0")")"

export ORBIT_DIST_DIR="${HERE}/usr/share/orbit-creative/dist"
export ORBIT_DB_PATH="${ORBIT_DB_PATH:-${XDG_DATA_HOME:-${HOME}/.local/share}/orbit-creative/cortes.db}"

if [[ "${XDG_SESSION_TYPE:-}" == "wayland" && -z "${WEBKIT_DISABLE_DMABUF_RENDERER:-}" ]]; then
  export WEBKIT_DISABLE_DMABUF_RENDERER=1
fi

exec "${HERE}/usr/bin/orbit-creative-desktop" "$@"
EOF
chmod +x "${APPDIR}/AppRun"

echo "==> [5/5] Empaquetando AppImage..."
if [[ -n "${APPIMAGETOOL:-}" ]]; then
  TOOL="${APPIMAGETOOL}"
elif command -v appimagetool >/dev/null 2>&1; then
  TOOL="appimagetool"
else
  echo "ERROR: No se encontró 'appimagetool' en PATH." >&2
  echo "El AppDir ya quedó listo en: ${APPDIR}" >&2
  echo "Para instalar appimagetool (x86_64):" >&2
  echo "  curl -L -o ~/.local/bin/appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage" >&2
  echo "  chmod +x ~/.local/bin/appimagetool" >&2
  echo "O pásalo explícitamente con: APPIMAGETOOL=/ruta/a/appimagetool ./scripts/build-appimage.sh" >&2
  exit 1
fi

ARCH="${ARCH}" "${TOOL}" "${APPDIR}" "${OUT_APPIMAGE}"
echo "Listo: ${OUT_APPIMAGE}"
