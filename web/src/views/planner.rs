use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{CreateVideoRequest, UpdateVideoRequest, VideoItem, VideoStage};

use crate::api;
use crate::icons::{IconChevronLeft, IconChevronRight, IconClose};

#[component]
pub fn PlannerView(notify: Callback<String>) -> impl IntoView {
    let (videos, set_videos) = signal(Vec::<VideoItem>::new());
    let (new_title, set_new_title) = signal(String::new());

    let reload = move || {
        spawn_local(async move {
            match api::fetch_videos().await {
                Ok(list) => set_videos.set(list),
                Err(e) => notify.run(format!("Error cargando videos: {e}")),
            }
        });
    };

    Effect::new(move |_| reload());

    let add_video = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = new_title.get();
        if t.trim().is_empty() {
            return;
        }
        let req = CreateVideoRequest {
            title: t,
            stage: VideoStage::Idea,
            priority: Some("Media".to_string()),
            duration_target_sec: Some(540),
            ..Default::default()
        };
        spawn_local(async move {
            match api::create_video(&req).await {
                Ok(_) => {
                    set_new_title.set(String::new());
                    reload();
                    notify.run("Video añadido al tablero.".to_string());
                }
                Err(e) => notify.run(format!("Error: {e}")),
            }
        });
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Planificación de videos"</h1>
                <p class="view-subtitle">"Tablero de 6 etapas persistente en SQLite."</p>
            </div>
            <form class="inline-form" on:submit=add_video>
                <input
                    class="input"
                    style="width:260px"
                    type="text"
                    placeholder="Nuevo video..."
                    prop:value=new_title
                    on:input=move |ev| set_new_title.set(event_target_value(&ev))
                />
                <button type="submit" class="btn btn-primary">"+ Añadir"</button>
            </form>
        </div>

        <div class="kanban-board">
            {VideoStage::ALL.into_iter().map(|stage| {
                view! {
                    <section class="kanban-col">
                        <div class="kanban-col-header">
                            <span>{stage.label()}</span>
                            <span class="badge">
                                {move || videos.get().iter().filter(|v| v.stage == stage).count()}
                            </span>
                        </div>
                        {move || videos.get().into_iter().filter(|v| v.stage == stage).map(|v| {
                            let id_prev = v.id.clone();
                            let id_next = v.id.clone();
                            let id_del = v.id.clone();
                            let prev_stage = v.stage.prev();
                            let next_stage = v.stage.next();
                            view! {
                                <div class="kanban-card">
                                    <div class="row-between">
                                        <span class="badge badge-accent">{v.priority.clone()}</span>
                                        <span class="muted">{format!("{}m", v.duration_target_sec / 60)}</span>
                                    </div>
                                    <strong>{v.title.clone()}</strong>
                                    {v.due_date.clone().map(|d| view! { <span class="muted">{format!("Fecha: {d}")}</span> })}
                                    <div class="row-between">
                                        <div class="toolbar">
                                            {prev_stage.map(|ps| view! {
                                                <button class="btn btn-sm" title="Retroceder" on:click=move |_| {
                                                    let id = id_prev.clone();
                                                    spawn_local(async move {
                                                        let _ = api::update_video(&id, &UpdateVideoRequest {
                                                            stage: Some(ps),
                                                            ..Default::default()
                                                        }).await;
                                                        reload();
                                                    });
                                                }><IconChevronLeft /></button>
                                            })}
                                            {next_stage.map(|ns| view! {
                                                <button class="btn btn-sm" title="Avanzar" on:click=move |_| {
                                                    let id = id_next.clone();
                                                    spawn_local(async move {
                                                        let _ = api::update_video(&id, &UpdateVideoRequest {
                                                            stage: Some(ns),
                                                            ..Default::default()
                                                        }).await;
                                                        reload();
                                                    });
                                                }><IconChevronRight /></button>
                                            })}
                                        </div>
                                        <button class="btn btn-ghost btn-sm" title="Eliminar" on:click=move |_| {
                                            let id = id_del.clone();
                                            spawn_local(async move {
                                                let _ = api::delete_video(&id).await;
                                                reload();
                                            });
                                        }><IconClose /></button>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </section>
                }
            }).collect_view()}
        </div>
    }
}
