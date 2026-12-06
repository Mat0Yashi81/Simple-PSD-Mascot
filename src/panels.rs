use super::*;

const CHROME: Color32 = Color32::from_rgb(255, 255, 255);
const PANEL: Color32 = Color32::from_rgb(252, 254, 255);
const CANVAS: Color32 = Color32::from_rgb(246, 250, 253);
const SURFACE: Color32 = Color32::from_rgb(241, 247, 252);
const LINE: Color32 = Color32::from_rgb(199, 219, 232);
const TEXT: Color32 = Color32::from_rgb(22, 42, 59);
const MUTED: Color32 = Color32::from_rgb(76, 101, 121);
const ACCENT: Color32 = Color32::from_rgb(134, 207, 247);

pub(super) fn configure_style(ctx: &Context) {
    use egui::{FontId, Rounding, Stroke, TextStyle};
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.panel_fill = CANVAS;
    style.visuals.window_fill = PANEL;
    style.visuals.extreme_bg_color = CHROME;
    style.visuals.faint_bg_color = SURFACE;
    style.visuals.override_text_color = None;
    style.visuals.hyperlink_color = Color32::from_rgb(21, 106, 163);
    style.visuals.selection.bg_fill = Color32::from_rgb(198, 234, 253);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, Color32::from_rgb(20, 92, 142));
    for (widgets, fill, text) in [
        (&mut style.visuals.widgets.noninteractive, PANEL, TEXT),
        (&mut style.visuals.widgets.inactive, SURFACE, TEXT),
        (
            &mut style.visuals.widgets.hovered,
            Color32::from_rgb(223, 243, 255),
            TEXT,
        ),
        (
            &mut style.visuals.widgets.active,
            Color32::from_rgb(193, 231, 252),
            TEXT,
        ),
        (
            &mut style.visuals.widgets.open,
            Color32::from_rgb(223, 243, 255),
            TEXT,
        ),
    ] {
        widgets.bg_fill = fill;
        widgets.weak_bg_fill = fill;
        widgets.bg_stroke = Stroke::new(1.0_f32, LINE);
        widgets.fg_stroke = Stroke::new(1.0_f32, text);
        widgets.rounding = Rounding::same(6.0);
    }
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    style.visuals.window_stroke = Stroke::new(1.0_f32, LINE);
    style.spacing.item_spacing = egui::vec2(9.0, 8.0);
    style.spacing.button_padding = egui::vec2(11.0, 5.0);
    style.spacing.interact_size.y = 29.0;
    for (role, size) in [
        (TextStyle::Heading, 22.0),
        (TextStyle::Body, 14.0),
        (TextStyle::Button, 14.0),
        (TextStyle::Small, 12.0),
    ] {
        style.text_styles.insert(role, FontId::proportional(size));
    }
    ctx.set_theme(egui::Theme::Light);
    ctx.set_style_of(egui::Theme::Light, style);
}

pub(super) fn chrome(header: bool) -> egui::Frame {
    egui::Frame::none()
        .fill(CHROME)
        .inner_margin(egui::Margin::symmetric(
            if header { 18.0 } else { 14.0 },
            if header { 12.0 } else { 6.0 },
        ))
}

pub(super) fn panel_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(PANEL)
        .inner_margin(egui::Margin::same(14.0))
}

pub(super) fn preview_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(CANVAS)
        .inner_margin(egui::Margin::symmetric(18.0, 14.0))
}

pub(super) fn preview_grid_texture(ctx: &Context) -> TextureHandle {
    let a = Color32::from_rgb(231, 239, 247);
    let b = Color32::from_rgb(247, 251, 255);
    ctx.load_texture(
        "Transparency grid",
        ColorImage {
            size: [2, 2],
            pixels: vec![a, b, b, a],
        },
        egui::TextureOptions::NEAREST_REPEAT,
    )
}

fn primary(label: &str) -> egui::Button<'_> {
    egui::Button::new(egui::RichText::new(label).strong().color(TEXT)).fill(ACCENT)
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).strong().color(TEXT));
}

