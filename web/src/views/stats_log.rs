use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{CreateSnapshotRequest, SnapshotWindow, StatSnapshot};

use crate::api;
use crate::icons::{IconClose, IconDownload, IconUpload};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowFilter {
    All,
    H24,
    D7,
    D30,
}

#[component]
pub fn StatsLogView(notify: Callback<String>) -> impl IntoView {
    let (snapshots, set_snapshots) = signal(Vec::<StatSnapshot>::new());
    let (filter, set_filter) = signal(WindowFilter::All);
    let (show_import, set_show_import) = signal(false);
    let (label, set_label) = signal(String::new());
    let (window, set_window) = signal(SnapshotWindow::H24);
    let (views, set_views) = signal(0u64);
    let (ctr, set_ctr) = signal(6.5f64);

    let reload = move || {
        spawn_local(async move {
            match api::fetch_snapshots().await {
                Ok(list) => set_snapshots.set(list),
                Err(e) => notify.run(format!("Error cargando snapshots: {e}")),
            }
        });
    };

    Effect::new(move |_| reload());

    let filtered = move || {
        let f = filter.get();
        snapshots
            .get()
            .into_iter()
            .filter(|s| match f {
                WindowFilter::All => true,
                WindowFilter::H24 => s.window == SnapshotWindow::H24,
                WindowFilter::D7 => s.window == SnapshotWindow::D7,
                WindowFilter::D30 => s.window == SnapshotWindow::D30,
            })
            .collect::<Vec<_>>()
    };

    let add_snap = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if label.get().trim().is_empty() {
            return;
        }
        let req = CreateSnapshotRequest {
            label: label.get(),
            window: window.get(),
            views: views.get(),
            ctr: ctr.get(),
            likes: views.get() / 12,
            comments: views.get() / 90,
            avg_view_duration_sec: 270,
            subscribers_gained: (views.get() / 60) as i64,
            ..Default::default()
        };
        spawn_local(async move {
            match api::create_snapshot(&req).await {
                Ok(_) => {
                    set_label.set(String::new());
                    reload();
                    notify.run("Snapshot guardado en SQLite.".to_string());
                }
                Err(e) => notify.run(format!("Error: {e}")),
            }
        });
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Registro de estadísticas"</h1>
                <p class="view-subtitle">"Snapshots 24h / 7d / 30d, importación JSON y exportación CSV / JSON."</p>
            </div>
            <div class="toolbar">
                <button class="btn" on:click=move |_| set_show_import.set(true)><IconUpload />" Importar JSON"</button>
                <a class="btn" href=api::export_csv_url() target="_blank"><IconDownload />" CSV"</a>
                <a class="btn btn-primary" href=api::export_json_url() target="_blank"><IconDownload />" JSON"</a>
            </div>
        </div>

        <div class="card">
            <form class="inline-form" on:submit=add_snap>
                <div class="field" style="flex:1;min-width:200px">
                    <label>"Etiqueta"</label>
                    <input class="input" type="text" placeholder="Ej: Nuevo video — 24h" prop:value=label on:input=move |ev| set_label.set(event_target_value(&ev)) />
                </div>
                <div class="field" style="width:110px">
                    <label>"Ventana"</label>
                    <select class="select" on:change=move |ev| {
                        let v = event_target_value(&ev);
                        set_window.set(SnapshotWindow::from_db(&v));
                    }>
                        <option value="24h">"24h"</option>
                        <option value="7d">"7d"</option>
                        <option value="30d">"30d"</option>
                    </select>
                </div>
                <div class="field" style="width:120px">
                    <label>"Vistas"</label>
                    <input class="input" type="number" min="0" prop:value=move || views.get().to_string() on:input=move |ev| {
                        if let Ok(v) = event_target_value(&ev).parse::<u64>() { set_views.set(v); }
                    } />
                </div>
                <div class="field" style="width:100px">
                    <label>"CTR %"</label>
                    <input class="input" type="number" step="0.1" prop:value=move || format!("{:.1}", ctr.get()) on:input=move |ev| {
                        if let Ok(v) = event_target_value(&ev).parse::<f64>() { set_ctr.set(v); }
                    } />
                </div>
                <button type="submit" class="btn btn-primary">"+ Registrar"</button>
            </form>
        </div>

        <div class="chip-group">
            {[
                (WindowFilter::All, "Todos"),
                (WindowFilter::H24, "24h"),
                (WindowFilter::D7, "7d"),
                (WindowFilter::D30, "30d"),
            ].into_iter().map(|(f, text)| view! {
                <button
                    class=move || if filter.get() == f { "chip active" } else { "chip" }
                    on:click=move |_| set_filter.set(f)
                >
                    {text}
                </button>
            }).collect_view()}
        </div>

        <div class="table-wrap">
            <table>
                <thead>
                    <tr>
                        <th>"Etiqueta"</th>
                        <th>"Ventana"</th>
                        <th>"Vistas"</th>
                        <th>"Likes"</th>
                        <th>"CTR"</th>
                        <th>"Subs +"</th>
                        <th>"Fecha"</th>
                        <th></th>
                    </tr>
                </thead>
                <tbody>
                    {move || filtered().into_iter().map(|s| {
                        let id_del = s.id.clone();
                        view! {
                            <tr>
                                <td><strong>{s.label.clone()}</strong></td>
                                <td><span class="badge badge-accent">{s.window.as_str()}</span></td>
                                <td>{s.views.to_string()}</td>
                                <td>{s.likes.to_string()}</td>
                                <td>{format!("{:.1}%", s.ctr)}</td>
                                <td>{s.subscribers_gained.to_string()}</td>
                                <td class="muted">{s.recorded_at.chars().take(10).collect::<String>()}</td>
                                <td>
                                    <button class="btn btn-ghost btn-sm" on:click=move |_| {
                                        let id = id_del.clone();
                                        spawn_local(async move {
                                            let _ = api::delete_snapshot(&id).await;
                                            reload();
                                        });
                                    }><IconClose /></button>
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>

        {move || show_import.get().then(|| view! {
            <ImportJsonModal on_close=move || set_show_import.set(false) on_done=reload notify=notify />
        })}
    }
}

#[component]
fn ImportJsonModal(
    on_close: impl Fn() + 'static + Copy,
    on_done: impl Fn() + 'static + Copy,
    notify: Callback<String>,
) -> impl IntoView {
    let (raw, set_raw) = signal(String::new());

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let text = raw.get();
        let parsed: serde_json::Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                notify.run(format!("JSON inválido: {e}"));
                return;
            }
        };
        spawn_local(async move {
            match api::import_json_raw(&parsed).await {
                Ok(res) => {
                    notify.run(res.message);
                    on_done();
                    on_close();
                }
                Err(e) => notify.run(format!("Error importando: {e}")),
            }
        });
    };

    view! {
        <div class="modal-backdrop">
            <form class="modal" on:submit=submit>
                <div class="modal-header">
                    <h3>"Importar JSON"</h3>
                    <button type="button" class="btn btn-ghost btn-sm" aria-label="Cerrar" on:click=move |_| on_close()><IconClose /></button>
                </div>
                <p class="muted">"Pega un objeto con { \"snapshots\": [...] } o un snapshot individual."</p>
                <textarea
                    class="textarea"
                    style="min-height:150px"
                    prop:value=raw
                    on:input=move |ev| set_raw.set(event_target_value(&ev))
                ></textarea>
                <div class="row-between">
                    <button type="button" class="btn" on:click=move |_| on_close()>"Cancelar"</button>
                    <button type="submit" class="btn btn-primary">"Importar"</button>
                </div>
            </form>
        </div>
    }
}
