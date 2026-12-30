use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::Deserialize;
use shared::{ChannelVideo, ConnectionCheck, ScriptVariation, SupportChatMessage, TitleAngle};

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

#[derive(Debug, Deserialize)]
struct GeneratedScriptItem {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    hook: String,
    #[serde(default)]
    development: String,
    #[serde(default)]
    cuts_broll: String,
}

#[derive(Debug, Deserialize)]
struct GeneratedScriptsJson {
    variations: Vec<GeneratedScriptItem>,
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
    let url =
        format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");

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
            (
                i.title.trim().to_string(),
                i.description.trim().to_string(),
                cat,
                tags,
            )
        })
        .collect();

    if items.is_empty() {
        return Err("Gemini no devolvió ninguna idea utilizable.".to_string());
    }
    Ok((items, provider))
}

fn script_spoken_chars(hook: &str, development: &str) -> usize {
    let h = hook.trim();
    let d = development.trim();
    match (h.is_empty(), d.is_empty()) {
        (true, true) => 0,
        (true, false) => d.chars().count(),
        (false, true) => h.chars().count(),
        (false, false) => h.chars().count() + 1 + d.chars().count(),
    }
}

pub async fn generate_scripts_with_ai(
    api_key: &str,
    title: &str,
    hook: &str,
    development: &str,
    cuts_broll: &str,
    target_ppm: u32,
    min_chars: u32,
    count: usize,
) -> Result<(Vec<ScriptVariation>, String), String> {
    let system_prompt =
        "Eres guionista de videos de YouTube. Respondes solo JSON válido en español.";
    let clip = |s: &str, max: usize| -> String {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            "(vacío)".to_string()
        } else if trimmed.chars().count() <= max {
            trimmed.to_string()
        } else {
            trimmed.chars().take(max).collect()
        }
    };
    let base_title = clip(title, 200);
    let base_hook = clip(hook, 4000);
    let base_development = clip(development, 6000);
    let base_cuts = clip(cuts_broll, 3000);
    let target = target_ppm.max(40);
    let word_min = target.saturating_sub(5).max(1);
    let word_max = target.saturating_add(5);
    let count = count.max(1);
    let min_chars = min_chars.max(200);
    let max_chars = min_chars.saturating_add(250);

    let user_prompt = format!(
        "Genera exactamente {count} variaciones de guion de YouTube en español para un video de 1 minuto, tomando como base el siguiente guion actual.\n\
         Guion actual:\n\
         Título: {base_title}\n\
         Hook: {base_hook}\n\
         Desarrollo: {base_development}\n\
         Cortes / B-roll: {base_cuts}\n\
         Restricciones:\n\
         - Ritmo objetivo: {target} PPM (palabras por minuto). Para 1 minuto, Hook + Desarrollo deben tener entre {word_min} y {word_max} palabras habladas.\n\
         - Extensión OBLIGATORIA: Hook + Desarrollo deben tener al menos {min_chars} caracteres contando espacios (ideal entre {min_chars} y {max_chars}).\n\
         - Cada variación debe proponer un enfoque distinto y concreto, manteniendo el tema del guion actual.\n\
         - Incluye Cortes / B-roll con marcas de tiempo como [00:00], [00:12], [00:30].\n\
         Devuelve ÚNICAMENTE un objeto JSON válido (sin markdown, sin explicación) con esta estructura exacta:\n\
         {{\"variations\":[{{\"label\":\"...\",\"hook\":\"...\",\"development\":\"...\",\"cuts_broll\":\"...\"}}]}}\n\
         Reglas:\n\
         - REGLA OBLIGATORIA: cada variación DEBE superar {min_chars} caracteres en Hook + Desarrollo. Si te quedas corto, amplía el Desarrollo con más pasos, ejemplos concretos, datos y un cierre claro. NO devuelvas Hook + Desarrollo por debajo de {min_chars} caracteres.\n\
         - No agregues campos extra ni texto fuera del JSON.\n\
         - Escribe todo en español y sin relleno."
    );

    let mut best_items: Option<(Vec<ScriptVariation>, usize)> = None;
    let mut provider = String::new();
    let mut last_min = 0usize;

    for attempt in 0..2 {
        let attempt_prompt = if attempt == 0 {
            user_prompt.clone()
        } else {
            format!(
                "{user_prompt}\n\nCORRECCIÓN OBLIGATORIA (intento {}/2): La respuesta anterior quedó por debajo del mínimo (la variación más corta tuvo {last_min} caracteres). Regenera las {count} variaciones completas y asegúrate de que cada Hook + Desarrollo tenga al menos {} caracteres contando espacios. Amplía el Desarrollo con más detalles concretos, ejemplos y cierre. Mantén exactamente el JSON solicitado.",
                attempt + 1,
                min_chars.saturating_add(100)
            )
        };

        let call_result = call_ai_json(api_key, system_prompt, &attempt_prompt).await;
        let (raw_text, prov) = match call_result {
            Ok(value) => value,
            Err(err) => {
                if attempt == 0 {
                    return Err(err);
                }
                break;
            }
        };
        provider = prov;

        let slice = match extract_json_object(&raw_text) {
            Some(slice) => slice,
            None => {
                if attempt == 0 {
                    return Err(
                        "La respuesta de Gemini no contiene un objeto JSON válido.".to_string()
                    );
                }
                break;
            }
        };
        let parsed: GeneratedScriptsJson = match serde_json::from_str(slice) {
            Ok(parsed) => parsed,
            Err(e) => {
                if attempt == 0 {
                    return Err(format!(
                        "No se pudo parsear el JSON de guiones devuelto por Gemini: {e}"
                    ));
                }
                break;
            }
        };

        let items: Vec<ScriptVariation> = parsed
            .variations
            .into_iter()
            .take(count)
            .filter(|i| !i.hook.trim().is_empty() || !i.development.trim().is_empty())
            .enumerate()
            .map(|(idx, i)| ScriptVariation {
                label: i
                    .label
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("Opción {}", idx + 1)),
                hook: i.hook.trim().to_string(),
                development: i.development.trim().to_string(),
                cuts_broll: i.cuts_broll.trim().to_string(),
            })
            .collect();

        if items.is_empty() {
            if attempt == 0 {
                return Err("Gemini no devolvió ninguna variación utilizable.".to_string());
            }
            break;
        }

        let min_achieved = items
            .iter()
            .map(|v| script_spoken_chars(&v.hook, &v.development))
            .min()
            .unwrap_or(0);
        last_min = min_achieved;
        let is_better = best_items
            .as_ref()
            .map(|(_, prev)| min_achieved > *prev)
            .unwrap_or(true);
        if is_better {
            best_items = Some((items, min_achieved));
        }

        if min_achieved >= min_chars as usize {
            break;
        }
    }

    let (items, _) =
        best_items.ok_or_else(|| "Gemini no devolvió ninguna variación utilizable.".to_string())?;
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
        (
            TitleAngle::Curiosidad,
            curiosidad_opts[idx % curiosidad_opts.len()].clone(),
        ),
        (
            TitleAngle::Directo,
            directo_opts[(idx + 1) % directo_opts.len()].clone(),
        ),
        (
            TitleAngle::Contraste,
            contraste_opts[(idx + 2) % contraste_opts.len()].clone(),
        ),
        (
            TitleAngle::Tutorial,
            tutorial_opts[(idx + 3) % tutorial_opts.len()].clone(),
        ),
    ]
}

