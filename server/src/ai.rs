use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::Deserialize;
use shared::{ChannelVideo, ConnectionCheck, TitleAngle};

const DEFAULT_GEMINI_MODEL: &str = "gemini-3.5-flash-lite";

fn gemini_model() -> String {
    std::env::var("GEMINI_MODEL")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_GEMINI_MODEL.to_string())
}

#[derive(Debug, Deserialize)]
struct GeneratedTitlesJson {
    curiosidad: String,
    directo: String,
    contraste: String,
    tutorial: String,
}

#[derive(Debug, Deserialize)]
struct GeneratedIdeaItem {
    title: String,
    description: String,
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct GeneratedIdeasJson {
    ideas: Vec<GeneratedIdeaItem>,
}

pub struct YoutubeChannelStats {
    pub handle: String,
    pub subscribers: u64,
    pub total_views: u64,
    pub video_count: u64,
}

fn http_client() -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("No se pudo inicializar el cliente HTTP: {e}"))
}

fn extract_json_object(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let without_fences = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim())
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(trimmed);
    let start = without_fences.find('{')?;
    let end = without_fences.rfind('}')?;
    if end >= start {
        Some(&without_fences[start..=end])
    } else {
        None
    }
}

/// Llama siempre a Google Gemini (`gemini-2.5-flash`) enviando cualquier clave no vacía
/// mediante la cabecera `x-goog-api-key` (sin filtrar ni desviar por prefijo).
async fn call_ai_json(
    api_key: &str,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<(String, String), String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("No hay API Key de Gemini configurada.".to_string());
    }

    let model = gemini_model();
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent"
    );

    let client = http_client()?;
    let body = serde_json::json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": [{
            "parts": [{ "text": user_prompt }]
        }],
        "generationConfig": {
            "temperature": 0.9,
            "responseMimeType": "application/json"
        }
    });

    let resp = client
        .post(&url)
        .header("x-goog-api-key", key)
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Error de red conectando con Gemini: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err_text = resp.text().await.unwrap_or_default();
        let snippet: String = err_text.chars().take(240).collect();
        return Err(format!("Gemini respondió HTTP {status}: {snippet}"));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo JSON de Gemini: {e}"))?;
    let text = json
        .pointer("/candidates/0/content/parts/0/text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Gemini no devolvió texto en la respuesta.".to_string())?;

    Ok((text.to_string(), format!("Gemini ({model})")))
}

pub async fn generate_titles_with_ai(
    api_key: &str,
    topic: &str,
) -> Result<(Vec<(TitleAngle, String)>, String), String> {
    let system_prompt =
        "Eres un estratega editorial de YouTube. Respondes solo JSON válido en español.";
    let user_prompt = format!(
        "Genera exactamente 4 títulos distintos de YouTube en español para el tema: \"{topic}\".\n\
         Debes devolver ÚNICAMENTE un objeto JSON válido (sin markdown, sin explicación) con estas claves exactas:\n\
         {{\"curiosidad\":\"...\",\"directo\":\"...\",\"contraste\":\"...\",\"tutorial\":\"...\"}}\n\
         Reglas:\n\
         - Cada título debe ser natural, atractivo y menor a 72 caracteres.\n\
         - NO uses clichés repetitivos como \"Lo que nadie te cuenta sobre\", \"forma lenta vs forma inteligente\", ni \"el secreto\".\n\
         - Ajusta cada título claramente a su ángulo: curiosidad, directo, contraste, tutorial."
    );

    let (raw_text, provider) = call_ai_json(api_key, system_prompt, &user_prompt).await?;
    let slice = extract_json_object(&raw_text)
        .ok_or_else(|| "La respuesta de Gemini no contiene un objeto JSON válido.".to_string())?;
    let parsed: GeneratedTitlesJson = serde_json::from_str(slice)
        .map_err(|e| format!("No se pudo parsear el JSON devuelto por Gemini: {e}"))?;

    let items = vec![
        (TitleAngle::Curiosidad, parsed.curiosidad.trim().to_string()),
        (TitleAngle::Directo, parsed.directo.trim().to_string()),
        (TitleAngle::Contraste, parsed.contraste.trim().to_string()),
        (TitleAngle::Tutorial, parsed.tutorial.trim().to_string()),
    ];
    if items.iter().any(|(_, t)| t.is_empty()) {
        return Err("Gemini devolvió uno o más títulos vacíos.".to_string());
    }
    Ok((items, provider))
}

