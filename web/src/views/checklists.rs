use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{CreateChecklistRequest, PublishChecklist, UpdateChecklistRequest};

use crate::api;
use crate::icons::IconExternal;

#[component]
pub fn ChecklistsView(notify: Callback<String>) -> impl IntoView {
    let (items, set_items) = signal(Vec::<PublishChecklist>::new());
    let (new_title, set_new_title) = signal(String::new());

    let reload = move || {
        spawn_local(async move {
            match api::fetch_checklists().await {
                Ok(list) => set_items.set(list),
                Err(e) => notify.run(format!("Error cargando checklists: {e}")),
            }
        });
    };

    Effect::new(move |_| reload());

    let add_item = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = new_title.get();
        if t.trim().is_empty() {
            return;
        }
        let req = CreateChecklistRequest {
            video_title: t,
            ..Default::default()
        };
        spawn_local(async move {
            match api::create_checklist(&req).await {
                Ok(_) => {
                    set_new_title.set(String::new());
                    reload();
                    notify.run("Checklist de publicación creada.".to_string());
                }
                Err(e) => notify.run(format!("Error: {e}")),
            }
        });
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Seguimiento de publicaciones"</h1>
                <p class="view-subtitle">"Checklist 5/5 y enlaces de YouTube / Google Drive."</p>
            </div>
            <form class="inline-form" on:submit=add_item>
                <input
                    class="input"
                    style="width:260px"
                    type="text"
                    placeholder="Título del video..."
                    prop:value=new_title
                    on:input=move |ev| set_new_title.set(event_target_value(&ev))
                />
                <button type="submit" class="btn btn-primary">"+ Nueva checklist"</button>
            </form>
        </div>

        <div class="card-grid">
            {move || items.get().into_iter().map(|c| {
                let done = c.completed_count();
                let pct = (done as usize) * 20;
                let id1 = c.id.clone();
                let id2 = c.id.clone();
                let id3 = c.id.clone();
                let id4 = c.id.clone();
                let id5 = c.id.clone();
                let id_del = c.id.clone();
                let yt = c.youtube_url.clone().unwrap_or_default();
                let dr = c.drive_url.clone().unwrap_or_default();

                view! {
                    <article class="card">
                        <div class="row-between">
                            <h3 class="card-title">{c.video_title.clone()}</h3>
                            <span class=if done == 5 { "badge badge-ok" } else { "badge badge-accent" }>
                                {format!("{done}/5")}
                            </span>
                        </div>
                        <div class="progress-bar">
                            <div class="progress-fill" style=format!("width:{pct}%")></div>
                        </div>

                        <label class="check-row">
                            <input type="checkbox" checked=c.title_seo_ok on:change=move |_| {
                                let id = id1.clone();
                                let next = !c.title_seo_ok;
                                spawn_local(async move {
                                    let _ = api::update_checklist(&id, &UpdateChecklistRequest {
                                        title_seo_ok: Some(next),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            } />
                            <span>"Título final y SEO"</span>
                        </label>
                        <label class="check-row">
                            <input type="checkbox" checked=c.thumbnail_ok on:change=move |_| {
                                let id = id2.clone();
                                let next = !c.thumbnail_ok;
                                spawn_local(async move {
                                    let _ = api::update_checklist(&id, &UpdateChecklistRequest {
                                        thumbnail_ok: Some(next),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            } />
                            <span>"Miniatura lista"</span>
                        </label>
                        <label class="check-row">
                            <input type="checkbox" checked=c.description_tags_ok on:change=move |_| {
                                let id = id3.clone();
                                let next = !c.description_tags_ok;
                                spawn_local(async move {
                                    let _ = api::update_checklist(&id, &UpdateChecklistRequest {
                                        description_tags_ok: Some(next),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            } />
                            <span>"Descripción y tags"</span>
                        </label>
                        <label class="check-row">
                            <input type="checkbox" checked=c.cards_endscreen_ok on:change=move |_| {
                                let id = id4.clone();
                                let next = !c.cards_endscreen_ok;
                                spawn_local(async move {
                                    let _ = api::update_checklist(&id, &UpdateChecklistRequest {
                                        cards_endscreen_ok: Some(next),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            } />
                            <span>"Tarjetas y pantalla final"</span>
                        </label>
                        <label class="check-row">
                            <input type="checkbox" checked=c.schedule_ok on:change=move |_| {
                                let id = id5.clone();
                                let next = !c.schedule_ok;
                                spawn_local(async move {
                                    let _ = api::update_checklist(&id, &UpdateChecklistRequest {
                                        schedule_ok: Some(next),
                                        ..Default::default()
                                    }).await;
                                    reload();
                                });
                            } />
                            <span>"Programación / Estreno"</span>
                        </label>

                        <div class="card-meta">
                            {if !yt.is_empty() {
                                view! { <a class="btn btn-sm" href=yt target="_blank">"YouTube " <IconExternal /></a> }.into_any()
                            } else {
                                view! { <span class="muted">"Sin enlace YT"</span> }.into_any()
                            }}
                            {if !dr.is_empty() {
                                view! { <a class="btn btn-sm" href=dr target="_blank">"Drive " <IconExternal /></a> }.into_any()
                            } else {
                                view! { <span class="muted">"Sin enlace Drive"</span> }.into_any()
                            }}
                            <button class="btn btn-sm btn-danger" on:click=move |_| {
                                let id = id_del.clone();
                                spawn_local(async move {
                                    let _ = api::delete_checklist(&id).await;
                                    reload();
                                });
                            }>"Eliminar"</button>
                        </div>
                    </article>
                }
            }).collect_view()}
        </div>
    }
}
