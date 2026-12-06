use std::path::PathBuf;
use std::sync::Arc;

use egui::{Color32, ColorImage, Key, Modifiers, Pos2, Rounding, Stroke, TextureHandle, TextureOptions, ViewportCommand};

use crate::canvas::{
    from_color32, show_canvas, to_color32, CanvasState, Tool, ToolDefaults,
};
use crate::export::{
    calculate_auto_scale, copy_scene_to_clipboard, default_save_dir, save_scene_png, ExportConfig,
};
use crate::model::{
    ArrowHeadStyle, Color, DimensionMode, ElementKind, LineStyle, Scene, SnipImageElement,
    StrokeStyle, Vec2,
};
use crate::snip::{capture_virtual_screen, crop_rgba, CapturedScreen};

struct SnipOverlayState {
    screen: CapturedScreen,
    texture: TextureHandle,
    drag_start: Option<Pos2>,
    drag_current: Option<Pos2>,
}

/// Top-level eframe application state for the Callout Snipping Tool.
pub struct CalloutApp {
    scene: Scene,
    undo_stack: Vec<Scene>,
    redo_stack: Vec<Scene>,
    canvas_state: CanvasState,
    active_tool: Tool,
    tool_defaults: ToolDefaults,
    export_config: ExportConfig,
    save_dir: PathBuf,
    status_message: String,
    renaming_layer_id: Option<u64>,
    rename_buffer: String,
    snip_overlay: Option<SnipOverlayState>,
}

impl Default for CalloutApp {
    fn default() -> Self {
        Self {
            scene: Scene::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            canvas_state: CanvasState::default(),
            active_tool: Tool::Select,
            tool_defaults: ToolDefaults::default(),
            export_config: ExportConfig::default(),
            save_dir: default_save_dir(),
            status_message: "Ready — click Snip Screen or pick a drawing tool".to_string(),
            renaming_layer_id: None,
            rename_buffer: String::new(),
            snip_overlay: None,
        }
    }
}

impl CalloutApp {
    fn push_undo_snapshot(undo_stack: &mut Vec<Scene>, redo_stack: &mut Vec<Scene>, snapshot: &Scene) {
        undo_stack.push(snapshot.clone());
        if undo_stack.len() > 50 {
            undo_stack.remove(0);
        }
        redo_stack.clear();
    }

