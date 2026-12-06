use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

pub type Visibility = BTreeMap<String, bool>;
pub const ROLES: [(&str, &str); 6] = [
    ("brow", "眉"),
    ("eye_open", "開いた目"),
    ("eye_closed", "閉じた目"),
    ("mouth_closed", "閉じた口"),
    ("mouth_open", "開いた口"),
    ("accessory", "アクセサリ"),
];

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Motion {
    pub roles: BTreeMap<String, Option<String>>,
    pub lipsync: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Action {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub expression: String,
    pub voice: String,
    pub duration: f32,
}

pub fn id() -> String {
    format!("{:032x}", rand::random::<u128>())
}

impl Default for Action {
    fn default() -> Self {
        Self {
            id: id(),
            name: "放置アクション".into(),
            enabled: true,
            expression: String::new(),
            voice: String::new(),
            duration: 2.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reaction {
    pub rect: [f32; 4],
    #[serde(flatten)]
    pub action: Action,
}

impl Default for Reaction {
    fn default() -> Self {
        Self {
            rect: [0.25, 0.25, 0.5, 0.5],
            action: Action {
                name: "当たり判定".into(),
                ..Action::default()
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Idle {
    pub enabled: bool,
    pub min_seconds: f32,
    pub max_seconds: f32,
    pub actions: Vec<Action>,
}

impl Default for Idle {
    fn default() -> Self {
        Self {
            enabled: true,
            min_seconds: 30.0,
            max_seconds: 60.0,
            actions: vec![],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DocumentSettings {
    pub schema_version: u32,
    pub visibility: Visibility,
    pub presets: BTreeMap<String, Visibility>,
    pub preset_order: Vec<String>,
    pub outfit_menu: Vec<String>,
    pub expression_presets: BTreeMap<String, Motion>,
    pub expression_order: Vec<String>,
    pub expression_layers: Vec<String>,
    pub motion: Motion,
    pub reactions: Vec<Reaction>,
    pub idle: Idle,
}

impl Default for DocumentSettings {
    fn default() -> Self {
        Self {
            schema_version: 7,
            visibility: Visibility::new(),
            presets: BTreeMap::new(),
            preset_order: vec![],
            outfit_menu: vec![],
            expression_presets: BTreeMap::new(),
            expression_order: vec![],
            expression_layers: vec![],
            motion: Motion::default(),
            reactions: vec![],
            idle: Idle::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub desktop_scale: u32,
    pub blink_interval: f32,
    pub voice_mouth_mode: String,
    pub font_scale: u32,
    pub topmost: bool,
    pub log_enabled: bool,
    pub last_psd_path: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            desktop_scale: 100,
            blink_interval: 3.5,
            voice_mouth_mode: "flap".into(),
            font_scale: 100,
            topmost: true,
            log_enabled: false,
            last_psd_path: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub file: String,
    #[serde(default)]
    pub voice: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voices {
    pub schema_version: u32,
    pub presets: Vec<Voice>,
}

pub fn settings_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(runtime_dir)
        .join("PSD Mascot")
        .join("PSD Mascot")
}

pub fn runtime_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn document_path(path: &Path) -> PathBuf {
    use caseless::Caseless;
    let folded: String = path.to_string_lossy().chars().default_case_fold().collect();
    let digest = format!("{:x}", Sha256::digest(folded.as_bytes()));
    settings_dir().join(format!("{}.json", &digest[..20]))
}

pub fn read<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    serde_json::from_slice(&fs::read(path)?).map_err(io::Error::other)
}

pub fn read_legacy<T: DeserializeOwned>(path: &Path) -> io::Result<T> {
    let result = read(path);
    if !result
        .as_ref()
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        return result;
    }
    let Some(parent) = path.parent() else {
        return result;
    };
    let Some(name) = path.file_name() else {
        return result;
    };
    for version in [
        "v0.4.1", "v0.4.0", "v0.3.9", "v0.3.8", "v0.3.6", "v0.3.5", "v0.3.4", "v0.3.3", "v0.3.2",
        "v0.3.1", "v0.3.0", "v0.2.2",
    ] {
        let legacy = parent.join(version).join(name);
        if let Ok(bytes) = fs::read(legacy) {
            if let Ok(value) = serde_json::from_slice(&bytes) {
                let _ = write_bytes(path, &bytes);
                return Ok(value);
            }
        }
    }
    result
}

pub fn write<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(io::Error::other)?;
    write_bytes(path, &bytes)
}

fn write_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = path.with_extension(format!("{}.tmp", id()));
    let result = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

pub fn ordered<V>(map: &BTreeMap<String, V>, order: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for name in order.iter().chain(map.keys()) {
        if map.contains_key(name) && !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

pub fn move_item<T>(items: &mut [T], index: usize, step: isize) {
    if let Some(other) = index.checked_add_signed(step).filter(|i| *i < items.len()) {
        items.swap(index, other);
    }
}
