use crate::model::{Motion, Visibility};
use psd::{BlendMode, Psd};
use std::{fs, path::Path, sync::Arc};

pub struct Node {
    pub key: String,
    pub name: String,
    pub visible: bool,
    pub children: Vec<Node>,
    pub layer: Option<usize>,
    opacity: u8,
    mode: BlendMode,
}

struct Layer {
    pixels: Vec<u8>,
    bounds: [usize; 4],
    opacity: u8,
    mode: BlendMode,
    clipped: bool,
}

pub struct Document {
    pub size: [usize; 2],
    pub cache: crate::cache::Cache,
    pub nodes: Vec<Node>,
    layers: Vec<Layer>,
    merged: Option<Vec<u8>>,
    profile: Option<Vec<u8>>,
}

impl Document {
    pub fn open(path: &Path) -> Result<Arc<Self>, String> {
        let bytes = fs::read(path).map_err(|error| error.to_string())?;
        std::panic::catch_unwind(|| Self::decode(&bytes, path))
            .map_err(|_| "PSDのデコードに失敗しました".to_string())?
            .map(Arc::new)
    }

    fn decode(bytes: &[u8], path: &Path) -> Result<Self, String> {
        let header = bytes.get(..26).ok_or("PSDヘッダーがありません")?;
        if &header[..6] != b"8BPS\0\x01"
            || header[22..24] != [0, 8]
            || !matches!(header[24..26], [0, 1] | [0, 3])
        {
            return Err("RGBまたはグレースケールの8ビットPSDを選択してください".into());
        }
        let height = u32::from_be_bytes(header[14..18].try_into().unwrap()) as usize;
        let width = u32::from_be_bytes(header[18..22].try_into().unwrap()) as usize;
        if width == 0 || height == 0 || width.saturating_mul(height) > 32_000_000 {
            return Err("PSDのキャンバスサイズが範囲外です".into());
        }
        let psd = Psd::from_bytes(bytes).map_err(|error| format!("{error:?}"))?;
        let nodes = build_nodes(&psd, None, "");
        let mut layers = Vec::new();
        let mut decoded_bytes = 0usize;
        for layer in psd.layers() {
            let clip_x = |x: i32| (x.max(0) as usize).min(width);
            let clip_y = |y: i32| (y.max(0) as usize).min(height);
            let bounds = [
                clip_x(layer.layer_left()),
                clip_y(layer.layer_top()),
                clip_x(layer.layer_right().saturating_add(1)),
                clip_y(layer.layer_bottom().saturating_add(1)),
            ];
            let [left, top, right, bottom] = bounds;
            let mut pixels = Vec::new();
            if right > left && bottom > top {
                decoded_bytes += (right - left) * (bottom - top) * 4;
                if decoded_bytes > 512 * 1024 * 1024 {
                    return Err("レイヤー画像を展開すると512 MiBを超えます".into());
                }
                let rgba = layer.rgba();
                for y in top..bottom {
                    pixels
                        .extend_from_slice(&rgba[(y * width + left) * 4..(y * width + right) * 4]);
                }
            }
            layers.push(Layer {
                pixels,
                bounds,
                opacity: layer.opacity(),
                mode: layer.blend_mode(),
                clipped: layer.is_clipping_mask(),
            });
        }
        let merged = layers.is_empty().then(|| psd.rgba());
        Ok(Self {
            size: [width, height],
            nodes,
            layers,
            merged,
            profile: icc_profile(bytes).map(<[u8]>::to_vec),
            cache: crate::cache::Cache::new(path, bytes),
        })
    }

    pub fn render(&self, visible: &Visibility) -> Vec<u8> {
        self.render_until_cancelled(visible, &std::sync::atomic::AtomicBool::new(false))
            .unwrap()
    }

