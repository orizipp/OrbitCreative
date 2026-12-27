use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{AppSettings, TestSettingsRequest, TestSettingsResponse, UpdateAppSettingsRequest};

use crate::api;
use crate::icons::*;
use crate::views;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Ideas,
    Planner,
    Titles,
    Scripts,
    Checklists,
    ChannelStats,
    StatsLog,
    Help,
}

impl View {
    pub const ALL: [View; 8] = [
        Self::Ideas,
        Self::Planner,
        Self::Titles,
        Self::Scripts,
        Self::Checklists,
        Self::ChannelStats,
        Self::StatsLog,
        Self::Help,
    ];

    pub fn icon(self) -> impl IntoView {
        match self {
            Self::Ideas => view! { <IconIdeas /> }.into_any(),
            Self::Planner => view! { <IconPlanner /> }.into_any(),
            Self::Titles => view! { <IconTitles /> }.into_any(),
            Self::Scripts => view! { <IconScripts /> }.into_any(),
            Self::Checklists => view! { <IconChecklists /> }.into_any(),
            Self::ChannelStats => view! { <IconStats /> }.into_any(),
            Self::StatsLog => view! { <IconHistory /> }.into_any(),
            Self::Help => view! { <IconHelp /> }.into_any(),
        }
    }

    pub fn hash(self) -> &'static str {
        match self {
            Self::Ideas => "#ideas",
            Self::Planner => "#planner",
            Self::Titles => "#titles",
            Self::Scripts => "#scripts",
            Self::Checklists => "#checklists",
            Self::ChannelStats => "#stats",
            Self::StatsLog => "#stats-log",
            Self::Help => "#help",
        }
    }

    pub fn from_hash(raw: &str) -> Self {
        match raw.trim() {
            "#planner" => Self::Planner,
            "#titles" => Self::Titles,
            "#scripts" => Self::Scripts,
            "#checklists" => Self::Checklists,
            "#stats" => Self::ChannelStats,
            "#stats-log" => Self::StatsLog,
            "#help" => Self::Help,
            _ => Self::Ideas,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ideas => "Banco de ideas",
            Self::Planner => "Planificación",
            Self::Titles => "Generador de títulos",
            Self::Scripts => "Guiones",
            Self::Checklists => "Publicaciones",
            Self::ChannelStats => "Estadísticas",
            Self::StatsLog => "Registro de stats",
            Self::Help => "Ayuda",
        }
    }
}

fn read_hash_view() -> View {
    web_sys::window()
        .and_then(|w| w.location().hash().ok())
        .map(|h| View::from_hash(&h))
        .unwrap_or(View::Ideas)
}

fn write_hash_view(view: View) {
    if let Some(w) = web_sys::window() {
        let _ = w.location().set_hash(view.hash());
    }
}

const WELCOME_SESSION_KEY: &str = "orbit_welcome_seen";

fn should_show_welcome() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Ok(Some(storage)) = window.session_storage() else {
        return false;
    };
    if storage.get_item(WELCOME_SESSION_KEY).ok().flatten().is_some() {
        return false;
    }
    let _ = storage.set_item(WELCOME_SESSION_KEY, "1");
    true
}

