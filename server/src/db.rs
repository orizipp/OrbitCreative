use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::{params, Connection, Result as SqlResult};
use shared::*;
use uuid::Uuid;

pub fn now_iso() -> String {
    Utc::now().to_rfc3339()
}

/// Devuelve la ruta canónica de `cortes.db`:
/// 1. `ORBIT_DB_PATH` si está definida y no vacía.
/// 2. En builds release o si no existe la raíz del workspace:
///    `$XDG_DATA_HOME/orbit-creative/cortes.db` (fallback `~/.local/share/orbit-creative/cortes.db`).
/// 3. En desarrollo local (debug dentro del workspace): `<workspace>/data/cortes.db`.
pub fn canonical_db_path() -> PathBuf {
    if let Ok(custom) = std::env::var("ORBIT_DB_PATH") {
        let trimmed = custom.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }

    let xdg_db = || -> Option<PathBuf> {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return Some(
                    PathBuf::from(trimmed)
                        .join("orbit-creative")
                        .join("cortes.db"),
                );
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = home.trim();
            if !trimmed.is_empty() {
                return Some(
                    PathBuf::from(trimmed)
                        .join(".local")
                        .join("share")
                        .join("orbit-creative")
                        .join("cortes.db"),
                );
            }
        }
        None
    };

    #[cfg(not(debug_assertions))]
    {
        if let Some(p) = xdg_db() {
            return p;
        }
    }

    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    if let Some(root) = workspace_root {
        if root.join("Cargo.toml").is_file() {
            return root.join("data").join("cortes.db");
        }
    }

    xdg_db().unwrap_or_else(|| PathBuf::from("data").join("cortes.db"))
}