fn card(ui: &mut Ui, content: impl FnOnce(&mut Ui)) {
    egui::Frame::none()
        .fill(CHROME)
        .rounding(8.0)
        .stroke(egui::Stroke::new(1.0_f32, LINE))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            content(ui);
        });
}

fn list(ui: &mut Ui, id: &str, content: impl FnOnce(&mut Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .auto_shrink([false, false])
        .show(ui, content);
}

fn preset_actions(
    ui: &mut Ui,
    label: &str,
    inline_width: f32,
    right: impl FnOnce(&mut Ui),
) -> bool {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.spacing_mut().button_padding.x = 6.0;
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        if ui.available_width() >= inline_width {
            ui.horizontal(|ui| {
                let apply = ui.button(label).clicked();
                ui.with_layout(layout, right);
                apply
            })
            .inner
        } else {
            let apply = ui.button(label).clicked();
            ui.with_layout(layout, right);
            apply
        }
    })
    .inner
}

impl MascotApp {
    pub(super) fn open_psd(&mut self, ctx: &Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("PSD", &["psd"])
            .pick_file()
        {
            self.load(ctx, path);
        }
    }

    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if let Some(icon) = &self.ui_icon {
                ui.image((icon.id(), egui::vec2(30.0, 30.0)));
            }
            ui.label(
                egui::RichText::new("Simple PSD Mascot")
                    .size(21.0)
                    .strong()
                    .color(TEXT),
            );
            ui.add_space(12.0);
            if ui
                .add(primary("PSDを開く…"))
                .on_hover_text("Ctrl+O")
                .clicked()
            {
                self.open_psd(ui.ctx());
            }
            let stage_label = if self.stage {
                "マスコットを隠す"
            } else {
                "デスクトップに表示"
            };
            if ui
                .add_enabled(self.document.is_some(), egui::Button::new(stage_label))
                .clicked()
            {
                self.stage = !self.stage;
            }
        });
    }

    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if let Some(job) = &self.warmup {
                let (done, total) = job.counts;
                let fraction = if total == 0 {
                    0.0
                } else {
                    done as f32 / total as f32
                };
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(150.0)
                        .text(format!("事前キャッシュ {done} / {total}")),
                );
                if ui.small_button("中止").clicked() {
                    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            } else {
                if self.loading.is_some() || self.composing.is_some() {
                    ui.add(egui::Spinner::new().size(13.0));
                }
                let message = match (&self.path, self.loading.is_some()) {
                    (_, true) => "PSDを読み込み中…",
                    (Some(path), false) if path.to_string_lossy() == self.status => {
                        "PSDを読み込み済み"
                    }
                    _ => &self.status,
                };
                ui.add(
                    egui::Label::new(egui::RichText::new(message).small().color(MUTED)).truncate(),
                )
                .on_hover_text(&self.status);
            }
        });
    }

    pub(super) fn controls(&mut self, ui: &mut Ui) {
        for row in [
            [
                (Tab::Layers, "レイヤー"),
                (Tab::Outfits, "服装"),
                (Tab::Motion, "動き"),
                (Tab::Expressions, "表情"),
            ],
            [
                (Tab::Reactions, "リアクション"),
                (Tab::Idle, "放置"),
                (Tab::Voice, "セリフ"),
                (Tab::Settings, "設定"),
            ],
        ] {
            ui.horizontal_wrapped(|ui| {
                for (tab, name) in row {
                    ui.selectable_value(&mut self.tab, tab, name);
                }
            });
        }
        ui.add_space(4.0);
        ui.separator();
        let title = match self.tab {
            Tab::Layers => "レイヤー",
            Tab::Outfits => "服装",
            Tab::Motion => "動き",
            Tab::Expressions => "表情",
            Tab::Reactions => "リアクション",
            Tab::Idle => "放置",
            Tab::Voice => "セリフ",
            Tab::Settings => "設定",
        };
        ui.heading(egui::RichText::new(title).color(TEXT));
        if self.document.is_none() && !matches!(self.tab, Tab::Voice | Tab::Settings) {
            ui.label(egui::RichText::new("PSDを開くと設定できます。").color(MUTED));
            return;
        }
        match self.tab {
            Tab::Layers => self.layers(ui),
            Tab::Outfits => self.outfits(ui),
            Tab::Expressions => self.expressions(ui),
            Tab::Reactions => self.reactions(ui),
            tab => list(ui, title, |ui| match tab {
                Tab::Motion => self.motion(ui),
                Tab::Idle => self.idle(ui),
                Tab::Voice => self.voice_library(ui),
                Tab::Settings => self.app_settings(ui),
                _ => unreachable!(),
            }),
        }
    }

    fn layers(&mut self, ui: &mut Ui) {
        self.cache_button(ui, "すべての事前キャッシュを生成", cache::Scope::All);
        ui.add(
            egui::TextEdit::singleline(&mut self.layer_query)
                .hint_text("レイヤー名で検索")
                .desired_width(ui.available_width()),
        );
        ui.separator();
        let query = self.layer_query.trim().to_lowercase();
        list(ui, "layer-list", |ui| {
            if let Some(doc) = &self.document {
                let mut found = false;
                for node in &doc.nodes {
                    if layer_matches(node, &query) {
                        found = true;
                        layer_toggle(ui, node, &mut self.data.visibility, &query);
                    }
                }
                if !found {
                    ui.label(
                        egui::RichText::new(if query.is_empty() {
                            "切り替えられるレイヤーがありません。"
                        } else {
                            "該当するレイヤーがありません。"
                        })
                        .color(MUTED),
                    );
                }
            }
        });
    }

    pub(super) fn preview(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("プレビュー")
                    .size(19.0)
                    .strong()
                    .color(TEXT),
            );
            if let Some(doc) = &self.document {
                let [width, height] = doc.size;
                ui.label(
                    egui::RichText::new(format!("{width} × {height} px"))
                        .small()
                        .color(MUTED),
                );
                ui.checkbox(&mut self.preview_grid, "透過グリッド");
            }
        });
        if let Some(path) = &self.path {
            let name = path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy();
            ui.add(egui::Label::new(egui::RichText::new(name).color(MUTED)).truncate())
                .on_hover_text(path.display().to_string());
        }
        if self.tab == Tab::Reactions && self.document.is_some() {
            ui.label(
                egui::RichText::new("範囲をドラッグして移動。右下の点でサイズを変更。")
                    .small()
                    .color(MUTED),
            );
        }
        ui.separator();
        let Some(texture) = &self.texture else {
            ui.allocate_ui_with_layout(
                ui.available_size(),
                egui::Layout::top_down(egui::Align::Center),
                |ui| {
                    ui.add_space((ui.available_height() * 0.36).max(8.0));
                    if self.loading.is_some() || self.document.is_some() {
                        ui.spinner();
                        ui.label("プレビューを準備中…");
                    } else {
                        ui.label(
                            egui::RichText::new("PSDをドロップ")
                                .size(22.0)
                                .strong()
                                .color(TEXT),
                        );
                        ui.label(
                            egui::RichText::new("ファイルを選んで開くこともできます。")
                                .color(MUTED),
                        );
                        if ui.add(primary("PSDを選ぶ…")).clicked() {
                            self.open_psd(ui.ctx());
                        }
                    }
                },
            );
            return;
        };
        let size = texture.size_vec2();
        let available = (ui.available_size() - egui::vec2(16.0, 16.0)).max(egui::Vec2::ZERO);
        let factor = (available.x / size.x).min(available.y / size.y).max(0.01);
        let center = ui.available_rect_before_wrap().center();
        let rect = Rect::from_center_size(center, size * factor);
        let response = ui.allocate_rect(
            rect,
            if self.tab == Tab::Reactions {
                egui::Sense::drag()
            } else {
                egui::Sense::hover()
            },
        );
        if self.preview_grid {
            let uv = Rect::from_min_size(egui::Pos2::ZERO, rect.size() / 32.0);
            ui.painter()
                .image(self.checker.id(), rect, uv, Color32::WHITE);
        } else {
            ui.painter().rect_filled(rect, 0., CHROME);
        }
        ui.painter()
            .image(texture.id(), rect, uv_rect(), Color32::WHITE);
        ui.painter()
            .rect_stroke(rect.expand(0.5), 0.0, egui::Stroke::new(1.0_f32, LINE));
        if self.tab != Tab::Reactions {
            return;
        }
        for (i, reaction) in self.data.reactions.iter().enumerate() {
            let [x, y, w, h] = reaction.rect;
            let min = rect.min + rect.size() * egui::vec2(x, y);
            let region = Rect::from_min_size(min, rect.size() * egui::vec2(w, h));
            let color = if i == self.reaction_index {
                Color32::from_rgb(19, 103, 168)
            } else {
                Color32::from_rgb(46, 139, 192)
            };
            ui.painter()
                .rect_stroke(region, 0., egui::Stroke::new(2.0_f32, color));
            ui.painter().text(
                region.min + egui::vec2(4., 4.),
                egui::Align2::LEFT_TOP,
                &reaction.action.name,
                egui::FontId::proportional(13.),
                color,
            );
            if i == self.reaction_index {
                ui.painter().circle_filled(region.max, 5., color);
            }
        }
        if response.drag_started() {
            if let Some(pos) = response.interact_pointer_pos() {
                let pos = pos - response.drag_delta();
                let target = self
                    .data
                    .reactions
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, reaction)| {
                        let [x, y, w, h] = reaction.rect;
                        Rect::from_min_size(
                            rect.min + rect.size() * egui::vec2(x, y),
                            rect.size() * egui::vec2(w, h),
                        )
                        .expand(7.)
                        .contains(pos)
                    });
                if let Some((index, reaction)) = target {
                    self.reaction_index = index;
                    let [x, y, w, h] = reaction.rect;
                    let corner = rect.min + rect.size() * egui::vec2(x + w, y + h);
                    self.reaction_drag = Some((reaction.rect, pos, pos.distance(corner) <= 12.));
                }
            }
        }
        if let Some((original, starting, resize)) = self.reaction_drag {
            if let (Some(pos), Some(region)) = (
                response.interact_pointer_pos(),
                self.data.reactions.get_mut(self.reaction_index),
            ) {
                let delta = (pos - starting) / rect.size();
                let [x, y, w, h] = original;
                region.rect = if resize {
                    [
                        x,
                        y,
                        (w + delta.x).clamp(0.01, (1. - x).max(0.01)),
                        (h + delta.y).clamp(0.01, (1. - y).max(0.01)),
                    ]
                } else {
                    [
                        (x + delta.x).clamp(0., (1. - w).max(0.)),
                        (y + delta.y).clamp(0., (1. - h).max(0.)),
                        w,
                        h,
                    ]
                };
            }
            if response.drag_stopped() {
                self.reaction_drag = None;
            }
        }
    }

    fn outfits(&mut self, ui: &mut Ui) {
        self.cache_button(ui, "服装の事前キャッシュを生成", cache::Scope::Outfits);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.preset_name)
                    .hint_text("服装名")
                    .desired_width(145.0),
            );
            let name = self.preset_name.trim();
            if ui
                .add_enabled(!name.is_empty(), primary("現在の服装を保存"))
                .clicked()
            {
                if !self.data.presets.contains_key(name) {
                    self.data.preset_order.push(name.to_owned());
                }
                self.data
                    .presets
                    .insert(name.to_owned(), self.data.visibility.clone());
            }
        });
        ui.separator();

        self.data.preset_order = ordered(&self.data.presets, &self.data.preset_order);
        list(ui, "outfit-list", |ui| {
            if self.data.preset_order.is_empty() {
                ui.label(
                    egui::RichText::new("レイヤーの表示状態を服装として保存できます。")
                        .color(MUTED),
                );
            }
            for (i, name) in self.data.preset_order.clone().into_iter().enumerate() {
                ui.push_id(&name, |ui| {
                    card(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&name).strong().color(TEXT))
                                .truncate(),
                        )
                        .on_hover_text(&name);
                        if preset_actions(ui, "着替える", 282.0, |ui| {
                            let step = steps(ui);
                            if step != 0 {
                                move_item(&mut self.data.preset_order, i, step);
                            }
                            let mut menu = self.data.outfit_menu.contains(&name);
                            if ui
                                .checkbox(
                                    &mut menu,
                                    egui::RichText::new("右クリックに表示").size(12.0),
                                )
                                .changed()
                            {
                                self.data.outfit_menu.retain(|other| other != &name);
                                if menu {
                                    self.data.outfit_menu.push(name.clone());
                                }
                            }
                            if ui.button("削除").clicked() {
                                self.data.presets.remove(&name);
                                self.data.outfit_menu.retain(|other| other != &name);
                            }
                        }) {
                            self.apply_outfit(&name);
                            self.preset_name = name.clone();
                        }
                    });
                });
            }
        });
    }

    fn motion(&mut self, ui: &mut Ui) {
        let Some(document) = &self.document else {
            return;
        };
        let mut layers = Vec::new();
        document::visit(&document.nodes, 0, &mut |node, depth| {
            layers.push((
                node.key.clone(),
                format!("{}{}", "　".repeat(depth), node.name),
            ));
        });
        for (role, name) in ROLES {
            let selected = self.data.motion.roles.entry(role.into()).or_default();
            let label = selected
                .as_ref()
                .and_then(|key| layers.iter().find(|(k, _)| k == key))
                .map_or("未設定", |(_, text)| text.as_str());
            ui.label(egui::RichText::new(name).strong().color(TEXT));
            egui::ComboBox::from_id_salt(role)
                .selected_text(label)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(selected, None, "未設定");
                    for (key, text) in &layers {
                        ui.selectable_value(selected, Some(key.clone()), text);
                    }
                });
            if let Some(key) = selected {
                if !self.data.expression_layers.contains(key) {
                    self.data.expression_layers.push(key.clone());
                }
            }
        }
        ui.separator();
        ui.checkbox(&mut self.data.motion.lipsync, "口パクを有効にする");
        ui.checkbox(&mut self.preview_mouth, "口を開いた状態をプレビュー");
        if ui.button("まばたきを試す").clicked() {
            self.blink_end = Some(Instant::now() + Duration::from_millis(180));
        }
        self.cache_button(ui, "現在の事前キャッシュを生成", cache::Scope::Current);
    }

    fn expressions(&mut self, ui: &mut Ui) {
        self.cache_button(ui, "表情の事前キャッシュを生成", cache::Scope::Expressions);
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.expression_name)
                    .hint_text("表情名")
                    .desired_width(145.0),
            );
            let name = self.expression_name.trim();
            if ui
                .add_enabled(!name.is_empty(), primary("現在の表情を保存"))
                .clicked()
            {
                if !self.data.expression_presets.contains_key(name) {
                    self.data.expression_order.push(name.to_owned());
                }
                self.data
                    .expression_presets
                    .insert(name.to_owned(), self.data.motion.clone());
            }
        });
        ui.separator();

        self.data.expression_order =
            ordered(&self.data.expression_presets, &self.data.expression_order);
        list(ui, "expression-list", |ui| {
            if self.data.expression_order.is_empty() {
                ui.label(
                    egui::RichText::new("「動き」で設定した組み合わせを表情として保存できます。")
                        .color(MUTED),
                );
            }
            for (i, name) in self.data.expression_order.clone().into_iter().enumerate() {
                ui.push_id(&name, |ui| {
                    card(ui, |ui| {
                        ui.add(
                            egui::Label::new(egui::RichText::new(&name).strong().color(TEXT))
                                .truncate(),
                        )
                        .on_hover_text(&name);
                        if preset_actions(ui, "適用", 160.0, |ui| {
                            let step = steps(ui);
                            if step != 0 {
                                move_item(&mut self.data.expression_order, i, step);
                            }
                            if ui.button("削除").clicked() {
                                self.data.expression_presets.remove(&name);
                            }
                        }) {
                            if let Some(motion) = self.data.expression_presets.get(&name) {
                                self.temporary = None;
                                self.data.motion = motion.clone();
                                self.expression_name = name.clone();
                            }
                        }
                    });
                });
            }
        });
    }

    fn reactions(&mut self, ui: &mut Ui) {
        if ui.button("反応範囲を追加").clicked() {
            self.data.reactions.push(Reaction::default());
            self.reaction_index = self.data.reactions.len() - 1;
        }
        if self.data.reactions.is_empty() {
            return;
        }
        let compact = ui.available_height() < 285.0;
        if compact {
            egui::ComboBox::from_id_salt("reaction-selection")
                .selected_text(&self.data.reactions[self.reaction_index].action.name)
                .truncate()
                .show_ui(ui, |ui| self.reaction_list(ui));
        }
        egui::TopBottomPanel::bottom("reaction-settings")
            .default_height(242.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(PANEL))
            .show_inside(ui, |ui| self.reaction_settings(ui));
        if !compact {
            list(ui, "reaction-list", |ui| self.reaction_list(ui));
        }
    }

    fn reaction_list(&mut self, ui: &mut Ui) {
        for (index, region) in self.data.reactions.iter().enumerate() {
            if ui
                .selectable_value(&mut self.reaction_index, index, &region.action.name)
                .changed()
            {
                ui.ctx().request_repaint();
            }
        }
    }

    fn reaction_settings(&mut self, ui: &mut Ui) {
        let index = self.reaction_index;
        let Some(region) = self.data.reactions.get_mut(index) else {
            return;
        };
        ui.separator();
        let (action, step, delete) = ui
            .scope(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.spacing_mut().interact_size.y = 23.0;
                action_editor(
                    ui,
                    &mut region.action,
                    &self.data.expression_presets,
                    &self.voices.presets,
                );
                let [x, y, w, h] = &mut region.rect;
                ui.columns(2, |columns| {
                    let [left, right] = columns else {
                        unreachable!()
                    };
                    for column in [&mut *left, &mut *right] {
                        column.spacing_mut().item_spacing.x = 5.0;
                        column.spacing_mut().slider_width =
                            (column.available_width() - 92.0).clamp(12.0, 86.0);
                    }
                    left.add(egui::Slider::new(x, 0.0..=0.99).text("X"));
                    right.add(egui::Slider::new(y, 0.0..=0.99).text("Y"));
                    left.add(egui::Slider::new(w, 0.01..=(1. - *x).max(0.01)).text("幅"));
                    right.add(egui::Slider::new(h, 0.01..=(1. - *y).max(0.01)).text("高さ"));
                });
                ui.horizontal(|ui| {
                    let test = ui.button("試す").clicked();
                    let step = steps(ui);
                    (
                        test.then(|| region.action.clone()),
                        step,
                        ui.button("削除").clicked(),
                    )
                })
                .inner
            })
            .inner;
        if let Some(action) = action {
            self.run_action(action, false);
        }
        if step != 0 {
            let next = index.saturating_add_signed(step);
            move_item(&mut self.data.reactions, index, step);
            self.reaction_index = next.min(self.data.reactions.len() - 1);
        }
        if delete {
            self.data.reactions.remove(self.reaction_index);
            self.reaction_index = self
                .reaction_index
                .min(self.data.reactions.len().saturating_sub(1));
        }
    }

    fn idle(&mut self, ui: &mut Ui) {
        let idle = &mut self.data.idle;
        ui.checkbox(&mut idle.enabled, "放置アクションを実行");
        ui.horizontal(|ui| {
            ui.label("待ち時間（秒）");
            ui.add(
                egui::DragValue::new(&mut idle.min_seconds)
                    .range(0.1..=86400.)
                    .speed(0.5),
            );
            ui.label("〜");
            ui.add(
                egui::DragValue::new(&mut idle.max_seconds)
                    .range(0.1..=86400.)
                    .speed(0.5),
            );
        });
        if ui.button("アクションを追加").clicked() {
            idle.actions.push(Action::default());
        }
        let mut test = None;
        let mut remove = None;
        let mut reorder = None;
        for (index, action) in idle.actions.iter_mut().enumerate() {
            egui::CollapsingHeader::new(&action.name)
                .id_salt(index)
                .default_open(true)
                .show(ui, |ui| {
                    ui.checkbox(&mut action.enabled, "有効");
                    action_editor(
                        ui,
                        action,
                        &self.data.expression_presets,
                        &self.voices.presets,
                    );
                    ui.horizontal(|ui| {
                        if ui.button("試す").clicked() {
                            test = Some(action.clone());
                        }
                        if ui.button("削除").clicked() {
                            remove = Some(index);
                        }
                        let step = steps(ui);
                        if step != 0 {
                            reorder = Some((index, step));
                        }
                    });
                });
        }
        if let Some(index) = remove {
            idle.actions.remove(index);
        } else if let Some((index, step)) = reorder {
            move_item(&mut idle.actions, index, step);
        }
        if let Some(action) = test {
            self.run_action(action, false);
        }
    }

    fn voice_library(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("音声を取り込む…")).clicked() {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("音声", &["wav", "mp3", "ogg"])
                    .pick_file()
                {
                    if let Err(error) = self.import_voice(&path) {
                        self.status = format!("音声を保存できませんでした · {error}");
                    }
                }
            }
            if ui
                .add_enabled(self.playback.is_some(), egui::Button::new("停止"))
                .clicked()
            {
                self.playback = None;
            }
        });
        if self.voices.presets.is_empty() {
            ui.label(
                egui::RichText::new("WAV・MP3・OGGを取り込んでセリフを登録できます。").color(MUTED),
            );
        }
        let mut play = None;
        let mut remove = None;
        let mut reorder = None;
        for (index, voice) in self.voices.presets.iter_mut().enumerate() {
            ui.push_id(&voice.id, |ui| {
                card(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut voice.name)
                            .hint_text("音声名")
                            .desired_width(ui.available_width()),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut voice.voice, "右クリックに表示");
                        if ui.button("再生").clicked() {
                            play = Some(voice.id.clone());
                        }
                        if ui.button("削除").clicked() {
                            remove = Some(index);
                        }
                        let step = steps(ui);
                        if step != 0 {
                            reorder = Some((index, step));
                        }
                    });
                });
            });
        }
        if let Some(index) = remove {
            self.voices.presets.remove(index);
        } else if let Some((index, step)) = reorder {
            move_item(&mut self.voices.presets, index, step);
        }
        if let Some(id) = play {
            self.play(&id);
        }
        ui.separator();
        if ui.button("音声フォルダを開く").clicked() {
            let result = fs::create_dir_all(&self.voice_dir).and_then(|()| {
                std::process::Command::new("explorer.exe")
                    .arg(&self.voice_dir)
                    .spawn()
            });
            if let Err(error) = result {
                self.status = format!("音声フォルダを開けませんでした · {error}");
            }
        }
    }

    fn import_voice(&mut self, path: &Path) -> std::io::Result<()> {
        let Some(name) = path
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| valid_audio_name(s))
        else {
            return Err(std::io::Error::other("WAV・MP3・OGGを選択してください"));
        };
        let audio = File::open(path)?;
        Decoder::new(BufReader::new(audio)).map_err(std::io::Error::other)?;
        let id = id();
        let filename = format!(
            "{id}.{}",
            name.rsplit_once('.').unwrap().1.to_ascii_lowercase()
        );
        fs::create_dir_all(&self.voice_dir)?;
        fs::copy(path, self.voice_dir.join(&filename))?;
        self.voices.presets.push(Voice {
            id,
            name: Path::new(name)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            file: filename,
            voice: true,
        });
        Ok(())
    }

    fn app_settings(&mut self, ui: &mut Ui) {
        section(ui, "デスクトップ表示");
        ui.checkbox(&mut self.settings.topmost, "マスコットを最前面に表示");
        ui.add(
            egui::Slider::new(&mut self.settings.desktop_scale, 10..=300)
                .text("マスコット倍率")
                .suffix(" %"),
        );
        ui.add(
            egui::Slider::new(&mut self.settings.font_scale, 75..=200)
                .text("フォント倍率")
                .suffix(" %"),
        );
        ui.separator();
        section(ui, "アニメーション");
        ui.add(
            egui::Slider::new(&mut self.settings.blink_interval, 0.1..=60.)
                .text("まばたき間隔")
                .suffix(" 秒"),
        );
        choice(
            ui,
            "voice-mouth",
            "再生中の口の動き",
            &mut self.settings.voice_mouth_mode,
            [
                ("flap", "口パク"),
                ("open", "開けっ放し"),
                ("none", "動かさない"),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned())),
        );
        ui.separator();
        section(ui, "キャッシュとログ");
        ui.checkbox(&mut self.settings.log_enabled, "描画ログを保存");
        if ui.button("設定タブのリセット").clicked() {
            self.settings = Settings {
                last_psd_path: self.settings.last_psd_path.clone(),
                ..Settings::default()
            };
        }
        if ui
            .add_enabled(
                self.document.is_some() && self.warmup.is_none() && self.composing.is_none(),
                egui::Button::new("現在のPSDのキャッシュを削除"),
            )
            .clicked()
        {
            self.frames.clear();
            if let Some(doc) = &self.document {
                self.status = match doc.cache.clear() {
                    Ok(()) => "描画キャッシュを削除しました".into(),
                    Err(error) => format!("キャッシュを削除できませんでした · {error}"),
                };
            }
        }
    }

    fn cache_button(&mut self, ui: &mut Ui, label: &str, scope: cache::Scope) {
        if ui
            .add_enabled(self.warmup.is_none(), egui::Button::new(label))
            .clicked()
        {
            self.start_warmup(ui.ctx(), scope);
        }
    }
}