#[component]
pub fn App() -> impl IntoView {
    let initial_view = read_hash_view();
    let (active_view, set_active_view) = signal(initial_view);
    let (collapsed, set_collapsed) = signal(false);
    let (show_settings_modal, set_show_settings_modal) = signal(false);
    let (show_welcome, set_show_welcome) = signal(should_show_welcome());
    let (toast, set_toast) = signal(Option::<String>::None);
    let (toast_seq, set_toast_seq) = signal(0u64);
    let (settings, set_settings) = signal(AppSettings::default());

    Effect::new(move |_| {
        if show_welcome.get_untracked() {
            if let Some(window) = web_sys::window() {
                use wasm_bindgen::closure::Closure;
                use wasm_bindgen::JsCast;
                let cb = Closure::once_into_js(move || {
                    set_show_welcome.set(false);
                });
                let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                    cb.unchecked_ref(),
                    4650,
                );
            }
        }
    });

    let notify = Callback::new(move |msg: String| {
        let next = toast_seq.get_untracked().wrapping_add(1);
        set_toast_seq.set(next);
        set_toast.set(Some(msg));
        if let Some(window) = web_sys::window() {
            use wasm_bindgen::closure::Closure;
            use wasm_bindgen::JsCast;
            let cb = Closure::once_into_js(move || {
                if toast_seq.get_untracked() == next {
                    set_toast.set(None);
                }
            });
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.unchecked_ref(),
                3500,
            );
        }
    });

    let load_settings = move || {
        spawn_local(async move {
            if let Ok(s) = api::fetch_settings().await {
                set_settings.set(s);
            }
        });
    };

    Effect::new(move |_| {
        write_hash_view(active_view.get());
    });

    Effect::new(move |_| {
        load_settings();
    });

    let open_settings = Callback::new(move |_: ()| {
        load_settings();
        set_show_settings_modal.set(true);
    });

    view! {
        <div class="app-shell">
            <aside class=move || if collapsed.get() { "sidebar collapsed" } else { "sidebar" }>
                <div class="sidebar-header">
                    <div class="brand">
                        <img class="brand-logo" src="orbit-logo.png" alt="Orbit Creative" />
                        {move || if !collapsed.get() {
                            view! { <span class="brand-title">"Orbit Creative"</span> }.into_any()
                        } else {
                            view! { <span></span> }.into_any()
                        }}
                    </div>
                    <button
                        class="btn btn-ghost btn-sm"
                        title="Colapsar menú"
                        on:click=move |_| set_collapsed.update(|c| *c = !*c)
                    >
                        {move || if collapsed.get() {
                            view! { <IconChevronRight /> }.into_any()
                        } else {
                            view! { <IconChevronLeft /> }.into_any()
                        }}
                    </button>
                </div>

                <nav class="nav-list">
                    {View::ALL.into_iter().map(|v| {
                        view! {
                            <button
                                class=move || if active_view.get() == v { "nav-item active" } else { "nav-item" }
                                title=v.label()
                                on:click=move |_| set_active_view.set(v)
                            >
                                <span class="nav-icon">{v.icon()}</span>
                                {move || if !collapsed.get() {
                                    view! { <span>{v.label()}</span> }.into_any()
                                } else {
                                    view! { <span></span> }.into_any()
                                }}
                            </button>
                        }
                    }).collect_view()}
                </nav>

                <div class="sidebar-footer">
                    <button
                        class="nav-item"
                        title="Configurar API"
                        on:click=move |_| open_settings.run(())
                    >
                        <span class="nav-icon"><IconSettings /></span>
                        {move || if !collapsed.get() {
                            view! { <span>"Configurar API"</span> }.into_any()
                        } else {
                            view! { <span></span> }.into_any()
                        }}
                    </button>
                </div>
            </aside>

            <main class="main-content">
                {move || match active_view.get() {
                    View::Ideas => view! { <div class="view-panel"><views::ideas::IdeasView notify=notify /></div> }.into_any(),
                    View::Planner => view! { <div class="view-panel"><views::planner::PlannerView notify=notify /></div> }.into_any(),
                    View::Titles => view! { <div class="view-panel"><views::titles::TitlesView notify=notify /></div> }.into_any(),
                    View::Scripts => view! { <div class="view-panel"><views::scripts::ScriptsView notify=notify /></div> }.into_any(),
                    View::Checklists => view! { <div class="view-panel"><views::checklists::ChecklistsView notify=notify /></div> }.into_any(),
                    View::ChannelStats => view! {
                        <div class="view-panel">
                            <views::channel_stats::ChannelStatsView
                                notify=notify
                                open_settings=open_settings
                                settings=settings
                            />
                        </div>
                    }.into_any(),
                    View::StatsLog => view! { <div class="view-panel"><views::stats_log::StatsLogView notify=notify /></div> }.into_any(),
                    View::Help => view! { <div class="view-panel"><views::help::HelpView open_settings=open_settings /></div> }.into_any(),
                }}
            </main>

            {move || show_settings_modal.get().then(|| view! {
                <SettingsModal
                    settings=settings
                    set_settings=set_settings
                    on_close=move || set_show_settings_modal.set(false)
                    notify=notify
                />
            })}

            {move || show_welcome.get().then(|| view! {
                <div class="welcome-overlay" aria-hidden="true">
                    <div class="welcome-content">
                        <img class="welcome-logo" src="orbit-logo.png" alt="Orbit Creative" />
                        <div class="welcome-title">"Bienvenido a Orbit Creative"</div>
                    </div>
                </div>
            })}

            {move || toast.get().map(|msg| view! {
                <div class="toast" on:click=move |_| set_toast.set(None)>
                    {msg}
                </div>
            })}
        </div>
    }
}