pub async fn generate_ideas_with_ai(
    api_key: &str,
    niche: &str,
    count: usize,
    existing_titles: &[String],
) -> Result<(Vec<(String, String, String, Vec<String>)>, String), String> {
    let system_prompt =
        "Eres un productor creativo de canales de YouTube. Respondes solo JSON válido en español.";
    let prev_block = if existing_titles.is_empty() {
        "Ninguna todavía.".to_string()
    } else {
        existing_titles
            .iter()
            .take(15)
            .map(|t| format!("- {t}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let user_prompt = format!(
        "Propón exactamente {count} ideas concretas y originales de videos de YouTube en español para el nicho: \"{niche}\".\n\
         Tono: directo, práctico y sin relleno.\n\
         Ideas previas del canal (NO las repitas ni las parafrasees):\n{prev_block}\n\
         Devuelve ÚNICAMENTE un objeto JSON válido con esta estructura exacta:\n\
         {{\"ideas\":[{{\"title\":\"...\",\"description\":\"...\",\"category\":\"...\",\"tags\":[\"tag1\",\"tag2\"]}}]}}\n\
         Reglas:\n\
         - Evita títulos genéricos o clichés.\n\
         - Descripción breve y accionable (1-2 frases)."
    );

    let (raw_text, provider) = call_ai_json(api_key, system_prompt, &user_prompt).await?;
    let slice = extract_json_object(&raw_text)
        .ok_or_else(|| "La respuesta de Gemini no contiene un objeto JSON válido.".to_string())?;
    let parsed: GeneratedIdeasJson = serde_json::from_str(slice)
        .map_err(|e| format!("No se pudo parsear el JSON de ideas devuelto por Gemini: {e}"))?;

    let items: Vec<_> = parsed
        .ideas
        .into_iter()
        .take(count)
        .filter(|i| !i.title.trim().is_empty())
        .map(|i| {
            let cat = i
                .category
                .filter(|c| !c.trim().is_empty())
                .unwrap_or_else(|| "IA".to_string());
            let tags = i
                .tags
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| vec!["ia".to_string(), niche.to_lowercase()]);
            (i.title.trim().to_string(), i.description.trim().to_string(), cat, tags)
        })
        .collect();

    if items.is_empty() {
        return Err("Gemini no devolvió ninguna idea utilizable.".to_string());
    }
    Ok((items, provider))
}

/// Variantes locales de respaldo para Títulos cuando no hay clave de IA configurada.
pub fn generate_titles_fallback(topic: &str, seed_hint: usize) -> Vec<(TitleAngle, String)> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos() as usize)
        .unwrap_or(0);
    let idx = seed_hint.wrapping_add(nanos);

    let curiosidad_opts = [
        format!("Probé {topic} durante 7 días y esto cambió en mis videos"),
        format!("El detalle de {topic} que estaba arruinando mi retención"),
        format!("¿De verdad mejora {topic} si aplicas esta regla simple?"),
        format!("Rehice un proyecto entero solo cambiando {topic}"),
    ];
    let directo_opts = [
        format!("Mejora tu {topic} hoy mismo con 3 ajustes concretos"),
        format!("{topic} sin relleno: exactamente qué hago y por qué"),
        format!("Cómo acelerar {topic} y mantener calidad profesional"),
        format!("Checklist esencial de {topic} antes de publicar"),
    ];
    let contraste_opts = [
        format!("Sin plan vs con sistema: diferencia real en {topic}"),
        format!("Principiante vs avanzado: así se ve un buen {topic}"),
        format!("1 hora vs 15 minutos en {topic}: comparación real"),
        format!("Errores comunes en {topic} frente a la solución práctica"),
    ];
    let tutorial_opts = [
        format!("Cómo configurar {topic} desde cero en 10 minutos"),
        format!("Paso a paso: mi flujo real de {topic} para YouTube"),
        format!("Guía práctica de {topic} con ejemplos en pantalla"),
        format!("Aprende {topic} con una plantilla lista para usar"),
    ];

    vec![
        (TitleAngle::Curiosidad, curiosidad_opts[idx % curiosidad_opts.len()].clone()),
        (TitleAngle::Directo, directo_opts[(idx + 1) % directo_opts.len()].clone()),
        (TitleAngle::Contraste, contraste_opts[(idx + 2) % contraste_opts.len()].clone()),
        (TitleAngle::Tutorial, tutorial_opts[(idx + 3) % tutorial_opts.len()].clone()),
    ]
}

