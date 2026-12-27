use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{GenerateTitlesRequest, TitleAngle, TitleCandidate, UpdateTitleRequest};

use crate::api;
use crate::icons::{IconClose, IconStar};

const DRAFT_KEY_TITLES: &str = "orbit_draft_titles";

#[component]
pub fn TitlesView(notify: Callback<String>) -> impl IntoView {
    let initial_topic = api::load_draft(DRAFT_KEY_TITLES).unwrap_or_default();
    let (titles, set_titles) = signal(Vec::<TitleCandidate>::new());
    let (topic, set_topic) = signal(initial_topic);
    let (generating, set_generating) = signal(false);
    let (cooldown, set_cooldown) = signal(0u32);
    let (ai_calls_today, set_ai_calls_today) = signal(0u64);
    let (origin_notice, set_origin_notice) = signal(Option::<(String, String)>::None);

    let reload = move || {
        spawn_local(async move {
            match api::fetch_titles().await {
                Ok(list) => set_titles.set(list),
                Err(e) => notify.run(format!("Error cargando títulos: {e}")),
            }
            if let Ok(usage) = api::fetch_ai_usage().await {
                set_ai_calls_today.set(usage.count);
            }
        });
    };

    Effect::new(move |_| reload());

    let on_generate = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if generating.get() || cooldown.get() > 0 {
            return;
        }
        set_generating.set(true);
        let req = GenerateTitlesRequest {
            topic: topic.get(),
            video_id: None,
        };
        spawn_local(async move {
            match api::generate_titles(&req).await {
                Ok(res) => {
                    api::clear_draft(DRAFT_KEY_TITLES);
                    set_topic.set(String::new());
                    set_ai_calls_today.set(res.ai_calls_today);
                    set_origin_notice.set(Some((res.source.clone(), res.message.clone())));
                    reload();
                    notify.run(res.message);
                    api::start_countdown(set_cooldown, 15);
                }
                Err(e) => {
                    notify.run(format!("Error: {}", e.message));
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
        <div class="view-header">
            <div>
                <h1 class="view-title">"Generador de títulos"</h1>
                <p class="view-subtitle">"Organizado en 4 ángulos: Curiosidad, Directo, Contraste y Tutorial."</p>
            </div>
            <form class="inline-form" on:submit=on_generate>
                <span class="badge">{move || format!("Llamadas IA hoy: {}", ai_calls_today.get())}</span>
                <input
                    class="input"
                    style="width:260px"
                    type="text"
                    placeholder="Tema del video..."
                    prop:value=topic
                    on:input=move |ev| {
                        let val = event_target_value(&ev);
                        api::save_draft(DRAFT_KEY_TITLES, &val);
                        set_topic.set(val);
                    }
                />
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
                            "Generar 4 ángulos".to_string()
                        }
                    }}
                </button>
            </form>
        </div>

        {move || origin_notice.get().map(|(source, msg)| {
            let is_ai = source == "ai";
            let badge_class = if is_ai { "badge badge-accent" } else { "badge" };
            let badge_label = if is_ai { "Origen: IA" } else { "Origen: Fallback local" };
            view! {
                <div class="origin-notice">
                    <span class=badge_class>{badge_label}</span>
                    <span class="muted">{msg}</span>
                </div>
            }
        })}

        <div class="titles-grid">
            {TitleAngle::ALL.into_iter().map(|angle| view! {
                <section class="title-col">
                    <div class="kanban-col-header">
                        <span>{angle.label()}</span>
                        <span class="badge badge-accent">
                            {move || titles.get().iter().filter(|t| t.angle == angle).count()}
                        </span>
                    </div>
                    {move || titles.get().into_iter().filter(|t| t.angle == angle).map(|t| {
                        let id_fav = t.id.clone();
                        let id_del = t.id.clone();
                        let fav = t.is_favorite;
                        view! {
                            <div class="kanban-card">
                                <strong>{t.text.clone()}</strong>
                                <span class="muted">{format!("Tema: {}", t.topic)}</span>
                                <div class="row-between">
                                    <button class="btn btn-sm" on:click=move |_| {
                                        let id = id_fav.clone();
                                        spawn_local(async move {
                                            let _ = api::update_title(&id, &UpdateTitleRequest {
                                                text: None,
                                                is_favorite: Some(!fav),
                                            }).await;
                                            reload();
                                        });
                                    }>
                                        <IconStar filled=fav />
                                        " Favorito"
                                    </button>
                                    <button class="btn btn-ghost btn-sm" aria-label="Eliminar" on:click=move |_| {
                                        let id = id_del.clone();
                                        spawn_local(async move {
                                            let _ = api::delete_title(&id).await;
                                            reload();
                                        });
                                    }><IconClose /></button>
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </section>
            }).collect_view()}
        </div>
    }
}
