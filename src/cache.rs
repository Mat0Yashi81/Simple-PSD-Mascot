use super::*;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
};

const NAMESPACE: &str = "rust-v1";

#[derive(Clone)]
pub struct Cache {
    pub dir: PathBuf,
    gate: Arc<Mutex<()>>,
    generation: Arc<AtomicU64>,
}

impl Cache {
    pub fn new(path: &Path, bytes: &[u8]) -> Self {
        let mut hash = Sha256::new();
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update(bytes);
        let dir = runtime_dir()
            .join("cache")
            .join(NAMESPACE)
            .join(format!("{:x}", hash.finalize()));
        Self {
            dir,
            gate: Arc::new(Mutex::new(())),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    pub fn image(&self, doc: &Document, state: &Visibility) -> ColorImage {
        let frame = self.prepare(doc, state, &AtomicBool::new(false)).unwrap();
        if let Some(write) = frame.write_to {
            self.store(write, &frame.image, true);
        }
        frame.image
    }

    pub fn prepare(
        &self,
        doc: &Document,
        state: &Visibility,
        cancel: &AtomicBool,
    ) -> Option<Prepared> {
        let key = format!("{:x}", Sha256::digest(serde_json::to_vec(state).unwrap()));
        let path = self.dir.join(format!("{key}.png"));
        let generation = self.generation.load(Ordering::Relaxed);
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if let Ok(image) = read_image(&path) {
            return Some(Prepared {
                image,
                write_to: None,
            });
        }
        let pixels = doc.render_until_cancelled(state, cancel)?;
        Some(Prepared {
            image: smaller_image(doc.size, &pixels),
            write_to: Some(CacheWrite { path, generation }),
        })
    }

    pub fn store(&self, write: CacheWrite, image: &ColorImage, wait: bool) {
        let guard = if wait {
            self.gate.lock().ok()
        } else {
            self.gate.try_lock().ok()
        };
        let Some(_guard) = guard else { return };
        if self.generation.load(Ordering::Relaxed) != write.generation {
            return;
        }
        let rgba: Vec<_> = image
            .pixels
            .iter()
            .flat_map(|pixel| match pixel.a() {
                0 | 255 => pixel.to_array(),
                _ => pixel.to_srgba_unmultiplied(),
            })
            .collect();
        if fs::create_dir_all(&self.dir).is_ok() {
            let tmp = self.dir.join(format!("{}.tmp", id()));
            let result =
                write_png(&tmp, image.size, &rgba).and_then(|_| fs::rename(&tmp, write.path));
            if result.is_err() {
                let _ = fs::remove_file(tmp);
            }
        }
    }

    pub fn clear(&self) -> io::Result<()> {
        let _guard = self
            .gate
            .lock()
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.generation.fetch_add(1, Ordering::Relaxed);
        match fs::remove_dir_all(&self.dir) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

pub struct Prepared {
    pub image: ColorImage,
    pub write_to: Option<CacheWrite>,
}

pub struct CacheWrite {
    path: PathBuf,
    generation: u64,
}

fn read_image(path: &Path) -> io::Result<ColorImage> {
    let mut reader = png::Decoder::new(File::open(path)?).read_info()?;
    let info = reader.info();
    if info.width > 2048
        || info.height > 2048
        || info.color_type != png::ColorType::Rgba
        || info.bit_depth != png::BitDepth::Eight
    {
        return Err(io::Error::other("invalid cache PNG"));
    }
    let mut pixels = vec![0; reader.output_buffer_size()];
    let frame = reader.next_frame(&mut pixels)?;
    Ok(ColorImage::from_rgba_unmultiplied(
        [frame.width as usize, frame.height as usize],
        &pixels[..frame.buffer_size()],
    ))
}

#[derive(Clone, Copy)]
pub enum Scope {
    All,
    Outfits,
    Expressions,
    Current,
}

pub enum Progress {
    Frame(usize, usize),
    Done(bool),
}

pub struct Warmup {
    pub progress: Receiver<Progress>,
    pub cancel: Arc<AtomicBool>,
    pub counts: (usize, usize),
}

impl Drop for Warmup {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub fn start(doc: Arc<Document>, data: DocumentSettings, ctx: Context, scope: Scope) -> Warmup {
    let (sender, progress) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let mut outfits = vec![data.visibility.clone()];
        if matches!(scope, Scope::All | Scope::Outfits) {
            outfits.extend(data.presets.values().map(|preset| {
                let mut state = data.visibility.clone();
                state.extend(preset.clone());
                state
            }));
        }
        let mut motions = vec![&data.motion];
        if matches!(scope, Scope::All | Scope::Expressions) {
            motions.extend(data.expression_presets.values());
        }
        let mut states = BTreeSet::new();
        for outfit in &outfits {
            for motion in &motions {
                if cancelled.load(Ordering::Relaxed) {
                    let _ = sender.send(Progress::Done(true));
                    ctx.request_repaint();
                    return;
                }
                let blink = motion.roles.get("eye_closed").is_some_and(Option::is_some);
                let mouth = motion.roles.get("mouth_open").is_some_and(Option::is_some);
                for eyes_closed in [false, true].into_iter().take(1 + blink as usize) {
                    for mouth_open in [false, true].into_iter().take(1 + mouth as usize) {
                        states.insert(effective(
                            outfit,
                            motion,
                            &data.expression_layers,
                            eyes_closed,
                            mouth_open,
                        ));
                    }
                }
            }
        }
        let total = states.len();
        for (i, state) in states.into_iter().enumerate() {
            if cancelled.load(Ordering::Relaxed) {
                break;
            }
            doc.cache.image(&doc, &state);
            let _ = sender.send(Progress::Frame(i + 1, total));
            ctx.request_repaint();
        }
        let _ = sender.send(Progress::Done(cancelled.load(Ordering::Relaxed)));
        ctx.request_repaint();
    });
    Warmup {
        progress,
        cancel,
        counts: (0, 0),
    }
}
