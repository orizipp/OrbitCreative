use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::Client;
use serde::Deserialize;
use shared::TitleAngle;

const GEMINI_MODEL: &str = "gemini-2.5-flash";
const OPENAI_MODEL: &str = "gpt-4o-mini";

#[derive(Debug, Deserialize)]
struct GeneratedTitlesJson {
    curiosidad: String,
    directo: String,
    contraste: String,
    tutorial: String,
}

fn build_prompt(topic: &str) -> String {
    format!(
        "Genera exactamente 4 títulos distintos de YouTube en español para el tema: \"{topic}\".\n\
         Debes devolver ÚNICAMENTE un objeto JSON válido (sin markdown, sin explicación) con estas claves exactas:\n\
         {{\"curiosidad\":\"...\",\"directo\":\"...\",\"contraste\":\"...\",\"tutorial\":\"...\"}}\n\
         Reglas:\n\
         - Cada título debe ser natural, atractivo y menor a 72 caracteres.\n\
         - NO uses clichés repetitivos como \"Lo que nadie te cuenta sobre\", \"forma lenta vs forma inteligente\", ni \"el secreto\".\n\
         - Ajusta cada título claramente a su ángulo: curiosidad, directo, contraste, tutorial."
    )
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

fn parse_titles_payload(raw_text: &str) -> Result<Vec<(TitleAngle, String)>, String> {
    let slice = extract_json_object(raw_text)
        .ok_or_else(|| "La respuesta de IA no contiene un objeto JSON válido.".to_string())?;
    let parsed: GeneratedTitlesJson = serde_json::from_str(slice)
        .map_err(|e| format!("No se pudo parsear el JSON devuelto por IA: {e}"))?;

    let items = vec![
        (TitleAngle::Curiosidad, parsed.curiosidad.trim().to_string()),
        (TitleAngle::Directo, parsed.directo.trim().to_string()),
        (TitleAngle::Contraste, parsed.contraste.trim().to_string()),
        (TitleAngle::Tutorial, parsed.tutorial.trim().to_string()),
    ];

    if items.iter().any(|(_, t)| t.is_empty()) {
        return Err("La IA devolvió uno o más títulos vacíos.".to_string());
    }
    Ok(items)
}

/// Llama al proveedor de IA según el formato de la API Key:
/// - `AIza...` -> Google Gemini (`gemini-2.5-flash`)
/// - Otras (ej. `sk-...`) -> OpenAI (`gpt-4o-mini`)
pub async fn generate_titles_with_ai(
    api_key: &str,
    topic: &str,
) -> Result<(Vec<(TitleAngle, String)>, &'static str), String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("No hay API Key de IA configurada.".to_string());
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| format!("No se pudo inicializar el cliente HTTP: {e}"))?;

    let prompt = build_prompt(topic);

    if key.starts_with("AIza") {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{GEMINI_MODEL}:generateContent?key={key}"
        );
        let body = serde_json::json!({
            "contents": [{
                "parts": [{ "text": prompt }]
            }],
            "generationConfig": {
                "temperature": 0.9,
                "responseMimeType": "application/json"
            }
        });

        let resp = client
            .post(&url)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Error conectando con Gemini: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_text = resp.text().await.unwrap_or_default();
            let snippet: String = err_text.chars().take(180).collect();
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

        let titles = parse_titles_payload(text)?;
        Ok((titles, "Gemini (gemini-2.5-flash)"))
    } else {
        let body = serde_json::json!({
            "model": OPENAI_MODEL,
            "temperature": 0.9,
            "response_format": { "type": "json_object" },
            "messages": [
                {
                    "role": "system",
                    "content": "Eres un estratega editorial de YouTube. Respondes solo JSON válido en español."
                },
                {
                    "role": "user",
                    "content": prompt
                }
            ]
        });

        let resp = client
            .post("https://api.openai.com/v1/chat/completions")
            .bearer_auth(key)
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Error conectando con OpenAI: {e}"))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let err_text = resp.text().await.unwrap_or_default();
            let snippet: String = err_text.chars().take(180).collect();
            return Err(format!("OpenAI respondió HTTP {status}: {snippet}"));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| format!("Error leyendo JSON de OpenAI: {e}"))?;
        let text = json
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "OpenAI no devolvió contenido en la respuesta.".to_string())?;

        let titles = parse_titles_payload(text)?;
        Ok((titles, "OpenAI (gpt-4o-mini)"))
    }
}

/// Variantes locales diversas para fallback limpio cuando no hay API Key o la API falla.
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