/// Variantes locales de respaldo para Ideas cuando no hay clave de IA configurada.
pub fn generate_ideas_fallback(niche: &str, count: usize) -> Vec<(String, String)> {
    let templates = [
        (
            format!("3 errores invisibles en {niche} que frenan tu crecimiento"),
            format!("Análisis directo de los fallos más comunes en {niche} y cómo corregirlos hoy."),
        ),
        (
            format!("Mi flujo real de {niche} en menos de 45 minutos"),
            format!("Paso a paso cronometrado mostrando atajos y plantillas para {niche}."),
        ),
        (
            format!("Probé un enfoque distinto en {niche} durante 7 días"),
            format!("Resultados medibles, capturas de retención y lecciones clave sobre {niche}."),
        ),
        (
            format!("Qué cambiaría hoy si empezara desde cero en {niche}"),
            format!("Hoja de ruta mínima sin equipo caro para destacar en {niche}."),
        ),
        (
            format!("Comparativa real: método rápido vs método completo en {niche}"),
            format!("Prueba A/B con métricas claras de tiempo, calidad y retención."),
        ),
    ];
    templates.into_iter().take(count).collect()
}

/// Consulta real a YouTube Data API v3 usando la cabecera `x-goog-api-key`.
pub async fn fetch_youtube_channel_stats(
    api_key: &str,
    handle: &str,
) -> Result<YoutubeChannelStats, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("No hay YouTube API Key configurada.".to_string());
    }
    let clean_handle = handle.trim().trim_start_matches('@');
    if clean_handle.is_empty() {
        return Err("El @handle del canal está vacío.".to_string());
    }

    let client = http_client()?;
    let url = "https://www.googleapis.com/youtube/v3/channels";
    let resp = client
        .get(url)
        .header("x-goog-api-key", key)
        .query(&[("part", "snippet,statistics"), ("forHandle", clean_handle)])
        .send()
        .await
        .map_err(|e| format!("Error de red conectando con YouTube Data API: {e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(240).collect();
        return Err(format!("YouTube Data API respondió HTTP {status}: {snippet}"));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo respuesta JSON de YouTube: {e}"))?;

    let item = json
        .pointer("/items/0")
        .ok_or_else(|| format!("No se encontró el canal @{clean_handle} en YouTube Data API."))?;

    let stats = item
        .get("statistics")
        .ok_or_else(|| "La respuesta de YouTube no incluyó estadísticas del canal.".to_string())?;

    let parse_u64 = |field: &str| -> u64 {
        stats
            .get(field)
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    };

    let canonical_handle = item
        .pointer("/snippet/customUrl")
        .and_then(|v| v.as_str())
        .map(|s| {
            if s.starts_with('@') {
                s.to_string()
            } else {
                format!("@{s}")
            }
        })
        .unwrap_or_else(|| format!("@{clean_handle}"));

    Ok(YoutubeChannelStats {
        handle: canonical_handle,
        subscribers: parse_u64("subscriberCount"),
        total_views: parse_u64("viewCount"),
        video_count: parse_u64("videoCount"),
    })
}

/// Parsea duración ISO 8601 de YouTube (ej. `PT1M30S`, `PT45S`, `PT1H2M3S`) a segundos.
pub fn parse_iso8601_duration(raw: &str) -> u32 {
    let s = raw.trim().strip_prefix("PT").unwrap_or("");
    let mut num = 0u32;
    let mut total = 0u32;
    for ch in s.chars() {
        if let Some(d) = ch.to_digit(10) {
            num = num.saturating_mul(10).saturating_add(d);
        } else {
            match ch {
                'H' => total = total.saturating_add(num.saturating_mul(3600)),
                'M' => total = total.saturating_add(num.saturating_mul(60)),
                'S' => total = total.saturating_add(num),
                _ => {}
            }
            num = 0;
        }
    }
    total
}

/// Sincroniza hasta los 50 videos más recientes del canal usando YouTube Data API v3:
/// 1) `channels?part=snippet,statistics,contentDetails&forHandle=...` -> playlist de uploads
/// 2) `playlistItems?part=snippet,contentDetails&playlistId=...&maxResults=50`
/// 3) `videos?part=snippet,statistics,contentDetails&id=...` en lote
pub async fn fetch_youtube_channel_videos(
    api_key: &str,
    handle: &str,
) -> Result<Vec<ChannelVideo>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("No hay YouTube API Key configurada.".to_string());
    }
    let clean_handle = handle.trim().trim_start_matches('@');
    if clean_handle.is_empty() {
        return Err("El @handle del canal está vacío.".to_string());
    }

    let client = http_client()?;

    // Paso 1: obtener playlist de uploads
    let ch_resp = client
        .get("https://www.googleapis.com/youtube/v3/channels")
        .header("x-goog-api-key", key)
        .query(&[
            ("part", "snippet,statistics,contentDetails"),
            ("forHandle", clean_handle),
        ])
        .send()
        .await
        .map_err(|e| format!("Error de red consultando canal en YouTube: {e}"))?;

    if !ch_resp.status().is_success() {
        let status = ch_resp.status();
        let body = ch_resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(240).collect();
        return Err(format!("YouTube channels respondió HTTP {status}: {snippet}"));
    }

    let ch_json: serde_json::Value = ch_resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo JSON de channels: {e}"))?;
    let uploads_id = ch_json
        .pointer("/items/0/contentDetails/relatedPlaylists/uploads")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            format!("No se encontró la playlist de uploads para @{clean_handle}.")
        })?
        .to_string();

    // Paso 2: listar hasta 50 items de la playlist de uploads
    let pl_resp = client
        .get("https://www.googleapis.com/youtube/v3/playlistItems")
        .header("x-goog-api-key", key)
        .query(&[
            ("part", "snippet,contentDetails"),
            ("playlistId", uploads_id.as_str()),
            ("maxResults", "50"),
        ])
        .send()
        .await
        .map_err(|e| format!("Error de red consultando playlistItems: {e}"))?;

    if !pl_resp.status().is_success() {
        let status = pl_resp.status();
        let body = pl_resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(240).collect();
        return Err(format!(
            "YouTube playlistItems respondió HTTP {status}: {snippet}"
        ));
    }

    let pl_json: serde_json::Value = pl_resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo JSON de playlistItems: {e}"))?;

    let video_ids: Vec<String> = pl_json
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    item.pointer("/contentDetails/videoId")
                        .and_then(|v| v.as_str())
                        .map(|s| s.to_string())
                })
                .collect()
        })
        .unwrap_or_default();

    if video_ids.is_empty() {
        return Ok(Vec::new());
    }

    // Paso 3: obtener estadísticas y duración en lote
    let ids_csv = video_ids.join(",");
    let v_resp = client
        .get("https://www.googleapis.com/youtube/v3/videos")
        .header("x-goog-api-key", key)
        .query(&[
            ("part", "snippet,statistics,contentDetails"),
            ("id", ids_csv.as_str()),
        ])
        .send()
        .await
        .map_err(|e| format!("Error de red consultando videos en lote: {e}"))?;

    if !v_resp.status().is_success() {
        let status = v_resp.status();
        let body = v_resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(240).collect();
        return Err(format!("YouTube videos respondió HTTP {status}: {snippet}"));
    }

    let v_json: serde_json::Value = v_resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo JSON de videos: {e}"))?;

    let synced_at = chrono_now_iso();
    let parse_stat = |item: &serde_json::Value, field: &str| -> u64 {
        item.pointer(&format!("/statistics/{field}"))
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0)
    };

    let videos = v_json
        .get("items")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let video_id = item.get("id").and_then(|v| v.as_str())?.to_string();
                    let title = item
                        .pointer("/snippet/title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Sin título")
                        .to_string();
                    let published_at = item
                        .pointer("/snippet/publishedAt")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let dur_str = item
                        .pointer("/contentDetails/duration")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let duration_seconds = parse_iso8601_duration(dur_str);
                    Some(ChannelVideo {
                        video_id,
                        title,
                        published_at,
                        duration_seconds,
                        is_short: duration_seconds > 0 && duration_seconds <= 180,
                        views: parse_stat(item, "viewCount"),
                        likes: parse_stat(item, "likeCount"),
                        comments: parse_stat(item, "commentCount"),
                        synced_at: synced_at.clone(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(videos)
}

fn chrono_now_iso() -> String {
    chrono::Utc::now().to_rfc3339()
}

pub async fn test_youtube_connection(api_key: &str, handle: &str) -> ConnectionCheck {
    if api_key.trim().is_empty() {
        return ConnectionCheck {
            configured: false,
            ok: false,
            message: "Sin configurar.".to_string(),
        };
    }
    match fetch_youtube_channel_stats(api_key, handle).await {
        Ok(stats) => ConnectionCheck {
            configured: true,
            ok: true,
            message: format!(
                "Conectado a {} ({} subs, {} videos).",
                stats.handle, stats.subscribers, stats.video_count
            ),
        },
        Err(err) => ConnectionCheck {
            configured: true,
            ok: false,
            message: err,
        },
    }
}

/// Prueba Gemini directamente usando `x-goog-api-key` sin filtrar por prefijo.
pub async fn test_ai_connection(api_key: &str) -> ConnectionCheck {
    let key = api_key.trim();
    if key.is_empty() {
        return ConnectionCheck {
            configured: false,
            ok: false,
            message: "Sin configurar.".to_string(),
        };
    }
    let client = match http_client() {
        Ok(c) => c,
        Err(e) => {
            return ConnectionCheck {
                configured: true,
                ok: false,
                message: e,
            };
        }
    };

    let model = gemini_model();
    let url = format!("https://generativelanguage.googleapis.com/v1beta/models/{model}");

    match client
        .get(&url)
        .header("x-goog-api-key", key)
        .send()
        .await
    {
        Ok(resp) if resp.status().is_success() => ConnectionCheck {
            configured: true,
            ok: true,
            message: format!("Gemini API válida ({model})."),
        },
        Ok(resp) => {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            let snippet: String = body.chars().take(240).collect();
            ConnectionCheck {
                configured: true,
                ok: false,
                message: format!("Gemini respondió HTTP {status}: {snippet}"),
            }
        }
        Err(e) => ConnectionCheck {
            configured: true,
            ok: false,
            message: format!("Error de red con Gemini: {e}"),
        },
    }
}
