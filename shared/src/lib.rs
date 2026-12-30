use serde::{Deserialize, Serialize};

/// Enmascara una clave secreta para que nunca se exponga completa en respuestas GET.
pub fn mask_secret(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "••••••••".to_string();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars
        .iter()
        .rev()
        .take(4)
        .copied()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("{prefix}••••{suffix}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IdeaStatus {
    #[default]
    Activa,
    EnProduccion,
    Archivada,
}

impl IdeaStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Activa => "activa",
            Self::EnProduccion => "en_produccion",
            Self::Archivada => "archivada",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "en_produccion" => Self::EnProduccion,
            "archivada" => Self::Archivada,
            _ => Self::Activa,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Activa => "Activa",
            Self::EnProduccion => "En producción",
            Self::Archivada => "Archivada",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Idea {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub status: IdeaStatus,
    pub tags: Vec<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateIdeaRequest {
    pub title: String,
    pub description: String,
    pub category: String,
    #[serde(default)]
    pub status: IdeaStatus,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateIdeaRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    pub status: Option<IdeaStatus>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GenerateIdeasRequest {
    pub niche: String,
    #[serde(default)]
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateIdeasResponse {
    pub ideas: Vec<Idea>,
    pub source: String,
    pub message: String,
    #[serde(default)]
    pub ai_calls_today: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VideoStage {
    #[default]
    Idea,
    Guion,
    Grabacion,
    Edicion,
    Programado,
    Publicado,
}

impl VideoStage {
    pub const ALL: [VideoStage; 6] = [
        Self::Idea,
        Self::Guion,
        Self::Grabacion,
        Self::Edicion,
        Self::Programado,
        Self::Publicado,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Idea => "idea",
            Self::Guion => "guion",
            Self::Grabacion => "grabacion",
            Self::Edicion => "edicion",
            Self::Programado => "programado",
            Self::Publicado => "publicado",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "guion" => Self::Guion,
            "grabacion" => Self::Grabacion,
            "edicion" => Self::Edicion,
            "programado" => Self::Programado,
            "publicado" => Self::Publicado,
            _ => Self::Idea,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Idea => "Idea",
            Self::Guion => "Guion",
            Self::Grabacion => "Grabación",
            Self::Edicion => "Edición",
            Self::Programado => "Programado",
            Self::Publicado => "Publicado",
        }
    }

    pub fn prev(&self) -> Option<Self> {
        match self {
            Self::Idea => None,
            Self::Guion => Some(Self::Idea),
            Self::Grabacion => Some(Self::Guion),
            Self::Edicion => Some(Self::Grabacion),
            Self::Programado => Some(Self::Edicion),
            Self::Publicado => Some(Self::Programado),
        }
    }

    pub fn next(&self) -> Option<Self> {
        match self {
            Self::Idea => Some(Self::Guion),
            Self::Guion => Some(Self::Grabacion),
            Self::Grabacion => Some(Self::Edicion),
            Self::Edicion => Some(Self::Programado),
            Self::Programado => Some(Self::Publicado),
            Self::Publicado => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VideoItem {
    pub id: String,
    pub idea_id: Option<String>,
    pub title: String,
    pub stage: VideoStage,
    pub priority: String,
    pub due_date: Option<String>,
    pub duration_target_sec: u32,
    pub notes: String,
    pub youtube_url: Option<String>,
    pub drive_url: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateVideoRequest {
    pub idea_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub stage: VideoStage,
    pub priority: Option<String>,
    pub due_date: Option<String>,
    pub duration_target_sec: Option<u32>,
    #[serde(default)]
    pub notes: String,
    pub youtube_url: Option<String>,
    pub drive_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateVideoRequest {
    pub title: Option<String>,
    pub stage: Option<VideoStage>,
    pub priority: Option<String>,
    pub due_date: Option<String>,
    pub duration_target_sec: Option<u32>,
    pub notes: Option<String>,
    pub youtube_url: Option<String>,
    pub drive_url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TitleAngle {
    #[default]
    Curiosidad,
    Directo,
    Contraste,
    Tutorial,
}

impl TitleAngle {
    pub const ALL: [TitleAngle; 4] = [
        Self::Curiosidad,
        Self::Directo,
        Self::Contraste,
        Self::Tutorial,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Curiosidad => "curiosidad",
            Self::Directo => "directo",
            Self::Contraste => "contraste",
            Self::Tutorial => "tutorial",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "directo" => Self::Directo,
            "contraste" => Self::Contraste,
            "tutorial" => Self::Tutorial,
            _ => Self::Curiosidad,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Curiosidad => "Curiosidad",
            Self::Directo => "Directo",
            Self::Contraste => "Contraste",
            Self::Tutorial => "Tutorial",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TitleCandidate {
    pub id: String,
    pub video_id: Option<String>,
    pub topic: String,
    pub angle: TitleAngle,
    pub text: String,
    pub is_favorite: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateTitleRequest {
    pub video_id: Option<String>,
    pub topic: String,
    #[serde(default)]
    pub angle: TitleAngle,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateTitleRequest {
    pub text: Option<String>,
    pub is_favorite: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GenerateTitlesRequest {
    pub topic: String,
    pub video_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateTitlesResponse {
    pub titles: Vec<TitleCandidate>,
    pub source: String,
    pub message: String,
    #[serde(default)]
    pub ai_calls_today: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AiUsage {
    pub date: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScriptDoc {
    pub id: String,
    pub video_id: Option<String>,
    pub title: String,
    pub hook: String,
    pub development: String,
    pub cuts_broll: String,
    pub target_ppm: u32,
    pub updated_at: String,
}

impl ScriptDoc {
    pub fn word_count(&self) -> usize {
        let count = |s: &str| s.split_whitespace().count();
        count(&self.hook) + count(&self.development) + count(&self.cuts_broll)
    }

    pub fn spoken_word_count(&self) -> usize {
        let count = |s: &str| s.split_whitespace().count();
        count(&self.hook) + count(&self.development)
    }

    pub fn estimated_minutes(&self) -> f32 {
        let ppm = if self.target_ppm == 0 {
            150
        } else {
            self.target_ppm
        };
        self.spoken_word_count() as f32 / ppm as f32
    }

    pub fn to_markdown(&self) -> String {
        let words = self.word_count();
        let spoken = self.spoken_word_count();
        let minutes = self.estimated_minutes();
        format!(
            "# {}\n\n- **Palabras totales:** {}\n- **Palabras habladas (Hook + Desarrollo):** {}\n- **Ritmo objetivo:** {} PPM\n- **Duración estimada:** {:.1} min\n- **Actualizado:** {}\n\n## Hook\n\n{}\n\n## Desarrollo\n\n{}\n\n## Cortes / B-roll\n\n{}\n",
            self.title,
            words,
            spoken,
            self.target_ppm,
            minutes,
            self.updated_at,
            self.hook.trim(),
            self.development.trim(),
            self.cuts_broll.trim()
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateScriptRequest {
    pub video_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub hook: String,
    #[serde(default)]
    pub development: String,
    #[serde(default)]
    pub cuts_broll: String,
    pub target_ppm: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateScriptRequest {
    pub title: Option<String>,
    pub hook: Option<String>,
    pub development: Option<String>,
    pub cuts_broll: Option<String>,
    pub target_ppm: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GenerateScriptsRequest {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub hook: String,
    #[serde(default)]
    pub development: String,
    #[serde(default)]
    pub cuts_broll: String,
    #[serde(default)]
    pub target_ppm: Option<u32>,
    #[serde(default)]
    pub min_chars: Option<u32>,
    #[serde(default)]
    pub count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ScriptVariation {
    pub label: String,
    pub hook: String,
    pub development: String,
    pub cuts_broll: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerateScriptsResponse {
    pub variations: Vec<ScriptVariation>,
    pub source: String,
    pub message: String,
    #[serde(default)]
    pub ai_calls_today: u64,
    #[serde(default)]
    pub target_words: u32,
    #[serde(default)]
    pub min_chars: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PublishChecklist {
    pub id: String,
    pub video_id: Option<String>,
    pub video_title: String,
    pub title_seo_ok: bool,
    pub thumbnail_ok: bool,
    pub description_tags_ok: bool,
    pub cards_endscreen_ok: bool,
    pub schedule_ok: bool,
    pub youtube_url: Option<String>,
    pub drive_url: Option<String>,
    pub published_at: Option<String>,
    pub updated_at: String,
}

impl PublishChecklist {
    pub fn completed_count(&self) -> u8 {
        u8::from(self.title_seo_ok)
            + u8::from(self.thumbnail_ok)
            + u8::from(self.description_tags_ok)
            + u8::from(self.cards_endscreen_ok)
            + u8::from(self.schedule_ok)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateChecklistRequest {
    pub video_id: Option<String>,
    pub video_title: String,
    pub youtube_url: Option<String>,
    pub drive_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateChecklistRequest {
    pub video_title: Option<String>,
    pub title_seo_ok: Option<bool>,
    pub thumbnail_ok: Option<bool>,
    pub description_tags_ok: Option<bool>,
    pub cards_endscreen_ok: Option<bool>,
    pub schedule_ok: Option<bool>,
    pub youtube_url: Option<String>,
    pub drive_url: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SnapshotWindow {
    #[serde(rename = "24h")]
    #[default]
    H24,
    #[serde(rename = "7d")]
    D7,
    #[serde(rename = "30d")]
    D30,
}

impl SnapshotWindow {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::H24 => "24h",
            Self::D7 => "7d",
            Self::D30 => "30d",
        }
    }

    pub fn from_db(s: &str) -> Self {
        match s {
            "7d" => Self::D7,
            "30d" => Self::D30,
            _ => Self::H24,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StatSnapshot {
    pub id: String,
    pub video_id: Option<String>,
    pub label: String,
    pub window: SnapshotWindow,
    pub views: u64,
    pub likes: u64,
    pub comments: u64,
    pub ctr: f64,
    pub avg_view_duration_sec: u32,
    pub subscribers_gained: i64,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CreateSnapshotRequest {
    pub video_id: Option<String>,
    pub label: String,
    #[serde(default)]
    pub window: SnapshotWindow,
    pub views: u64,
    pub likes: u64,
    pub comments: u64,
    pub ctr: f64,
    pub avg_view_duration_sec: u32,
    pub subscribers_gained: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelKpis {
    pub id: i64,
    pub channel_handle: String,
    pub subscribers: u64,
    pub total_views: u64,
    pub video_count: u64,
    pub avg_ctr: f64,
    pub avg_retention_pct: f64,
    pub last_synced_at: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct KpiSnapshot {
    pub id: String,
    pub recorded_at: String,
    pub subscribers: u64,
    pub total_views: u64,
    pub video_count: u64,
    pub ctr: Option<f64>,
    pub retention: Option<f64>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelVideo {
    pub video_id: String,
    pub title: String,
    pub published_at: String,
    pub duration_seconds: u32,
    pub is_short: bool,
    pub views: u64,
    pub likes: u64,
    pub comments: u64,
    pub synced_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncVideosResponse {
    pub videos: Vec<ChannelVideo>,
    pub count: usize,
    pub message: String,
}

pub const DEFAULT_THEME: &str = "orbit-dark-purple";
pub const ORBIT_THEMES: [&str; 11] = [
    "orbit-dark-purple",
    "orbit-dark-white",
    "orbit-dark-red",
    "orbit-dark-blue",
    "orbit-dark-yellow",
    "orbit-dark-green",
    "orbit-white-black",
    "orbit-white-purple",
    "orbit-white-yellow",
    "orbit-white-blue",
    "orbit-white-green",
];

pub fn default_theme() -> String {
    DEFAULT_THEME.to_string()
}

pub fn normalize_theme(raw: &str) -> String {
    let trimmed = raw.trim();
    if ORBIT_THEMES.contains(&trimmed) {
        trimmed.to_string()
    } else {
        DEFAULT_THEME.to_string()
    }
}

/// Representación segura de ajustes de API devuelta por GET /api/settings.
/// Las claves nunca se envían en texto plano; siempre van enmascaradas.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppSettings {
    pub channel_handle: String,
    pub youtube_api_key_masked: String,
    pub has_youtube_api_key: bool,
    pub ai_api_key_masked: String,
    pub has_ai_api_key: bool,
    pub updated_at: String,
    #[serde(default = "default_theme")]
    pub theme: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            channel_handle: String::new(),
            youtube_api_key_masked: String::new(),
            has_youtube_api_key: false,
            ai_api_key_masked: String::new(),
            has_ai_api_key: false,
            updated_at: String::new(),
            theme: default_theme(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateAppSettingsRequest {
    pub channel_handle: Option<String>,
    pub youtube_api_key: Option<String>,
    pub ai_api_key: Option<String>,
    #[serde(default)]
    pub clear_youtube_api_key: bool,
    #[serde(default)]
    pub clear_ai_api_key: bool,
    #[serde(default)]
    pub theme: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncResponse {
    pub kpis: ChannelKpis,
    pub message: String,
    pub configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TestSettingsRequest {
    pub channel_handle: Option<String>,
    pub youtube_api_key: Option<String>,
    pub ai_api_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionCheck {
    pub configured: bool,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestSettingsResponse {
    pub youtube: ConnectionCheck,
    pub ai: ConnectionCheck,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportResponse {
    pub imported_ideas: usize,
    pub imported_snapshots: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExportBundle {
    pub exported_at: String,
    pub ideas: Vec<Idea>,
    pub videos: Vec<VideoItem>,
    pub titles: Vec<TitleCandidate>,
    pub scripts: Vec<ScriptDoc>,
    pub checklists: Vec<PublishChecklist>,
    pub snapshots: Vec<StatSnapshot>,
    pub kpis: Option<ChannelKpis>,
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SupportChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SupportChatRequest {
    #[serde(default)]
    pub messages: Vec<SupportChatMessage>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportChatResponse {
    pub reply: String,
    pub source: String,
    pub message: String,
}