fn layer_matches(node: &document::Node, query: &str) -> bool {
    query.is_empty()
        || node.name.to_lowercase().contains(query)
        || node
            .children
            .iter()
            .any(|child| layer_matches(child, query))
}

fn layer_toggle(ui: &mut Ui, node: &document::Node, visible: &mut Visibility, query: &str) {
    ui.push_id(&node.key, |ui| {
        let mut checked = visible.get(&node.key).copied().unwrap_or(node.visible);
        if node.layer.is_some() {
            if ui.checkbox(&mut checked, &node.name).changed() {
                visible.insert(node.key.clone(), checked);
            }
        } else {
            let header = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                ui.id().with(("group", !query.is_empty())),
                true,
            );
            header
                .show_header(ui, |ui| {
                    if ui.checkbox(&mut checked, &node.name).changed() {
                        visible.insert(node.key.clone(), checked);
                        document::visit(&node.children, 0, &mut |child, _| {
                            visible.insert(child.key.clone(), checked);
                        });
                    }
                })
                .body(|ui| {
                    let query = if query.is_empty() || node.name.to_lowercase().contains(query) {
                        ""
                    } else {
                        query
                    };
                    for child in &node.children {
                        if layer_matches(child, query) {
                            layer_toggle(ui, child, visible, query);
                        }
                    }
                });
        }
    });
}

