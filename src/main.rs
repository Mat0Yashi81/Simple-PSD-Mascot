#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cache;
mod document;
mod model;
mod panels;
mod stage;
mod tray;

use document::{effective, Document};
use eframe::egui::{self, Color32, ColorImage, Context, Rect, TextureHandle, Ui, ViewportBuilder};
use model::*;
use rand::{seq::SliceRandom, Rng};
use rodio::{Decoder, OutputStream, Sink};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

fn main() -> eframe::Result {
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    if file.as_deref() == Some(Path::new("--inspect-audio")) {
        let result = std::env::args_os()
            .nth(2)
            .ok_or("音声ファイルを指定してください".to_owned())
            .and_then(|path| {
                let file = File::open(path).map_err(|error| error.to_string())?;
                let mut decoder =
                    Decoder::new(BufReader::new(file)).map_err(|error| error.to_string())?;
                decoder.next().ok_or("音声データがありません".to_owned())
            });
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if file.as_deref() == Some(Path::new("--render")) {
        let mut args = std::env::args_os().skip(2);
        let result = args
            .next()
            .zip(args.next())
            .ok_or("Usage: --render input.psd output.png".to_owned())
            .and_then(|(input, output)| {
                let doc = Document::open(Path::new(&input))?;
                let visibility = args
                    .next()
                    .map(|p| read::<Visibility>(Path::new(&p)))
                    .transpose()
                    .map_err(|e| e.to_string())?
                    .unwrap_or_default();
                write_png(Path::new(&output), doc.size, &doc.render(&visibility))
                    .map_err(|error| error.to_string())
            });
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let mut viewport = ViewportBuilder::default()
        .with_inner_size([1200., 780.])
        .with_min_inner_size([740., 490.])
        .with_drag_and_drop(true);
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let show_desktop = std::env::args_os()
        .nth(2)
        .is_some_and(|arg| arg == "--desktop");
    eframe::run_native(
        concat!("Simple PSD Mascot v", env!("CARGO_PKG_VERSION")),
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| {
            let mut app = MascotApp::new(&cc.egui_ctx, file);
            app.stage = show_desktop;
            Ok(Box::new(app))
        }),
    )
}

fn app_icon() -> Option<egui::IconData> {
    let ico = include_bytes!("../app-icon.ico");
    let count = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
    for entry in ico.get(6..6 + count * 16)?.chunks_exact(16) {
        if entry[0] != 128 || entry[1] != 128 {
            continue;
        }
        let length = u32::from_le_bytes(entry[8..12].try_into().ok()?) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().ok()?) as usize;
        return eframe::icon_data::from_png_bytes(ico.get(offset..offset + length)?).ok();
    }
    None
}

