use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{AppSettings, ChannelKpis, ChannelVideo, KpiSnapshot};

use crate::api;
use crate::icons::{IconSettings, IconSync};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChartMetric {
    Views,
    Subscribers,
    Ctr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoFilter {
    All,
    Videos,
    Shorts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoSort {
    Views,
    Recent,
    Engagement,
}

fn format_delta(current: u64, prev: u64) -> String {
    let diff = current as i64 - prev as i64;
    if diff > 0 {
        format!("+{diff}")
    } else if diff < 0 {
        format!("{diff}")
    } else {
        "0".to_string()
    }
}

fn format_duration(secs: u32) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

fn engagement_pct(v: &ChannelVideo) -> f64 {
    if v.views == 0 {
        0.0
    } else {
        ((v.likes + v.comments) as f64 / v.views as f64) * 100.0
    }
}

#[component]
pub fn ChannelStatsView(
    notify: Callback<String>,
    open_settings: Callback<()>,
    settings: ReadSignal<AppSettings>,
) -> impl IntoView {
    let (kpis, set_kpis) = signal(Option::<ChannelKpis>::None);
    let (snapshots, set_snapshots) = signal(Vec::<KpiSnapshot>::new());
    let (all_snapshots, set_all_snapshots) = signal(Vec::<KpiSnapshot>::new());
    let (videos, set_videos) = signal(Vec::<ChannelVideo>::new());

    let (syncing, set_syncing) = signal(false);
    let (cooldown, set_cooldown) = signal(0u32);
    let (syncing_videos, set_syncing_videos) = signal(false);
    let (videos_cooldown, set_videos_cooldown) = signal(0u32);

    let (metric, set_metric) = signal(ChartMetric::Views);
    let (range, set_range) = signal("30d");
    let (selected_snap_idx, set_selected_snap_idx) = signal(Option::<usize>::None);

    let (video_filter, set_video_filter) = signal(VideoFilter::All);
    let (video_sort, set_video_sort) = signal(VideoSort::Views);
    let (selected_video_id, set_selected_video_id) = signal(Option::<String>::None);

    let reload_snapshots = move |r: &'static str| {
        spawn_local(async move {
            if let Ok(list) = api::fetch_kpi_snapshots(r).await {
                set_snapshots.set(list);
                set_selected_snap_idx.set(None);
            }
        });
    };

    let reload_all = move || {
        let cur_range = range.get_untracked();
        spawn_local(async move {
            match api::fetch_kpis().await {
                Ok(k) => set_kpis.set(Some(k)),
                Err(e) => notify.run(format!("Error cargando KPIs: {e}")),
            }
            if let Ok(list) = api::fetch_kpi_snapshots(cur_range).await {
                set_snapshots.set(list);
            }
            if let Ok(all) = api::fetch_kpi_snapshots("all").await {
                set_all_snapshots.set(all);
            }
            if let Ok(vids) = api::fetch_channel_videos().await {
                set_videos.set(vids);
            }
        });
    };

    Effect::new(move |_| reload_all());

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
                    reload_all();
                    api::start_countdown(set_cooldown, 5);
                }
                Err(e) => {
                    notify.run(format!("Error sincronizando YT: {}", e.message));
                    if let Some(wait) = e.retry_after {
                        api::start_countdown(set_cooldown, wait);
                    }
                    reload_all();
                }
            }
            set_syncing.set(false);
        });
    };

    let on_sync_videos = move |_| {
        if syncing_videos.get() || videos_cooldown.get() > 0 {
            return;
        }
        set_syncing_videos.set(true);
        spawn_local(async move {
            match api::sync_youtube_videos().await {
                Ok(res) => {
                    set_videos.set(res.videos);
                    notify.run(res.message);
                    api::start_countdown(set_videos_cooldown, 10);
                }
                Err(e) => {
                    notify.run(format!("Error sincronizando videos: {}", e.message));
                    if let Some(wait) = e.retry_after {
                        api::start_countdown(set_videos_cooldown, wait);
                    }
                }
            }
            set_syncing_videos.set(false);
        });
    };

    let filtered_videos = move || {
        let f = video_filter.get();
        let s = video_sort.get();
        let mut list: Vec<ChannelVideo> = videos
            .get()
            .into_iter()
            .filter(|v| match f {
                VideoFilter::All => true,
                VideoFilter::Videos => !v.is_short,
                VideoFilter::Shorts => v.is_short,
            })
            .collect();
        match s {
            VideoSort::Views => list.sort_by(|a, b| b.views.cmp(&a.views)),
            VideoSort::Recent => list.sort_by(|a, b| b.published_at.cmp(&a.published_at)),
            VideoSort::Engagement => list.sort_by(|a, b| {
                engagement_pct(b)
                    .partial_cmp(&engagement_pct(a))
                    .unwrap_or(std::cmp::Ordering::Equal)
            }),
        }
        list.into_iter().take(16).collect::<Vec<_>>()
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
                let all = all_snapshots.get();
                let is_synced = k.source == "youtube_api_v3";
                let prev_snap = if all.len() >= 2 { Some(&all[all.len() - 2]) } else { None };
                let subs_delta = prev_snap.map(|p| format_delta(k.subscribers, p.subscribers));
                let views_delta = prev_snap.map(|p| format_delta(k.total_views, p.total_views));
                let vids_delta = prev_snap.map(|p| format_delta(k.video_count, p.video_count));

                let source_badge_class = if is_synced { "badge badge-ok" } else { "badge" };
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
                            {subs_delta.map(|d| view! { <div class="muted" style="font-size:12px;margin-top:4px">{format!("Δ {d} vs snapshot anterior")}</div> })}
                        </div>
                        <div class="kpi-card">
                            <div class="kpi-label">"Vistas totales"</div>
                            <div class="kpi-value">{views_val}</div>
                            {views_delta.map(|d| view! { <div class="muted" style="font-size:12px;margin-top:4px">{format!("Δ {d} vs snapshot anterior")}</div> })}
                        </div>
                        <div class="kpi-card">
                            <div class="kpi-label">"Videos publicados"</div>
                            <div class="kpi-value">{videos_val}</div>
                            {vids_delta.map(|d| view! { <div class="muted" style="font-size:12px;margin-top:4px">{format!("Δ {d} vs snapshot anterior")}</div> })}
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
                    </div>
                }.into_any()
            },
            None => view! { <div class="card muted">"Cargando métricas del canal..."</div> }.into_any(),
        }}

        // --- Gráfico SVG de curva interactivo ---
        <div class="card">
            <div class="row-between" style="flex-wrap:wrap">
                <div>
                    <h3 class="card-title">"Evolución histórica"</h3>
                    <p class="muted" style="font-size:12px">"Selecciona o pasa el cursor sobre un nodo para ver fecha, valor y origen."</p>
                </div>
                <div class="toolbar">
                    <div class="chip-group">
                        {[
                            (ChartMetric::Views, "Vistas"),
                            (ChartMetric::Subscribers, "Suscriptores"),
                            (ChartMetric::Ctr, "CTR"),
                        ].into_iter().map(|(m, label)| view! {
                            <button
                                class=move || if metric.get() == m { "chip active" } else { "chip" }
                                on:click=move |_| set_metric.set(m)
                            >{label}</button>
                        }).collect_view()}
                    </div>
                    <div class="chip-group">
                        {[("7d", "7D"), ("30d", "30D"), ("all", "Todo")].into_iter().map(|(r, label)| view! {
                            <button
                                class=move || if range.get() == r { "chip active" } else { "chip" }
                                on:click=move |_| {
                                    set_range.set(r);
                                    reload_snapshots(r);
                                }
                            >{label}</button>
                        }).collect_view()}
                    </div>
                </div>
            </div>

            {move || {
                let m = metric.get();
                let points: Vec<(usize, f64, KpiSnapshot)> = snapshots
                    .get()
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, s)| {
                        let val = match m {
                            ChartMetric::Views => Some(s.total_views as f64),
                            ChartMetric::Subscribers => Some(s.subscribers as f64),
                            ChartMetric::Ctr => s.ctr,
                        }?;
                        Some((i, val, s))
                    })
                    .collect();

                if points.is_empty() {
                    return view! {
                        <p class="muted" style="padding:18px 0">"No hay snapshots para esta métrica y rango todavía."</p>
                    }.into_any();
                }

                let width = 760.0_f64;
                let height = 220.0_f64;
                let pad_x = 36.0_f64;
                let pad_y = 26.0_f64;
                let inner_w = width - pad_x * 2.0;
                let inner_h = height - pad_y * 2.0;

                let min_v = points.iter().map(|(_, v, _)| *v).fold(f64::INFINITY, f64::min);
                let max_v = points.iter().map(|(_, v, _)| *v).fold(f64::NEG_INFINITY, f64::max);
                let span_v = if (max_v - min_v).abs() < 0.001 { 1.0 } else { max_v - min_v };

                let n = points.len();
                let coords: Vec<(f64, f64, usize, f64, KpiSnapshot)> = points
                    .into_iter()
                    .enumerate()
                    .map(|(idx, (orig_i, v, snap))| {
                        let x = if n == 1 {
                            pad_x + inner_w / 2.0
                        } else {
                            pad_x + (idx as f64 / (n - 1) as f64) * inner_w
                        };
                        let y = pad_y + (1.0 - (v - min_v) / span_v) * inner_h;
                        (x, y, orig_i, v, snap)
                    })
                    .collect();

                let path_d = coords
                    .iter()
                    .enumerate()
                    .map(|(i, (x, y, _, _, _))| {
                        if i == 0 {
                            format!("M {x:.1} {y:.1}")
                        } else {
                            format!(" L {x:.1} {y:.1}")
                        }
                    })
                    .collect::<String>();

                let selected_detail = selected_snap_idx
                    .get()
                    .and_then(|sel| coords.iter().find(|(_, _, oi, _, _)| *oi == sel).cloned())
                    .or_else(|| coords.last().cloned());

                view! {
                    <div style="width:100%;overflow-x:auto">
                        <svg viewBox="0 0 760 220" style="width:100%;min-width:480px;height:220px;display:block">
                            <line x1="36" y1="26" x2="724" y2="26" stroke="#2B2B2B" stroke-width="1" />
                            <line x1="36" y1="110" x2="724" y2="110" stroke="#2B2B2B" stroke-width="1" stroke-dasharray="4 4" />
                            <line x1="36" y1="194" x2="724" y2="194" stroke="#2B2B2B" stroke-width="1" />
                            <path d=path_d fill="none" stroke="#A300FF" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" />
                            {coords.iter().map(|(x, y, orig_i, _v, _s)| {
                                let cx = format!("{x:.1}");
                                let cy = format!("{y:.1}");
                                let oi = *orig_i;
                                let is_sel = selected_snap_idx.get() == Some(oi);
                                let r = if is_sel { "6.5" } else { "4.5" };
                                view! {
                                    <circle
                                        cx=cx
                                        cy=cy
                                        r=r
                                        fill=if is_sel { "#FFFFFF" } else { "#A300FF" }
                                        stroke="#0F0F0F"
                                        stroke-width="2"
                                        style="cursor:pointer"
                                        on:mouseenter=move |_| set_selected_snap_idx.set(Some(oi))
                                        on:click=move |_| set_selected_snap_idx.set(Some(oi))
                                    />
                                }
                            }).collect_view()}
                        </svg>
                    </div>
                    {selected_detail.map(|(_, _, _, val, snap)| {
                        let date_short: String = snap.recorded_at.chars().take(16).collect();
                        let val_str = match m {
                            ChartMetric::Ctr => format!("{val:.2}%"),
                            _ => format!("{:.0}", val),
                        };
                        view! {
                            <div class="origin-notice">
                                <span class="badge badge-accent">{snap.source.clone()}</span>
                                <strong>{val_str}</strong>
                                <span class="muted">{date_short.replace('T', " ")}</span>
                            </div>
                        }
                    })}
                }.into_any()
            }}
        </div>

        // --- Gráfico de barras SVG por video (channel_videos) ---
        <div class="card">
            <div class="row-between" style="flex-wrap:wrap">
                <div>
                    <h3 class="card-title">"Rendimiento por video"</h3>
                    <p class="muted" style="font-size:12px">"Hasta los 50 videos más recientes de YouTube Data API v3 (is_short <= 180s)."</p>
                </div>
                <div class="toolbar">
                    <button
                        class="btn btn-primary"
                        disabled=move || syncing_videos.get() || (videos_cooldown.get() > 0)
                        on:click=on_sync_videos
                    >
                        <IconSync />
                        {move || {
                            if syncing_videos.get() {
                                " Sincronizando...".to_string()
                            } else if videos_cooldown.get() > 0 {
                                format!(" Espera {}s...", videos_cooldown.get())
                            } else {
                                " Sincronizar videos".to_string()
                            }
                        }}
                    </button>
                </div>
            </div>

            <div class="row-between" style="flex-wrap:wrap">
                <div class="chip-group">
                    {[
                        (VideoFilter::All, "Todos"),
                        (VideoFilter::Videos, "Videos"),
                        (VideoFilter::Shorts, "Shorts"),
                    ].into_iter().map(|(f, label)| view! {
                        <button
                            class=move || if video_filter.get() == f { "chip active" } else { "chip" }
                            on:click=move |_| set_video_filter.set(f)
                        >{label}</button>
                    }).collect_view()}
                </div>
                <div class="chip-group">
                    {[
                        (VideoSort::Views, "Vistas"),
                        (VideoSort::Recent, "Recientes"),
                        (VideoSort::Engagement, "Engagement"),
                    ].into_iter().map(|(s, label)| view! {
                        <button
                            class=move || if video_sort.get() == s { "chip active" } else { "chip" }
                            on:click=move |_| set_video_sort.set(s)
                        >{label}</button>
                    }).collect_view()}
                </div>
            </div>

            {move || {
                let list = filtered_videos();
                if list.is_empty() {
                    return view! {
                        <p class="muted" style="padding:18px 0">"No hay videos sincronizados todavía. Pulsa \"Sincronizar videos\"."</p>
                    }.into_any();
                }

                let max_views = list.iter().map(|v| v.views).max().unwrap_or(1).max(1) as f64;
                let count = list.len();
                let svg_w = 760.0_f64;
                let pad_x = 24.0_f64;
                let bar_gap = 8.0_f64;
                let avail_w = svg_w - pad_x * 2.0;
                let bar_w = ((avail_w - bar_gap * (count as f64 - 1.0).max(0.0)) / count as f64).max(10.0);

                let selected = selected_video_id
                    .get()
                    .and_then(|id| list.iter().find(|v| v.video_id == id).cloned())
                    .or_else(|| list.first().cloned());

                view! {
                    <div style="width:100%;overflow-x:auto">
                        <svg viewBox="0 0 760 210" style="width:100%;min-width:480px;height:210px;display:block">
                            <line x1="24" y1="186" x2="736" y2="186" stroke="#2B2B2B" stroke-width="1" />
                            {list.iter().enumerate().map(|(i, v)| {
                                let ratio = v.views as f64 / max_views;
                                let h = (ratio * 156.0).max(4.0);
                                let x = pad_x + i as f64 * (bar_w + bar_gap);
                                let y = 186.0 - h;
                                let vid = v.video_id.clone();
                                let vid_check = v.video_id.clone();
                                let is_sel = selected_video_id.get().as_deref() == Some(vid_check.as_str());
                                let fill = if is_sel { "#FFFFFF" } else if v.is_short { "#C44DFF" } else { "#A300FF" };
                                view! {
                                    <rect
                                        x=format!("{x:.1}")
                                        y=format!("{y:.1}")
                                        width=format!("{bar_w:.1}")
                                        height=format!("{h:.1}")
                                        rx="4"
                                        fill=fill
                                        style="cursor:pointer"
                                        on:click=move |_| set_selected_video_id.set(Some(vid.clone()))
                                    />
                                }
                            }).collect_view()}
                        </svg>
                    </div>
                    {selected.map(|v| {
                        let eng = engagement_pct(&v);
                        let kind = if v.is_short { "Short" } else { "Video" };
                        let pub_date: String = v.published_at.chars().take(10).collect();
                        let dur = format_duration(v.duration_seconds);
                        view! {
                            <div class="card" style="background:var(--bg);padding:12px 14px;gap:6px">
                                <div class="row-between">
                                    <strong>{v.title}</strong>
                                    <span class="badge badge-accent">{kind}</span>
                                </div>
                                <div class="card-meta">
                                    <span>{format!("Publicado: {pub_date}")}</span>
                                    <span>{format!("Duración: {dur}")}</span>
                                    <span>{format!("Vistas: {}", v.views)}</span>
                                    <span>{format!("Likes: {}", v.likes)}</span>
                                    <span>{format!("Comentarios: {}", v.comments)}</span>
                                    <span>{format!("Engagement: {eng:.2}%")}</span>
                                </div>
                            </div>
                        }
                    })}
                }.into_any()
            }}
        </div>
    }
}
