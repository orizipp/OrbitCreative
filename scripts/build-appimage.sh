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
  "${APPDIR}/usr/share/orbit-creative/dist" \
  "${APPDIR}/usr/share/icons/hicolor/256x256/apps"

cp "${ROOT_DIR}/target/release/server" "${APPDIR}/usr/bin/orbit-creative-server"
chmod +x "${APPDIR}/usr/bin/orbit-creative-server"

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
Categories=AudioVideo;Utility;
Terminal=false
EOF

cat > "${APPDIR}/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail

HERE="$(dirname "$(readlink -f "$0")")"
URL="http://127.0.0.1:3000"

export ORBIT_DIST_DIR="${HERE}/usr/share/orbit-creative/dist"
export ORBIT_DB_PATH="${ORBIT_DB_PATH:-${XDG_DATA_HOME:-${HOME}/.local/share}/orbit-creative/cortes.db}"

"${HERE}/usr/bin/orbit-creative-server" &
SERVER_PID=$!

cleanup() {
  if kill -0 "${SERVER_PID}" 2>/dev/null; then
    kill "${SERVER_PID}" 2>/dev/null || true
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
}
trap cleanup EXIT INT TERM

for _ in $(seq 1 50); do
  if ! kill -0 "${SERVER_PID}" 2>/dev/null; then
    echo "Orbit Creative server terminó inesperadamente." >&2
    exit 1
  fi
  if curl -sf "${URL}/api/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.1
done

if command -v xdg-open >/dev/null 2>&1; then
  xdg-open "${URL}" >/dev/null 2>&1 || true
else
  echo "Abre manualmente en tu navegador: ${URL}"
fi

wait "${SERVER_PID}"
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
