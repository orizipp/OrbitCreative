use gloo_net::http::Request;
use serde::de::DeserializeOwned;
use serde::Serialize;
use shared::*;

const API_BASE: &str = "/api";

async fn extract_error(resp: gloo_net::http::Response) -> String {
    let status = resp.status();
    if let Ok(json) = resp.json::<serde_json::Value>().await {
        if let Some(msg) = json.get("error").and_then(|v| v.as_str()) {
            return msg.to_string();
        }
    }
    format!("HTTP {status}")
}

async fn get_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let url = format!("{API_BASE}{path}");
    let resp = Request::get(&url)
        .send()
        .await
        .map_err(|e| format!("Error de red: {e}"))?;
    if !resp.ok() {
        return Err(extract_error(resp).await);
    }
    resp.json::<T>()
        .await
        .map_err(|e| format!("Error JSON: {e}"))
}

async fn post_json<B: Serialize, T: DeserializeOwned>(path: &str, body: &B) -> Result<T, String> {
    let url = format!("{API_BASE}{path}");
    let resp = Request::post(&url)
        .json(body)
        .map_err(|e| format!("Error serializando: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Error de red: {e}"))?;
    if !resp.ok() {
        return Err(extract_error(resp).await);
    }
    resp.json::<T>()
        .await
        .map_err(|e| format!("Error JSON: {e}"))
}

async fn put_json<B: Serialize, T: DeserializeOwned>(path: &str, body: &B) -> Result<T, String> {
    let url = format!("{API_BASE}{path}");
    let resp = Request::put(&url)
        .json(body)
        .map_err(|e| format!("Error serializando: {e}"))?
        .send()
        .await
        .map_err(|e| format!("Error de red: {e}"))?;
    if !resp.ok() {
        return Err(extract_error(resp).await);
    }
    resp.json::<T>()
        .await
        .map_err(|e| format!("Error JSON: {e}"))
}

async fn delete_req(path: &str) -> Result<(), String> {
    let url = format!("{API_BASE}{path}");
    let resp = Request::delete(&url)
        .send()
        .await
        .map_err(|e| format!("Error de red: {e}"))?;
    if !resp.ok() {
        return Err(format!("HTTP {}", resp.status()));
    }
    Ok(())
}

pub fn export_json_url() -> String {
    format!("{API_BASE}/export/json")
}

pub fn export_csv_url() -> String {
    format!("{API_BASE}/export/csv")
}

// Ideas
pub async fn fetch_ideas() -> Result<Vec<Idea>, String> {
    get_json("/ideas").await
}
pub async fn create_idea(req: &CreateIdeaRequest) -> Result<Idea, String> {
    post_json("/ideas", req).await
}
pub async fn update_idea(id: &str, req: &UpdateIdeaRequest) -> Result<Idea, String> {
    put_json(&format!("/ideas/{id}"), req).await
}
pub async fn delete_idea(id: &str) -> Result<(), String> {
    delete_req(&format!("/ideas/{id}")).await
}
pub async fn generate_ideas(req: &GenerateIdeasRequest) -> Result<GenerateIdeasResponse, String> {
    post_json("/ideas/generate", req).await
}

// Videos
pub async fn fetch_videos() -> Result<Vec<VideoItem>, String> {
    get_json("/videos").await
}
pub async fn create_video(req: &CreateVideoRequest) -> Result<VideoItem, String> {
    post_json("/videos", req).await
}
pub async fn update_video(id: &str, req: &UpdateVideoRequest) -> Result<VideoItem, String> {
    put_json(&format!("/videos/{id}"), req).await
}
pub async fn delete_video(id: &str) -> Result<(), String> {
    delete_req(&format!("/videos/{id}")).await
}

// Titles
pub async fn fetch_titles() -> Result<Vec<TitleCandidate>, String> {
    get_json("/titles").await
}
pub async fn generate_titles(
    req: &GenerateTitlesRequest,
) -> Result<GenerateTitlesResponse, String> {
    post_json("/titles/generate", req).await
}
pub async fn update_title(id: &str, req: &UpdateTitleRequest) -> Result<TitleCandidate, String> {
    put_json(&format!("/titles/{id}"), req).await
}
pub async fn delete_title(id: &str) -> Result<(), String> {
    delete_req(&format!("/titles/{id}")).await
}

