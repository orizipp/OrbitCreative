use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{
    CreateIdeaRequest, CreateVideoRequest, GenerateIdeasRequest, Idea, IdeaStatus,
    UpdateIdeaRequest, VideoStage,
};

use crate::api;
use crate::icons::{IconClose, IconSparkle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdeaFilter {
    Activas,
    EnProduccion,
    Archivadas,
    Todas,
}

#[component]
pub fn IdeasView(notify: Callback<String>) -> impl IntoView {
    let (ideas, set_ideas) = signal(Vec::<Idea>::new());
    let (filter, set_filter) = signal(IdeaFilter::Activas);
    let (show_new, set_show_new) = signal(false);
    let (show_ai, set_show_ai) = signal(false);
    let (ai_generating, set_ai_generating) = signal(false);
    let (ai_cooldown, set_ai_cooldown) = signal(0u32);
    let (ai_calls_today, set_ai_calls_today) = signal(0u64);

    let reload = move || {
        spawn_local(async move {
            match api::fetch_ideas().await {
                Ok(list) => set_ideas.set(list),
                Err(e) => notify.run(format!("Error cargando ideas: {e}")),
            }
            if let Ok(usage) = api::fetch_ai_usage().await {
                set_ai_calls_today.set(usage.count);
            }
        });
    };

    Effect::new(move |_| reload());

    let filtered = move || {
        let f = filter.get();
        ideas
            .get()
            .into_iter()
            .filter(|i| match f {
                IdeaFilter::Todas => true,
                IdeaFilter::Activas => i.status == IdeaStatus::Activa,
                IdeaFilter::EnProduccion => i.status == IdeaStatus::EnProduccion,
                IdeaFilter::Archivadas => i.status == IdeaStatus::Archivada,
            })
            .collect::<Vec<_>>()
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Banco de ideas"</h1>
                <p class="view-subtitle">"Captura, filtra y prioriza tus próximos videos."</p>
            </div>
            <div class="toolbar">
                <span class="badge">{move || format!("Llamadas IA hoy: {}", ai_calls_today.get())}</span>
                <button
                    class="btn"
                    disabled=move || ai_generating.get() || (ai_cooldown.get() > 0)
                    on:click=move |_| {
                        if !ai_generating.get() && ai_cooldown.get() == 0 {
                            set_show_ai.set(true);
                        }
                    }
                >
                    <IconSparkle />
                    {move || {
                        if ai_generating.get() {
                            " Generando...".to_string()
                        } else if ai_cooldown.get() > 0 {
                            format!(" Espera {}s...", ai_cooldown.get())
                        } else {
                            " Generar con IA".to_string()
                        }
                    }}
                </button>
                <button class="btn btn-primary" on:click=move |_| set_show_new.set(true)>"+ Nueva idea"</button>
            </div>
        </div>

        <div class="chip-group">
            {[
                (IdeaFilter::Activas, "Activas"),
                (IdeaFilter::EnProduccion, "En producción"),
                (IdeaFilter::Archivadas, "Archivadas"),
                (IdeaFilter::Todas, "Todas"),
            ].into_iter().map(|(f, label)| view! {
                <button
                    class=move || if filter.get() == f { "chip active" } else { "chip" }
                    on:click=move |_| set_filter.set(f)
                >
                    {label}
                </button>
            }).collect_view()}
        </div>

        <div class="card-grid">
            {move || filtered().into_iter().map(|idea| {
                let id_plan = idea.id.clone();
                let title_plan = idea.title.clone();
                let desc_plan = idea.description.clone();
                let id_prod = idea.id.clone();
                let id_arch = idea.id.clone();
                let id_del = idea.id.clone();
                view! {
                    <article class="card">
                        <div class="row-between">
                            <span class="badge badge-accent">{idea.category.clone()}</span>
                            <span class="badge">{idea.status.label()}</span>
                        </div>
                        <h3 class="card-title">{idea.title.clone()}</h3>
                        <p class="muted">{idea.description.clone()}</p>
                        <div class="card-meta">
                            {idea.tags.into_iter().map(|t| view! { <span>{format!("#{t}")}</span> }).collect_view()}
                        </div>
                        <div class="toolbar">
                            <button class="btn btn-sm btn-primary" on:click=move |_| {
                                let idea_id = id_plan.clone();
                                let title = title_plan.clone();
                                let notes = desc_plan.clone();
                                spawn_local(async move {
                                    let create_res = api::create_video(&CreateVideoRequest {
                                        idea_id: Some(idea_id.clone()),
                                        title,
                                        stage: VideoStage::Idea,
                                        priority: Some("Media".to_string()),
                                        duration_target_sec: Some(540),
                                        notes,
                                        ..Default::default()
                                    }).await;
                                    match create_res {
                                        Ok(_) => {
                                            let _ = api::update_idea(&idea_id, &UpdateIdeaRequest {
                                                status: Some(IdeaStatus::EnProduccion),
                                                ..Default::default()
                                            }).await;
                                            reload();
                                            notify.run("Idea enviada a Planificación.".to_string());
                                        }
                                        Err(e) => notify.run(format!("Error pasando a Planificación: {e}")),
                                    }
                                });
                            }>"Pasar a Planificación"</button>
                            <button class="btn btn-sm" on:click=move |_| {
                                let id = id_prod.clone();
                                spawn_local(async move {
                                    let _ = api::update_idea(&id, &UpdateIdeaRequest {
                                        status: Some(IdeaStatus::EnProduccion),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            }>"A producción"</button>
                            <button class="btn btn-sm" on:click=move |_| {
                                let id = id_arch.clone();
                                spawn_local(async move {
                                    let _ = api::update_idea(&id, &UpdateIdeaRequest {
                                        status: Some(IdeaStatus::Archivada),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            }>"Archivar"</button>
                            <button class="btn btn-sm btn-danger" on:click=move |_| {
                                let id = id_del.clone();
                                spawn_local(async move {
                                    let _ = api::delete_idea(&id).await;
                                    reload();
                                });
                            }>"Eliminar"</button>
                        </div>
                    </article>
                }
            }).collect_view()}
        </div>

        {move || show_new.get().then(|| view! {
            <NewIdeaModal on_close=move || set_show_new.set(false) on_saved=reload notify=notify />
        })}

        {move || show_ai.get().then(|| view! {
            <GenerateIdeasModal
                on_close=move || set_show_ai.set(false)
                on_saved=reload
                notify=notify
                generating=ai_generating
                set_generating=set_ai_generating
                cooldown=ai_cooldown
                set_cooldown=set_ai_cooldown
                set_ai_calls_today=set_ai_calls_today
            />
        })}
    }
}

#[component]
fn NewIdeaModal(
    on_close: impl Fn() + 'static + Copy,
    on_saved: impl Fn() + 'static + Copy,
    notify: Callback<String>,
) -> impl IntoView {
    let (title, set_title) = signal(String::new());
    let (desc, set_desc) = signal(String::new());
    let (cat, set_cat) = signal("General".to_string());
    let (tags, set_tags) = signal(String::new());

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let title_value = title.get().trim().to_string();
        if title_value.is_empty() {
            notify.run("El título es obligatorio.".to_string());
            return;
        }
        let req = CreateIdeaRequest {
            title: title_value,
            description: desc.get(),
            category: cat.get(),
            status: IdeaStatus::Activa,
            tags: tags
                .get()
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        };
        spawn_local(async move {
            match api::create_idea(&req).await {
                Ok(_) => {
                    notify.run("Idea guardada en SQLite.".to_string());
                    on_saved();
                    on_close();
                }
                Err(e) => notify.run(format!("Error: {e}")),
            }
        });
    };

    view! {
        <div class="modal-backdrop">
            <form class="modal modal-idea" on:submit=submit>
                <div class="modal-header">
                    <h3>"Nueva idea"</h3>
                    <button type="button" class="btn btn-ghost btn-sm" aria-label="Cerrar" on:click=move |_| on_close()><IconClose /></button>
                </div>
                <div class="modal-body">
                    <div class="field">
                        <label>"Título"</label>
                        <input class="input" type="text" required minlength="1" autocomplete="off" prop:value=title on:input=move |ev| set_title.set(event_target_value(&ev)) />
                    </div>
                    <div class="field">
                        <label>"Descripción"</label>
                        <textarea class="textarea textarea-bounded" rows="4" prop:value=desc on:input=move |ev| set_desc.set(event_target_value(&ev))></textarea>
                    </div>
                    <div class="field">
                        <label>"Categoría"</label>
                        <input class="input" type="text" prop:value=cat on:input=move |ev| set_cat.set(event_target_value(&ev)) />
                    </div>
                    <div class="field">
                        <label>"Etiquetas (separadas por coma)"</label>
                        <input class="input" type="text" placeholder="edicion, audio, hook" prop:value=tags on:input=move |ev| set_tags.set(event_target_value(&ev)) />
                    </div>
                </div>
                <div class="row-between">
                    <button type="button" class="btn" on:click=move |_| on_close()>"Cancelar"</button>
                    <button type="submit" class="btn btn-primary">"Crear idea"</button>
                </div>
            </form>
        </div>
    }
}

#[component]
fn GenerateIdeasModal(
    on_close: impl Fn() + 'static + Copy,
    on_saved: impl Fn() + 'static + Copy,
    notify: Callback<String>,
    generating: ReadSignal<bool>,
    set_generating: WriteSignal<bool>,
    cooldown: ReadSignal<u32>,
    set_cooldown: WriteSignal<u32>,
    set_ai_calls_today: WriteSignal<u64>,
) -> impl IntoView {
    let (niche, set_niche) = signal("edición de video".to_string());
    let (count, set_count) = signal(3usize);

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if generating.get() || cooldown.get() > 0 {
            return;
        }
        set_generating.set(true);
        let req = GenerateIdeasRequest {
            niche: niche.get(),
            count: Some(count.get()),
        };
        spawn_local(async move {
            match api::generate_ideas(&req).await {
                Ok(res) => {
                    set_ai_calls_today.set(res.ai_calls_today);
                    notify.run(res.message);
                    on_saved();
                    on_close();
                    api::start_countdown(set_cooldown, 15);
                }
                Err(e) => {
                    notify.run(format!("Error generando ideas: {}", e.message));
                    let wait = e.retry_after.unwrap_or(15);
                    api::start_countdown(set_cooldown, wait);
                    if let Ok(usage) = api::fetch_ai_usage().await {
                        set_ai_calls_today.set(usage.count);
                    }
                }
            }
            set_generating.set(false);
        });
    };

    view! {
        <div class="modal-backdrop">
            <form class="modal" on:submit=submit>
                <div class="modal-header">
                    <h3>"Generar ideas con IA"</h3>
                    <button type="button" class="btn btn-ghost btn-sm" aria-label="Cerrar" on:click=move |_| on_close()><IconClose /></button>
                </div>
                <p class="muted">"Usa tu API Key de Gemini configurada en Ajustes. Si no hay clave, genera variantes locales."</p>
                <div class="field">
                    <label>"Tema o nicho"</label>
                    <input class="input" type="text" prop:value=niche on:input=move |ev| set_niche.set(event_target_value(&ev)) />
                </div>
                <div class="field">
                    <label>"Cantidad (1–5)"</label>
                    <input
                        class="input"
                        type="number"
                        min="1"
                        max="5"
                        prop:value=move || count.get().to_string()
                        on:input=move |ev| {
                            if let Ok(v) = event_target_value(&ev).parse::<usize>() {
                                set_count.set(v.clamp(1, 5));
                            }
                        }
                    />
                </div>
                <div class="row-between">
                    <button type="button" class="btn" on:click=move |_| on_close()>"Cancelar"</button>
                    <button
                        type="submit"
                        class="btn btn-primary"
                        disabled=move || generating.get() || (cooldown.get() > 0)
                    >
                        {move || {
                            if generating.get() {
                                "Generando...".to_string()
                            } else if cooldown.get() > 0 {
                                format!("Espera {}s...", cooldown.get())
                            } else {
                                "Generar y guardar".to_string()
                            }
                        }}
                    </button>
                </div>
            </form>
        </div>
    }
}
