use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use shared::{
    CreateScriptRequest, GenerateScriptsRequest, ScriptDoc, ScriptVariation, UpdateScriptRequest,
};

use crate::api;
use crate::icons::{IconDownload, IconSparkle};

pub(crate) const DRAFT_KEY_SCRIPT: &str = "orbit_draft_script";

fn spoken_words_text(hook: &str, development: &str) -> usize {
    hook.split_whitespace().count() + development.split_whitespace().count()
}

fn spoken_chars_text(hook: &str, development: &str) -> usize {
    let h = hook.trim();
    let d = development.trim();
    match (h.is_empty(), d.is_empty()) {
        (true, true) => 0,
        (true, false) => d.chars().count(),
        (false, true) => h.chars().count(),
        (false, false) => h.chars().count() + 1 + d.chars().count(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScriptDraft {
    id: String,
    title: String,
    hook: String,
    development: String,
    cuts_broll: String,
    target_ppm: u32,
}

#[component]
pub fn ScriptsView(notify: Callback<String>, set_leave_guard: WriteSignal<bool>) -> impl IntoView {
    let (scripts, set_scripts) = signal(Vec::<ScriptDoc>::new());
    let (selected_id, set_selected_id) = signal(Option::<String>::None);
    let (title, set_title) = signal(String::new());
    let (hook, set_hook) = signal(String::new());
    let (development, set_development) = signal(String::new());
    let (cuts, set_cuts) = signal(String::new());
    let (ppm, set_ppm) = signal(155u32);
    let (dirty, set_dirty) = signal(false);
    let (min_chars, set_min_chars) = signal(850u32);
    let (ai_variations, set_ai_variations) = signal(Vec::<ScriptVariation>::new());
    let (ai_source, set_ai_source) = signal(Option::<(String, String)>::None);
    let (ai_generating, set_ai_generating) = signal(false);
    let (ai_cooldown, set_ai_cooldown) = signal(0u32);
    let (ai_calls_today, set_ai_calls_today) = signal(0u64);

    let guard_active = move || dirty.get() || !ai_variations.get().is_empty();
    Effect::new(move |_| {
        set_leave_guard.set(guard_active());
    });

    let persist_draft = move || {
        let Some(id) = selected_id.get_untracked() else {
            return;
        };
        let draft = ScriptDraft {
            id,
            title: title.get_untracked(),
            hook: hook.get_untracked(),
            development: development.get_untracked(),
            cuts_broll: cuts.get_untracked(),
            target_ppm: ppm.get_untracked(),
        };
        if let Ok(json) = serde_json::to_string(&draft) {
            api::save_draft(DRAFT_KEY_SCRIPT, &json);
        }
    };

    let mark_dirty = move || {
        set_dirty.set(true);
        persist_draft();
    };

    let apply_doc = move |doc: &ScriptDoc| {
        set_selected_id.set(Some(doc.id.clone()));
        set_title.set(doc.title.clone());
        set_hook.set(doc.hook.clone());
        set_development.set(doc.development.clone());
        set_cuts.set(doc.cuts_broll.clone());
        set_ppm.set(doc.target_ppm);
        set_dirty.set(false);
    };

    let reload = move |keep_current: bool| {
        spawn_local(async move {
            match api::fetch_scripts().await {
                Ok(list) => {
                    if !keep_current {
                        let restored = api::load_draft(DRAFT_KEY_SCRIPT)
                            .and_then(|raw| serde_json::from_str::<ScriptDraft>(&raw).ok());
                        if let Some(first) = list.first() {
                            if let Some(draft) = restored {
                                if list.iter().any(|s| s.id == draft.id) {
                                    set_selected_id.set(Some(draft.id));
                                    set_title.set(draft.title);
                                    set_hook.set(draft.hook);
                                    set_development.set(draft.development);
                                    set_cuts.set(draft.cuts_broll);
                                    set_ppm.set(draft.target_ppm);
                                    set_dirty.set(true);
                                    set_scripts.set(list);
                                    return;
                                }
                            }
                            apply_doc(first);
                        }
                    }
                    set_scripts.set(list);
                }
                Err(e) => notify.run(format!("Error cargando guiones: {e}")),
            }
            if let Ok(usage) = api::fetch_ai_usage().await {
                set_ai_calls_today.set(usage.count);
            }
        });
    };

    Effect::new(move |_| reload(false));

    let word_count = move || {
        hook.get().split_whitespace().count()
            + development.get().split_whitespace().count()
            + cuts.get().split_whitespace().count()
    };

    let spoken_words = move || {
        hook.get().split_whitespace().count() + development.get().split_whitespace().count()
    };

    let est_minutes = move || {
        let p = ppm.get().max(80) as f32;
        spoken_words() as f32 / p
    };

    let create_new = move |_| {
        let req = CreateScriptRequest {
            title: "Nuevo guion".to_string(),
            hook: "Escribe el hook inicial aquí...".to_string(),
            development: "Puntos principales del desarrollo...".to_string(),
            cuts_broll: "[00:00] Plano inicial".to_string(),
            target_ppm: Some(155),
            ..Default::default()
        };
        spawn_local(async move {
            match api::create_script(&req).await {
                Ok(doc) => {
                    api::clear_draft(DRAFT_KEY_SCRIPT);
                    apply_doc(&doc);
                    reload(true);
                    notify.run("Nuevo guion creado.".to_string());
                }
                Err(e) => notify.run(format!("Error: {e}")),
            }
        });
    };

    let do_save = move || {
        let Some(id) = selected_id.get_untracked() else {
            return;
        };
        let req = UpdateScriptRequest {
            title: Some(title.get_untracked()),
            hook: Some(hook.get_untracked()),
            development: Some(development.get_untracked()),
            cuts_broll: Some(cuts.get_untracked()),
            target_ppm: Some(ppm.get_untracked().max(80)),
        };
        spawn_local(async move {
            match api::update_script(&id, &req).await {
                Ok(_) => {
                    api::clear_draft(DRAFT_KEY_SCRIPT);
                    set_dirty.set(false);
                    reload(true);
                    notify.run("Guion guardado en SQLite.".to_string());
                }
                Err(e) => notify.run(format!("Error guardando guion: {e}")),
            }
        });
    };

    let save_current = move |_| {
        do_save();
    };

    let on_keydown = move |ev: leptos::ev::KeyboardEvent| {
        if (ev.ctrl_key() || ev.meta_key()) && ev.key().eq_ignore_ascii_case("s") {
            ev.prevent_default();
            do_save();
        }
    };

    let delete_current = move |_| {
        let Some(id) = selected_id.get() else { return };
        spawn_local(async move {
            match api::delete_script(&id).await {
                Ok(_) => {
                    api::clear_draft(DRAFT_KEY_SCRIPT);
                    set_selected_id.set(None);
                    set_dirty.set(false);
                    reload(false);
                    notify.run("Guion eliminado.".to_string());
                }
                Err(e) => notify.run(format!("Error eliminando guion: {e}")),
            }
        });
    };

    let generate_ai = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if ai_generating.get() || ai_cooldown.get() > 0 {
            return;
        }
        set_ai_generating.set(true);
        let req = GenerateScriptsRequest {
            title: title.get(),
            hook: hook.get(),
            development: development.get(),
            cuts_broll: cuts.get(),
            target_ppm: Some(ppm.get().max(80)),
            min_chars: Some(min_chars.get().clamp(200, 4000)),
            count: Some(3),
        };
        spawn_local(async move {
            match api::generate_scripts(&req).await {
                Ok(res) => {
                    set_ai_calls_today.set(res.ai_calls_today);
                    set_ai_variations.set(res.variations);
                    set_ai_source.set(Some((res.source.clone(), res.message.clone())));
                    notify.run(res.message);
                    api::start_countdown(set_ai_cooldown, 15);
                }
                Err(e) => {
                    notify.run(format!("Error generando variaciones: {}", e.message));
                    let wait = e.retry_after.unwrap_or(15);
                    api::start_countdown(set_ai_cooldown, wait);
                    if let Ok(usage) = api::fetch_ai_usage().await {
                        set_ai_calls_today.set(usage.count);
                    }
                }
            }
            set_ai_generating.set(false);
        });
    };

    let export_md = move |_| {
        let doc = ScriptDoc {
            id: selected_id.get().unwrap_or_default(),
            video_id: None,
            title: title.get(),
            hook: hook.get(),
            development: development.get(),
            cuts_broll: cuts.get(),
            target_ppm: ppm.get().max(80),
            updated_at: "exportado".to_string(),
        };
        let filename = format!(
            "{}.md",
            doc.title
                .to_lowercase()
                .replace(' ', "-")
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '.')
                .collect::<String>()
        );
        api::download_text_file(&filename, &doc.to_markdown(), "text/markdown;charset=utf-8");
        notify.run(format!("Exportado {filename}"));
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Organización de guiones"</h1>
                <p class="view-subtitle">"Bloques Hook, Desarrollo y Cortes/B-roll con cálculo de palabras y PPM (Ctrl+S para guardar)."</p>
            </div>
            <div class="toolbar">
                {move || dirty.get().then(|| view! {
                    <span class="badge">"Cambios sin guardar"</span>
                })}
                <button class="btn" on:click=create_new>"+ Nuevo guion"</button>
                <button class="btn btn-danger" on:click=delete_current>"Eliminar"</button>
                <button class="btn" on:click=export_md><IconDownload />" Exportar .md"</button>
                <button class="btn btn-primary" on:click=save_current>"Guardar"</button>
            </div>
        </div>

        <div class="script-layout" on:keydown=on_keydown>
            <div class="script-list">
                {move || scripts.get().into_iter().map(|s| {
                    let s_click = s.clone();
                    let s_id = s.id.clone();
                    view! {
                        <button
                            class=move || if selected_id.get().as_deref() == Some(s_id.as_str()) { "script-item active" } else { "script-item" }
                            on:click=move |_| {
                                api::clear_draft(DRAFT_KEY_SCRIPT);
                                apply_doc(&s_click);
                            }
                        >
                            <strong>{s.title.clone()}</strong>
                            <div class="muted">{format!("{} palabras · {} PPM", s.word_count(), s.target_ppm)}</div>
                        </button>
                    }
                }).collect_view()}
            </div>

            <div class="card">
                <div class="metric-strip">
                    <div class="metric-pill"><strong>{word_count}</strong>" palabras totales"</div>
                    <div class="metric-pill"><strong>{spoken_words}</strong>" habladas"</div>
                    <div class="metric-pill"><strong>{move || format!("{:.1} min", est_minutes())}</strong>" estimados"</div>
                    <div class="metric-pill" style="display:flex;align-items:center;gap:6px">
                        <span>"PPM:"</span>
                        <input
                            class="input"
                            style="width:74px;padding:3px 6px"
                            type="number"
                            min="80"
                            max="260"
                            prop:value=move || ppm.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                    set_ppm.set(v);
                                    mark_dirty();
                                }
                            }
                        />
                    </div>
                </div>

                <div class="field">
                    <label>"Título del guion"</label>
                    <input
                        class="input"
                        type="text"
                        prop:value=title
                        on:input=move |ev| {
                            set_title.set(event_target_value(&ev));
                            mark_dirty();
                        }
                    />
                </div>

                <div class="field">
                    <label>"Hook"</label>
                    <textarea
                        class="textarea"
                        prop:value=hook
                        on:input=move |ev| {
                            set_hook.set(event_target_value(&ev));
                            mark_dirty();
                        }
                    ></textarea>
                </div>

                <div class="field">
                    <label>"Desarrollo"</label>
                    <textarea
                        class="textarea"
                        style="min-height:140px"
                        prop:value=development
                        on:input=move |ev| {
                            set_development.set(event_target_value(&ev));
                            mark_dirty();
                        }
                    ></textarea>
                </div>

                <div class="field">
                    <label>"Cortes / B-roll"</label>
                    <textarea
                        class="textarea"
                        prop:value=cuts
                        on:input=move |ev| {
                            set_cuts.set(event_target_value(&ev));
                            mark_dirty();
                        }
                    ></textarea>
                </div>

                <div class="ai-script-panel">
                    <div class="ai-script-head">
                        <div>
                            <h3 class="card-title">"Variaciones de guion con IA"</h3>
                            <p class="muted">"Toma el guion actual y propone 3 opciones para 1 minuto respetando el ritmo en PPM."</p>
                        </div>
                        <span class="badge">{move || format!("Llamadas IA hoy: {}", ai_calls_today.get())}</span>
                    </div>

                    <form class="ai-script-controls" on:submit=generate_ai>
                        <div class="field" style="width:180px">
                            <label>"Mínimo de caracteres (1 min)"</label>
                            <input
                                class="input"
                                type="number"
                                min="200"
                                max="4000"
                                step="50"
                                prop:value=move || min_chars.get().to_string()
                                on:input=move |ev| {
                                    if let Ok(v) = event_target_value(&ev).parse::<u32>() {
                                        set_min_chars.set(v.clamp(200, 4000));
                                    }
                                }
                            />
                        </div>
                        <div class="field" style="flex:1;min-width:220px">
                            <label>"Objetivo"</label>
                            <div class="metric-pill">
                                {move || format!("~{} palabras habladas ({} PPM) · mínimo {} caracteres", ppm.get().max(80), ppm.get().max(80), min_chars.get())}
                            </div>
                        </div>
                        <button
                            type="submit"
                            class="btn btn-primary"
                            disabled=move || ai_generating.get() || (ai_cooldown.get() > 0)
                        >
                            <IconSparkle />
                            {move || {
                                if ai_generating.get() {
                                    " Generando...".to_string()
                                } else if ai_cooldown.get() > 0 {
                                    format!(" Espera {}s...", ai_cooldown.get())
                                } else {
                                    " Generar 3 variaciones".to_string()
                                }
                            }}
                        </button>
                    </form>

                    {move || ai_source.get().map(|(source, msg)| {
                        let is_ai = source == "ai";
                        let badge_class = if is_ai { "badge badge-accent" } else { "badge" };
                        let badge_label = if is_ai { "Origen: IA" } else { "Origen: Respaldo local" };
                        view! {
                            <div class="origin-notice">
                                <span class=badge_class>{badge_label}</span>
                                <span class="muted">{msg}</span>
                            </div>
                        }
                    })}

                    {move || ai_variations.get().into_iter().map(|variation| {
                        let use_variation = variation.clone();
                        let words = spoken_words_text(&variation.hook, &variation.development);
                        let chars = spoken_chars_text(&variation.hook, &variation.development);
                        let min_chars_now = min_chars.get() as usize;
                        let target_words = ppm.get().max(80) as usize;
                        let meets_chars = chars >= min_chars_now;
                        let meets_words = words >= target_words.saturating_sub(5) && words <= target_words + 5;
                        let words_label = if meets_words {
                            format!("{} palabras (ritmo OK)", words)
                        } else {
                            format!("{} palabras (objetivo ~{})", words, target_words)
                        };
                        let chars_label = if meets_chars {
                            format!("Cumple mínimo: {} car.", chars)
                        } else {
                            format!("Faltan {} car.", min_chars_now.saturating_sub(chars))
                        };
                        let badge_class = if meets_chars && meets_words { "badge badge-ok" } else { "badge" };
                        view! {
                            <div class="ai-script-card">
                                <div class="row-between">
                                    <span class="badge badge-accent">{variation.label.clone()}</span>
                                    <span class=badge_class>{format!("{} · {}", words_label, chars_label)}</span>
                                </div>
                                <div class="field">
                                    <label>"Hook"</label>
                                    <div class="ai-script-block">{variation.hook.clone()}</div>
                                </div>
                                <div class="field">
                                    <label>"Desarrollo"</label>
                                    <div class="ai-script-block">{variation.development.clone()}</div>
                                </div>
                                <div class="field">
                                    <label>"Cortes / B-roll"</label>
                                    <div class="ai-script-block">{variation.cuts_broll.clone()}</div>
                                </div>
                                <div class="row-between">
                                    <span class="muted">{format!("{} palabras · {} caracteres (Hook + Desarrollo)", words, chars)}</span>
                                    <button
                                        type="button"
                                        class="btn btn-sm btn-primary"
                                        on:click=move |_| {
                                            set_hook.set(use_variation.hook.clone());
                                            set_development.set(use_variation.development.clone());
                                            set_cuts.set(use_variation.cuts_broll.clone());
                                            mark_dirty();
                                            notify.run("Variación cargada en el guion. Recuerda guardar.".to_string());
                                        }
                                    >
                                        "Usar en este guion"
                                    </button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            </div>
        </div>
    }
}