// Scripts
pub async fn fetch_scripts() -> Result<Vec<ScriptDoc>, String> {
    get_json("/scripts").await
}
pub async fn create_script(req: &CreateScriptRequest) -> Result<ScriptDoc, String> {
    post_json("/scripts", req).await
}
pub async fn update_script(id: &str, req: &UpdateScriptRequest) -> Result<ScriptDoc, String> {
    put_json(&format!("/scripts/{id}"), req).await
}
pub async fn delete_script(id: &str) -> Result<(), String> {
    delete_req(&format!("/scripts/{id}")).await
}

// Checklists
pub async fn fetch_checklists() -> Result<Vec<PublishChecklist>, String> {
    get_json("/checklists").await
}
pub async fn create_checklist(req: &CreateChecklistRequest) -> Result<PublishChecklist, String> {
    post_json("/checklists", req).await
}
pub async fn update_checklist(
    id: &str,
    req: &UpdateChecklistRequest,
) -> Result<PublishChecklist, String> {
    put_json(&format!("/checklists/{id}"), req).await
}
pub async fn delete_checklist(id: &str) -> Result<(), String> {
    delete_req(&format!("/checklists/{id}")).await
}

// Snapshots & KPIs
pub async fn fetch_snapshots() -> Result<Vec<StatSnapshot>, String> {
    get_json("/snapshots").await
}
pub async fn create_snapshot(req: &CreateSnapshotRequest) -> Result<StatSnapshot, String> {
    post_json("/snapshots", req).await
}
pub async fn delete_snapshot(id: &str) -> Result<(), String> {
    delete_req(&format!("/snapshots/{id}")).await
}
pub async fn fetch_kpis() -> Result<ChannelKpis, String> {
    get_json("/kpis").await
}
pub async fn sync_youtube() -> Result<SyncResponse, String> {
    post_json("/youtube/sync", &serde_json::json!({})).await
}

// Settings
pub async fn fetch_settings() -> Result<AppSettings, String> {
    get_json("/settings").await
}
pub async fn update_settings(req: &UpdateAppSettingsRequest) -> Result<AppSettings, String> {
    put_json("/settings", req).await
}
pub async fn test_settings(req: &TestSettingsRequest) -> Result<TestSettingsResponse, String> {
    post_json("/settings/test", req).await
}

// Import
pub async fn import_json_raw(value: &serde_json::Value) -> Result<ImportResponse, String> {
    post_json("/import/json", value).await
}

/// Lee un borrador local opcional desde `localStorage` (clave aislada por vista).
pub fn load_draft(key: &str) -> Option<String> {
    web_sys::window()?
        .local_storage()
        .ok()??
        .get_item(key)
        .ok()?
}

/// Guarda un borrador local en `localStorage` para no perder lo escrito si se cierra la app.
pub fn save_draft(key: &str, value: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        if value.trim().is_empty() {
            let _ = storage.remove_item(key);
        } else {
            let _ = storage.set_item(key, value);
        }
    }
}

/// Elimina el borrador local de `localStorage` tras guardar o generar con éxito.
pub fn clear_draft(key: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.remove_item(key);
    }
}

/// Descarga un archivo de texto (por ejemplo `.md`) desde el cliente Wasm sin JS externo.
pub fn download_text_file(filename: &str, content: &str, mime: &str) {
    use wasm_bindgen::JsCast;
    let array = wasm_bindgen::JsValue::from(web_sys::js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(content)));
    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&array, &opts) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        if let Ok(el) = doc.create_element("a") {
            if let Ok(a) = el.dyn_into::<web_sys::HtmlAnchorElement>() {
                a.set_href(&url);
                a.set_download(filename);
                a.click();
            }
        }
    }
    let _ = web_sys::Url::revoke_object_url(&url);
}
