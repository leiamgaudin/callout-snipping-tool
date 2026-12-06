use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Color32, ColorImage, Key, Modifiers, Pos2, Rounding, Stroke, TextureHandle, TextureOptions,
    ViewportCommand,
};

use crate::canvas::{show_canvas, CanvasState, Tool, ToolDefaults};
use crate::export::{
    calculate_auto_scale, copy_scene_to_clipboard, default_save_dir, save_scene_png, ExportConfig,
};
use crate::model::{
    ArrowHeadStyle, Color, DimensionMode, ElementKind, LineStyle, Scene, SnipImageElement,
    StrokeStyle, Vec2,
};
use crate::project::{load_canvas_file, save_canvas_file};
use crate::snip::{capture_virtual_screen, crop_rgba, CapturedScreen};

#[derive(Clone, Copy, Debug)]
enum LayerDndPayload {
    Layer(u64),
    Element(u64),
}

struct SnipOverlayState {
    screen: CapturedScreen,
    texture: TextureHandle,
    drag_start: Option<Pos2>,
    drag_current: Option<Pos2>,
}

enum SnipMode {
    Idle,
    Pending { capture_at: Instant },
    Overlay(SnipOverlayState),
}

struct CanvasTab {
    id: u64,
    title: String,
    file_path: Option<PathBuf>,
    dirty: bool,
    scene: Scene,
    canvas: CanvasState,
    undo_stack: Vec<Scene>,
    redo_stack: Vec<Scene>,
    export_config: ExportConfig,
}

impl CanvasTab {
    fn new(id: u64, title: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            file_path: None,
            dirty: false,
            scene: Scene::new(),
            canvas: CanvasState::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            export_config: ExportConfig::default(),
        }
    }

    fn is_blank_clean(&self) -> bool {
        !self.dirty
            && self.file_path.is_none()
            && self.scene.layers.len() == 1
            && self.scene.layers[0].elements.is_empty()
    }

    fn push_undo(&mut self, snapshot: &Scene) {
        self.undo_stack.push(snapshot.clone());
        if self.undo_stack.len() > 50 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.dirty = true;
    }

    fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.scene.clone());
        self.scene = prev;
        if let Some(sel) = self.canvas.selected_id {
            if self.scene.find_element(sel).is_none() {
                self.canvas.selected_id = None;
            }
        }
        self.canvas.prune_textures(&self.scene);
        self.dirty = true;
        true
    }

    fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.scene.clone());
        self.scene = next;
        if let Some(sel) = self.canvas.selected_id {
            if self.scene.find_element(sel).is_none() {
                self.canvas.selected_id = None;
            }
        }
        self.canvas.prune_textures(&self.scene);
        self.dirty = true;
        true
    }
}

/// Top-level eframe application state for the Callout Snipping Tool.
pub struct CalloutApp {
    tabs: Vec<CanvasTab>,
    active_tab: usize,
    next_tab_id: u64,
    active_tool: Tool,
    tool_defaults: ToolDefaults,
    save_dir: PathBuf,
    status_message: String,
    renaming_layer_id: Option<u64>,
    rename_buffer: String,
    snip_mode: SnipMode,
    snip_saved_pos: Option<egui::Pos2>,
}

impl Default for CalloutApp {
    fn default() -> Self {
        Self {
            tabs: vec![CanvasTab::new(1, "Canvas 1")],
            active_tab: 0,
            next_tab_id: 2,
            active_tool: Tool::Select,
            tool_defaults: ToolDefaults::default(),
            save_dir: default_save_dir(),
            status_message: "Ready — click Snip Screen or pick a drawing tool".to_string(),
            renaming_layer_id: None,
            rename_buffer: String::new(),
            snip_mode: SnipMode::Idle,
            snip_saved_pos: None,
        }
    }
}

impl CalloutApp {
    #[inline]
    fn tab(&self) -> &CanvasTab {
        &self.tabs[self.active_tab.min(self.tabs.len() - 1)]
    }

    #[inline]
    fn tab_mut(&mut self) -> &mut CanvasTab {
        let idx = self.active_tab.min(self.tabs.len() - 1);
        &mut self.tabs[idx]
    }

    fn new_tab(&mut self) {
        let id = self.next_tab_id;
        self.next_tab_id += 1;
        self.tabs.push(CanvasTab::new(id, format!("Canvas {id}")));
        self.active_tab = self.tabs.len() - 1;
        self.renaming_layer_id = None;
        self.status_message = format!("Created Canvas {id}");
    }

    fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 {
            let id = self.next_tab_id;
            self.next_tab_id += 1;
            self.tabs[0] = CanvasTab::new(id, "Canvas 1");
            self.active_tab = 0;
            self.renaming_layer_id = None;
            self.status_message = "Reset canvas".to_string();
            return;
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        }
        self.renaming_layer_id = None;
    }

    fn open_callout_dialog(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Callout Canvas", &["callout"])
            .pick_file()
        else {
            return;
        };
        match load_canvas_file(&path) {
            Ok(scene) => {
                let title = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Canvas")
                    .to_string();

                let target_idx = if self.tab().is_blank_clean() {
                    self.active_tab
                } else {
                    let id = self.next_tab_id;
                    self.next_tab_id += 1;
                    self.tabs.push(CanvasTab::new(id, title.clone()));
                    self.tabs.len() - 1
                };
                self.active_tab = target_idx;

                let tab = self.tab_mut();
                tab.title = title;
                tab.file_path = Some(path.clone());
                tab.dirty = false;
                tab.scene = scene;
                tab.undo_stack.clear();
                tab.redo_stack.clear();
                tab.canvas.selected_id = None;
                tab.canvas.prune_textures(&tab.scene);
                let bounds = tab.scene.auto_canvas_bounds();
                if let Some(rect) = tab.canvas.last_canvas_rect {
                    tab.canvas.viewport.fit_bounds(bounds, rect);
                } else {
                    let c = bounds.center();
                    tab.canvas.viewport.pan = egui::vec2(c.x, c.y);
                }
                self.renaming_layer_id = None;
                self.status_message = format!("Opened {}", path.display());
            }
            Err(err) => {
                self.status_message = format!("Open failed: {err}");
            }
        }
    }

    fn save_callout(&mut self, save_as: bool) {
        let current_path = if save_as {
            None
        } else {
            self.tab().file_path.clone()
        };
        let path = match current_path {
            Some(p) => p,
            None => {
                let default_name = format!("{}.callout", self.tab().title);
                let Some(picked) = rfd::FileDialog::new()
                    .add_filter("Callout Canvas", &["callout"])
                    .set_file_name(&default_name)
                    .save_file()
                else {
                    return;
                };
                picked
            }
        };

        let result = save_canvas_file(&self.tab().scene, &path);
        match result {
            Ok(()) => {
                let title = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Canvas")
                    .to_string();
                let tab = self.tab_mut();
                tab.title = title;
                tab.file_path = Some(path.clone());
                tab.dirty = false;
                self.status_message = format!("Saved {}", path.display());
            }
            Err(err) => {
                self.status_message = format!("Save failed: {err}");
            }
        }
    }

    fn start_snip(&mut self, ctx: &egui::Context) {
        self.snip_saved_pos = ctx.input(|i| i.viewport().outer_rect).map(|r| r.min);
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(-32000.0, -32000.0)));
        self.snip_mode = SnipMode::Pending {
            capture_at: Instant::now() + Duration::from_millis(200),
        };
        ctx.request_repaint_after(Duration::from_millis(50));
        self.status_message = "Preparing screen snip...".to_string();
    }

    fn restore_window_from_snip(&mut self, ctx: &egui::Context) {
        self.snip_mode = SnipMode::Idle;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
        if let Some(pos) = self.snip_saved_pos.take() {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        }
        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn show_snip_overlay(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.restore_window_from_snip(ctx);
            self.status_message = "Snip cancelled".to_string();
            return;
        }

        let mut completed_crop: Option<CapturedScreen> = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                let resp = ui.allocate_rect(full_rect, egui::Sense::click_and_drag());
                let painter = ui.painter_at(full_rect);

                if let SnipMode::Overlay(overlay) = &mut self.snip_mode {
                    let uv_full =
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    painter.image(overlay.texture.id(), full_rect, uv_full, Color32::WHITE);
                    painter.rect_filled(full_rect, 0.0, Color32::from_black_alpha(120));

                    if resp.drag_started() {
                        let pos = ctx
                            .input(|i| i.pointer.interact_pos())
                            .unwrap_or(full_rect.min);
                        overlay.drag_start = Some(pos);
                        overlay.drag_current = Some(pos);
                    } else if resp.dragged() {
                        if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                            overlay.drag_current = Some(pos);
                        }
                    }

                    if let (Some(a), Some(b)) = (overlay.drag_start, overlay.drag_current) {
                        let sel_rect = egui::Rect::from_two_pos(a, b).intersect(full_rect);
                        if sel_rect.width() > 1.0 && sel_rect.height() > 1.0 {
                            let uv = egui::Rect::from_min_max(
                                egui::pos2(
                                    (sel_rect.min.x - full_rect.min.x) / full_rect.width().max(1.0),
                                    (sel_rect.min.y - full_rect.min.y) / full_rect.height().max(1.0),
                                ),
                                egui::pos2(
                                    (sel_rect.max.x - full_rect.min.x) / full_rect.width().max(1.0),
                                    (sel_rect.max.y - full_rect.min.y) / full_rect.height().max(1.0),
                                ),
                            );
                            painter.image(overlay.texture.id(), sel_rect, uv, Color32::WHITE);
                            painter.rect_stroke(
                                sel_rect,
                                0.0,
                                Stroke::new(2.0_f32, Color32::from_rgb(56, 189, 248)),
                            );

                            let px_w =
                                (uv.width() * overlay.screen.width as f32).round().max(1.0) as u32;
                            let px_h =
                                (uv.height() * overlay.screen.height as f32).round().max(1.0) as u32;
                            let label = format!("{px_w} × {px_h} px");
                            let badge_pos =
                                egui::pos2(sel_rect.min.x, (sel_rect.min.y - 24.0).max(4.0));
                            let galley = painter.layout_no_wrap(
                                label,
                                egui::FontId::proportional(14.0),
                                Color32::WHITE,
                            );
                            let badge_rect = egui::Rect::from_min_size(
                                badge_pos,
                                galley.size() + egui::vec2(10.0, 4.0),
                            );
                            painter.rect_filled(
                                badge_rect,
                                Rounding::same(4.0),
                                Color32::from_rgba_unmultiplied(15, 23, 42, 220),
                            );
                            painter.galley(
                                badge_rect.min + egui::vec2(5.0, 2.0),
                                galley,
                                Color32::WHITE,
                            );

                            if resp.drag_stopped() {
                                let x = (uv.min.x * overlay.screen.width as f32).round().max(0.0)
                                    as u32;
                                let y = (uv.min.y * overlay.screen.height as f32).round().max(0.0)
                                    as u32;
                                completed_crop = crop_rgba(&overlay.screen, x, y, px_w, px_h);
                            }
                        } else if resp.drag_stopped() {
                            overlay.drag_start = None;
                            overlay.drag_current = None;
                        }
                    }
                }
            });

        if let Some(cropped) = completed_crop {
            self.restore_window_from_snip(ctx);
            if cropped.width >= 2 && cropped.height >= 2 {
                let tab = self.tab_mut();
                let snapshot = tab.scene.clone();
                tab.push_undo(&snapshot);
                let size = Vec2::new(cropped.width as f32, cropped.height as f32);
                let pos = Vec2::new(
                    tab.canvas.viewport.pan.x - size.x * 0.5,
                    tab.canvas.viewport.pan.y - size.y * 0.5,
                );
                let id = tab.scene.add_element(
                    format!("Snip {}×{}", cropped.width, cropped.height),
                    ElementKind::SnipImage(SnipImageElement {
                        pos,
                        size,
                        width_px: cropped.width,
                        height_px: cropped.height,
                        rgba: Arc::new(cropped.rgba),
                        opacity: 1.0,
                        lock_aspect: true,
                    }),
                );
                tab.canvas.selected_id = Some(id);
                if let Some(rect) = tab.canvas.last_canvas_rect {
                    tab.canvas
                        .viewport
                        .fit_bounds(tab.scene.auto_canvas_bounds(), rect);
                }
                self.active_tool = Tool::Select;
                self.status_message =
                    format!("Inserted {}×{} px snip", cropped.width, cropped.height);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.wants_keyboard_input();
        if ctx.input(|i| i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::Z)) {
            if self.tab_mut().undo() {
                self.status_message = "Undid action".to_string();
            }
        } else if ctx.input(|i| {
            (i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::Y))
                || (i.modifiers.matches_logically(Modifiers::CTRL | Modifiers::SHIFT)
                    && i.key_pressed(Key::Z))
        }) {
            if self.tab_mut().redo() {
                self.status_message = "Redid action".to_string();
            }
        } else if ctx.input(|i| i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::T))
        {
            self.new_tab();
        } else if ctx.input(|i| i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::O))
        {
            self.open_callout_dialog();
        } else if ctx.input(|i| i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::S))
        {
            self.save_callout(false);
        } else if !wants_kb
            && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            let tab = self.tab_mut();
            if let Some(sel) = tab.canvas.selected_id {
                let snapshot = tab.scene.clone();
                tab.push_undo(&snapshot);
                if tab.scene.remove_element(sel) {
                    tab.canvas.selected_id = None;
                    tab.canvas.prune_textures(&tab.scene);
                    self.status_message = "Deleted element".to_string();
                }
            }
        } else if !wants_kb && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.active_tool != Tool::Select {
                self.active_tool = Tool::Select;
            } else {
                self.tab_mut().canvas.selected_id = None;
            }
        } else if !wants_kb
            && ctx.input(|i| !i.modifiers.ctrl && !i.modifiers.alt && i.key_pressed(Key::R))
        {
            self.active_tool = Tool::Rect;
        } else if !wants_kb
            && ctx.input(|i| !i.modifiers.ctrl && !i.modifiers.alt && i.key_pressed(Key::K))
        {
            self.active_tool = Tool::LabeledArrow;
        }
    }

    fn show_tab_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("tab_bar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut switch_to: Option<usize> = None;
                let mut close_idx: Option<usize> = None;

                for (idx, tab) in self.tabs.iter().enumerate() {
                    let is_active = idx == self.active_tab;
                    let label = if tab.dirty {
                        format!("{}*", tab.title)
                    } else {
                        tab.title.clone()
                    };
                    egui::Frame::none()
                        .fill(if is_active {
                            Color32::from_rgba_unmultiplied(59, 130, 246, 55)
                        } else {
                            Color32::TRANSPARENT
                        })
                        .rounding(4.0)
                        .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if ui.selectable_label(is_active, label).clicked() {
                                    switch_to = Some(idx);
                                }
                                if ui
                                    .small_button("×")
                                    .on_hover_text("Close tab")
                                    .clicked()
                                {
                                    close_idx = Some(idx);
                                }
                            });
                        });
                }

                if ui.small_button("+").on_hover_text("New Tab (Ctrl+T)").clicked() {
                    self.new_tab();
                }

                if let Some(idx) = switch_to {
                    self.active_tab = idx;
                    self.renaming_layer_id = None;
                }
                if let Some(idx) = close_idx {
                    self.close_tab(idx);
                }
            });
        });
    }

    fn show_top_toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Snip Screen")
                    .on_hover_text("Hide window briefly and capture a region from the screen")
                    .clicked()
                {
                    self.start_snip(ctx);
                }

                ui.separator();

                for tool in Tool::ALL {
                    let selected = self.active_tool == tool;
                    if ui.selectable_label(selected, tool.label()).clicked() {
                        self.active_tool = tool;
                    }
                }

                ui.separator();

                let can_undo = !self.tab().undo_stack.is_empty();
                let can_redo = !self.tab().redo_stack.is_empty();
                if ui
                    .add_enabled(can_undo, egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                    && self.tab_mut().undo()
                {
                    self.status_message = "Undid action".to_string();
                }
                if ui
                    .add_enabled(can_redo, egui::Button::new("Redo"))
                    .on_hover_text("Ctrl+Y")
                    .clicked()
                    && self.tab_mut().redo()
                {
                    self.status_message = "Redid action".to_string();
                }

                ui.separator();

                if ui.button("Open").on_hover_text("Open .callout file (Ctrl+O)").clicked() {
                    self.open_callout_dialog();
                }
                if ui
                    .button("Save .callout")
                    .on_hover_text("Save .callout project file (Ctrl+S)")
                    .clicked()
                {
                    self.save_callout(false);
                }
                if ui.button("Save As").clicked() {
                    self.save_callout(true);
                }

                ui.separator();

                if ui.button("Copy PNG").clicked() {
                    let res = {
                        let tab = self.tab();
                        copy_scene_to_clipboard(&tab.scene, &tab.export_config)
                    };
                    match res {
                        Ok((scale, w, h)) => {
                            self.status_message =
                                format!("Copied {w}×{h} px PNG (@ {scale:.2}×) to clipboard");
                        }
                        Err(e) => {
                            self.status_message = format!("Copy failed: {e}");
                        }
                    }
                }

                if ui.button("Save PNG").clicked() {
                    let res = {
                        let tab = self.tab();
                        save_scene_png(&tab.scene, &tab.export_config, &self.save_dir)
                    };
                    match res {
                        Ok((path, scale, w, h)) => {
                            self.status_message = format!(
                                "Saved {w}×{h} px (@ {scale:.2}×) to {}",
                                path.display()
                            );
                        }
                        Err(e) => {
                            self.status_message = format!("Save failed: {e}");
                        }
                    }
                }

                let folder_name = self
                    .save_dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| self.save_dir.display().to_string());

                egui::ComboBox::from_id_salt("save_folder_combo")
                    .selected_text(format!("Folder: {folder_name}"))
                    .show_ui(ui, |ui| {
                        if let Some(dirs) = directories::UserDirs::new() {
                            if let Some(dl) = dirs.download_dir() {
                                if ui.selectable_label(self.save_dir == dl, "Downloads").clicked() {
                                    self.save_dir = dl.to_path_buf();
                                }
                            }
                            if let Some(desk) = dirs.desktop_dir() {
                                if ui.selectable_label(self.save_dir == desk, "Desktop").clicked() {
                                    self.save_dir = desk.to_path_buf();
                                }
                            }
                            if let Some(pics) = dirs.picture_dir() {
                                if ui.selectable_label(self.save_dir == pics, "Pictures").clicked() {
                                    self.save_dir = pics.to_path_buf();
                                }
                            }
                        }
                        ui.separator();
                        if ui.button("Choose Folder...").clicked() {
                            if let Some(picked) = rfd::FileDialog::new().pick_folder() {
                                self.save_dir = picked;
                            }
                        }
                    });

                ui.separator();

                let tab = self.tab_mut();
                ui.checkbox(&mut tab.export_config.auto_scale, "Auto Scale");
                let (scale, ew, eh) = calculate_auto_scale(&tab.scene, &tab.export_config);
                if tab.export_config.auto_scale {
                    ui.label(format!("{ew}×{eh} @ {scale:.2}×"));
                } else {
                    ui.add(
                        egui::Slider::new(&mut tab.export_config.manual_scale, 0.5..=8.0)
                            .step_by(0.25)
                            .suffix("×"),
                    );
                }
            });
        });
    }

    fn show_layers_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("layers_panel")
            .default_width(240.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Layers");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_remove = self.tab().scene.layers.len() > 1;
                        if ui.add_enabled(can_remove, egui::Button::new("-")).clicked() {
                            let tab = self.tab_mut();
                            let snap = tab.scene.clone();
                            tab.push_undo(&snap);
                            let active = tab.scene.active_layer_id;
                            tab.scene.remove_layer(active);
                            tab.canvas.prune_textures(&tab.scene);
                        }
                        if ui.button("+").clicked() {
                            let tab = self.tab_mut();
                            let snap = tab.scene.clone();
                            tab.push_undo(&snap);
                            let num = tab.scene.layers.len() + 1;
                            tab.scene.add_layer(format!("Layer {num}"));
                        }
                    });
                });
                ui.separator();

                let mut layer_action: Option<LayerAction> = None;
                let mut select_el: Option<u64> = None;
                let mut toggle_el_vis: Option<u64> = None;
                let mut dnd_move_layer: Option<(u64, usize)> = None;
                let mut dnd_move_element: Option<(u64, u64)> = None;

                let tab_id = self.tab().id;
                let active_layer_id = self.tab().scene.active_layer_id;
                let selected_id = self.tab().canvas.selected_id;
                let layers_snapshot: Vec<(usize, u64, String, bool, bool, Vec<(u64, String, bool)>)> = self
                    .tab()
                    .scene
                    .layers
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(idx, l)| {
                        let els = l
                            .elements
                            .iter()
                            .rev()
                            .map(|e| (e.id, e.name.clone(), e.visible))
                            .collect();
                        (idx, l.id, l.name.clone(), l.visible, l.locked, els)
                    })
                    .collect();

                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (dst_idx, layer_id, layer_name, layer_vis, layer_locked, elements) in
                        layers_snapshot
                    {
                        let is_active = active_layer_id == layer_id;
                        let frame_fill = if is_active {
                            Color32::from_rgba_unmultiplied(59, 130, 246, 40)
                        } else {
                            Color32::TRANSPARENT
                        };

                        let frame_resp = egui::Frame::none()
                            .fill(frame_fill)
                            .inner_margin(4.0)
                            .rounding(4.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let vis_label = if layer_vis { "V" } else { "-" };
                                    if ui
                                        .small_button(vis_label)
                                        .on_hover_text("Toggle visibility")
                                        .clicked()
                                    {
                                        layer_action = Some(LayerAction::ToggleVisible(layer_id));
                                    }
                                    let lock_label = if layer_locked { "L" } else { "U" };
                                    if ui
                                        .small_button(lock_label)
                                        .on_hover_text("Toggle lock")
                                        .clicked()
                                    {
                                        layer_action = Some(LayerAction::ToggleLock(layer_id));
                                    }

                                    if self.renaming_layer_id == Some(layer_id) {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut self.rename_buffer)
                                                .desired_width(90.0),
                                        );
                                        if resp.lost_focus()
                                            || ui.input(|i| i.key_pressed(Key::Enter))
                                        {
                                            layer_action = Some(LayerAction::CommitRename(
                                                layer_id,
                                                self.rename_buffer.clone(),
                                            ));
                                        }
                                    } else {
                                        let drag_id = egui::Id::new(("layer_dnd", tab_id, layer_id));
                                        let inner = ui.dnd_drag_source(
                                            drag_id,
                                            LayerDndPayload::Layer(layer_id),
                                            |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label("::");
                                                    ui.selectable_label(is_active, &layer_name)
                                                })
                                                .inner
                                            },
                                        );
                                        if inner.inner.clicked() {
                                            layer_action = Some(LayerAction::SetActive(layer_id));
                                        }
                                        if inner.inner.double_clicked() {
                                            self.renaming_layer_id = Some(layer_id);
                                            self.rename_buffer = layer_name.clone();
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("v").clicked() {
                                                layer_action = Some(LayerAction::MoveDown(layer_id));
                                            }
                                            if ui.small_button("^").clicked() {
                                                layer_action = Some(LayerAction::MoveUp(layer_id));
                                            }
                                        },
                                    );
                                });

                                if !elements.is_empty() {
                                    egui::CollapsingHeader::new(format!(
                                        "{} items",
                                        elements.len()
                                    ))
                                    .id_salt(("layer_items", tab_id, layer_id))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        for (el_id, el_name, el_vis) in &elements {
                                            ui.horizontal(|ui| {
                                                let ev = if *el_vis { "V" } else { "-" };
                                                if ui.small_button(ev).clicked() {
                                                    toggle_el_vis = Some(*el_id);
                                                }
                                                let selected = selected_id == Some(*el_id);
                                                let dnd_id =
                                                    egui::Id::new(("elem_dnd", tab_id, *el_id));
                                                let drag_resp = ui.dnd_drag_source(
                                                    dnd_id,
                                                    LayerDndPayload::Element(*el_id),
                                                    |ui| ui.selectable_label(selected, el_name),
                                                );
                                                if drag_resp.inner.clicked() {
                                                    select_el = Some(*el_id);
                                                }
                                            });
                                        }
                                    });
                                }
                            });

                        // Highlight valid drop targets and process drop payload.
                        if let Some(payload) =
                            frame_resp.response.dnd_hover_payload::<LayerDndPayload>()
                        {
                            let valid = match *payload {
                                LayerDndPayload::Layer(src_id) => src_id != layer_id,
                                LayerDndPayload::Element(el_id) => {
                                    !elements.iter().any(|(id, _, _)| *id == el_id)
                                }
                            };
                            if valid {
                                ui.painter().rect_stroke(
                                    frame_resp.response.rect,
                                    4.0,
                                    Stroke::new(2.0_f32, Color32::from_rgb(56, 189, 248)),
                                );
                            }
                        }

                        if let Some(payload) =
                            frame_resp.response.dnd_release_payload::<LayerDndPayload>()
                        {
                            match *payload {
                                LayerDndPayload::Layer(src_id) if src_id != layer_id => {
                                    dnd_move_layer = Some((src_id, dst_idx));
                                }
                                LayerDndPayload::Element(el_id) => {
                                    dnd_move_element = Some((el_id, layer_id));
                                }
                                _ => {}
                            }
                        }
                    }
                });

                if let Some((src_id, dst_idx)) = dnd_move_layer {
                    let tab = self.tab_mut();
                    let snap = tab.scene.clone();
                    if tab.scene.move_layer_to(src_id, dst_idx) {
                        tab.push_undo(&snap);
                        self.status_message = "Reordered layer".to_string();
                    }
                }
                if let Some((el_id, target_layer_id)) = dnd_move_element {
                    let tab = self.tab_mut();
                    let snap = tab.scene.clone();
                    if tab.scene.move_element_to_layer(el_id, target_layer_id) {
                        tab.push_undo(&snap);
                        self.status_message = "Moved element to layer".to_string();
                    }
                }
                if let Some(id) = select_el {
                    self.tab_mut().canvas.selected_id = Some(id);
                    self.active_tool = Tool::Select;
                }
                if let Some(id) = toggle_el_vis {
                    let tab = self.tab_mut();
                    let snap = tab.scene.clone();
                    tab.push_undo(&snap);
                    if let Some(el) = tab.scene.find_element_mut(id) {
                        el.visible = !el.visible;
                    }
                }
                if let Some(act) = layer_action {
                    match act {
                        LayerAction::SetActive(id) => {
                            self.tab_mut().scene.active_layer_id = id;
                        }
                        LayerAction::ToggleVisible(id) => {
                            let tab = self.tab_mut();
                            let snap = tab.scene.clone();
                            tab.push_undo(&snap);
                            if let Some(l) = tab.scene.layers.iter_mut().find(|l| l.id == id) {
                                l.visible = !l.visible;
                            }
                        }
                        LayerAction::ToggleLock(id) => {
                            let tab = self.tab_mut();
                            let snap = tab.scene.clone();
                            tab.push_undo(&snap);
                            if let Some(l) = tab.scene.layers.iter_mut().find(|l| l.id == id) {
                                l.locked = !l.locked;
                            }
                        }
                        LayerAction::MoveUp(id) => {
                            let tab = self.tab_mut();
                            let snap = tab.scene.clone();
                            if tab.scene.move_layer_up(id) {
                                tab.push_undo(&snap);
                            }
                        }
                        LayerAction::MoveDown(id) => {
                            let tab = self.tab_mut();
                            let snap = tab.scene.clone();
                            if tab.scene.move_layer_down(id) {
                                tab.push_undo(&snap);
                            }
                        }
                        LayerAction::CommitRename(id, name) => {
                            let trimmed = name.trim();
                            if !trimmed.is_empty() {
                                let tab = self.tab_mut();
                                let snap = tab.scene.clone();
                                tab.push_undo(&snap);
                                if let Some(l) = tab.scene.layers.iter_mut().find(|l| l.id == id) {
                                    l.name = trimmed.to_string();
                                }
                            }
                            self.renaming_layer_id = None;
                        }
                    }
                }
            });
    }

    fn show_inspector_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("inspector_panel")
            .default_width(270.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.heading("Inspector");
                ui.separator();

                let sel_id = self.tab().canvas.selected_id;
                let Some(sel_id) = sel_id else {
                    self.show_scene_and_tool_defaults_inspector(ui);
                    return;
                };

                let existing = self.tab().scene.find_element(sel_id).cloned();
                let Some(existing) = existing else {
                    self.tab_mut().canvas.selected_id = None;
                    self.show_scene_and_tool_defaults_inspector(ui);
                    return;
                };

                let mut edited = existing.clone();
                let mut delete_requested = false;
                let mut duplicate_requested = false;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.text_edit_singleline(&mut edited.name);
                    });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut edited.visible, "Visible");
                        ui.checkbox(&mut edited.locked, "Locked");
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Duplicate").clicked() {
                            duplicate_requested = true;
                        }
                        if ui.button("Delete").clicked() {
                            delete_requested = true;
                        }
                    });
                    ui.separator();

                    match &mut edited.kind {
                        ElementKind::SnipImage(s) => {
                            ui.label(format!("Source: {}×{} px", s.width_px, s.height_px));
                            ui.checkbox(&mut s.lock_aspect, "Lock Aspect Ratio");
                            ui.horizontal(|ui| {
                                ui.label("W:");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut s.size.x)
                                            .range(16.0..=10000.0)
                                            .speed(1.0),
                                    )
                                    .changed()
                                    && s.lock_aspect
                                    && s.width_px > 0
                                    && s.height_px > 0
                                {
                                    s.size.y = (s.size.x * s.height_px as f32 / s.width_px as f32)
                                        .max(16.0);
                                }
                                ui.label("H:");
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut s.size.y)
                                            .range(16.0..=10000.0)
                                            .speed(1.0),
                                    )
                                    .changed()
                                    && s.lock_aspect
                                    && s.width_px > 0
                                    && s.height_px > 0
                                {
                                    s.size.x = (s.size.y * s.width_px as f32 / s.height_px as f32)
                                        .max(16.0);
                                }
                            });
                            ui.add(egui::Slider::new(&mut s.opacity, 0.05..=1.0).text("Opacity"));
                            if ui.button("Reset 1:1").clicked() {
                                s.size = Vec2::new(s.width_px as f32, s.height_px as f32);
                            }
                        }
                        ElementKind::Line(l) => {
                            edit_stroke_style(ui, &mut l.stroke, "line_stroke");
                        }
                        ElementKind::Arrow(a) => {
                            edit_stroke_style(ui, &mut a.stroke, "arrow_stroke");
                            edit_arrowhead_combo(ui, "Start Head", &mut a.start_head, "arr_sh");
                            edit_arrowhead_combo(ui, "End Head", &mut a.end_head, "arr_eh");
                            ui.add(egui::Slider::new(&mut a.head_size, 4.0..=36.0).text("Head Size"));
                            let mut curved = a.control.is_some();
                            if ui.checkbox(&mut curved, "Curved").changed() {
                                a.control = if curved {
                                    let mid = (a.start + a.end) * 0.5;
                                    let perp = (a.end - a.start).perp().normalized() * 40.0;
                                    Some(mid + perp)
                                } else {
                                    None
                                };
                            }
                        }
                        ElementKind::Curve(c) => {
                            edit_stroke_style(ui, &mut c.stroke, "curve_stroke");
                        }
                        ElementKind::Ellipse(e) => {
                            edit_stroke_style(ui, &mut e.stroke, "ellipse_stroke");
                            edit_optional_color(
                                ui,
                                "Fill",
                                &mut e.fill,
                                Color::rgba(37, 99, 235, 64),
                            );
                        }
                        ElementKind::Rect(r) => {
                            edit_optional_color(
                                ui,
                                "Fill",
                                &mut r.fill,
                                Color::rgba(37, 99, 235, 64),
                            );
                            ui.add(
                                egui::Slider::new(&mut r.corner_radius, 0.0..=64.0)
                                    .text("Corner Radius"),
                            );
                            edit_stroke_style(ui, &mut r.stroke, "rect_stroke");
                        }
                        ElementKind::Text(t) => {
                            ui.label("Text:");
                            ui.text_edit_multiline(&mut t.text);
                            ui.add(egui::Slider::new(&mut t.font_size, 8.0..=96.0).text("Font Size"));
                            edit_color_row(ui, "Text Color", &mut t.color);
                            edit_optional_color(
                                ui,
                                "Background",
                                &mut t.bg_color,
                                Color::rgba(255, 255, 255, 220),
                            );
                            ui.add(egui::Slider::new(&mut t.padding, 0.0..=24.0).text("Padding"));
                        }
                        ElementKind::Dimension(d) => {
                            edit_dimension_mode_combo(ui, &mut d.mode, "dim_mode");
                            ui.checkbox(&mut d.auto_measure, "Auto Measure");
                            if !d.auto_measure {
                                ui.horizontal(|ui| {
                                    ui.label("Label:");
                                    ui.text_edit_singleline(&mut d.label);
                                });
                            }
                            ui.horizontal(|ui| {
                                ui.label("Offset:");
                                ui.add(egui::DragValue::new(&mut d.offset).speed(1.0));
                            });
                            edit_stroke_style(ui, &mut d.stroke, "dim_stroke");
                            edit_arrowhead_combo(ui, "Head Style", &mut d.head_style, "dim_head");
                            ui.add(egui::Slider::new(&mut d.head_size, 4.0..=28.0).text("Head Size"));
                            ui.add(egui::Slider::new(&mut d.font_size, 8.0..=64.0).text("Font Size"));
                            edit_color_row(ui, "Text Color", &mut d.text_color);
                        }
                        ElementKind::CoordSystem(cs) => {
                            let mut deg = cs.angle_rad.to_degrees();
                            if ui
                                .add(egui::Slider::new(&mut deg, -180.0..=180.0).text("Angle (°)"))
                                .changed()
                            {
                                cs.angle_rad = deg.to_radians();
                            }
                            ui.horizontal(|ui| {
                                ui.label("X Len:");
                                ui.add(egui::DragValue::new(&mut cs.x_len).range(10.0..=2000.0));
                                ui.label("Y Len:");
                                ui.add(egui::DragValue::new(&mut cs.y_len).range(10.0..=2000.0));
                            });
                            ui.horizontal(|ui| {
                                ui.label("X Label:");
                                ui.text_edit_singleline(&mut cs.x_label);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Y Label:");
                                ui.text_edit_singleline(&mut cs.y_label);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Origin:");
                                ui.text_edit_singleline(&mut cs.origin_label);
                            });
                            ui.checkbox(&mut cs.show_grid_ticks, "Show Grid Ticks");
                            ui.checkbox(&mut cs.show_z, "Show 3rd Axis (Z)");
                            if cs.show_z {
                                ui.horizontal(|ui| {
                                    ui.label("Z Label:");
                                    ui.text_edit_singleline(&mut cs.z_label);
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Z Length:");
                                    ui.add(
                                        egui::DragValue::new(&mut cs.z_len).range(20.0..=2000.0),
                                    );
                                });
                                let mut z_deg = cs.z_angle_rad.to_degrees();
                                if ui
                                    .add(
                                        egui::Slider::new(&mut z_deg, -180.0..=180.0)
                                            .text("Z Angle (°)"),
                                    )
                                    .changed()
                                {
                                    cs.z_angle_rad = z_deg.to_radians();
                                }
                            }
                            edit_stroke_style(ui, &mut cs.stroke, "cs_stroke");
                            edit_arrowhead_combo(ui, "Head Style", &mut cs.head_style, "cs_head");
                            ui.add(egui::Slider::new(&mut cs.head_size, 4.0..=28.0).text("Head Size"));
                            ui.add(egui::Slider::new(&mut cs.font_size, 8.0..=64.0).text("Font Size"));
                        }
                        ElementKind::LabeledArrow(la) => {
                            ui.label("Text:");
                            ui.text_edit_multiline(&mut la.text);
                            ui.add(
                                egui::Slider::new(&mut la.font_size, 8.0..=96.0).text("Font Size"),
                            );
                            edit_color_row(ui, "Text Color", &mut la.text_color);
                            edit_optional_color(
                                ui,
                                "Background",
                                &mut la.bg_color,
                                Color::rgba(255, 255, 255, 220),
                            );
                            ui.add(egui::Slider::new(&mut la.padding, 0.0..=24.0).text("Padding"));
                            edit_arrowhead_combo(ui, "Head Style", &mut la.head_style, "la_head");
                            ui.add(
                                egui::Slider::new(&mut la.head_size, 4.0..=36.0).text("Head Size"),
                            );
                            edit_stroke_style(ui, &mut la.stroke, "la_stroke");
                        }
                    }
                });

                if delete_requested {
                    let tab = self.tab_mut();
                    let snap = tab.scene.clone();
                    tab.push_undo(&snap);
                    tab.scene.remove_element(sel_id);
                    tab.canvas.selected_id = None;
                    tab.canvas.prune_textures(&tab.scene);
                    self.status_message = "Deleted element".to_string();
                } else if duplicate_requested {
                    let tab = self.tab_mut();
                    let snap = tab.scene.clone();
                    tab.push_undo(&snap);
                    let mut dup_name = format!("{} Copy", edited.name);
                    let dup_kind = edited.kind.clone();
                    let new_id = tab.scene.add_element(std::mem::take(&mut dup_name), dup_kind);
                    if let Some(el) = tab.scene.find_element_mut(new_id) {
                        el.translate(Vec2::new(20.0, 20.0));
                    }
                    tab.canvas.selected_id = Some(new_id);
                    self.status_message = "Duplicated element".to_string();
                } else if edited != existing {
                    let tab = self.tab_mut();
                    let snap = tab.scene.clone();
                    tab.push_undo(&snap);
                    if let Some(slot) = tab.scene.find_element_mut(sel_id) {
                        *slot = edited;
                    }
                }
            });
    }

    fn show_scene_and_tool_defaults_inspector(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.strong("Tool Defaults");
            edit_stroke_style(ui, &mut self.tool_defaults.stroke, "def_stroke");
            edit_arrowhead_combo(
                ui,
                "Start Head",
                &mut self.tool_defaults.start_head,
                "def_sh",
            );
            edit_arrowhead_combo(ui, "End Head", &mut self.tool_defaults.end_head, "def_eh");
            ui.add(
                egui::Slider::new(&mut self.tool_defaults.head_size, 4.0..=36.0).text("Head Size"),
            );
            edit_optional_color(
                ui,
                "Default Fill",
                &mut self.tool_defaults.fill,
                Color::rgba(37, 99, 235, 64),
            );
            ui.add(
                egui::Slider::new(&mut self.tool_defaults.font_size, 8.0..=72.0).text("Font Size"),
            );
            edit_dimension_mode_combo(ui, &mut self.tool_defaults.dimension_mode, "def_dim_mode");

            ui.separator();
            ui.strong("Canvas Settings");
            let mut pad = self.tab().scene.canvas_padding;
            if ui
                .add(egui::Slider::new(&mut pad, 0.0..=200.0).text("Padding"))
                .changed()
            {
                let tab = self.tab_mut();
                let snap = tab.scene.clone();
                tab.push_undo(&snap);
                tab.scene.canvas_padding = pad;
            }
            let mut bg = self.tab().scene.background;
            edit_optional_color(ui, "Background", &mut bg, Color::WHITE);
            if bg != self.tab().scene.background {
                let tab = self.tab_mut();
                let snap = tab.scene.clone();
                tab.push_undo(&snap);
                tab.scene.background = bg;
            }
        });
    }

    fn show_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Zoom: {:.0}%", self.tab().canvas.viewport.zoom * 100.0));
                if ui.small_button("Fit").clicked() {
                    let tab = self.tab_mut();
                    if let Some(rect) = tab.canvas.last_canvas_rect {
                        let bounds = tab.scene.auto_canvas_bounds();
                        tab.canvas.viewport.fit_bounds(bounds, rect);
                    }
                }
                if ui.small_button("100%").clicked() {
                    self.tab_mut().canvas.viewport.zoom = 1.0;
                }

                ui.separator();
                let bounds = self.tab().scene.auto_canvas_bounds();
                ui.label(format!(
                    "Canvas: {:.0}×{:.0}",
                    bounds.width(),
                    bounds.height()
                ));

                ui.separator();
                let (scale, ew, eh) = {
                    let tab = self.tab();
                    calculate_auto_scale(&tab.scene, &tab.export_config)
                };
                ui.label(format!("Export PNG: {ew}×{eh} px @ {scale:.2}×"));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(&self.status_message);
                });
            });
        });
    }
}