/// Variantes locales de respaldo para Ideas cuando no hay clave de IA configurada.
pub fn generate_ideas_fallback(niche: &str, count: usize) -> Vec<(String, String)> {
    let templates = [
        (
            format!("3 errores invisibles en {niche} que frenan tu crecimiento"),
            format!(
                "Análisis directo de los fallos más comunes en {niche} y cómo corregirlos hoy."
            ),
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

/// Variantes locales de respaldo para Guiones cuando no hay clave de IA configurada.
pub fn generate_scripts_fallback(
    title: &str,
    hook: &str,
    development: &str,
    cuts_broll: &str,
    target_ppm: u32,
    min_chars: u32,
    count: usize,
) -> Vec<ScriptVariation> {
    let topic = if title.trim().is_empty() {
        "tu idea"
    } else {
        title.trim()
    };
    let base_hook = if hook.trim().is_empty() {
        format!("¿Y si {topic} se pudiera resolver en 60 segundos?")
    } else {
        hook.trim().to_string()
    };
    let base_development = if development.trim().is_empty() {
        format!("Explica el punto clave de {topic} con un ejemplo práctico y un cierre claro para el espectador.")
    } else {
        development.trim().to_string()
    };
    let base_cuts = if cuts_broll.trim().is_empty() {
        "[00:00] Plano inicial\n[00:15] Apoyo visual del punto clave\n[00:45] Cierre en pantalla"
            .to_string()
    } else {
        cuts_broll.trim().to_string()
    };
    let _ = (target_ppm, min_chars);

    let mut items = vec![
        ScriptVariation {
            label: "Opción 1 · Directa".to_string(),
            hook: base_hook.clone(),
            development: base_development.clone(),
            cuts_broll: base_cuts.clone(),
        },
        ScriptVariation {
            label: "Opción 2 · Problema y solución".to_string(),
            hook: format!("Si {topic} no te está funcionando, el problema no es el esfuerzo: es el orden de los pasos."),
            development: base_development.clone(),
            cuts_broll: base_cuts.clone(),
        },
        ScriptVariation {
            label: "Opción 3 · Demostración rápida".to_string(),
            hook: format!("Mira cómo cambia {topic} en menos de un minuto con este ajuste concreto."),
            development: base_development,
            cuts_broll: base_cuts,
        },
    ];
    items.truncate(count.clamp(1, 3));
    items
}

async fn call_ai_text(
    api_key: &str,
    system_prompt: &str,
    contents: serde_json::Value,
) -> Result<(String, String), String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("No hay API Key de Gemini configurada.".to_string());
    }
    let model = gemini_model();
    let url =
        format!("https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent");
    let client = http_client()?;
    let body = serde_json::json!({
        "system_instruction": {
            "parts": [{ "text": system_prompt }]
        },
        "contents": contents,
        "generationConfig": {
            "temperature": 0.5,
            "maxOutputTokens": 4096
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
    let parts = json
        .pointer("/candidates/0/content/parts")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Gemini no devolvió texto en la respuesta.".to_string())?;
    let mut text = String::new();
    for part in parts {
        if part
            .get("thought")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(chunk) = part.get("text").and_then(|v| v.as_str()) {
            text.push_str(chunk);
        }
    }
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Err("Gemini no devolvió texto en la respuesta.".to_string());
    }
    let finish_reason = json
        .pointer("/candidates/0/finishReason")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if finish_reason == "MAX_TOKENS" {
        tracing::warn!("Gemini agotó maxOutputTokens al responder el chat");
    }
    Ok((trimmed, format!("Gemini ({model})")))
}

pub async fn support_chat_with_ai(
    api_key: &str,
    messages: &[SupportChatMessage],
) -> Result<(String, String), String> {
    let system_prompt = "Eres el asistente de ayuda de Orbit Creative, una app local-first de escritorio en español para planificar videos de YouTube. Explica cómo usar la app y cómo configurar las API de YouTube Data API v3 y Gemini. Responde en español, breve, claro y directo. No inventes funciones; si no sabes algo, dilo. No tienes acceso a la base de datos ni puedes modificarla. No incluyas bloques de código largos.";

    let valid: Vec<&SupportChatMessage> = messages
        .iter()
        .filter(|m| !m.content.trim().is_empty() && (m.role == "user" || m.role == "assistant"))
        .collect();
    let start = valid.len().saturating_sub(12);
    let contents: Vec<serde_json::Value> = valid[start..]
        .iter()
        .map(|m| {
            let role = if m.role == "assistant" {
                "model"
            } else {
                "user"
            };
            let text: String = m.content.trim().chars().take(2500).collect();
            serde_json::json!({
                "role": role,
                "parts": [{ "text": text }]
            })
        })
        .collect();

    if contents.is_empty() {
        return Err("No hay mensajes para responder.".to_string());
    }
    let (reply, provider) =
        call_ai_text(api_key, system_prompt, serde_json::Value::Array(contents)).await?;
    if reply.trim().is_empty() {
        return Err("Gemini no devolvió texto en la respuesta.".to_string());
    }
    Ok((reply, provider))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ApiSupportTopic {
    Gemini,
    YouTube,
    Both,
}

const GEMINI_API_GUIDE: &str = "\
Para conseguir tu clave de **Gemini** con **Google AI Studio**:\n\
\n\
1. Entra a **Google AI Studio** (`aistudio.google.com`) con tu cuenta de Google.\n\
2. Haz clic en el **botón con forma de llave (`Get API key`)** en la parte inferior del menú lateral izquierdo.\n\
3. Haz clic en **«Create API key»**, selecciona un proyecto nuevo o existente y copia la clave generada.\n\
4. En Orbit Creative, abre **«Configurar API»** (en la parte inferior del menú lateral izquierdo), pega tu clave de Gemini, pulsa **«Guardar»** y luego **«Probar conexión»**.\n\
\n\
Sin clave de Gemini, la app usa respuestas locales de respaldo para las funciones de IA.";

const YOUTUBE_API_GUIDE: &str = "\
Para conseguir tu **YouTube Data API v3 Key** con **Google Cloud Console**:\n\
\n\
1. Entra a **Google Cloud Console** (`console.cloud.google.com`).\n\
2. Crea un proyecto nuevo o selecciona uno existente.\n\
3. Ve a **«Bibliotecas»** (Library), busca **«YouTube Data API v3»** y actívala.\n\
4. Ve a **«Credenciales»** (Credentials) y haz clic en **«Crear credenciales» > «Clave de API»** (API Key).\n\
5. Copia esa clave y pégala junto a tu `@handle` en **«Configurar API»** dentro de Orbit Creative, luego pulsa **«Guardar»** y **«Probar conexión»**.";

const YOUTUBE_API_HINT: &str = "Si también necesitas la clave de **YouTube Data API v3**, escríbeme «¿y la de YouTube?» y te muestro sus pasos.";

const API_SECURITY_NOTE: &str = "**Seguridad:** tus claves se guardan localmente en SQLite (se muestran enmascaradas en la interfaz) y nunca salen de tu equipo salvo hacia los servidores oficiales de Google.";

fn normalize_support_text(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

fn contains_any_support_term(haystack: &str, terms: &[&str]) -> bool {
    terms.iter().any(|term| haystack.contains(term))
}

fn contains_support_word(haystack: &str, word: &str) -> bool {
    haystack.match_indices(word).any(|(idx, _)| {
        let before = haystack[..idx]
            .chars()
            .next_back()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        let after = haystack[idx + word.len()..]
            .chars()
            .next()
            .map(|c| !c.is_alphanumeric())
            .unwrap_or(true);
        before && after
    })
}

fn has_api_signal(q: &str) -> bool {
    contains_support_word(q, "api")
        || contains_support_word(q, "apis")
        || contains_support_word(q, "key")
        || contains_any_support_term(
            q,
            &[
                "api key",
                "apikey",
                "clave",
                "claves",
                "credencial",
                "credenciales",
                "token",
                "configurar api",
                "configurar la api",
                "configurar las apis",
                "no tengo api",
                "obtener key",
                "crear clave",
                "crear la clave",
                "obtener la clave",
                "conseguir la clave",
                "conseguir key",
                "como funciona la ia",
            ],
        )
}

fn detect_explicit_api_topic(q: &str) -> Option<ApiSupportTopic> {
    let mentions_youtube = q.contains("youtube");
    let mentions_gemini = q.contains("gemini")
        || q.contains("google ai studio")
        || q.contains("ai studio")
        || q.contains("como funciona la ia");
    let mentions_cloud = q.contains("google cloud");
    let channel_context = contains_any_support_term(
        q,
        &["canal", "estadisticas", "estadistica", "stats", "metricas"],
    );
    let wants_youtube =
        mentions_youtube || mentions_cloud || (has_api_signal(q) && channel_context);
    let wants_gemini = mentions_gemini;
    match (wants_gemini, wants_youtube) {
        (true, true) => Some(ApiSupportTopic::Both),
        (false, true) => Some(ApiSupportTopic::YouTube),
        (true, false) => Some(ApiSupportTopic::Gemini),
        (false, false) => None,
    }
}

fn is_api_followup(q: &str) -> bool {
    contains_any_support_term(
        q,
        &[
            "como la configuro",
            "como lo configuro",
            "como se configura",
            "como se saca",
            "como la saco",
            "como lo saco",
            "como la consigo",
            "como lo consigo",
            "como obtenerla",
            "como obtenerlo",
            "como se obtiene",
            "donde la consigo",
            "donde la saco",
            "donde saco",
            "de donde saco",
            "y la de ",
            "y la clave",
        ],
    )
}

fn detect_guide_topic(q: &str) -> Option<ApiSupportTopic> {
    let mentions_gemini = q.contains("google ai studio") || q.contains("aistudio.google.com");
    let mentions_youtube =
        q.contains("google cloud console") || q.contains("console.cloud.google.com");
    match (mentions_gemini, mentions_youtube) {
        (true, true) => Some(ApiSupportTopic::Both),
        (false, true) => Some(ApiSupportTopic::YouTube),
        (true, false) => Some(ApiSupportTopic::Gemini),
        (false, false) => None,
    }
}

fn previous_api_topic(history: &[SupportChatMessage]) -> Option<ApiSupportTopic> {
    // El último mensaje del historial es la pregunta actual; miramos los dos anteriores.
    for message in history.iter().rev().skip(1).take(2) {
        let normalized = normalize_support_text(message.content.trim());
        if normalized.is_empty() {
            continue;
        }
        if message.role == "assistant" {
            if let Some(topic) = detect_guide_topic(&normalized) {
                return Some(topic);
            }
        } else {
            if let Some(topic) = detect_explicit_api_topic(&normalized) {
                return Some(topic);
            }
            if has_api_signal(&normalized) || is_api_followup(&normalized) {
                return Some(ApiSupportTopic::Gemini);
            }
        }
    }
    None
}

fn api_support_guide(topic: ApiSupportTopic) -> String {
    match topic {
        ApiSupportTopic::Gemini => {
            format!("{GEMINI_API_GUIDE}\n\n{YOUTUBE_API_HINT}\n\n{API_SECURITY_NOTE}")
        }
        ApiSupportTopic::YouTube => format!("{YOUTUBE_API_GUIDE}\n\n{API_SECURITY_NOTE}"),
        ApiSupportTopic::Both => {
            format!("{GEMINI_API_GUIDE}\n\n{YOUTUBE_API_GUIDE}\n\n{API_SECURITY_NOTE}")
        }
    }
}

/// Respuestas locales de respaldo para el chat de Ayuda cuando no hay IA disponible.
pub fn support_chat_fallback(question: &str, history: &[SupportChatMessage]) -> String {
    let q = question.to_lowercase();
    let nq = normalize_support_text(&q);
    let has = |words: &[&str]| words.iter().any(|w| q.contains(w));

    let api_topic = if let Some(topic) = detect_explicit_api_topic(&nq) {
        Some(topic)
    } else if has_api_signal(&nq) || is_api_followup(&nq) {
        previous_api_topic(history).or(Some(ApiSupportTopic::Gemini))
    } else {
        None
    };

    if let Some(topic) = api_topic {
        return api_support_guide(topic);
    }

    if has(&["guion", "guiones", "hook", "ppm", "b-roll", "broll"]) {
        "En «Guiones» organizas cada video en Título, Hook, Desarrollo y Cortes/B-roll. El ritmo se mide en PPM (palabras por minuto) y puedes guardar con el botón Guardar o con Ctrl+S. El apartado de IA genera variaciones para 1 minuto respetando tu PPM y el mínimo de caracteres; «Usar en este guion» carga la variación sin sustituir tu historial.".to_string()
    } else if has(&["banco de ideas", "idea", "ideas"]) {
        "En «Banco de ideas» puedes crear ideas con título, descripción, categoría y etiquetas, filtrarlas por Activas, En producción o Archivadas, generar ideas con IA y enviar una idea a Planificación. Las ideas se guardan en tu base local.".to_string()
    } else if has(&["título", "titulos", "títulos", "ángulo", "angulo"]) {
        "En «Generador de títulos» puedes crear títulos agrupados en cuatro ángulos: Curiosidad, Directo, Contraste y Tutorial. Puedes marcar favoritos, eliminar los que no uses y generar propuestas con Gemini según tu tema.".to_string()
    } else if has(&[
        "planificación",
        "planificacion",
        "kanban",
        "etapa",
        "etapas",
    ]) {
        "En «Planificación» ves tus videos como tablero por etapas: Idea, Guion, Grabación, Edición, Programado y Publicado. Puedes actualizar prioridad, fecha, duración objetivo y enlaces de YouTube o Drive.".to_string()
    } else if has(&["publicación", "publicacion", "checklist", "checklists"]) {
        "En «Publicaciones» llevas un checklist por video: título SEO, miniatura, descripción y etiquetas, tarjetas y pantalla final, y programación. Sirve para no olvidar pasos antes de publicar.".to_string()
    } else if has(&[
        "estadística",
        "estadistica",
        "estadísticas",
        "kpi",
        "sincronizar",
        "canal",
        "videos",
    ]) {
        "En «Estadísticas» sincronizas los datos públicos de tu canal con YouTube Data API v3 y ves suscriptores, vistas totales, cantidad de videos y videos recientes. El CTR y la retención media suelen aparecer como «—» porque la API pública no los entrega; puedes registrarlos manualmente en «Registro de stats».".to_string()
    } else if has(&[
        "registro",
        "snapshot",
        "snapshots",
        "exportar",
        "importar",
        "csv",
        "json",
    ]) {
        "En «Registro de stats» guardas snapshots manuales de 24h, 7d o 30d y puedes exportar CSV o JSON. La importación JSON restaura ideas y snapshots. Para una copia completa, guarda también tu archivo cortes.db o usa los respaldos de la app.".to_string()
    } else if has(&[
        "dato",
        "datos",
        "sqlite",
        "guardado",
        "respaldo",
        "backup",
        "cortes.db",
    ]) {
        "Orbit Creative funciona en local: tus datos viven en SQLite (data/cortes.db en desarrollo o ~/.local/share/orbit-creative/cortes.db en la app empaquetada). Tus claves se guardan en esa base local con permisos restringidos y se muestran enmascaradas. Puedes respaldar copiando cortes.db o exportando desde la app.".to_string()
    } else if has(&["atajo", "guardar", "ctrl"]) {
        "Puedes guardar el guion con el botón Guardar o con Ctrl+S. Si tienes cambios sin guardar o variaciones generadas, la app te avisa antes de cambiar de pestaña o cerrar la ventana.".to_string()
    } else if has(&["cuota", "límite", "limite", "error", "cooldown", "espera"]) {
        "Si Gemini o YouTube fallan por cuota, red o clave inválida, la app muestra un aviso y no se bloquea. En IA hay una espera breve entre llamadas para cuidar tu cuota; sin clave de Gemini se usan respuestas locales de respaldo.".to_string()
    } else {
        "Puedo ayudarte con cómo usar Orbit Creative y cómo configurar las APIs. Pregúntame por Banco de ideas, Planificación, Títulos, Guiones, Publicaciones, Estadísticas, Registro de stats, datos locales o por Configurar API.".to_string()
    }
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
        return Err(format!(
            "YouTube Data API respondió HTTP {status}: {snippet}"
        ));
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
        return Err(format!(
            "YouTube channels respondió HTTP {status}: {snippet}"
        ));
    }

    let ch_json: serde_json::Value = ch_resp
        .json()
        .await
        .map_err(|e| format!("Error leyendo JSON de channels: {e}"))?;
    let uploads_id = ch_json
        .pointer("/items/0/contentDetails/relatedPlaylists/uploads")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("No se encontró la playlist de uploads para @{clean_handle}."))?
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

    match client.get(&url).header("x-goog-api-key", key).send().await {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> SupportChatMessage {
        SupportChatMessage {
            role: role.to_string(),
            content: content.to_string(),
        }
    }

    #[test]
    fn gemini_guide_mentions_google_ai_studio() {
        let reply = support_chat_fallback("¿cómo consigo la clave de Gemini?", &[]);
        assert!(reply.contains("Google AI Studio"));
        assert!(reply.contains("aistudio.google.com"));
        assert!(reply.contains("Create API key"));
        assert!(reply.contains("**Seguridad:**"));
        assert_eq!(reply.matches("**").count() % 2, 0);
    }

    #[test]
    fn youtube_guide_mentions_google_cloud_console() {
        let reply = support_chat_fallback("¿dónde saco la YouTube Data API key?", &[]);
        assert!(reply.contains("Google Cloud Console"));
        assert!(reply.contains("console.cloud.google.com"));
        assert!(reply.contains("YouTube Data API v3"));
        assert!(reply.contains("@handle"));
        assert!(reply.contains("**Seguridad:**"));
    }

    #[test]
    fn general_api_guide_includes_youtube_hint() {
        let reply = support_chat_fallback("configurar api", &[]);
        assert!(reply.contains("Google AI Studio"));
        assert!(reply.contains("¿y la de YouTube?"));
    }

    #[test]
    fn followup_uses_previous_gemini_topic() {
        let first = support_chat_fallback("gemini", &[]);
        let history = vec![
            msg("user", "gemini"),
            msg("assistant", &first),
            msg("user", "¿cómo la configuro?"),
        ];
        let reply = support_chat_fallback("¿cómo la configuro?", &history);
        assert!(reply.contains("Google AI Studio"));
        assert!(!reply.contains("Google Cloud Console"));
    }

    #[test]
    fn followup_uses_previous_youtube_topic() {
        let first = support_chat_fallback("youtube", &[]);
        let history = vec![
            msg("user", "youtube"),
            msg("assistant", &first),
            msg("user", "¿dónde la consigo?"),
        ];
        let reply = support_chat_fallback("¿dónde la consigo?", &history);
        assert!(reply.contains("Google Cloud Console"));
        assert!(!reply.contains("Google AI Studio"));
    }

    #[test]
    fn unrelated_question_keeps_generic_help() {
        let reply = support_chat_fallback("¿cómo funcionan los guiones?", &[]);
        assert!(reply.contains("En «Guiones»"));
    }
}
