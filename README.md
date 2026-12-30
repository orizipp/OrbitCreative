# Orbit Creative

Estudio local-first 100 % en Rust (Axum + SQLite + Leptos CSR en Wasm) para planificar videos, organizar guiones, generar ideas/títulos con Gemini y seguir métricas reales de YouTube Data API v3.

## Dónde se guardan tus datos y API Keys

- **Desarrollo local:** `data/cortes.db` en la raíz del repositorio.
- **Release / AppImage en Linux:** `$XDG_DATA_HOME/orbit-creative/cortes.db` (fallback `~/.local/share/orbit-creative/cortes.db`), o la ruta definida en `ORBIT_DB_PATH`.
- En sistemas Unix/Linux, el servidor aplica permisos `0600` sobre `cortes.db` (y sus archivos `-wal`/`-shm` cuando existen).
- **API Keys:** cada usuario introduce su propia **YouTube Data API v3 Key** y su **Gemini API Key** desde el modal *Configurar API*. Se almacenan en texto plano dentro de esa base SQLite local (siempre enmascaradas en `GET /api/settings`) y se envían mediante la cabecera `x-goog-api-key`.
- Puedes cambiar el modelo de Gemini con la variable de entorno `GEMINI_MODEL` (por defecto: `gemini-3.5-flash-lite`).

## Requisitos en Linux

- **Para ejecutar el `.AppImage`:** Linux `x86_64` (y `webkit2gtk4.1` + `gtk3` cuando se use la ventana nativa `wry`).
- **Para compilar desde código:**
  - Rust + target `wasm32-unknown-unknown`
  - `trunk` (`cargo install trunk`)
  - `appimagetool` (para empaquetar `.AppImage`)
  - Para la ventana nativa (`tao` + `wry`) en Fedora/Nobara: `sudo dnf install webkit2gtk4.1-devel gtk3-devel`

## Comandos principales

```bash
# Verificar workspace y target Wasm
cargo check --workspace
cargo check -p web --target wasm32-unknown-unknown

# Desarrollo (2 terminales)
cargo run -p server                  # http://127.0.0.1:3000 (configurable con ORBIT_PORT)
cd web && trunk serve                # http://127.0.0.1:8080

# Empaquetar AppImage (v0.1.0)
./scripts/build-appimage.sh
```

## Licencia

Distribuido bajo licencia [MIT](LICENSE).