#[component]
fn SettingsModal(
    settings: ReadSignal<AppSettings>,
    set_settings: WriteSignal<AppSettings>,
    on_close: impl Fn() + 'static + Copy,
    notify: Callback<String>,
) -> impl IntoView {
    let (handle, set_handle) = signal(settings.get().channel_handle);
    let (yt_key, set_yt_key) = signal(String::new());
    let (ai_key, set_ai_key) = signal(String::new());
    let (saving, set_saving) = signal(false);
    let (testing, set_testing) = signal(false);
    let (test_result, set_test_result) = signal(Option::<TestSettingsResponse>::None);

    let on_test = move |_| {
        set_testing.set(true);
        let req = TestSettingsRequest {
            channel_handle: {
                let v = handle.get();
                if v.trim().is_empty() { None } else { Some(v) }
            },
            youtube_api_key: {
                let v = yt_key.get();
                if v.trim().is_empty() { None } else { Some(v) }
            },
            ai_api_key: {
                let v = ai_key.get();
                if v.trim().is_empty() { None } else { Some(v) }
            },
        };
        spawn_local(async move {
            match api::test_settings(&req).await {
                Ok(res) => set_test_result.set(Some(res)),
                Err(e) => notify.run(format!("Error probando conexión: {e}")),
            }
            set_testing.set(false);
        });
    };

    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        set_saving.set(true);
        let req = UpdateAppSettingsRequest {
            channel_handle: Some(handle.get()),
            youtube_api_key: {
                let v = yt_key.get();
                if v.trim().is_empty() { None } else { Some(v) }
            },
            ai_api_key: {
                let v = ai_key.get();
                if v.trim().is_empty() { None } else { Some(v) }
            },
            clear_youtube_api_key: false,
            clear_ai_api_key: false,
        };
        spawn_local(async move {
            match api::update_settings(&req).await {
                Ok(updated) => {
                    set_settings.set(updated);
                    set_yt_key.set(String::new());
                    set_ai_key.set(String::new());
                    notify.run("Ajustes de API guardados en SQLite.".to_string());
                    on_close();
                }
                Err(e) => notify.run(format!("Error guardando ajustes: {e}")),
            }
            set_saving.set(false);
        });
    };

    view! {
        <div class="modal-backdrop">
            <form class="modal" on:submit=save>
                <div class="modal-header">
                    <h3>"Configurar API y canal"</h3>
                    <button type="button" class="btn btn-ghost btn-sm" aria-label="Cerrar" on:click=move |_| on_close()><IconClose /></button>
                </div>
                <p class="muted">
                    "Las claves se guardan localmente en SQLite y el backend siempre las devuelve enmascaradas en GET /api/settings."
                </p>

                <div class="field">
                    <label>"@handle del canal"</label>
                    <input
                        class="input"
                        type="text"
                        placeholder="@orbitcr"
                        prop:value=handle
                        on:input=move |ev| set_handle.set(event_target_value(&ev))
                    />
                </div>

                <div class="field">
                    <label>
                        {move || {
                            let s = settings.get();
                            if s.has_youtube_api_key {
                                format!("YouTube API Key (actual: {})", s.youtube_api_key_masked)
                            } else {
                                "YouTube API Key (sin configurar)".to_string()
                            }
                        }}
                    </label>
                    <input
                        class="input"
                        type="password"
                        placeholder="Pega una nueva clave para guardar/reemplazar"
                        prop:value=yt_key
                        on:input=move |ev| set_yt_key.set(event_target_value(&ev))
                    />
                </div>

                <div class="field">
                    <label>
                        {move || {
                            let s = settings.get();
                            if s.has_ai_api_key {
                                format!("API Key de IA opcional (actual: {})", s.ai_api_key_masked)
                            } else {
                                "API Key de IA opcional (sin configurar)".to_string()
                            }
                        }}
                    </label>
                    <input
                        class="input"
                        type="password"
                        placeholder="Opcional: clave para generación con IA"
                        prop:value=ai_key
                        on:input=move |ev| set_ai_key.set(event_target_value(&ev))
                    />
                </div>

                {move || test_result.get().map(|res| {
                    let yt_badge = if !res.youtube.configured {
                        "badge"
                    } else if res.youtube.ok {
                        "badge badge-ok"
                    } else {
                        "badge btn-danger"
                    };
                    let ai_badge = if !res.ai.configured {
                        "badge"
                    } else if res.ai.ok {
                        "badge badge-ok"
                    } else {
                        "badge btn-danger"
                    };
                    view! {
                        <div class="card" style="padding:10px 12px;gap:8px;background:var(--bg)">
                            <div class="row-between">
                                <span class="muted" style="font-size:12px">"YouTube API"</span>
                                <span class=yt_badge>
                                    {if !res.youtube.configured { "Sin configurar" } else if res.youtube.ok { "OK" } else { "Error" }}
                                </span>
                            </div>
                            <span class="muted" style="font-size:12px">{res.youtube.message}</span>
                            <div class="row-between" style="margin-top:4px">
                                <span class="muted" style="font-size:12px">"IA / Gemini"</span>
                                <span class=ai_badge>
                                    {if !res.ai.configured { "Sin configurar" } else if res.ai.ok { "OK" } else { "Error" }}
                                </span>
                            </div>
                            <span class="muted" style="font-size:12px">{res.ai.message}</span>
                        </div>
                    }
                })}

                <div class="row-between">
                    <button type="button" class="btn" disabled=testing on:click=on_test>
                        {move || if testing.get() { "Probando..." } else { "Probar conexión" }}
                    </button>
                    <div class="toolbar">
                        <button type="button" class="btn" on:click=move |_| on_close()>"Cancelar"</button>
                        <button type="submit" class="btn btn-primary" disabled=saving>
                            {move || if saving.get() { "Guardando..." } else { "Guardar ajustes" }}
                        </button>
                    </div>
                </div>
            </form>
        </div>
    }
}
