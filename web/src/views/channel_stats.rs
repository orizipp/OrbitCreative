use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{AppSettings, ChannelKpis};

use crate::api;
use crate::icons::{IconSettings, IconSync};

#[component]
pub fn ChannelStatsView(
    notify: Callback<String>,
    open_settings: Callback<()>,
    settings: ReadSignal<AppSettings>,
) -> impl IntoView {
    let (kpis, set_kpis) = signal(Option::<ChannelKpis>::None);
    let (syncing, set_syncing) = signal(false);
    let (cooldown, set_cooldown) = signal(0u32);

    let reload = move || {
        spawn_local(async move {
            match api::fetch_kpis().await {
                Ok(k) => set_kpis.set(Some(k)),
                Err(e) => notify.run(format!("Error cargando KPIs: {e}")),
            }
        });
    };

    Effect::new(move |_| reload());

    let on_sync = move |_| {
        if syncing.get() || cooldown.get() > 0 {
            return;
        }
        set_syncing.set(true);
        spawn_local(async move {
            match api::sync_youtube().await {
                Ok(res) => {
                    set_kpis.set(Some(res.kpis));
                    notify.run(res.message);
                    api::start_countdown(set_cooldown, 5);
                }
                Err(e) => {
                    notify.run(format!("Error sincronizando YT: {}", e.message));
                    if let Some(wait) = e.retry_after {
                        api::start_countdown(set_cooldown, wait);
                    }
                    reload();
                }
            }
            set_syncing.set(false);
        });
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Estadísticas del canal"</h1>
                <p class="view-subtitle">
                    {move || {
                        let s = settings.get();
                        let key_status = if s.has_youtube_api_key {
                            format!("API Key: {}", s.youtube_api_key_masked)
                        } else {
                            "API Key sin configurar".to_string()
                        };
                        format!("Canal {} · {key_status}", s.channel_handle)
                    }}
                </p>
            </div>
            <div class="toolbar">
                <button class="btn" on:click=move |_| open_settings.run(())><IconSettings />" Configurar API"</button>
                <button
                    class="btn btn-primary"
                    disabled=move || syncing.get() || (cooldown.get() > 0)
                    on:click=on_sync
                >
                    <IconSync />
                    {move || {
                        if syncing.get() {
                            " Sincronizando...".to_string()
                        } else if cooldown.get() > 0 {
                            format!(" Espera {}s...", cooldown.get())
                        } else {
                            " Sincronizar YT".to_string()
                        }
                    }}
                </button>
            </div>
        </div>

        {move || match kpis.get() {
            Some(k) => {
                let is_synced = k.source == "youtube_api_v3";
                let source_badge_class = if is_synced {
                    "badge badge-ok"
                } else {
                    "badge"
                };
                let subs_val = if is_synced { k.subscribers.to_string() } else { "—".to_string() };
                let views_val = if is_synced { k.total_views.to_string() } else { "—".to_string() };
                let videos_val = if is_synced { k.video_count.to_string() } else { "—".to_string() };
                let ctr_val = if k.avg_ctr > 0.0 { format!("{:.1}%", k.avg_ctr) } else { "—".to_string() };
                let ret_val = if k.avg_retention_pct > 0.0 { format!("{:.1}%", k.avg_retention_pct) } else { "—".to_string() };
                view! {
                    <div class="kpi-grid">
                        <div class="kpi-card">
                            <div class="kpi-label">"Suscriptores"</div>
                            <div class="kpi-value">{subs_val}</div>
                        </div>
                        <div class="kpi-card">
                            <div class="kpi-label">"Vistas totales"</div>
                            <div class="kpi-value">{views_val}</div>
                        </div>
                        <div class="kpi-card">
                            <div class="kpi-label">"Videos publicados"</div>
                            <div class="kpi-value">{videos_val}</div>
                        </div>
                        <div class="kpi-card">
                            <div class="kpi-label">"CTR medio"</div>
                            <div class="kpi-value">{ctr_val}</div>
                        </div>
                        <div class="kpi-card">
                            <div class="kpi-label">"Retención media"</div>
                            <div class="kpi-value">{ret_val}</div>
                        </div>
                    </div>

                    <div class="card">
                        <div class="row-between">
                            <strong>"Estado de sincronización"</strong>
                            <span class=source_badge_class>{k.source.clone()}</span>
                        </div>
                        <p class="muted">
                            {format!(
                                "Última sincronización: {}",
                                k.last_synced_at.clone().unwrap_or_else(|| "Sin sincronizar".to_string())
                            )}
                        </p>
                        <p class="muted">
                            "CTR y retención media requieren YouTube Analytics OAuth o registro manual en Snapshots; la API pública v3 solo devuelve suscriptores, vistas totales y videos."
                        </p>
                    </div>
                }.into_any()
            },
            None => view! { <div class="card muted">"Cargando métricas del canal..."</div> }.into_any(),
        }}
    }
}
