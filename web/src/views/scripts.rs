use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::{Deserialize, Serialize};
use shared::{CreateScriptRequest, ScriptDoc, UpdateScriptRequest};

use crate::api;
use crate::icons::IconDownload;

const DRAFT_KEY_SCRIPT: &str = "orbit_draft_script";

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
pub fn ScriptsView(notify: Callback<String>) -> impl IntoView {
    let (scripts, set_scripts) = signal(Vec::<ScriptDoc>::new());
    let (selected_id, set_selected_id) = signal(Option::<String>::None);
    let (title, set_title) = signal(String::new());
    let (hook, set_hook) = signal(String::new());
    let (development, set_development) = signal(String::new());
    let (cuts, set_cuts) = signal(String::new());
    let (ppm, set_ppm) = signal(155u32);
    let (dirty, set_dirty) = signal(false);

    let persist_draft = move || {
        let Some(id) = selected_id.get_untracked() else { return };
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
        let Some(id) = selected_id.get_untracked() else { return };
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
            </div>
        </div>
    }
}