fn write_png(path: &Path, size: [usize; 2], rgba: &[u8]) -> std::io::Result<()> {
    let mut encoder = png::Encoder::new(File::create(path)?, size[0] as u32, size[1] as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(rgba)?;
    Ok(())
}

fn seconds(value: f32, maximum: f32) -> Duration {
    Duration::from_secs_f32(value.clamp(0.1, maximum))
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Layers,
    Outfits,
    Motion,
    Expressions,
    Reactions,
    Idle,
    Voice,
    Settings,
}

struct Playback {
    sink: Sink,
    _stream: OutputStream,
    start: Instant,
    idle: bool,
    frozen_mouth: bool,
}

struct TemporaryAction {
    motion: Motion,
    end: Option<Instant>,
    idle: bool,
    duration: Duration,
    voice: String,
}

enum StageEvent {
    Touch(f32, f32),
    Outfit(String),
    Voice(String),
    Hide,
    Activity,
}

type Loading = Receiver<(PathBuf, Result<Arc<Document>, String>)>;
struct Composing {
    state: Visibility,
    cancel: Arc<AtomicBool>,
    result: Receiver<Option<Arc<ColorImage>>>,
}

impl Drop for Composing {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct MascotApp {
    document: Option<Arc<Document>>,
    path: Option<PathBuf>,
    loading: Option<Loading>,
    composing: Option<Composing>,
    outfit_pending: bool,
    warmup: Option<cache::Warmup>,
    settings: Settings,
    data: DocumentSettings,
    voices: Voices,
    settings_file: PathBuf,
    voice_dir: PathBuf,
    playback: Option<Playback>,
    temporary: Option<TemporaryAction>,
    next_blink: Instant,
    blink_end: Option<Instant>,
    mouth_cycle: Instant,
    idle_deadline: Option<Instant>,
    texture: Option<TextureHandle>,
    frames: VecDeque<(Visibility, TextureHandle, Arc<ColorImage>)>,
    last_frame: Option<Visibility>,
    stage: bool,
    desktop_image: Option<Arc<ColorImage>>,
    desktop_window: Option<stage::Stage>,
    tab: Tab,
    ui_icon: Option<TextureHandle>,
    checker: TextureHandle,
    layer_query: String,
    preview_grid: bool,
    status: String,
    preset_name: String,
    expression_name: String,
    preview_mouth: bool,
    reaction_index: usize,
    reaction_drag: Option<([f32; 4], egui::Pos2, bool)>,
    tray: Option<tray::Tray>,
    main_window: windows_sys::Win32::Foundation::HWND,
}

impl MascotApp {
    fn new(ctx: &Context, requested: Option<PathBuf>) -> Self {
        panels::configure_style(ctx);
        let fonts_path = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("Fonts");
        if let Some(bytes) = ["meiryo.ttc", "YuGothM.ttc", "msgothic.ttc", "segoeui.ttf"]
            .iter()
            .find_map(|name| fs::read(fonts_path.join(name)).ok())
        {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("meiryo".into(), egui::FontData::from_owned(bytes));
            for chain in fonts.families.values_mut() {
                chain.push("meiryo".into());
            }
            ctx.set_fonts(fonts);
        }
        let settings_file = settings_dir().join("app-settings.json");
        let settings = read_legacy::<Settings>(&settings_file).unwrap_or_default();
        ctx.set_zoom_factor(settings.font_scale.clamp(75, 200) as f32 / 100.0);
        let voice_dir = runtime_dir().join("voice");
        let mut voices = read::<Voices>(&voice_dir.join("presets.json")).unwrap_or_default();
        voices.presets.retain(|entry| valid_audio_name(&entry.file));
        let mut app = Self {
            document: None,
            path: None,
            loading: None,
            composing: None,
            outfit_pending: false,
            warmup: None,
            data: DocumentSettings::default(),
            voices,
            voice_dir,
            playback: None,
            temporary: None,
            next_blink: Instant::now() + seconds(settings.blink_interval, 60.),
            settings_file,
            settings,
            blink_end: None,
            mouth_cycle: Instant::now(),
            idle_deadline: None,
            texture: None,
            frames: VecDeque::new(),
            last_frame: None,
            stage: false,
            desktop_image: None,
            desktop_window: None,
            tab: Tab::Layers,
            ui_icon: app_icon().map(|icon| {
                ctx.load_texture(
                    "Simple PSD Mascot icon",
                    ColorImage::from_rgba_unmultiplied(
                        [icon.width as usize, icon.height as usize],
                        &icon.rgba,
                    ),
                    egui::TextureOptions::LINEAR,
                )
            }),
            checker: panels::preview_grid_texture(ctx),
            layer_query: String::new(),
            preview_grid: true,
            status: "PSDを開いてください".into(),
            preset_name: String::new(),
            expression_name: String::new(),
            preview_mouth: false,
            reaction_index: 0,
            reaction_drag: None,
            tray: tray::Tray::new(ctx).ok(),
            main_window: std::ptr::null_mut(),
        };
        if let Some(path) = requested.or_else(|| app.settings.last_psd_path.clone()) {
            app.load(ctx, path);
        }
        app
    }

    fn load(&mut self, ctx: &Context, path: PathBuf) {
        self.status = "PSDを読み込み中…".into();
        let (sender, receiver) = mpsc::channel();
        let context = ctx.clone();
        self.loading = Some(receiver);
        std::thread::spawn(move || {
            let path = std::path::absolute(&path).unwrap_or(path);
            let result = Document::open(&path);
            let _ = sender.send((path, result));
            context.request_repaint();
        });
    }

    fn finish_load(&mut self, path: PathBuf, doc: Arc<Document>) {
        let data_path = document_path(&path);
        let mut data: DocumentSettings = self.read_config(&data_path);
        if data.motion.roles.is_empty() {
            if let Ok(value) = read::<serde_json::Value>(&data_path) {
                if let Some(roles) = value.get("roles") {
                    data.motion.roles = serde_json::from_value(roles.clone()).unwrap_or_default();
                }
            }
            if !data_path.exists() {
                data.motion = default_motion(&doc);
            }
        }
        let mut visibility = Visibility::new();
        document::visit(&doc.nodes, 0, &mut |node, _| {
            visibility.insert(
                node.key.clone(),
                data.visibility
                    .get(&node.key)
                    .copied()
                    .unwrap_or(node.visible),
            );
        });
        data.visibility = visibility;
        for key in data
            .motion
            .roles
            .values()
            .chain(
                data.expression_presets
                    .values()
                    .flat_map(|m| m.roles.values()),
            )
            .flatten()
        {
            if !data.expression_layers.contains(key) {
                data.expression_layers.push(key.clone());
            }
        }
        self.data = data;
        self.layer_query.clear();
        self.document = Some(doc);
        self.settings.last_psd_path = Some(path.clone());
        self.path = Some(path);
        self.temporary = None;
        self.playback = None;
        self.texture = None;
        self.desktop_image = None;
        self.desktop_window = None;
        self.frames.clear();
        self.last_frame = None;
        self.outfit_pending = false;
        self.composing = None;
        self.warmup = None;
        self.reaction_index = 0;
        self.idle_deadline = None;
    }

    fn read_config<T: serde::de::DeserializeOwned + Default>(&mut self, path: &Path) -> T {
        match read_legacy(path) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => T::default(),
            Err(error) => {
                self.status = format!("設定の読み込みに失敗しました · {error}");
                T::default()
            }
        }
    }

    fn play(&mut self, id: &str) {
        self.play_from(id, false);
    }

    fn play_from(&mut self, id: &str, idle: bool) {
        let Some(entry) = self.voices.presets.iter().find(|v| v.id == id) else {
            self.status = "指定されたセリフが見つかりません".into();
            return;
        };
        let frozen_mouth = self.mouth_open();
        let result = (|| -> Result<Playback, Box<dyn std::error::Error>> {
            let source = Decoder::new(BufReader::new(File::open(
                self.voice_dir.join(&entry.file),
            )?))?;
            let (stream, handle) = OutputStream::try_default()?;
            let sink = Sink::try_new(&handle)?;
            sink.append(source);
            Ok(Playback {
                sink,
                _stream: stream,
                start: Instant::now(),
                idle,
                frozen_mouth,
            })
        })();
        match result {
            Ok(playback) => self.playback = Some(playback),
            Err(error) => self.status = format!("再生できませんでした · {error}"),
        }
    }

    fn run_action(&mut self, action: Action, idle: bool) {
        let Some(motion) = self
            .data
            .expression_presets
            .get(&action.expression)
            .cloned()
        else {
            if !action.voice.is_empty() {
                self.play_from(&action.voice, idle);
            } else {
                self.status = "有効な表情またはセリフを指定してください".into();
            }
            return;
        };
        self.temporary = Some(TemporaryAction {
            motion,
            end: None,
            idle,
            duration: seconds(action.duration, 600.),
            voice: action.voice,
        });
    }

    fn expression_frame_shown(&mut self) {
        let Some(action) = self
            .temporary
            .as_mut()
            .filter(|action| action.end.is_none())
        else {
            return;
        };
        action.end = Some(Instant::now() + action.duration);
        let idle = action.idle;
        let voice = std::mem::take(&mut action.voice);
        if !voice.is_empty() {
            self.play_from(&voice, idle);
        }
    }

    fn motion_state(&self) -> &Motion {
        self.temporary
            .as_ref()
            .map_or(&self.data.motion, |action| &action.motion)
    }

    fn mouth_open(&self) -> bool {
        if let Some(playback) = &self.playback {
            return match self.settings.voice_mouth_mode.as_str() {
                "open" => true,
                "flap" => playback.start.elapsed().as_millis() % 280 < 120,
                _ => playback.frozen_mouth,
            };
        }
        self.preview_mouth
            || (self.motion_state().lipsync && self.mouth_cycle.elapsed().as_millis() % 280 < 120)
    }

    fn activity(&mut self) {
        self.idle_deadline = None;
        if self.temporary.as_ref().is_some_and(|action| action.idle) {
            self.temporary = None;
        }
        if self.playback.as_ref().is_some_and(|audio| audio.idle) {
            self.playback = None;
        }
    }

    fn tick(&mut self, ctx: &Context) {
        let now = Instant::now();
        if self.playback.as_ref().is_some_and(|a| a.sink.empty()) {
            self.playback = None;
        }
        if self
            .temporary
            .as_ref()
            .and_then(|a| a.end)
            .is_some_and(|end| end <= now)
        {
            self.temporary = None;
        }
        if self.blink_end.is_some_and(|end| end <= now) {
            self.blink_end = None;
        }
        if !self.outfit_pending && now >= self.next_blink {
            self.blink_end = Some(now + Duration::from_millis(140));
            self.next_blink = now + seconds(self.settings.blink_interval, 60.);
        }
        if self.stage
            && self.texture.is_some()
            && self.data.idle.enabled
            && self.loading.is_none()
            && self.warmup.is_none()
            && self.temporary.is_none()
            && self.playback.is_none()
        {
            if self.idle_deadline.is_none() {
                let a = self.data.idle.min_seconds.clamp(0.1, 86400.);
                let b = self.data.idle.max_seconds.clamp(0.1, 86400.);
                self.idle_deadline =
                    Some(now + seconds(rand::thread_rng().gen_range(a.min(b)..=a.max(b)), 86400.));
            }
            if self.idle_deadline.is_some_and(|end| end <= now)
                && self.temporary.is_none()
                && self.playback.is_none()
            {
                self.idle_deadline = None;
                let candidates: Vec<_> = self
                    .data
                    .idle
                    .actions
                    .iter()
                    .filter(|a| {
                        a.enabled
                            && (self.data.expression_presets.contains_key(&a.expression)
                                || self.voices.presets.iter().any(|v| v.id == a.voice))
                    })
                    .collect();
                if let Some(action) = candidates.choose(&mut rand::thread_rng()) {
                    self.run_action((*action).clone(), true);
                }
            }
        } else {
            self.idle_deadline = None;
        }
        if self.document.is_some() {
            ctx.request_repaint_after(
                if self.playback.is_some()
                    || self.blink_end.is_some()
                    || self.motion_state().lipsync
                {
                    Duration::from_millis(50)
                } else {
                    Duration::from_millis(250).min(self.next_blink.saturating_duration_since(now))
                },
            );
        }
    }

    fn frame(&mut self, ctx: &Context) {
        let Some(doc) = self.document.clone() else {
            return;
        };
        let state = effective(
            &self.data.visibility,
            self.motion_state(),
            &self.data.expression_layers,
            !self.outfit_pending && self.blink_end.is_some(),
            !self.outfit_pending && self.mouth_open(),
        );
        if let Some(job) = &self.composing {
            if self.outfit_pending && job.state != state {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        let mut completed = None;
        if let Some(job) = &self.composing {
            match job.result.try_recv() {
                Ok(result) => {
                    let job = self.composing.take().unwrap();
                    if let Some(image) = result {
                        let texture = ctx.load_texture(
                            "PSD",
                            egui::ImageData::Color(image.clone()),
                            egui::TextureOptions::LINEAR,
                        );
                        if self.frames.len() >= 8 {
                            self.frames.pop_front();
                        }
                        self.frames.push_back((job.state.clone(), texture, image));
                        completed = Some(self.frames.len() - 1);
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.composing = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let ready = self.last_frame.as_ref() == Some(&state);
        if let Some(index) = self
            .frames
            .iter()
            .position(|(key, _, _)| *key == state)
            .or_else(|| {
                (!ready && !self.outfit_pending)
                    .then_some(completed)
                    .flatten()
            })
        {
            let cached = self.frames.remove(index).unwrap();
            self.last_frame = Some(cached.0.clone());
            self.texture = Some(cached.1.clone());
            self.desktop_image = Some(cached.2.clone());
            self.frames.push_back(cached);
        }

        if self.last_frame.as_ref() == Some(&state) {
            if std::mem::take(&mut self.outfit_pending) {
                self.next_blink = Instant::now() + seconds(self.settings.blink_interval, 60.);
            }
            self.expression_frame_shown();
        } else if self.composing.is_none() {
            self.compose(ctx, doc, state);
        }
    }

    fn compose(&mut self, ctx: &Context, doc: Arc<Document>, state: Visibility) {
        let (send, result) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        self.composing = Some(Composing {
            state: state.clone(),
            result,
            cancel: cancel.clone(),
        });
        let ctx = ctx.clone();
        let log = self.settings.log_enabled;
        std::thread::spawn(move || {
            use std::io::Write;
            let started = Instant::now();
            let Some(prepared) = doc.cache.prepare(&doc, &state, &cancel) else {
                let _ = send.send(None);
                ctx.request_repaint();
                return;
            };
            let image = Arc::new(prepared.image);
            let render_ms = started.elapsed().as_millis();
            if send.send(Some(image.clone())).is_err() {
                return;
            }
            ctx.request_repaint();
            if let Some(write) = prepared.write_to {
                doc.cache.store(write, &image, false);
            }
            if log {
                let dir = runtime_dir().join("logs");
                if fs::create_dir_all(&dir).is_ok() {
                    if let Ok(mut file) = fs::OpenOptions::new()
                        .append(true)
                        .create(true)
                        .open(dir.join("rust-performance.jsonl"))
                    {
                        let _ = writeln!(file, "{{\"render_ms\":{render_ms}}}");
                    }
                }
            }
        });
    }

    fn apply_outfit(&mut self, name: &str) {
        if let Some(preset) = self.data.presets.get(name) {
            let mut changed = self.temporary.take().is_some();
            for (key, visible) in preset {
                if let Some(current) = self.data.visibility.get_mut(key) {
                    changed |= *current != *visible;
                    *current = *visible;
                }
            }
            if changed {
                self.outfit_pending = true;
                self.blink_end = None;
            }
        }
    }

    fn start_warmup(&mut self, ctx: &Context, scope: cache::Scope) {
        if let Some(doc) = &self.document {
            self.warmup = Some(cache::start(
                Arc::clone(doc),
                self.data.clone(),
                ctx.clone(),
                scope,
            ));
        }
    }

    fn poll_warmup(&mut self) {
        let Some(job) = &mut self.warmup else { return };
        while let Ok(message) = job.progress.try_recv() {
            match message {
                cache::Progress::Frame(done, total) => job.counts = (done, total),
                cache::Progress::Done(cancelled) => {
                    self.status = if cancelled {
                        "事前キャッシュ生成を中止しました"
                    } else {
                        "事前キャッシュ生成が完了しました"
                    }
                    .into();
                    self.warmup = None;
                    return;
                }
            }
        }
    }

    fn stage_ui(&mut self, ctx: &Context) {
        if !self.stage {
            self.desktop_window = None;
            return;
        }
        let (Some(texture), Some(image)) = (&self.texture, &self.desktop_image) else {
            return;
        };
        if self.desktop_window.is_none() {
            match stage::Stage::new(ctx, self.main_window) {
                Ok(window) => self.desktop_window = Some(window),
                Err(error) => {
                    self.status = format!("マスコットウィンドウを作成できませんでした · {error}");
                    self.stage = false;
                    return;
                }
            }
        }
        let window = self.desktop_window.as_mut().unwrap();
        let menus = stage::Menus {
            outfits: ordered(&self.data.presets, &self.data.preset_order)
                .into_iter()
                .filter(|name| self.data.outfit_menu.contains(name))
                .collect(),
            voices: self
                .voices
                .presets
                .iter()
                .filter(|voice| voice.voice)
                .map(|voice| (voice.id.clone(), voice.name.clone()))
                .collect(),
        };
        let scale = self.settings.desktop_scale.clamp(10, 300) as f32 / 100.0
            * ctx.native_pixels_per_point().unwrap_or(1.0);
        if let Err(error) = window.update(texture.id(), image, scale, self.settings.topmost, menus)
        {
            self.status = format!("マスコットを描画できませんでした · {error}");
            self.stage = false;
            self.desktop_window = None;
            return;
        }
    }

    fn handle_stage_events(&mut self) {
        let events = self
            .desktop_window
            .as_ref()
            .map_or_else(Vec::new, stage::Stage::events);
        for event in events {
            self.activity();
            match event {
                StageEvent::Activity => (),
                StageEvent::Hide => self.stage = false,
                StageEvent::Outfit(name) => self.apply_outfit(&name),
                StageEvent::Voice(id) => self.play(&id),
                StageEvent::Touch(x, y) => {
                    let target = self.data.reactions.iter().rev().find(|region| {
                        let [l, t, w, h] = region.rect;
                        x >= l && x <= l + w && y >= t && y <= t + h
                    });
                    if let Some(region) = target {
                        self.run_action(region.action.clone(), false);
                    }
                }
            }
        }
    }
}

fn smaller_image(size: [usize; 2], pixels: &[u8]) -> ColorImage {
    let [width, height] = size;
    let divisor = width.max(height).div_ceil(2048);
    if divisor == 1 {
        return ColorImage::from_rgba_unmultiplied(size, pixels);
    }
    let out = [width.div_ceil(divisor), height.div_ceil(divisor)];
    let mut scaled = Vec::with_capacity(out[0] * out[1] * 4);
    for y in 0..out[1] {
        for x in 0..out[0] {
            let offset = (y * divisor * width + x * divisor) * 4;
            scaled.extend_from_slice(&pixels[offset..offset + 4]);
        }
    }
    ColorImage::from_rgba_unmultiplied(out, &scaled)
}

fn valid_audio_name(name: &str) -> bool {
    !name.contains(['/', '\\', ':'])
        && Path::new(name)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| {
                ["wav", "mp3", "ogg"]
                    .iter()
                    .any(|v| e.eq_ignore_ascii_case(v))
            })
}

fn default_motion(doc: &Document) -> Motion {
    let candidates: [(&str, &[&str]); 4] = [
        (
            "eye_open",
            &["開き目", "目開", "通常目", "eye_open", "eyes_open"],
        ),
        (
            "eye_closed",
            &[
                "閉じ目",
                "目閉",
                "まばたき",
                "瞬き",
                "eye_close",
                "eyes_closed",
                "blink",
            ],
        ),
        (
            "mouth_open",
            &["口開", "開口", "口パク", "mouth_open", "mouthopen"],
        ),
        (
            "mouth_closed",
            &["口閉", "閉口", "mouth_closed", "mouthclose"],
        ),
    ];
    let mut motion = Motion::default();
    document::visit(&doc.nodes, 0, &mut |node, _| {
        let name = node.name.to_lowercase();
        for (role, terms) in candidates {
            if terms.iter().any(|term| name.contains(term)) {
                motion
                    .roles
                    .entry(role.into())
                    .or_insert_with(|| Some(node.key.clone()));
            }
        }
    });
    motion
}

fn uv_rect() -> Rect {
    Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1., 1.))
}

impl eframe::App for MascotApp {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0., 0., 0., 0.]
    }

    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(handle) = frame.window_handle() {
            if let RawWindowHandle::Win32(handle) = handle.as_raw() {
                self.main_window = handle.hwnd.get() as _;
            }
        }
        if let Some(tray) = &self.tray {
            tray.poll(ctx);
        }
        self.poll_warmup();
        let prev_settings = self.settings.clone();
        if let Some((path, result)) = self.loading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.loading = None;
            match result {
                Ok(doc) => {
                    self.status = path.display().to_string();
                    self.finish_load(path, doc);
                }
                Err(error) => {
                    self.status = format!("PSDを開けませんでした · {} · {error}", path.display())
                }
            }
        }
        let prev_data = self.data.clone();
        let prev_voices = self.voices.clone();
        self.handle_stage_events();
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .find_map(|file| file.path.clone())
        });
        if let Some(path) = dropped {
            self.load(ctx, path);
        }
        if ctx.input(|i| !i.events.is_empty()) {
            self.activity();
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
            self.open_psd(ctx);
        }
        egui::TopBottomPanel::top("toolbar")
            .frame(panels::chrome(true))
            .show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("status")
            .frame(panels::chrome(false))
            .show(ctx, |ui| self.status_bar(ui));
        let max_panel = (ctx.screen_rect().width() * 0.56).min(610.0);
        egui::SidePanel::left("controls")
            .resizable(true)
            .default_width(365.0_f32.min(max_panel))
            .width_range(270.0_f32.min(max_panel)..=max_panel)
            .frame(panels::panel_frame())
            .show(ctx, |ui| self.controls(ui));
        self.tick(ctx);
        self.frame(ctx);
        egui::CentralPanel::default()
            .frame(panels::preview_frame())
            .show(ctx, |ui| self.preview(ui));
        self.stage_ui(ctx);
        if self.settings != prev_settings {
            if let Err(error) = write(&self.settings_file, &self.settings) {
                self.status = format!("設定を保存できませんでした · {error}");
            }
            if self.settings.font_scale != prev_settings.font_scale {
                ctx.set_zoom_factor(self.settings.font_scale as f32 / 100.0);
            }
        }
        if self.data != prev_data {
            if let Some(path) = &self.path {
                if let Err(error) = write(&document_path(path), &self.data) {
                    self.status = format!("PSD設定を保存できませんでした · {error}");
                }
            }
        }
        if self.voices != prev_voices {
            self.voices.schema_version = 1;
            if let Err(error) = write(&self.voice_dir.join("presets.json"), &self.voices) {
                self.status = format!("セリフを保存できませんでした · {error}");
            }
        }
    }
}