fn steps(ui: &mut Ui) -> isize {
    let up = ui.small_button("↑").on_hover_text("上に移動").clicked();
    let down = ui.small_button("↓").on_hover_text("下に移動").clicked();
    if up {
        -1
    } else if down {
        1
    } else {
        0
    }
}

fn action_editor(
    ui: &mut Ui,
    action: &mut Action,
    expressions: &std::collections::BTreeMap<String, Motion>,
    voices: &[Voice],
) {
    ui.push_id(&action.id, |ui| {
        ui.text_edit_singleline(&mut action.name);
        choice(
            ui,
            "expression",
            "表情",
            &mut action.expression,
            std::iter::once((String::new(), "未設定".into()))
                .chain(expressions.keys().map(|name| (name.clone(), name.clone()))),
        );
        choice(
            ui,
            "voice",
            "セリフ",
            &mut action.voice,
            std::iter::once((String::new(), "未設定".into())).chain(
                voices
                    .iter()
                    .map(|voice| (voice.id.clone(), voice.name.clone())),
            ),
        );
        ui.add(
            egui::DragValue::new(&mut action.duration)
                .range(0.1..=600.)
                .speed(0.1)
                .suffix(" 秒"),
        );
    });
}

fn choice(
    ui: &mut Ui,
    id: &str,
    title: &str,
    value: &mut String,
    choices: impl Iterator<Item = (String, String)>,
) {
    let choices: Vec<_> = choices.collect();
    let selected = choices
        .iter()
        .find(|(key, _)| key == value)
        .map_or("未設定", |(_, label)| label);
    ui.horizontal(|ui| {
        ui.label(title);
        egui::ComboBox::from_id_salt(id)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for (key, label) in &choices {
                    ui.selectable_value(value, key.clone(), label);
                }
            });
    });
}