    fn undo(&mut self) {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.scene.clone());
            self.scene = prev;
            if let Some(sel) = self.canvas_state.selected_id {
                if self.scene.find_element(sel).is_none() {
                    self.canvas_state.selected_id = None;
                }
            }
            self.canvas_state.prune_textures(&self.scene);
            self.status_message = "Undid action".to_string();
        }
    }

    fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.scene.clone());
            self.scene = next;
            if let Some(sel) = self.canvas_state.selected_id {
                if self.scene.find_element(sel).is_none() {
                    self.canvas_state.selected_id = None;
                }
            }
            self.canvas_state.prune_textures(&self.scene);
            self.status_message = "Redid action".to_string();
        }
    }

    fn begin_snip_overlay(&mut self, ctx: &egui::Context) {
        match capture_virtual_screen() {
            Ok(screen) => {
                let img = ColorImage::from_rgba_unmultiplied(
                    [screen.width as usize, screen.height as usize],
                    &screen.rgba,
                );
                let texture = ctx.load_texture("snip_overlay_bg", img, TextureOptions::LINEAR);
                self.snip_overlay = Some(SnipOverlayState {
                    screen,
                    texture,
                    drag_start: None,
                    drag_current: None,
                });
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                self.status_message = "Drag to snip region (Esc to cancel)".to_string();
            }
            Err(err) => {
                self.status_message = format!("Snip failed: {err}");
            }
        }
    }

    fn end_snip_overlay(&mut self, ctx: &egui::Context) {
        self.snip_overlay = None;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
    }

    fn show_snip_overlay(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.end_snip_overlay(ctx);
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

                if let Some(overlay) = &mut self.snip_overlay {
                    let uv_full =
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    painter.image(overlay.texture.id(), full_rect, uv_full, Color32::WHITE);
                    painter.rect_filled(full_rect, 0.0, Color32::from_black_alpha(120));

                    if resp.drag_started() {
                        let pos = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(full_rect.min);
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

                            let px_w = (uv.width() * overlay.screen.width as f32).round().max(1.0) as u32;
                            let px_h = (uv.height() * overlay.screen.height as f32).round().max(1.0) as u32;
                            let label = format!("{px_w} × {px_h} px");
                            let badge_pos = egui::pos2(sel_rect.min.x, (sel_rect.min.y - 24.0).max(4.0));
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
                            painter.galley(badge_rect.min + egui::vec2(5.0, 2.0), galley, Color32::WHITE);

                            if resp.drag_stopped() {
                                let x = (uv.min.x * overlay.screen.width as f32).round().max(0.0) as u32;
                                let y = (uv.min.y * overlay.screen.height as f32).round().max(0.0) as u32;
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
            self.end_snip_overlay(ctx);
            if cropped.width >= 2 && cropped.height >= 2 {
                Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                let size = Vec2::new(cropped.width as f32, cropped.height as f32);
                let pos = Vec2::new(
                    self.canvas_state.viewport.pan.x - size.x * 0.5,
                    self.canvas_state.viewport.pan.y - size.y * 0.5,
                );
                let id = self.scene.add_element(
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
                self.canvas_state.selected_id = Some(id);
                self.active_tool = Tool::Select;
                if let Some(rect) = self.canvas_state.last_canvas_rect {
                    self.canvas_state
                        .viewport
                        .fit_bounds(self.scene.auto_canvas_bounds(), rect);
                }
                self.status_message = format!("Inserted {}×{} px snip", cropped.width, cropped.height);
            }
        }
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let wants_kb = ctx.wants_keyboard_input();
        if ctx.input(|i| i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::Z)) {
            self.undo();
        } else if ctx.input(|i| {
            (i.modifiers.matches_logically(Modifiers::CTRL) && i.key_pressed(Key::Y))
                || (i.modifiers.matches_logically(Modifiers::CTRL | Modifiers::SHIFT)
                    && i.key_pressed(Key::Z))
        }) {
            self.redo();
        } else if !wants_kb
            && ctx.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        {
            if let Some(sel) = self.canvas_state.selected_id {
                Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                if self.scene.remove_element(sel) {
                    self.canvas_state.selected_id = None;
                    self.canvas_state.prune_textures(&self.scene);
                    self.status_message = "Deleted element".to_string();
                }
            }
        } else if !wants_kb && ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.active_tool != Tool::Select {
                self.active_tool = Tool::Select;
            } else {
                self.canvas_state.selected_id = None;
            }
        }
    }

    fn show_top_toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top_toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Snip Screen")
                    .on_hover_text("Capture a region from the screen")
                    .clicked()
                {
                    self.begin_snip_overlay(ctx);
                }

                ui.separator();

                for tool in Tool::ALL {
                    let selected = self.active_tool == tool;
                    if ui.selectable_label(selected, tool.label()).clicked() {
                        self.active_tool = tool;
                    }
                }

                ui.separator();

                if ui
                    .add_enabled(!self.undo_stack.is_empty(), egui::Button::new("Undo"))
                    .on_hover_text("Ctrl+Z")
                    .clicked()
                {
                    self.undo();
                }
                if ui
                    .add_enabled(!self.redo_stack.is_empty(), egui::Button::new("Redo"))
                    .on_hover_text("Ctrl+Y")
                    .clicked()
                {
                    self.redo();
                }

                ui.separator();

                if ui.button("Copy PNG").clicked() {
                    match copy_scene_to_clipboard(&self.scene, &self.export_config) {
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
                    match save_scene_png(&self.scene, &self.export_config, &self.save_dir) {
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

                // Folder dropdown selector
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

                ui.checkbox(&mut self.export_config.auto_scale, "Auto Scale");
                let (scale, ew, eh) = calculate_auto_scale(&self.scene, &self.export_config);
                if self.export_config.auto_scale {
                    ui.label(format!("{ew}×{eh} @ {scale:.2}×"));
                } else {
                    ui.add(
                        egui::Slider::new(&mut self.export_config.manual_scale, 0.5..=8.0)
                            .step_by(0.25)
                            .suffix("×"),
                    );
                }
            });
        });
    }

    fn show_layers_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("layers_panel")
            .default_width(230.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading("Layers");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let can_remove = self.scene.layers.len() > 1;
                        if ui.add_enabled(can_remove, egui::Button::new("-")).clicked() {
                            Self::push_undo_snapshot(
                                &mut self.undo_stack,
                                &mut self.redo_stack,
                                &self.scene,
                            );
                            let active = self.scene.active_layer_id;
                            self.scene.remove_layer(active);
                            self.canvas_state.prune_textures(&self.scene);
                        }
                        if ui.button("+").clicked() {
                            Self::push_undo_snapshot(
                                &mut self.undo_stack,
                                &mut self.redo_stack,
                                &self.scene,
                            );
                            let num = self.scene.layers.len() + 1;
                            self.scene.add_layer(format!("Layer {num}"));
                        }
                    });
                });
                ui.separator();

                let mut layer_action: Option<LayerAction> = None;
                let mut select_el: Option<u64> = None;
                let mut toggle_el_vis: Option<u64> = None;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    let layer_ids: Vec<u64> = self.scene.layers.iter().rev().map(|l| l.id).collect();
                    for layer_id in layer_ids {
                        let Some(layer) = self.scene.layers.iter().find(|l| l.id == layer_id) else {
                            continue;
                        };
                        let is_active = self.scene.active_layer_id == layer.id;
                        let frame_fill = if is_active {
                            Color32::from_rgba_unmultiplied(59, 130, 246, 40)
                        } else {
                            Color32::TRANSPARENT
                        };

                        egui::Frame::none()
                            .fill(frame_fill)
                            .inner_margin(4.0)
                            .rounding(4.0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let vis_label = if layer.visible { "V" } else { "-" };
                                    if ui
                                        .small_button(vis_label)
                                        .on_hover_text("Toggle visibility")
                                        .clicked()
                                    {
                                        layer_action = Some(LayerAction::ToggleVisible(layer.id));
                                    }
                                    let lock_label = if layer.locked { "L" } else { "U" };
                                    if ui
                                        .small_button(lock_label)
                                        .on_hover_text("Toggle lock")
                                        .clicked()
                                    {
                                        layer_action = Some(LayerAction::ToggleLock(layer.id));
                                    }

                                    if self.renaming_layer_id == Some(layer.id) {
                                        let resp = ui.add(
                                            egui::TextEdit::singleline(&mut self.rename_buffer)
                                                .desired_width(90.0),
                                        );
                                        if resp.lost_focus()
                                            || ui.input(|i| i.key_pressed(Key::Enter))
                                        {
                                            layer_action = Some(LayerAction::CommitRename(
                                                layer.id,
                                                self.rename_buffer.clone(),
                                            ));
                                        }
                                    } else {
                                        let resp = ui.selectable_label(is_active, &layer.name);
                                        if resp.clicked() {
                                            layer_action = Some(LayerAction::SetActive(layer.id));
                                        }
                                        if resp.double_clicked() {
                                            self.renaming_layer_id = Some(layer.id);
                                            self.rename_buffer = layer.name.clone();
                                        }
                                    }

                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("v").clicked() {
                                                layer_action = Some(LayerAction::MoveDown(layer.id));
                                            }
                                            if ui.small_button("^").clicked() {
                                                layer_action = Some(LayerAction::MoveUp(layer.id));
                                            }
                                        },
                                    );
                                });

                                if !layer.elements.is_empty() {
                                    egui::CollapsingHeader::new(format!(
                                        "{} items",
                                        layer.elements.len()
                                    ))
                                    .id_salt(format!("layer_items_{}", layer.id))
                                    .default_open(true)
                                    .show(ui, |ui| {
                                        for el in layer.elements.iter().rev() {
                                            ui.horizontal(|ui| {
                                                let ev = if el.visible { "V" } else { "-" };
                                                if ui.small_button(ev).clicked() {
                                                    toggle_el_vis = Some(el.id);
                                                }
                                                let selected =
                                                    self.canvas_state.selected_id == Some(el.id);
                                                if ui
                                                    .selectable_label(selected, &el.name)
                                                    .clicked()
                                                {
                                                    select_el = Some(el.id);
                                                }
                                            });
                                        }
                                    });
                                }
                            });
                    }
                });

                if let Some(id) = select_el {
                    self.canvas_state.selected_id = Some(id);
                    self.active_tool = Tool::Select;
                }
                if let Some(id) = toggle_el_vis {
                    Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                    if let Some(el) = self.scene.find_element_mut(id) {
                        el.visible = !el.visible;
                    }
                }
                if let Some(act) = layer_action {
                    match act {
                        LayerAction::SetActive(id) => {
                            self.scene.active_layer_id = id;
                        }
                        LayerAction::ToggleVisible(id) => {
                            Self::push_undo_snapshot(
                                &mut self.undo_stack,
                                &mut self.redo_stack,
                                &self.scene,
                            );
                            if let Some(l) = self.scene.layers.iter_mut().find(|l| l.id == id) {
                                l.visible = !l.visible;
                            }
                        }
                        LayerAction::ToggleLock(id) => {
                            Self::push_undo_snapshot(
                                &mut self.undo_stack,
                                &mut self.redo_stack,
                                &self.scene,
                            );
                            if let Some(l) = self.scene.layers.iter_mut().find(|l| l.id == id) {
                                l.locked = !l.locked;
                            }
                        }
                        LayerAction::MoveUp(id) => {
                            Self::push_undo_snapshot(
                                &mut self.undo_stack,
                                &mut self.redo_stack,
                                &self.scene,
                            );
                            self.scene.move_layer_up(id);
                        }
                        LayerAction::MoveDown(id) => {
                            Self::push_undo_snapshot(
                                &mut self.undo_stack,
                                &mut self.redo_stack,
                                &self.scene,
                            );
                            self.scene.move_layer_down(id);
                        }
                        LayerAction::CommitRename(id, name) => {
                            let trimmed = name.trim();
                            if !trimmed.is_empty() {
                                Self::push_undo_snapshot(
                                    &mut self.undo_stack,
                                    &mut self.redo_stack,
                                    &self.scene,
                                );
                                if let Some(l) = self.scene.layers.iter_mut().find(|l| l.id == id) {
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

                let Some(sel_id) = self.canvas_state.selected_id else {
                    self.show_scene_and_tool_defaults_inspector(ui);
                    return;
                };

                let Some(existing) = self.scene.find_element(sel_id).cloned() else {
                    self.canvas_state.selected_id = None;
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
                            edit_optional_color(ui, "Fill", &mut e.fill, Color::rgba(37, 99, 235, 64));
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
                                    ui.add(egui::DragValue::new(&mut cs.z_len).range(20.0..=2000.0));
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
                    }
                });

                if delete_requested {
                    Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                    self.scene.remove_element(sel_id);
                    self.canvas_state.selected_id = None;
                    self.canvas_state.prune_textures(&self.scene);
                    self.status_message = "Deleted element".to_string();
                } else if duplicate_requested {
                    Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                    let mut dup_name = format!("{} Copy", edited.name);
                    let dup_kind = edited.kind.clone();
                    let new_id = self.scene.add_element(std::mem::take(&mut dup_name), dup_kind);
                    if let Some(el) = self.scene.find_element_mut(new_id) {
                        el.translate(Vec2::new(20.0, 20.0));
                    }
                    self.canvas_state.selected_id = Some(new_id);
                    self.status_message = "Duplicated element".to_string();
                } else if edited != existing {
                    Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                    if let Some(slot) = self.scene.find_element_mut(sel_id) {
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
            ui.add(egui::Slider::new(&mut self.tool_defaults.head_size, 4.0..=36.0).text("Head Size"));
            edit_optional_color(
                ui,
                "Default Fill",
                &mut self.tool_defaults.fill,
                Color::rgba(37, 99, 235, 64),
            );
            ui.add(egui::Slider::new(&mut self.tool_defaults.font_size, 8.0..=72.0).text("Font Size"));
            edit_dimension_mode_combo(ui, &mut self.tool_defaults.dimension_mode, "def_dim_mode");

            ui.separator();
            ui.strong("Canvas Settings");
            let mut pad = self.scene.canvas_padding;
            if ui
                .add(egui::Slider::new(&mut pad, 0.0..=200.0).text("Padding"))
                .changed()
            {
                Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                self.scene.canvas_padding = pad;
            }
            let mut bg = self.scene.background;
            edit_optional_color(ui, "Background", &mut bg, Color::WHITE);
            if bg != self.scene.background {
                Self::push_undo_snapshot(&mut self.undo_stack, &mut self.redo_stack, &self.scene);
                self.scene.background = bg;
            }
        });
    }

    fn show_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!("Zoom: {:.0}%", self.canvas_state.viewport.zoom * 100.0));
                if ui.small_button("Fit").clicked() {
                    if let Some(rect) = self.canvas_state.last_canvas_rect {
                        self.canvas_state
                            .viewport
                            .fit_bounds(self.scene.auto_canvas_bounds(), rect);
                    }
                }
                if ui.small_button("100%").clicked() {
                    self.canvas_state.viewport.zoom = 1.0;
                }

                ui.separator();
                let bounds = self.scene.auto_canvas_bounds();
                ui.label(format!(
                    "Canvas: {:.0}×{:.0}",
                    bounds.width(),
                    bounds.height()
                ));

                ui.separator();
                let (scale, ew, eh) = calculate_auto_scale(&self.scene, &self.export_config);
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
        if self.snip_overlay.is_some() {
            self.show_snip_overlay(ctx);
            return;
        }

        self.handle_shortcuts(ctx);
        self.show_top_toolbar(ctx);
        self.show_status_bar(ctx);
        self.show_layers_panel(ctx);
        self.show_inspector_panel(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let undo_stack = &mut self.undo_stack;
                let redo_stack = &mut self.redo_stack;
                show_canvas(
                    ui,
                    ctx,
                    &mut self.scene,
                    &mut self.canvas_state,
                    &mut self.active_tool,
                    &self.tool_defaults,
                    |snapshot| Self::push_undo_snapshot(undo_stack, redo_stack, snapshot),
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
        let mut c32 = to_color32(*color);
        if ui.color_edit_button_srgba(&mut c32).changed() {
            *color = from_color32(c32);
        }
    });
}

fn edit_optional_color(ui: &mut egui::Ui, label: &str, color: &mut Option<Color>, default_val: Color) {
    ui.horizontal(|ui| {
        let mut enabled = color.is_some();
        if ui.checkbox(&mut enabled, label).changed() {
            *color = if enabled { Some(default_val) } else { None };
        }
        if let Some(c) = color {
            let mut c32 = to_color32(*c);
            if ui.color_edit_button_srgba(&mut c32).changed() {
                *c = from_color32(c32);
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