pub fn init_db(db_path: &str) -> SqlResult<Connection> {
    if let Some(parent) = Path::new(db_path).parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let conn = Connection::open(db_path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [
            db_path.to_string(),
            format!("{db_path}-wal"),
            format!("{db_path}-shm"),
        ] {
            if Path::new(&path).exists() {
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        }
    }
    conn.execute_batch(
        "
        PRAGMA foreign_keys = ON;
        PRAGMA journal_mode = WAL;
        PRAGMA synchronous = NORMAL;

        CREATE TABLE IF NOT EXISTS ideas (
            id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            description TEXT NOT NULL DEFAULT '',
            category TEXT NOT NULL DEFAULT 'General',
            status TEXT NOT NULL DEFAULT 'activa',
            tags_json TEXT NOT NULL DEFAULT '[]',
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS videos (
            id TEXT PRIMARY KEY,
            idea_id TEXT,
            title TEXT NOT NULL,
            stage TEXT NOT NULL DEFAULT 'idea',
            priority TEXT NOT NULL DEFAULT 'Media',
            due_date TEXT,
            duration_target_sec INTEGER NOT NULL DEFAULT 600,
            notes TEXT NOT NULL DEFAULT '',
            youtube_url TEXT,
            drive_url TEXT,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS titles (
            id TEXT PRIMARY KEY,
            video_id TEXT,
            topic TEXT NOT NULL,
            angle TEXT NOT NULL,
            text TEXT NOT NULL,
            is_favorite INTEGER NOT NULL DEFAULT 0,
            created_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS scripts (
            id TEXT PRIMARY KEY,
            video_id TEXT,
            title TEXT NOT NULL,
            hook TEXT NOT NULL DEFAULT '',
            development TEXT NOT NULL DEFAULT '',
            cuts_broll TEXT NOT NULL DEFAULT '',
            target_ppm INTEGER NOT NULL DEFAULT 155,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS publish_checklists (
            id TEXT PRIMARY KEY,
            video_id TEXT,
            video_title TEXT NOT NULL,
            title_seo_ok INTEGER NOT NULL DEFAULT 0,
            thumbnail_ok INTEGER NOT NULL DEFAULT 0,
            description_tags_ok INTEGER NOT NULL DEFAULT 0,
            cards_endscreen_ok INTEGER NOT NULL DEFAULT 0,
            schedule_ok INTEGER NOT NULL DEFAULT 0,
            youtube_url TEXT,
            drive_url TEXT,
            published_at TEXT,
            updated_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS stat_snapshots (
            id TEXT PRIMARY KEY,
            video_id TEXT,
            label TEXT NOT NULL,
            window TEXT NOT NULL DEFAULT '24h',
            views INTEGER NOT NULL DEFAULT 0,
            likes INTEGER NOT NULL DEFAULT 0,
            comments INTEGER NOT NULL DEFAULT 0,
            ctr REAL NOT NULL DEFAULT 0.0,
            avg_view_duration_sec INTEGER NOT NULL DEFAULT 0,
            subscribers_gained INTEGER NOT NULL DEFAULT 0,
            recorded_at TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS channel_kpis (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            channel_handle TEXT NOT NULL,
            subscribers INTEGER NOT NULL DEFAULT 0,
            total_views INTEGER NOT NULL DEFAULT 0,
            video_count INTEGER NOT NULL DEFAULT 0,
            avg_ctr REAL NOT NULL DEFAULT 0.0,
            avg_retention_pct REAL NOT NULL DEFAULT 0.0,
            last_synced_at TEXT,
            source TEXT NOT NULL DEFAULT 'local'
        );

        CREATE TABLE IF NOT EXISTS settings (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            channel_handle TEXT NOT NULL DEFAULT '@orbitcr',
            youtube_api_key TEXT NOT NULL DEFAULT '',
            ai_api_key TEXT NOT NULL DEFAULT '',
            updated_at TEXT NOT NULL,
            theme TEXT NOT NULL DEFAULT 'orbit-dark-purple'
        );

        CREATE TABLE IF NOT EXISTS ai_daily_usage (
            date TEXT PRIMARY KEY,
            count INTEGER NOT NULL DEFAULT 0
        );

        CREATE TABLE IF NOT EXISTS kpi_snapshots (
            id TEXT PRIMARY KEY,
            recorded_at TEXT NOT NULL,
            subscribers INTEGER NOT NULL DEFAULT 0,
            total_views INTEGER NOT NULL DEFAULT 0,
            video_count INTEGER NOT NULL DEFAULT 0,
            ctr REAL,
            retention REAL,
            source TEXT NOT NULL DEFAULT 'youtube_api_v3'
        );

        CREATE TABLE IF NOT EXISTS channel_videos (
            video_id TEXT PRIMARY KEY,
            title TEXT NOT NULL,
            published_at TEXT NOT NULL,
            duration_seconds INTEGER NOT NULL DEFAULT 0,
            is_short INTEGER NOT NULL DEFAULT 0,
            views INTEGER NOT NULL DEFAULT 0,
            likes INTEGER NOT NULL DEFAULT 0,
            comments INTEGER NOT NULL DEFAULT 0,
            synced_at TEXT NOT NULL
        );
        ",
    )?;

    ensure_settings_theme_column(&conn)?;
    seed_if_empty(&conn)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [
            db_path.to_string(),
            format!("{db_path}-wal"),
            format!("{db_path}-shm"),
        ] {
            if Path::new(&path).exists() {
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        }
    }
    Ok(conn)
}

fn ensure_settings_theme_column(conn: &Connection) -> SqlResult<()> {
    let mut stmt = conn.prepare("PRAGMA table_info(settings)")?;
    let mut has_theme = false;
    {
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let name: String = row.get(1)?;
            if name == "theme" {
                has_theme = true;
                break;
            }
        }
    }
    drop(stmt);
    if !has_theme {
        conn.execute(
            &format!(
                "ALTER TABLE settings ADD COLUMN theme TEXT NOT NULL DEFAULT '{}'",
                DEFAULT_THEME
            ),
            [],
        )?;
    }
    Ok(())
}

fn seed_if_empty(conn: &Connection) -> SqlResult<()> {
    let now = now_iso();

    let settings_count: i64 = conn.query_row("SELECT COUNT(*) FROM settings", [], |r| r.get(0))?;
    if settings_count == 0 {
        conn.execute(
            "INSERT INTO settings (id, channel_handle, youtube_api_key, ai_api_key, updated_at) VALUES (1, ?1, '', '', ?2)",
            params!["@orbitcr", now],
        )?;
    }

    let kpi_count: i64 = conn.query_row("SELECT COUNT(*) FROM channel_kpis", [], |r| r.get(0))?;
    if kpi_count == 0 {
        conn.execute(
            "INSERT INTO channel_kpis (id, channel_handle, subscribers, total_views, video_count, avg_ctr, avg_retention_pct, last_synced_at, source)
             VALUES (1, ?1, 0, 0, 0, 0.0, 0.0, NULL, 'sin_sincronizar')",
            params!["@orbitcr"],
        )?;
    } else {
        // Limpia datos semilla/demo previos para no mostrar métricas falsas.
        conn.execute(
            "UPDATE channel_kpis
             SET subscribers = 0, total_views = 0, video_count = 0, avg_ctr = 0.0, avg_retention_pct = 0.0, last_synced_at = NULL, source = 'sin_sincronizar'
             WHERE id = 1 AND source IN ('seed', 'youtube_api_ready', 'local_demo')",
            [],
        )?;
    }

    let idea_count: i64 = conn.query_row("SELECT COUNT(*) FROM ideas", [], |r| r.get(0))?;
    if idea_count == 0 {
        let seed_ideas = vec![
            (
                "Por qué edito todos mis cortes con atajos de teclado",
                "Comparativa de tiempo real editando un video de 10 minutos con ratón vs flujo teclado.",
                "Edición",
                "activa",
                r#"["edicion","productividad","flujo"]"#,
            ),
            (
                "Mi setup de audio económico que suena a estudio",
                "Microfono dinámico, posición y cadena de compresión básica sin plugins caros.",
                "Audio",
                "en_produccion",
                r#"["audio","setup","presupuesto"]"#,
            ),
            (
                "3 errores de pacing que matan la retención en los primeros 30s",
                "Desglose frame a frame de intros reales y cómo reescribir el hook.",
                "Guion",
                "activa",
                r#"["retencion","hook","guion"]"#,
            ),
            (
                "Cómo organizo 1TB de material B-roll en 15 minutos",
                "Estructura de carpetas, nomenclatura por fecha y proxies rápidos.",
                "Workflow",
                "archivada",
                r#"["archivo","broll","organizacion"]"#,
            ),
        ];
        for (title, desc, cat, status, tags) in seed_ideas {
            conn.execute(
                "INSERT INTO ideas (id, title, description, category, status, tags_json, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![Uuid::new_v4().to_string(), title, desc, cat, status, tags, now],
            )?;
        }
    }

    let video_count: i64 = conn.query_row("SELECT COUNT(*) FROM videos", [], |r| r.get(0))?;
    if video_count == 0 {
        let v1 = Uuid::new_v4().to_string();
        let v2 = Uuid::new_v4().to_string();
        let v3 = Uuid::new_v4().to_string();
        let v4 = Uuid::new_v4().to_string();
        let v5 = Uuid::new_v4().to_string();
        let v6 = Uuid::new_v4().to_string();

        let seed_videos = vec![
            (
                &v1,
                "Atajos de edición que te ahorran 2 horas",
                "idea",
                "Alta",
                Some("2027-01-05"),
                540,
                "Incluir contador en pantalla.",
            ),
            (
                &v2,
                "Guía rápida de hooks de 5 segundos",
                "guion",
                "Alta",
                Some("2027-01-02"),
                480,
                "Cerrar bloque Desarrollo con 3 ejemplos.",
            ),
            (
                &v3,
                "Mi setup de audio por menos de $100",
                "grabacion",
                "Media",
                Some("2026-12-29"),
                600,
                "Grabar prueba A/B sin filtro.",
            ),
            (
                &v4,
                "Cortes invisibles en DaVinci Resolve",
                "edicion",
                "Alta",
                Some("2026-12-26"),
                660,
                "Añadir B-roll del timeline.",
            ),
            (
                &v5,
                "Checklist antes de publicar en YouTube",
                "programado",
                "Media",
                Some("2026-12-24"),
                420,
                "Listo para estreno 18:00.",
            ),
            (
                &v6,
                "Por qué cambié mi iluminación principal",
                "publicado",
                "Baja",
                Some("2026-12-18"),
                510,
                "Monitorear snapshot 7d.",
            ),
        ];
        for (id, title, stage, priority, due, dur, notes) in seed_videos {
            conn.execute(
                "INSERT INTO videos (id, idea_id, title, stage, priority, due_date, duration_target_sec, notes, youtube_url, drive_url, updated_at)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, NULL, NULL, ?8)",
                params![id, title, stage, priority, due, dur, notes, now],
            )?;
        }

        conn.execute(
            "INSERT INTO publish_checklists (id, video_id, video_title, title_seo_ok, thumbnail_ok, description_tags_ok, cards_endscreen_ok, schedule_ok, youtube_url, drive_url, published_at, updated_at)
             VALUES (?1, ?2, ?3, 1, 1, 1, 0, 1, ?4, ?5, NULL, ?6)",
            params![
                Uuid::new_v4().to_string(),
                v5,
                "Checklist antes de publicar en YouTube",
                "https://youtube.com/watch?v=demo123",
                "https://drive.google.com/drive/folders/demo",
                now
            ],
        )?;
        conn.execute(
            "INSERT INTO publish_checklists (id, video_id, video_title, title_seo_ok, thumbnail_ok, description_tags_ok, cards_endscreen_ok, schedule_ok, youtube_url, drive_url, published_at, updated_at)
             VALUES (?1, ?2, ?3, 1, 1, 1, 1, 1, ?4, ?5, ?6, ?6)",
            params![
                Uuid::new_v4().to_string(),
                v6,
                "Por qué cambié mi iluminación principal",
                "https://youtube.com/watch?v=demo456",
                "https://drive.google.com/drive/folders/demo2",
                now
            ],
        )?;
    }

    let title_count: i64 = conn.query_row("SELECT COUNT(*) FROM titles", [], |r| r.get(0))?;
    if title_count == 0 {
        let seed_titles = vec![
            (
                "Edición rápida",
                "curiosidad",
                "El atajo oculto que duplicó mi velocidad de edición",
                1,
            ),
            (
                "Edición rápida",
                "directo",
                "Cómo edito un video de 10 minutos en 40 minutos",
                0,
            ),
            (
                "Edición rápida",
                "contraste",
                "Ratón vs Teclado: así edita un principiante vs un pro",
                1,
            ),
            (
                "Edición rápida",
                "tutorial",
                "Guía paso a paso para dominar el ritmo de corte",
                0,
            ),
        ];
        for (topic, angle, text, fav) in seed_titles {
            conn.execute(
                "INSERT INTO titles (id, video_id, topic, angle, text, is_favorite, created_at)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6)",
                params![Uuid::new_v4().to_string(), topic, angle, text, fav, now],
            )?;
        }
    }

    let script_count: i64 = conn.query_row("SELECT COUNT(*) FROM scripts", [], |r| r.get(0))?;
    if script_count == 0 {
        conn.execute(
            "INSERT INTO scripts (id, video_id, title, hook, development, cuts_broll, target_ppm, updated_at)
             VALUES (?1, NULL, ?2, ?3, ?4, ?5, 155, ?6)",
            params![
                Uuid::new_v4().to_string(),
                "Guía rápida de hooks de 5 segundos",
                "Si pierdes al 40% de tu audiencia antes del segundo 15, el problema no es tu edición: es tu primera frase. En este video vamos a arreglarlo con tres fórmulas reales.",
                "Primero, evita saludar con tu nombre y explicar el contexto largo. Segundo, abre con una tensión visual o una promesa concreta medible. Tercero, cambia de plano o inserta un patrón visual antes del segundo 6 para confirmar que el video cumple lo que promete el título.",
                "[00:00] Plano medio directo + texto grande '40%'\n[00:05] Corte rápido a gráfica de retención\n[00:18] B-roll manos en teclado editando timeline\n[00:42] Ejemplo A/B con pantalla dividida",
                now
            ],
        )?;
    }

    let snap_count: i64 =
        conn.query_row("SELECT COUNT(*) FROM stat_snapshots", [], |r| r.get(0))?;
    if snap_count == 0 {
        let seed_snaps = vec![
            (
                "Iluminación principal — 24h",
                "24h",
                3420_i64,
                290_i64,
                41_i64,
                7.2_f64,
                285_i64,
                68_i64,
            ),
            (
                "Iluminación principal — 7d",
                "7d",
                12850_i64,
                980_i64,
                112_i64,
                6.9_f64,
                272_i64,
                240_i64,
            ),
            (
                "Canal global — 30d",
                "30d",
                68400_i64,
                4120_i64,
                389_i64,
                6.8_f64,
                298_i64,
                1140_i64,
            ),
        ];
        for (label, win, views, likes, comments, ctr, dur, subs) in seed_snaps {
            conn.execute(
                "INSERT INTO stat_snapshots (id, video_id, label, window, views, likes, comments, ctr, avg_view_duration_sec, subscribers_gained, recorded_at)
                 VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![Uuid::new_v4().to_string(), label, win, views, likes, comments, ctr, dur, subs, now],
            )?;
        }
    }

    Ok(())
}

// --- Settings ---
pub fn get_settings_public(conn: &Connection) -> SqlResult<AppSettings> {
    conn.query_row(
        "SELECT channel_handle, youtube_api_key, ai_api_key, updated_at, theme FROM settings WHERE id = 1",
        [],
        |r| {
            let handle: String = r.get(0)?;
            let yt_key: String = r.get(1)?;
            let ai_key: String = r.get(2)?;
            let updated_at: String = r.get(3)?;
            let theme: String = r.get(4)?;
            Ok(AppSettings {
                channel_handle: handle,
                youtube_api_key_masked: mask_secret(&yt_key),
                has_youtube_api_key: !yt_key.trim().is_empty(),
                ai_api_key_masked: mask_secret(&ai_key),
                has_ai_api_key: !ai_key.trim().is_empty(),
                updated_at,
                theme: normalize_theme(&theme),
            })
        },
    )
}

pub fn get_raw_youtube_key(conn: &Connection) -> SqlResult<(String, String)> {
    conn.query_row(
        "SELECT channel_handle, youtube_api_key FROM settings WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
}

pub fn get_raw_ai_key(conn: &Connection) -> SqlResult<String> {
    conn.query_row("SELECT ai_api_key FROM settings WHERE id = 1", [], |r| {
        r.get(0)
    })
}

pub fn get_raw_all_settings(conn: &Connection) -> SqlResult<(String, String, String)> {
    conn.query_row(
        "SELECT channel_handle, youtube_api_key, ai_api_key FROM settings WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
}

pub fn update_settings(conn: &Connection, req: UpdateAppSettingsRequest) -> SqlResult<AppSettings> {
    let (mut handle, mut yt_key, mut ai_key, mut theme): (String, String, String, String) = conn
        .query_row(
            "SELECT channel_handle, youtube_api_key, ai_api_key, theme FROM settings WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;

    if let Some(h) = req.channel_handle {
        let trimmed = h.trim();
        if !trimmed.is_empty() {
            handle = if trimmed.starts_with('@') {
                trimmed.to_string()
            } else {
                format!("@{trimmed}")
            };
        }
    }
    if req.clear_youtube_api_key {
        yt_key.clear();
    } else if let Some(k) = req.youtube_api_key {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            yt_key = trimmed.to_string();
        }
    }
    if req.clear_ai_api_key {
        ai_key.clear();
    } else if let Some(k) = req.ai_api_key {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            ai_key = trimmed.to_string();
        }
    }
    if let Some(t) = req.theme {
        let trimmed = t.trim();
        if ORBIT_THEMES.contains(&trimmed) {
            theme = trimmed.to_string();
        }
    }

    let now = now_iso();
    conn.execute(
        "UPDATE settings SET channel_handle = ?1, youtube_api_key = ?2, ai_api_key = ?3, updated_at = ?4, theme = ?5 WHERE id = 1",
        params![handle, yt_key, ai_key, now, theme],
    )?;
    conn.execute(
        "UPDATE channel_kpis SET channel_handle = ?1 WHERE id = 1",
        params![handle],
    )?;

    get_settings_public(conn)
}

// --- Ideas ---
pub fn list_ideas(conn: &Connection) -> SqlResult<Vec<Idea>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, description, category, status, tags_json, created_at, updated_at
         FROM ideas ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        let tags_json: String = r.get(5)?;
        let tags: Vec<String> = serde_json::from_str(&tags_json).unwrap_or_default();
        Ok(Idea {
            id: r.get(0)?,
            title: r.get(1)?,
            description: r.get(2)?,
            category: r.get(3)?,
            status: IdeaStatus::from_db(&r.get::<_, String>(4)?),
            tags,
            created_at: r.get(6)?,
            updated_at: r.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn create_idea(conn: &Connection, req: CreateIdeaRequest) -> SqlResult<Idea> {
    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    let tags_json = serde_json::to_string(&req.tags).unwrap_or_else(|_| "[]".to_string());
    let category = if req.category.trim().is_empty() {
        "General".to_string()
    } else {
        req.category.trim().to_string()
    };
    conn.execute(
        "INSERT INTO ideas (id, title, description, category, status, tags_json, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            id,
            req.title.trim(),
            req.description.trim(),
            category,
            req.status.as_str(),
            tags_json,
            now
        ],
    )?;
    Ok(Idea {
        id,
        title: req.title.trim().to_string(),
        description: req.description.trim().to_string(),
        category,
        status: req.status,
        tags: req.tags,
        created_at: now.clone(),
        updated_at: now,
    })
}

pub fn update_idea(conn: &Connection, id: &str, req: UpdateIdeaRequest) -> SqlResult<Option<Idea>> {
    let mut existing = match list_ideas(conn)?.into_iter().find(|i| i.id == id) {
        Some(i) => i,
        None => return Ok(None),
    };
    if let Some(t) = req.title {
        existing.title = t;
    }
    if let Some(d) = req.description {
        existing.description = d;
    }
    if let Some(c) = req.category {
        existing.category = c;
    }
    if let Some(s) = req.status {
        existing.status = s;
    }
    if let Some(tags) = req.tags {
        existing.tags = tags;
    }
    existing.updated_at = now_iso();
    let tags_json = serde_json::to_string(&existing.tags).unwrap_or_else(|_| "[]".to_string());
    conn.execute(
        "UPDATE ideas SET title = ?1, description = ?2, category = ?3, status = ?4, tags_json = ?5, updated_at = ?6 WHERE id = ?7",
        params![existing.title, existing.description, existing.category, existing.status.as_str(), tags_json, existing.updated_at, id],
    )?;
    Ok(Some(existing))
}

pub fn delete_idea(conn: &Connection, id: &str) -> SqlResult<bool> {
    let changed = conn.execute("DELETE FROM ideas WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

// --- Videos ---
pub fn list_videos(conn: &Connection) -> SqlResult<Vec<VideoItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, idea_id, title, stage, priority, due_date, duration_target_sec, notes, youtube_url, drive_url, updated_at
         FROM videos ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(VideoItem {
            id: r.get(0)?,
            idea_id: r.get(1)?,
            title: r.get(2)?,
            stage: VideoStage::from_db(&r.get::<_, String>(3)?),
            priority: r.get(4)?,
            due_date: r.get(5)?,
            duration_target_sec: r.get::<_, i64>(6)? as u32,
            notes: r.get(7)?,
            youtube_url: r.get(8)?,
            drive_url: r.get(9)?,
            updated_at: r.get(10)?,
        })
    })?;
    rows.collect()
}

pub fn create_video(conn: &Connection, req: CreateVideoRequest) -> SqlResult<VideoItem> {
    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    let priority = req.priority.unwrap_or_else(|| "Media".to_string());
    let dur = req.duration_target_sec.unwrap_or(600);
    conn.execute(
        "INSERT INTO videos (id, idea_id, title, stage, priority, due_date, duration_target_sec, notes, youtube_url, drive_url, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
            req.idea_id,
            req.title.trim(),
            req.stage.as_str(),
            priority,
            req.due_date,
            dur as i64,
            req.notes,
            req.youtube_url,
            req.drive_url,
            now
        ],
    )?;
    Ok(VideoItem {
        id,
        idea_id: req.idea_id,
        title: req.title.trim().to_string(),
        stage: req.stage,
        priority,
        due_date: req.due_date,
        duration_target_sec: dur,
        notes: req.notes,
        youtube_url: req.youtube_url,
        drive_url: req.drive_url,
        updated_at: now,
    })
}

pub fn update_video(
    conn: &Connection,
    id: &str,
    req: UpdateVideoRequest,
) -> SqlResult<Option<VideoItem>> {
    let mut existing = match list_videos(conn)?.into_iter().find(|v| v.id == id) {
        Some(v) => v,
        None => return Ok(None),
    };
    if let Some(t) = req.title {
        existing.title = t;
    }
    if let Some(s) = req.stage {
        existing.stage = s;
    }
    if let Some(p) = req.priority {
        existing.priority = p;
    }
    if req.due_date.is_some() {
        existing.due_date = req.due_date;
    }
    if let Some(d) = req.duration_target_sec {
        existing.duration_target_sec = d;
    }
    if let Some(n) = req.notes {
        existing.notes = n;
    }
    if req.youtube_url.is_some() {
        existing.youtube_url = req.youtube_url;
    }
    if req.drive_url.is_some() {
        existing.drive_url = req.drive_url;
    }
    existing.updated_at = now_iso();
    conn.execute(
        "UPDATE videos SET title = ?1, stage = ?2, priority = ?3, due_date = ?4, duration_target_sec = ?5, notes = ?6, youtube_url = ?7, drive_url = ?8, updated_at = ?9 WHERE id = ?10",
        params![
            existing.title,
            existing.stage.as_str(),
            existing.priority,
            existing.due_date,
            existing.duration_target_sec as i64,
            existing.notes,
            existing.youtube_url,
            existing.drive_url,
            existing.updated_at,
            id
        ],
    )?;
    Ok(Some(existing))
}

pub fn delete_video(conn: &Connection, id: &str) -> SqlResult<bool> {
    let changed = conn.execute("DELETE FROM videos WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

// --- Titles ---
pub fn list_titles(conn: &Connection) -> SqlResult<Vec<TitleCandidate>> {
    let mut stmt = conn.prepare(
        "SELECT id, video_id, topic, angle, text, is_favorite, created_at
         FROM titles ORDER BY is_favorite DESC, created_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(TitleCandidate {
            id: r.get(0)?,
            video_id: r.get(1)?,
            topic: r.get(2)?,
            angle: TitleAngle::from_db(&r.get::<_, String>(3)?),
            text: r.get(4)?,
            is_favorite: r.get::<_, i64>(5)? != 0,
            created_at: r.get(6)?,
        })
    })?;
    rows.collect()
}

pub fn create_title(conn: &Connection, req: CreateTitleRequest) -> SqlResult<TitleCandidate> {
    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    conn.execute(
        "INSERT INTO titles (id, video_id, topic, angle, text, is_favorite, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
        params![
            id,
            req.video_id,
            req.topic.trim(),
            req.angle.as_str(),
            req.text.trim(),
            now
        ],
    )?;
    Ok(TitleCandidate {
        id,
        video_id: req.video_id,
        topic: req.topic.trim().to_string(),
        angle: req.angle,
        text: req.text.trim().to_string(),
        is_favorite: false,
        created_at: now,
    })
}

pub fn update_title(
    conn: &Connection,
    id: &str,
    req: UpdateTitleRequest,
) -> SqlResult<Option<TitleCandidate>> {
    let mut existing = match list_titles(conn)?.into_iter().find(|t| t.id == id) {
        Some(t) => t,
        None => return Ok(None),
    };
    if let Some(t) = req.text {
        existing.text = t;
    }
    if let Some(f) = req.is_favorite {
        existing.is_favorite = f;
    }
    conn.execute(
        "UPDATE titles SET text = ?1, is_favorite = ?2 WHERE id = ?3",
        params![existing.text, i64::from(existing.is_favorite), id],
    )?;
    Ok(Some(existing))
}

pub fn delete_title(conn: &Connection, id: &str) -> SqlResult<bool> {
    let changed = conn.execute("DELETE FROM titles WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

// --- Scripts ---
pub fn list_scripts(conn: &Connection) -> SqlResult<Vec<ScriptDoc>> {
    let mut stmt = conn.prepare(
        "SELECT id, video_id, title, hook, development, cuts_broll, target_ppm, updated_at
         FROM scripts ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ScriptDoc {
            id: r.get(0)?,
            video_id: r.get(1)?,
            title: r.get(2)?,
            hook: r.get(3)?,
            development: r.get(4)?,
            cuts_broll: r.get(5)?,
            target_ppm: r.get::<_, i64>(6)? as u32,
            updated_at: r.get(7)?,
        })
    })?;
    rows.collect()
}

pub fn create_script(conn: &Connection, req: CreateScriptRequest) -> SqlResult<ScriptDoc> {
    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    let ppm = req.target_ppm.unwrap_or(155).max(80);
    conn.execute(
        "INSERT INTO scripts (id, video_id, title, hook, development, cuts_broll, target_ppm, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, req.video_id, req.title.trim(), req.hook, req.development, req.cuts_broll, ppm as i64, now],
    )?;
    Ok(ScriptDoc {
        id,
        video_id: req.video_id,
        title: req.title.trim().to_string(),
        hook: req.hook,
        development: req.development,
        cuts_broll: req.cuts_broll,
        target_ppm: ppm,
        updated_at: now,
    })
}

pub fn update_script(
    conn: &Connection,
    id: &str,
    req: UpdateScriptRequest,
) -> SqlResult<Option<ScriptDoc>> {
    let mut existing = match list_scripts(conn)?.into_iter().find(|s| s.id == id) {
        Some(s) => s,
        None => return Ok(None),
    };
    if let Some(t) = req.title {
        existing.title = t;
    }
    if let Some(h) = req.hook {
        existing.hook = h;
    }
    if let Some(d) = req.development {
        existing.development = d;
    }
    if let Some(c) = req.cuts_broll {
        existing.cuts_broll = c;
    }
    if let Some(p) = req.target_ppm {
        existing.target_ppm = p.max(80);
    }
    existing.updated_at = now_iso();
    conn.execute(
        "UPDATE scripts SET title = ?1, hook = ?2, development = ?3, cuts_broll = ?4, target_ppm = ?5, updated_at = ?6 WHERE id = ?7",
        params![existing.title, existing.hook, existing.development, existing.cuts_broll, existing.target_ppm as i64, existing.updated_at, id],
    )?;
    Ok(Some(existing))
}

pub fn delete_script(conn: &Connection, id: &str) -> SqlResult<bool> {
    let changed = conn.execute("DELETE FROM scripts WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

// --- Checklists ---
pub fn list_checklists(conn: &Connection) -> SqlResult<Vec<PublishChecklist>> {
    let mut stmt = conn.prepare(
        "SELECT id, video_id, video_title, title_seo_ok, thumbnail_ok, description_tags_ok, cards_endscreen_ok, schedule_ok, youtube_url, drive_url, published_at, updated_at
         FROM publish_checklists ORDER BY updated_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(PublishChecklist {
            id: r.get(0)?,
            video_id: r.get(1)?,
            video_title: r.get(2)?,
            title_seo_ok: r.get::<_, i64>(3)? != 0,
            thumbnail_ok: r.get::<_, i64>(4)? != 0,
            description_tags_ok: r.get::<_, i64>(5)? != 0,
            cards_endscreen_ok: r.get::<_, i64>(6)? != 0,
            schedule_ok: r.get::<_, i64>(7)? != 0,
            youtube_url: r.get(8)?,
            drive_url: r.get(9)?,
            published_at: r.get(10)?,
            updated_at: r.get(11)?,
        })
    })?;
    rows.collect()
}

pub fn create_checklist(
    conn: &Connection,
    req: CreateChecklistRequest,
) -> SqlResult<PublishChecklist> {
    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    conn.execute(
        "INSERT INTO publish_checklists (id, video_id, video_title, title_seo_ok, thumbnail_ok, description_tags_ok, cards_endscreen_ok, schedule_ok, youtube_url, drive_url, published_at, updated_at)
         VALUES (?1, ?2, ?3, 0, 0, 0, 0, 0, ?4, ?5, NULL, ?6)",
        params![id, req.video_id, req.video_title.trim(), req.youtube_url, req.drive_url, now],
    )?;
    Ok(PublishChecklist {
        id,
        video_id: req.video_id,
        video_title: req.video_title.trim().to_string(),
        title_seo_ok: false,
        thumbnail_ok: false,
        description_tags_ok: false,
        cards_endscreen_ok: false,
        schedule_ok: false,
        youtube_url: req.youtube_url,
        drive_url: req.drive_url,
        published_at: None,
        updated_at: now,
    })
}

pub fn update_checklist(
    conn: &Connection,
    id: &str,
    req: UpdateChecklistRequest,
) -> SqlResult<Option<PublishChecklist>> {
    let mut existing = match list_checklists(conn)?.into_iter().find(|c| c.id == id) {
        Some(c) => c,
        None => return Ok(None),
    };
    if let Some(t) = req.video_title {
        existing.video_title = t;
    }
    if let Some(v) = req.title_seo_ok {
        existing.title_seo_ok = v;
    }
    if let Some(v) = req.thumbnail_ok {
        existing.thumbnail_ok = v;
    }
    if let Some(v) = req.description_tags_ok {
        existing.description_tags_ok = v;
    }
    if let Some(v) = req.cards_endscreen_ok {
        existing.cards_endscreen_ok = v;
    }
    if let Some(v) = req.schedule_ok {
        existing.schedule_ok = v;
    }
    if req.youtube_url.is_some() {
        existing.youtube_url = req.youtube_url;
    }
    if req.drive_url.is_some() {
        existing.drive_url = req.drive_url;
    }
    if req.published_at.is_some() {
        existing.published_at = req.published_at;
    }
    existing.updated_at = now_iso();
    conn.execute(
        "UPDATE publish_checklists SET video_title = ?1, title_seo_ok = ?2, thumbnail_ok = ?3, description_tags_ok = ?4, cards_endscreen_ok = ?5, schedule_ok = ?6, youtube_url = ?7, drive_url = ?8, published_at = ?9, updated_at = ?10 WHERE id = ?11",
        params![
            existing.video_title,
            i64::from(existing.title_seo_ok),
            i64::from(existing.thumbnail_ok),
            i64::from(existing.description_tags_ok),
            i64::from(existing.cards_endscreen_ok),
            i64::from(existing.schedule_ok),
            existing.youtube_url,
            existing.drive_url,
            existing.published_at,
            existing.updated_at,
            id
        ],
    )?;
    Ok(Some(existing))
}

pub fn delete_checklist(conn: &Connection, id: &str) -> SqlResult<bool> {
    let changed = conn.execute("DELETE FROM publish_checklists WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

// --- Snapshots & KPIs ---
pub fn list_snapshots(conn: &Connection) -> SqlResult<Vec<StatSnapshot>> {
    let mut stmt = conn.prepare(
        "SELECT id, video_id, label, window, views, likes, comments, ctr, avg_view_duration_sec, subscribers_gained, recorded_at
         FROM stat_snapshots ORDER BY recorded_at DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(StatSnapshot {
            id: r.get(0)?,
            video_id: r.get(1)?,
            label: r.get(2)?,
            window: SnapshotWindow::from_db(&r.get::<_, String>(3)?),
            views: r.get::<_, i64>(4)? as u64,
            likes: r.get::<_, i64>(5)? as u64,
            comments: r.get::<_, i64>(6)? as u64,
            ctr: r.get(7)?,
            avg_view_duration_sec: r.get::<_, i64>(8)? as u32,
            subscribers_gained: r.get(9)?,
            recorded_at: r.get(10)?,
        })
    })?;
    rows.collect()
}

pub fn create_snapshot(conn: &Connection, req: CreateSnapshotRequest) -> SqlResult<StatSnapshot> {
    let id = Uuid::new_v4().to_string();
    let now = now_iso();
    conn.execute(
        "INSERT INTO stat_snapshots (id, video_id, label, window, views, likes, comments, ctr, avg_view_duration_sec, subscribers_gained, recorded_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            id,
            req.video_id,
            req.label.trim(),
            req.window.as_str(),
            req.views as i64,
            req.likes as i64,
            req.comments as i64,
            req.ctr,
            req.avg_view_duration_sec as i64,
            req.subscribers_gained,
            now
        ],
    )?;
    Ok(StatSnapshot {
        id,
        video_id: req.video_id,
        label: req.label.trim().to_string(),
        window: req.window,
        views: req.views,
        likes: req.likes,
        comments: req.comments,
        ctr: req.ctr,
        avg_view_duration_sec: req.avg_view_duration_sec,
        subscribers_gained: req.subscribers_gained,
        recorded_at: now,
    })
}

pub fn delete_snapshot(conn: &Connection, id: &str) -> SqlResult<bool> {
    let changed = conn.execute("DELETE FROM stat_snapshots WHERE id = ?1", params![id])?;
    Ok(changed > 0)
}

pub fn get_kpis(conn: &Connection) -> SqlResult<ChannelKpis> {
    conn.query_row(
        "SELECT id, channel_handle, subscribers, total_views, video_count, avg_ctr, avg_retention_pct, last_synced_at, source
         FROM channel_kpis WHERE id = 1",
        [],
        |r| {
            Ok(ChannelKpis {
                id: r.get(0)?,
                channel_handle: r.get(1)?,
                subscribers: r.get::<_, i64>(2)? as u64,
                total_views: r.get::<_, i64>(3)? as u64,
                video_count: r.get::<_, i64>(4)? as u64,
                avg_ctr: r.get(5)?,
                avg_retention_pct: r.get(6)?,
                last_synced_at: r.get(7)?,
                source: r.get(8)?,
            })
        },
    )
}

pub fn update_kpis_from_youtube(
    conn: &Connection,
    handle: &str,
    subscribers: u64,
    total_views: u64,
    video_count: u64,
) -> SqlResult<ChannelKpis> {
    let now = now_iso();
    conn.execute(
        "UPDATE channel_kpis
         SET channel_handle = ?1,
             subscribers = ?2,
             total_views = ?3,
             video_count = ?4,
             last_synced_at = ?5,
             source = 'youtube_api_v3'
         WHERE id = 1",
        params![
            handle,
            subscribers as i64,
            total_views as i64,
            video_count as i64,
            now
        ],
    )?;
    get_kpis(conn)
}

pub fn mark_kpis_error(conn: &Connection, handle: &str) -> SqlResult<ChannelKpis> {
    conn.execute(
        "UPDATE channel_kpis SET channel_handle = ?1, source = 'error_sync' WHERE id = 1",
        params![handle],
    )?;
    get_kpis(conn)
}

pub fn build_export_bundle(conn: &Connection) -> SqlResult<ExportBundle> {
    Ok(ExportBundle {
        exported_at: now_iso(),
        ideas: list_ideas(conn)?,
        videos: list_videos(conn)?,
        titles: list_titles(conn)?,
        scripts: list_scripts(conn)?,
        checklists: list_checklists(conn)?,
        snapshots: list_snapshots(conn)?,
        kpis: get_kpis(conn).ok(),
        settings: get_settings_public(conn)?,
    })
}

// --- AI Daily Usage (informativo, no bloqueante) ---
pub fn today_date() -> String {
    Utc::now().format("%Y-%m-%d").to_string()
}

pub fn get_ai_daily_usage(conn: &Connection) -> SqlResult<AiUsage> {
    let date = today_date();
    let count: i64 = conn
        .query_row(
            "SELECT count FROM ai_daily_usage WHERE date = ?1",
            params![&date],
            |r| r.get(0),
        )
        .unwrap_or(0);
    Ok(AiUsage {
        date,
        count: count.max(0) as u64,
    })
}

pub fn increment_ai_daily_usage(conn: &Connection) -> SqlResult<u64> {
    let date = today_date();
    conn.execute(
        "INSERT INTO ai_daily_usage (date, count) VALUES (?1, 1)
         ON CONFLICT(date) DO UPDATE SET count = count + 1",
        params![&date],
    )?;
    let count: i64 = conn.query_row(
        "SELECT count FROM ai_daily_usage WHERE date = ?1",
        params![&date],
        |r| r.get(0),
    )?;
    Ok(count.max(0) as u64)
}

// --- KPI Snapshots ---
pub fn insert_kpi_snapshot_dedup(
    conn: &Connection,
    subscribers: u64,
    total_views: u64,
    video_count: u64,
    ctr: Option<f64>,
    retention: Option<f64>,
    source: &str,
) -> SqlResult<()> {
    let now = now_iso();
    let current_hour: String = now.chars().take(13).collect(); // YYYY-MM-DDTHH

    let last: Option<(String, i64, i64, i64, Option<f64>, Option<f64>, String)> = conn
        .query_row(
            "SELECT recorded_at, subscribers, total_views, video_count, ctr, retention, source
             FROM kpi_snapshots ORDER BY recorded_at DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .ok();

    if let Some((last_at, last_subs, last_views, last_vids, last_ctr, last_ret, last_src)) = last {
        let last_hour: String = last_at.chars().take(13).collect();
        let same_ctr = match (last_ctr, ctr) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 0.001,
            _ => false,
        };
        let same_ret = match (last_ret, retention) {
            (None, None) => true,
            (Some(a), Some(b)) => (a - b).abs() < 0.001,
            _ => false,
        };
        if last_hour == current_hour
            && last_subs == subscribers as i64
            && last_views == total_views as i64
            && last_vids == video_count as i64
            && same_ctr
            && same_ret
            && last_src == source
        {
            return Ok(());
        }
    }

    conn.execute(
        "INSERT INTO kpi_snapshots (id, recorded_at, subscribers, total_views, video_count, ctr, retention, source)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            Uuid::new_v4().to_string(),
            now,
            subscribers as i64,
            total_views as i64,
            video_count as i64,
            ctr,
            retention,
            source
        ],
    )?;
    Ok(())
}

pub fn list_kpi_snapshots(conn: &Connection, range: &str) -> SqlResult<Vec<KpiSnapshot>> {
    let cutoff: Option<String> = match range {
        "7d" => Some((Utc::now() - chrono::Duration::days(7)).to_rfc3339()),
        "30d" => Some((Utc::now() - chrono::Duration::days(30)).to_rfc3339()),
        _ => None,
    };

    let mut out = Vec::new();
    match cutoff {
        Some(since) => {
            let mut stmt = conn.prepare(
                "SELECT id, recorded_at, subscribers, total_views, video_count, ctr, retention, source
                 FROM kpi_snapshots WHERE recorded_at >= ?1 ORDER BY recorded_at ASC",
            )?;
            let rows = stmt.query_map(params![since], |r| {
                Ok(KpiSnapshot {
                    id: r.get(0)?,
                    recorded_at: r.get(1)?,
                    subscribers: r.get::<_, i64>(2)?.max(0) as u64,
                    total_views: r.get::<_, i64>(3)?.max(0) as u64,
                    video_count: r.get::<_, i64>(4)?.max(0) as u64,
                    ctr: r.get(5)?,
                    retention: r.get(6)?,
                    source: r.get(7)?,
                })
            })?;
            for item in rows {
                out.push(item?);
            }
        }
        None => {
            let mut stmt = conn.prepare(
                "SELECT id, recorded_at, subscribers, total_views, video_count, ctr, retention, source
                 FROM kpi_snapshots ORDER BY recorded_at ASC",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(KpiSnapshot {
                    id: r.get(0)?,
                    recorded_at: r.get(1)?,
                    subscribers: r.get::<_, i64>(2)?.max(0) as u64,
                    total_views: r.get::<_, i64>(3)?.max(0) as u64,
                    video_count: r.get::<_, i64>(4)?.max(0) as u64,
                    ctr: r.get(5)?,
                    retention: r.get(6)?,
                    source: r.get(7)?,
                })
            })?;
            for item in rows {
                out.push(item?);
            }
        }
    }
    Ok(out)
}

pub fn update_manual_ctr_kpi(conn: &Connection, ctr: f64) -> SqlResult<()> {
    if ctr > 0.0 {
        conn.execute(
            "UPDATE channel_kpis SET avg_ctr = ?1 WHERE id = 1",
            params![ctr],
        )?;
    }
    Ok(())
}

// --- Channel Videos ---
pub fn upsert_channel_videos(conn: &Connection, videos: &[ChannelVideo]) -> SqlResult<()> {
    for v in videos {
        conn.execute(
            "INSERT INTO channel_videos (video_id, title, published_at, duration_seconds, is_short, views, likes, comments, synced_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT(video_id) DO UPDATE SET
                title = excluded.title,
                published_at = excluded.published_at,
                duration_seconds = excluded.duration_seconds,
                is_short = excluded.is_short,
                views = excluded.views,
                likes = excluded.likes,
                comments = excluded.comments,
                synced_at = excluded.synced_at",
            params![
                v.video_id,
                v.title,
                v.published_at,
                v.duration_seconds as i64,
                i64::from(v.is_short),
                v.views as i64,
                v.likes as i64,
                v.comments as i64,
                v.synced_at
            ],
        )?;
    }
    Ok(())
}

pub fn list_channel_videos(conn: &Connection) -> SqlResult<Vec<ChannelVideo>> {
    let mut stmt = conn.prepare(
        "SELECT video_id, title, published_at, duration_seconds, is_short, views, likes, comments, synced_at
         FROM channel_videos ORDER BY views DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ChannelVideo {
            video_id: r.get(0)?,
            title: r.get(1)?,
            published_at: r.get(2)?,
            duration_seconds: r.get::<_, i64>(3)?.max(0) as u32,
            is_short: r.get::<_, i64>(4)? != 0,
            views: r.get::<_, i64>(5)?.max(0) as u64,
            likes: r.get::<_, i64>(6)?.max(0) as u64,
            comments: r.get::<_, i64>(7)?.max(0) as u64,
            synced_at: r.get(8)?,
        })
    })?;
    rows.collect()
}