impl eframe::App for CalloutApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        match &self.snip_mode {
            SnipMode::Pending { capture_at } => {
                if Instant::now() < *capture_at {
                    ctx.request_repaint_after(Duration::from_millis(25));
                    return;
                }
                match capture_virtual_screen() {
                    Ok(screen) => {
                        let img = ColorImage::from_rgba_unmultiplied(
                            [screen.width as usize, screen.height as usize],
                            &screen.rgba,
                        );
                        let texture =
                            ctx.load_texture("snip_overlay_bg", img, TextureOptions::LINEAR);
                        self.snip_mode = SnipMode::Overlay(SnipOverlayState {
                            screen,
                            texture,
                            drag_start: None,
                            drag_current: None,
                        });
                        if let Some(pos) = self.snip_saved_pos {
                            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
                        }
                        ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                        self.status_message = "Drag to snip region (Esc to cancel)".to_string();
                    }
                    Err(err) => {
                        self.restore_window_from_snip(ctx);
                        self.status_message = format!("Snip failed: {err}");
                    }
                }
                return;
            }
            SnipMode::Overlay(_) => {
                self.show_snip_overlay(ctx);
                return;
            }
            SnipMode::Idle => {}
        }

        self.handle_shortcuts(ctx);
        self.show_tab_bar(ctx);
        self.show_top_toolbar(ctx);
        self.show_status_bar(ctx);
        self.show_layers_panel(ctx);
        self.show_inspector_panel(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let active_tool = &mut self.active_tool;
                let tool_defaults = &self.tool_defaults;
                let idx = self.active_tab.min(self.tabs.len() - 1);
                let tab = &mut self.tabs[idx];
                let scene = &mut tab.scene;
                let canvas = &mut tab.canvas;
                let undo_stack = &mut tab.undo_stack;
                let redo_stack = &mut tab.redo_stack;
                let dirty = &mut tab.dirty;

                show_canvas(
                    ui,
                    ctx,
                    scene,
                    canvas,
                    active_tool,
                    tool_defaults,
                    |snapshot| {
                        undo_stack.push(snapshot.clone());
                        if undo_stack.len() > 50 {
                            undo_stack.remove(0);
                        }
                        redo_stack.clear();
                        *dirty = true;
                    },
                );
            });
    }
}

