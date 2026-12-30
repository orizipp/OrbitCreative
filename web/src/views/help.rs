use leptos::prelude::*;
use leptos::task::spawn_local;
use shared::{SupportChatMessage, SupportChatRequest};

use crate::api;
use crate::icons::{IconSettings, IconSparkle};

const SUPPORT_MAX_USER_MESSAGES: usize = 20;

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

fn find_char(chars: &[char], start: usize, target: char) -> Option<usize> {
    let mut i = start;
    while i < chars.len() {
        if chars[i] == target {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_double_star(chars: &[char], start: usize) -> Option<usize> {
    let mut i = start;
    while i + 1 < chars.len() {
        if chars[i] == '*' && chars[i + 1] == '*' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn render_inline_markdown(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '*' && i + 1 < chars.len() && chars[i + 1] == '*' {
            if let Some(end) = find_double_star(&chars, i + 2) {
                let inner: String = chars[i + 2..end].iter().collect();
                out.push_str("<strong>");
                out.push_str(&render_inline_markdown(&inner));
                out.push_str("</strong>");
                i = end + 2;
                continue;
            }
        }
        if chars[i] == '[' {
            if let Some(close) = find_char(&chars, i + 1, ']') {
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(end) = find_char(&chars, close + 2, ')') {
                        let label: String = chars[i + 1..close].iter().collect();
                        let url: String = chars[close + 2..end].iter().collect();
                        let trimmed = url.trim();
                        let lower = trimmed.to_ascii_lowercase();
                        if lower.starts_with("http://") || lower.starts_with("https://") {
                            out.push_str("<a href=\"");
                            out.push_str(&escape_html(trimmed));
                            out.push_str("\" target=\"_blank\" rel=\"noopener noreferrer\">");
                            out.push_str(&render_inline_markdown(&label));
                            out.push_str("</a>");
                            i = end + 1;
                            continue;
                        }
                    }
                }
            }
        }
        if chars[i] == '`' {
            if let Some(end) = find_char(&chars, i + 1, '`') {
                let inner: String = chars[i + 1..end].iter().collect();
                if !inner.is_empty() {
                    out.push_str("<code>");
                    out.push_str(&escape_html(&inner));
                    out.push_str("</code>");
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push_str(&escape_html(&chars[i].to_string()));
        i += 1;
    }
    out
}

fn strip_list_item(line: &str) -> Option<(bool, &str)> {
    let t = line.trim();
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return Some((false, rest));
        }
    }
    if let Some(dot) = t.find(". ") {
        if dot > 0 && t[..dot].chars().all(|c| c.is_ascii_digit()) {
            return Some((true, &t[dot + 2..]));
        }
    }
    None
}

fn markdown_to_html(src: &str) -> String {
    let mut out = String::new();
    let mut lines = src.lines().peekable();
    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((ordered, first_item)) = strip_list_item(trimmed) {
            let tag = if ordered { "ol" } else { "ul" };
            let first_owned = first_item.to_string();
            out.push('<');
            out.push_str(tag);
            out.push('>');
            out.push_str("<li>");
            out.push_str(&render_inline_markdown(&first_owned));
            out.push_str("</li>");
            while let Some(next_line) = lines.peek() {
                let nt = next_line.trim();
                if let Some((next_ordered, item)) = strip_list_item(nt) {
                    if next_ordered != ordered {
                        break;
                    }
                    let item_owned = item.to_string();
                    lines.next();
                    out.push_str("<li>");
                    out.push_str(&render_inline_markdown(&item_owned));
                    out.push_str("</li>");
                } else {
                    break;
                }
            }
            out.push_str("</");
            out.push_str(tag);
            out.push('>');
            continue;
        }
        let mut paragraph = trimmed.to_string();
        while let Some(next_line) = lines.peek() {
            let nt = next_line.trim();
            if nt.is_empty() || strip_list_item(nt).is_some() {
                break;
            }
            let owned = nt.to_string();
            lines.next();
            paragraph.push(' ');
            paragraph.push_str(&owned);
        }
        out.push_str("<p>");
        out.push_str(&render_inline_markdown(&paragraph));
        out.push_str("</p>");
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HelpCategory {
    All,
    Api,
    Stats,
    Flow,
    Privacy,
}

impl HelpCategory {
    fn label(self) -> &'static str {
        match self {
            Self::All => "Todas",
            Self::Api => "API y claves",
            Self::Stats => "Estadísticas y cuotas",
            Self::Flow => "Flujo de ideas y títulos",
            Self::Privacy => "Privacidad y datos locales",
        }
    }
}

struct HelpEntry {
    category: HelpCategory,
    question: &'static str,
    answer: &'static str,
    keywords: &'static str,
}

const HELP_ENTRIES: &[HelpEntry] = &[
    HelpEntry {
        category: HelpCategory::Api,
        question: "¿Por qué usar la API de Gemini dentro de la app en vez de copiar desde un chat o Google AI Studio?",
        answer: "Google AI Studio es el entorno visual y playground de pruebas para experimentar con prompts; no usa un modelo inferior. La ventaja de conectar la API de Gemini directamente en Orbit Creative es el flujo integrado: la app envía prompts estructurados en JSON, evita duplicados contra tu SQLite, respeta cooldowns para cuidar tu cuota y maneja errores reales con claridad en vez de depender de copiar y pegar manualmente.",
        keywords: "gemini ai studio chat api modelo ventajas playground json prompts",
    },
    HelpEntry {
        category: HelpCategory::Stats,
        question: "¿Por qué CTR y retención media salen en \"—\"?",
        answer: "La YouTube Data API v3 pública únicamente expone métricas globales del canal (suscriptores, vistas totales y cantidad de videos). No entrega CTR ni retención media porque esos datos requieren permisos privados de YouTube Analytics OAuth. Cuando registras un CTR manual en Registro de stats, la tarjeta y la curva de CTR se actualizan automáticamente.",
        keywords: "ctr retencion raya guion youtube analytics oauth manual stats",
    },
    HelpEntry {
        category: HelpCategory::Stats,
        question: "¿Por qué la gráfica de 30D no muestra datos de hace un mes si acabo de conectar el canal?",
        answer: "YouTube Data API v3 no devuelve tu historial diario pasado. Orbit Creative empieza a acumular snapshots en SQLite (tabla kpi_snapshots) desde la primera vez que sincronizas o guardas un registro manual. A medida que sincronices en distintos días, la curva de 7D, 30D y Todo se irá llenando con evolución real.",
        keywords: "30d 7d grafica historial snapshots vacia conectar canal",
    },
    HelpEntry {
        category: HelpCategory::Stats,
        question: "¿Qué significa el cooldown de 15s, \"Espera Xs...\" o HTTP 429?",
        answer: "Son protecciones ligeras contra dobles clics y consumo accidental de cuota. En generación con IA (Ideas y Títulos) existe un cooldown global de 15 segundos; en sincronización de canal es de 5 segundos y en sincronización de videos es de 10 segundos. El contador \"Llamadas IA hoy\" en SQLite es solo informativo y nunca bloquea tu trabajo si deseas seguir generando después del cooldown.",
        keywords: "cooldown 15s espera 429 cuota limite doble clic contador ai_daily_usage",
    },
    HelpEntry {
        category: HelpCategory::Api,
        question: "¿Cómo resolver errores 401, 403 o 404 al probar conexión?",
        answer: "HTTP 401/403 suele indicar una clave inválida, vencida, con restricciones de API/IP o que falta habilitar \"YouTube Data API v3\" o \"Generative Language API\" en tu proyecto de Google Cloud. HTTP 404 en YouTube normalmente se debe a un @handle mal escrito o inexistente. HTTP 404 en Gemini indica que el modelo configurado no está disponible para tu clave; puedes cambiarlo con la variable de entorno GEMINI_MODEL (por defecto: gemini-3.5-flash-lite).",
        keywords: "401 403 404 error probar conexion clave handle modelo gemini_model",
    },
    HelpEntry {
        category: HelpCategory::Privacy,
        question: "¿Dónde viven mis datos y API Keys?",
        answer: "Todo funciona en modo local-first dentro de SQLite (data/cortes.db en desarrollo o ~/.local/share/orbit-creative/cortes.db en builds release/empaquetados). Las API Keys se guardan localmente y GET /api/settings siempre las devuelve enmascaradas. Recomendación: exporta periódicamente un respaldo desde Registro de stats (JSON o CSV) o haz copia de seguridad de tu archivo cortes.db.",
        keywords: "privacidad sqlite local datos backup respaldo cortes.db claves enmascaradas",
    },
    HelpEntry {
        category: HelpCategory::Flow,
        question: "¿Qué significan las etiquetas de origen (youtube_api_v3, manual, fallback, error_sync)?",
        answer: "youtube_api_v3: dato público real traído desde YouTube Data API v3. manual: métrica o snapshot ingresado por ti en Registro de stats. fallback: variantes locales generadas porque no había API Key de IA configurada. error_sync: la última sincronización con YouTube falló (revisa el toast y Prueba conexión en Ajustes).",
        keywords: "etiquetas origen source youtube_api_v3 manual fallback error_sync sin_sincronizar",
    },
    HelpEntry {
        category: HelpCategory::Flow,
        question: "Flujo recomendado de 4 pasos para empezar",
        answer: "1) Configurar API: abre el modal y guarda tu @handle, tu YouTube API Key y tu clave de Gemini. 2) Probar conexión: pulsa \"Probar conexión\" para validar ambos servicios antes de cerrar. 3) Sincronizar YT y videos: actualiza KPIs del canal y tus últimos 50 videos en Estadísticas. 4) Generar ideas/títulos y pasar a Planificación/Guiones: genera propuestas sin duplicados, usa \"Pasar a Planificación\" y escribe tus bloques con borrador automático y Ctrl+S.",
        keywords: "flujo pasos empezar guia inicio rapidos planificacion guiones",
    },
];

#[component]
pub fn HelpView(
    open_settings: Callback<()>,
    support_messages: ReadSignal<Vec<SupportChatMessage>>,
    set_support_messages: WriteSignal<Vec<SupportChatMessage>>,
) -> impl IntoView {
    let (query, set_query) = signal(String::new());
    let (category, set_category) = signal(HelpCategory::All);
    let (open_idx, set_open_idx) = signal(Option::<usize>::Some(0));
    let (chat_draft, set_chat_draft) = signal(String::new());
    let (chat_sending, set_chat_sending) = signal(false);
    let (chat_notice, set_chat_notice) = signal(Option::<(String, String)>::None);

    let user_messages_used = move || {
        support_messages
            .get()
            .iter()
            .filter(|m| m.role == "user")
            .count()
    };
    let chat_limit_reached = move || user_messages_used() >= SUPPORT_MAX_USER_MESSAGES;

    Effect::new(move |_| {
        if support_messages.get().len() == 0 {
            return;
        }
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("support-chat-messages"))
        {
            el.set_scroll_top(el.scroll_height());
        }
    });

    let send_chat = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if chat_sending.get() || chat_limit_reached() {
            return;
        }
        let text = chat_draft.get().trim().to_string();
        if text.is_empty() {
            return;
        }
        let mut next_messages = support_messages.get_untracked();
        next_messages.push(SupportChatMessage {
            role: "user".to_string(),
            content: text,
        });
        set_support_messages.set(next_messages.clone());
        set_chat_draft.set(String::new());
        set_chat_sending.set(true);
        set_chat_notice.set(None);
        let req = SupportChatRequest {
            messages: next_messages,
        };
        spawn_local(async move {
            match api::support_chat(&req).await {
                Ok(res) => {
                    set_support_messages.update(|msgs| {
                        msgs.push(SupportChatMessage {
                            role: "assistant".to_string(),
                            content: res.reply,
                        });
                    });
                    set_chat_notice.set(Some((res.source, res.message)));
                }
                Err(e) => {
                    set_chat_notice.set(Some(("error".to_string(), e.message)));
                    set_support_messages.update(|msgs| {
                        msgs.push(SupportChatMessage {
                            role: "assistant".to_string(),
                            content: "No pude conectar con el servidor del chat ahora mismo. Inténtalo de nuevo en unos segundos.".to_string(),
                        });
                    });
                }
            }
            set_chat_sending.set(false);
        });
    };

    let filtered = move || {
        let q = query.get().trim().to_lowercase();
        let cat = category.get();
        HELP_ENTRIES
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                let cat_ok = cat == HelpCategory::All || entry.category == cat;
                let query_ok = q.is_empty()
                    || entry.question.to_lowercase().contains(&q)
                    || entry.answer.to_lowercase().contains(&q)
                    || entry.keywords.to_lowercase().contains(&q);
                cat_ok && query_ok
            })
            .collect::<Vec<_>>()
    };

    view! {
        <div class="view-header">
            <div>
                <h1 class="view-title">"Ayuda"</h1>
                <p class="view-subtitle">"Guía práctica sobre APIs, métricas reales, cuotas y datos locales en Orbit Creative."</p>
            </div>
            <div class="toolbar">
                <button class="btn btn-primary" on:click=move |_| open_settings.run(())>
                    <IconSettings />
                    " Configurar API"
                </button>
            </div>
        </div>

        <div class="card support-chat">
            <div class="row-between">
                <div>
                    <h3 class="card-title">"Chat de ayuda con IA"</h3>
                    <p class="muted">"Pregunta cómo usar Orbit Creative o cómo configurar las APIs. El historial vive solo en memoria mientras la app esté abierta."</p>
                </div>
                <span class="badge badge-accent">{move || format!("Mensajes: {}/{}", user_messages_used(), SUPPORT_MAX_USER_MESSAGES)}</span>
            </div>

            {move || chat_notice.get().map(|(source, msg)| {
                let is_ai = source == "ai";
                let is_error = source == "error";
                let badge_class = if is_ai { "badge badge-accent" } else if is_error { "badge btn-danger" } else { "badge" };
                let badge_label = if is_ai { "Origen: IA" } else if is_error { "Error" } else { "Origen: Respaldo local" };
                view! {
                    <div class="origin-notice">
                        <span class=badge_class>{badge_label}</span>
                        <span class="muted">{msg}</span>
                    </div>
                }
            })}

            <div class="support-chat-messages" id="support-chat-messages">
                {move || {
                    let msgs = support_messages.get();
                    if msgs.is_empty() {
                        view! {
                            <div class="muted">"Empieza con una pregunta como «¿Cómo configuro la API de Gemini?» o «¿Cómo funcionan los guiones?»."</div>
                        }
                        .into_any()
                    } else {
                        msgs.into_iter()
                            .map(|m| {
                                let is_user = m.role == "user";
                                let msg_class = if is_user {
                                    "support-msg support-msg-user"
                                } else {
                                    "support-msg support-msg-assistant"
                                };
                                let role_label = if is_user { "Tú" } else { "Asistente" };
                                let html = markdown_to_html(&m.content);
                                view! {
                                    <div class=msg_class>
                                        <strong>{role_label}</strong>
                                        <div class="support-msg-text" inner_html=html></div>
                                    </div>
                                }
                            })
                            .collect_view()
                            .into_any()
                    }
                }}
            </div>

            <form class="support-chat-form" on:submit=send_chat>
                <input
                    class="input"
                    type="text"
                    maxlength="800"
                    placeholder="Ej: ¿Cómo configuro la API de Gemini?"
                    prop:value=chat_draft
                    disabled=move || chat_sending.get() || chat_limit_reached()
                    on:input=move |ev| set_chat_draft.set(event_target_value(&ev))
                />
                <button
                    type="submit"
                    class="btn btn-primary"
                    disabled=move || chat_sending.get() || chat_limit_reached() || chat_draft.get().trim().is_empty()
                >
                    <IconSparkle />
                    {move || {
                        if chat_sending.get() {
                            " Respondiendo...".to_string()
                        } else if chat_limit_reached() {
                            " Límite alcanzado".to_string()
                        } else {
                            " Enviar".to_string()
                        }
                    }}
                </button>
            </form>

            {move || chat_limit_reached().then(|| view! {
                <p class="muted">"Llegaste al límite de 20 mensajes en esta sesión. Cierra y vuelve a abrir la app para iniciar otra conversación."</p>
            })}
        </div>

        <div class="card">
            <div class="inline-form">
                <div class="field" style="flex:1;min-width:240px">
                    <label>"Buscar en Ayuda"</label>
                    <input
                        class="input"
                        type="text"
                        placeholder="Ej: 404, CTR, Gemini, cooldown, SQLite..."
                        prop:value=query
                        on:input=move |ev| set_query.set(event_target_value(&ev))
                    />
                </div>
            </div>
            <div class="chip-group">
                {[
                    HelpCategory::All,
                    HelpCategory::Api,
                    HelpCategory::Stats,
                    HelpCategory::Flow,
                    HelpCategory::Privacy,
                ]
                .into_iter()
                .map(|c| {
                    view! {
                        <button
                            class=move || if category.get() == c { "chip active" } else { "chip" }
                            on:click=move |_| set_category.set(c)
                        >
                            {c.label()}
                        </button>
                    }
                })
                .collect_view()}
            </div>
        </div>

        <div class="card" style="background:var(--surface);gap:10px">
            <div class="row-between">
                <h3 class="card-title">"Flujo recomendado en 4 pasos"</h3>
                <span class="badge badge-accent">"Inicio rápido"</span>
            </div>
            <div class="kpi-grid">
                <div class="kpi-card" style="padding:12px">
                    <div class="kpi-label">"Paso 1"</div>
                    <strong>"Configurar API"</strong>
                    <div class="muted" style="font-size:12px;margin-top:4px">"Añade @handle, clave de YouTube y clave de Gemini."</div>
                </div>
                <div class="kpi-card" style="padding:12px">
                    <div class="kpi-label">"Paso 2"</div>
                    <strong>"Probar conexión"</strong>
                    <div class="muted" style="font-size:12px;margin-top:4px">"Valida ambos servicios antes de cerrar Ajustes."</div>
                </div>
                <div class="kpi-card" style="padding:12px">
                    <div class="kpi-label">"Paso 3"</div>
                    <strong>"Sincronizar YT / videos"</strong>
                    <div class="muted" style="font-size:12px;margin-top:4px">"Empieza a registrar snapshots y videos reales."</div>
                </div>
                <div class="kpi-card" style="padding:12px">
                    <div class="kpi-label">"Paso 4"</div>
                    <strong>"Crear y producir"</strong>
                    <div class="muted" style="font-size:12px;margin-top:4px">"Genera ideas/títulos y pásalos a Planificación y Guiones."</div>
                </div>
            </div>
        </div>

        <div style="display:flex;flex-direction:column;gap:10px">
            {move || {
                let items = filtered();
                if items.is_empty() {
                    return view! {
                        <div class="card muted">"No hay resultados para esa búsqueda."</div>
                    }
                    .into_any();
                }
                items
                    .into_iter()
                    .map(|(idx, entry)| {
                        let is_open = move || open_idx.get() == Some(idx);
                        view! {
                            <article class="card" style="gap:8px">
                                <button
                                    type="button"
                                    class="row-between"
                                    style="background:transparent;border:none;color:var(--text);cursor:pointer;text-align:left;width:100%;font-family:inherit;font-size:15px;font-weight:700"
                                    on:click=move |_| {
                                        set_open_idx.update(|cur| {
                                            if *cur == Some(idx) {
                                                *cur = None;
                                            } else {
                                                *cur = Some(idx);
                                            }
                                        });
                                    }
                                >
                                    <span>{entry.question}</span>
                                    <span class="badge">{entry.category.label()}</span>
                                </button>
                                {move || is_open().then(|| view! {
                                    <p class="muted" style="line-height:1.6">{entry.answer}</p>
                                })}
                            </article>
                        }
                    })
                    .collect_view()
                    .into_any()
            }}
        </div>
    }
}
