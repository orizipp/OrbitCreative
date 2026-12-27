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
        set_syncing.set(true);
        spawn_local(async move {
            match api::sync_youtube().await {
                Ok(res) => {
                    set_kpis.set(Some(res.kpis));
                    notify.run(res.message);
                }
                Err(e) => notify.run(format!("Error sincronizando YT: {e}")),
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
                <button class="btn btn-primary" disabled=syncing on:click=on_sync>
                    <IconSync />
                    {move || if syncing.get() { " Sincronizando..." } else { " Sincronizar YT" }}
                </button>
            </div>
        </div>

        {move || match kpis.get() {
            Some(k) => view! {
                <div class="kpi-grid">
                    <div class="kpi-card">
                        <div class="kpi-label">"Suscriptores"</div>
                        <div class="kpi-value">{k.subscribers.to_string()}</div>
                    </div>
                    <div class="kpi-card">
                        <div class="kpi-label">"Vistas totales"</div>
                        <div class="kpi-value">{k.total_views.to_string()}</div>
                    </div>
                    <div class="kpi-card">
                        <div class="kpi-label">"Videos publicados"</div>
                        <div class="kpi-value">{k.video_count.to_string()}</div>
                    </div>
                    <div class="kpi-card">
                        <div class="kpi-label">"CTR medio"</div>
                        <div class="kpi-value">{format!("{:.1}%", k.avg_ctr)}</div>
                    </div>
                    <div class="kpi-card">
                        <div class="kpi-label">"Retención media"</div>
                        <div class="kpi-value">{format!("{:.1}%", k.avg_retention_pct)}</div>
                    </div>
                </div>

                <div class="card">
                    <div class="row-between">
                        <strong>"Estado de sincronización"</strong>
                        <span class="badge badge-accent">{k.source.clone()}</span>
                    </div>
                    <p class="muted">
                        {format!(
                            "Última sincronización: {}",
                            k.last_synced_at.clone().unwrap_or_else(|| "Pendiente".to_string())
                        )}
                    </p>
                </div>
            }.into_any(),
            None => view! { <div class="card muted">"Cargando métricas del canal..."</div> }.into_any(),
        }}
    }
}