enum LayerAction {
    SetActive(u64),
    ToggleVisible(u64),
    ToggleLock(u64),
    MoveUp(u64),
    MoveDown(u64),
    CommitRename(u64, String),
}

fn edit_color_row(ui: &mut egui::Ui, label: &str, color: &mut Color) {
    ui.horizontal(|ui| {
        ui.label(label);
        let mut srgba = [color.r, color.g, color.b, color.a];
        if ui.color_edit_button_srgba_unmultiplied(&mut srgba).changed() {
            *color = Color::rgba(srgba[0], srgba[1], srgba[2], srgba[3]);
        }
    });
}

fn edit_optional_color(
    ui: &mut egui::Ui,
    label: &str,
    color: &mut Option<Color>,
    default_val: Color,
) {
    ui.horizontal(|ui| {
        let mut enabled = color.is_some();
        if ui.checkbox(&mut enabled, label).changed() {
            *color = if enabled { Some(default_val) } else { None };
        }
        if let Some(c) = color {
            let mut srgba = [c.r, c.g, c.b, c.a];
            if ui.color_edit_button_srgba_unmultiplied(&mut srgba).changed() {
                *c = Color::rgba(srgba[0], srgba[1], srgba[2], srgba[3]);
            }
        }
    });
}

fn edit_stroke_style(ui: &mut egui::Ui, stroke: &mut StrokeStyle, id_salt: &str) {
    edit_color_row(ui, "Stroke Color", &mut stroke.color);
    ui.add(egui::Slider::new(&mut stroke.width, 0.5..=24.0).text("Width"));
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(format!("{:?}", stroke.line_style))
        .show_ui(ui, |ui| {
            for ls in [
                LineStyle::Solid,
                LineStyle::Dashed,
                LineStyle::Dotted,
                LineStyle::DashDot,
            ] {
                ui.selectable_value(&mut stroke.line_style, ls, format!("{ls:?}"));
            }
        });
}

fn edit_arrowhead_combo(
    ui: &mut egui::Ui,
    label: &str,
    head: &mut ArrowHeadStyle,
    id_salt: &str,
) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(format!("{head:?}"))
            .show_ui(ui, |ui| {
                for st in [
                    ArrowHeadStyle::None,
                    ArrowHeadStyle::TriangleFilled,
                    ArrowHeadStyle::TriangleOpen,
                    ArrowHeadStyle::Vee,
                    ArrowHeadStyle::Dot,
                    ArrowHeadStyle::Bar,
                    ArrowHeadStyle::Square,
                ] {
                    ui.selectable_value(head, st, format!("{st:?}"));
                }
            });
    });
}

fn edit_dimension_mode_combo(ui: &mut egui::Ui, mode: &mut DimensionMode, id_salt: &str) {
    ui.horizontal(|ui| {
        ui.label("Mode");
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(format!("{mode:?}"))
            .show_ui(ui, |ui| {
                for m in [
                    DimensionMode::Aligned,
                    DimensionMode::Horizontal,
                    DimensionMode::Vertical,
                    DimensionMode::Diameter,
                    DimensionMode::LeaderCallout,
                ] {
                    ui.selectable_value(mode, m, format!("{m:?}"));
                }
            });
    });
}