    pub fn render_until_cancelled(
        &self,
        visible: &Visibility,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Option<Vec<u8>> {
        use std::sync::atomic::Ordering::Relaxed;
        let [width, height] = self.size;
        let mut result = if let Some(merged) = &self.merged {
            merged.clone()
        } else {
            let mut result = vec![0; width * height * 4];
            let row_bytes = width * 4;
            let rows_per_chunk = (128 * 1024 / row_bytes).max(1);
            for (index, chunk) in result.chunks_mut(rows_per_chunk * row_bytes).enumerate() {
                if cancel.load(Relaxed) {
                    return None;
                }
                let first_row = index * rows_per_chunk;
                self.render_nodes(
                    &self.nodes,
                    visible,
                    first_row,
                    first_row + chunk.len() / row_bytes,
                    chunk,
                );
            }
            result
        };
        if cancel.load(Relaxed) {
            return None;
        }
        if let Some(profile) = &self.profile {
            use moxcms::{ColorProfile, Layout, TransformOptions};
            if let Ok(source) = ColorProfile::new_from_slice(profile) {
                if let Ok(transform) = source.create_transform_8bit(
                    Layout::Rgba,
                    &ColorProfile::new_srgb(),
                    Layout::Rgba,
                    TransformOptions::default(),
                ) {
                    let mut converted = vec![0; result.len()];
                    if transform.transform(&result, &mut converted).is_ok() {
                        result = converted;
                    }
                }
            }
        }
        (!cancel.load(Relaxed)).then_some(result)
    }

    fn render_nodes(
        &self,
        nodes: &[Node],
        visible: &Visibility,
        first_row: usize,
        last_row: usize,
        result: &mut [u8],
    ) {
        let mut base: Option<&Layer> = None;
        for node in nodes {
            let shown = visible.get(&node.key).copied().unwrap_or(node.visible);
            let Some(index) = node.layer else {
                if shown && node.opacity != 0 {
                    let pass_through = matches!(node.mode, BlendMode::PassThrough);
                    if pass_through && node.opacity == 255 {
                        self.render_nodes(&node.children, visible, first_row, last_row, result);
                    } else {
                        let mut group = if pass_through {
                            result.to_vec()
                        } else {
                            vec![0; result.len()]
                        };
                        self.render_nodes(&node.children, visible, first_row, last_row, &mut group);
                        for (dst, src) in result.chunks_exact_mut(4).zip(group.chunks_exact(4)) {
                            if pass_through {
                                interpolate(dst, src, node.opacity);
                            } else {
                                blend(dst, src, node.opacity, node.mode, 1.0);
                            }
                        }
                    }
                }
                base = None;
                continue;
            };
            let layer = &self.layers[index];
            if shown && (!layer.clipped || base.is_some()) {
                let [left, top, right, bottom] = layer.bounds;
                for y in top.max(first_row)..bottom.min(last_row) {
                    for x in left..right {
                        let offset = ((y - top) * (right - left) + x - left) * 4;
                        let source = &layer.pixels[offset..offset + 4];
                        let dest = ((y - first_row) * self.size[0] + x) * 4;
                        let mask = if layer.clipped {
                            base.map_or(0.0, |l| l.alpha(x, y))
                        } else {
                            1.0
                        };
                        blend(
                            &mut result[dest..dest + 4],
                            source,
                            layer.opacity,
                            layer.mode,
                            mask,
                        );
                    }
                }
            }
            if !layer.clipped {
                base = shown.then_some(layer);
            }
        }
    }
}

impl Layer {
    fn alpha(&self, x: usize, y: usize) -> f32 {
        let [left, top, right, bottom] = self.bounds;
        if x < left || x >= right || y < top || y >= bottom {
            return 0.0;
        }
        self.pixels[((y - top) * (right - left) + x - left) * 4 + 3] as f32 / 255.0
    }
}

fn build_nodes(psd: &Psd, parent: Option<u32>, prefix: &str) -> Vec<Node> {
    let mut entries = Vec::new();
    for (i, layer) in psd.layers().iter().enumerate() {
        if layer.parent_id() == parent {
            entries.push((
                i,
                1,
                0,
                Some(i),
                layer.name(),
                layer.visible(),
                layer.opacity(),
                layer.blend_mode(),
            ));
        }
    }
    let start = psd.layers().as_ptr() as usize;
    for (id, group) in psd.groups() {
        if group.parent_id() == parent {
            let layers = psd.get_group_sub_layers(id).unwrap();
            let offset = (layers.as_ptr() as usize - start) / std::mem::size_of::<psd::PsdLayer>();
            entries.push((
                offset + layers.len(),
                0,
                *id,
                None,
                group.name(),
                group.visible(),
                group.opacity(),
                group.blend_mode(),
            ));
        }
    }
    entries.sort_by_key(|e| (e.0, e.1, e.2));
    entries
        .into_iter()
        .rev()
        .enumerate()
        .map(|(i, (_, _, id, layer, name, visible, opacity, mode))| {
            let key = format!("{prefix}{i}");
            let children = if layer.is_none() {
                build_nodes(psd, Some(id), &format!("{key}/"))
            } else {
                vec![]
            };
            Node {
                key,
                name: name.into(),
                visible,
                children,
                layer,
                opacity,
                mode,
            }
        })
        .collect()
}

fn interpolate(dst: &mut [u8], src: &[u8], opacity: u8) {
    let weight = opacity as f32 / 255.0;
    let a = dst[3] as f32 * (1.0 - weight);
    let b = src[3] as f32 * weight;
    if a + b == 0.0 {
        return;
    }
    for i in 0..3 {
        dst[i] = ((dst[i] as f32 * a + src[i] as f32 * b) / (a + b)).round() as u8;
    }
    dst[3] = (a + b).round() as u8;
}

fn icc_profile(bytes: &[u8]) -> Option<&[u8]> {
    let word = |data: &[u8]| Some(u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as usize);
    let color_len = word(bytes.get(26..)?)?;
    let resources = bytes.get(30 + color_len..)?;
    let length = word(resources)?;
    let mut remaining = resources.get(4..4 + length)?;
    while remaining.starts_with(b"8BIM") {
        let name = (*remaining.get(6)? as usize + 1).next_multiple_of(2);
        let offset = 6 + name;
        let size = word(remaining.get(offset..)?)?;
        if remaining.get(4..6)? == [0x04, 0x0f] {
            return remaining.get(offset + 4..offset + 4 + size);
        }
        remaining = remaining.get(offset + 4 + size.next_multiple_of(2)..)?;
    }
    None
}

fn blend(dst: &mut [u8], src: &[u8], opacity: u8, mode: BlendMode, mask: f32) {
    if src[3] == 255
        && opacity == 255
        && mask == 1.0
        && matches!(mode, BlendMode::Normal | BlendMode::PassThrough)
    {
        dst.copy_from_slice(src);
        return;
    }
    let a = src[3] as f32 * opacity as f32 / 65025.0 * mask;
    if a == 0.0 {
        return;
    }
    if dst[3] == 0 {
        dst[..3].copy_from_slice(&src[..3]);
        dst[3] = (255.0 * a).round() as u8;
        return;
    }
    let b = dst[3] as f32 / 255.0;
    let alpha = a + b * (1.0 - a);
    for i in 0..3 {
        let s = src[i] as f32 / 255.0;
        let d = dst[i] as f32 / 255.0;
        let mixed = match mode {
            BlendMode::Multiply => s * d,
            BlendMode::Screen => s + d - s * d,
            BlendMode::Darken => s.min(d),
            BlendMode::Lighten => s.max(d),
            BlendMode::LinearDodge => (s + d).min(1.0),
            BlendMode::LinearBurn => (s + d - 1.0).max(0.0),
            BlendMode::Difference => (s - d).abs(),
            BlendMode::Exclusion => s + d - 2.0 * s * d,
            BlendMode::Overlay => contrast(s, d),
            BlendMode::HardLight => contrast(d, s),
            BlendMode::ColorDodge => {
                if s >= 1.0 {
                    1.0
                } else {
                    (d / (1.0 - s)).min(1.0)
                }
            }
            BlendMode::ColorBurn => {
                if s <= 0.0 {
                    0.0
                } else {
                    1.0 - ((1.0 - d) / s).min(1.0)
                }
            }
            BlendMode::Subtract => (d - s).max(0.0),
            BlendMode::Divide => {
                if s <= 0.0 {
                    1.0
                } else {
                    (d / s).min(1.0)
                }
            }
            _ => s,
        };
        dst[i] =
            (255.0 * (d * b * (1.0 - a) + s * a * (1.0 - b) + mixed * a * b) / alpha).round() as u8;
    }
    dst[3] = (255.0 * alpha).round() as u8;
}

fn contrast(s: f32, d: f32) -> f32 {
    if d < 0.5 {
        2.0 * s * d
    } else {
        1.0 - 2.0 * (1.0 - s) * (1.0 - d)
    }
}

pub fn effective(
    base: &Visibility,
    motion: &Motion,
    controlled: &[String],
    blink: bool,
    mouth: bool,
) -> Visibility {
    let mut result = base.clone();
    for key in controlled {
        if let Some(value) = result.get_mut(key) {
            *value = false;
        }
    }
    let speaking = mouth && motion.roles.get("mouth_open").is_some_and(Option::is_some);
    for (role, state) in [
        ("eye_open", !blink),
        ("eye_closed", blink),
        ("brow", true),
        ("accessory", true),
        ("mouth_open", speaking),
        ("mouth_closed", !speaking),
    ] {
        if let Some(Some(key)) = motion.roles.get(role) {
            if let Some(value) = result.get_mut(key) {
                *value = state;
            }
        }
    }
    result
}

pub fn visit(nodes: &[Node], depth: usize, visitor: &mut impl FnMut(&Node, usize)) {
    for node in nodes {
        visitor(node, depth);
        visit(&node.children, depth + 1, visitor);
    }
}
