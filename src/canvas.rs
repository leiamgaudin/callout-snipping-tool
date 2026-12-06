use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::{CubicBezierShape, PathShape, QuadraticBezierShape};
use egui::{Color32, ColorImage, FontId, Pos2, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Ui};

use crate::model::{
    arrowhead_trim, coord_axes_dirs, coord_z_dir, trim_segment_for_heads, ArrowElement,
    ArrowHeadStyle, Color, CoordSystemElement, CurveElement, DimensionElement, DimensionMode,
    Element, ElementKind, EllipseElement, HandleId, LabeledArrowElement, LineElement, LineStyle,
    Rect, RectElement, Scene, StrokeStyle, TextElement, Vec2,
};

/// Active canvas editing/drawing tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Arrow,
    LabeledArrow,
    Line,
    Curve,
    Ellipse,
    Rect,
    Text,
    Dimension,
    CoordSystem,
}

impl Tool {
    pub const ALL: [Self; 10] = [
        Self::Select,
        Self::Arrow,
        Self::LabeledArrow,
        Self::Line,
        Self::Curve,
        Self::Ellipse,
        Self::Rect,
        Self::Text,
        Self::Dimension,
        Self::CoordSystem,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Arrow => "Arrow",
            Self::LabeledArrow => "Labeled Arrow",
            Self::Line => "Line",
            Self::Curve => "Curve",
            Self::Ellipse => "Ellipse",
            Self::Rect => "Rect",
            Self::Text => "Text",
            Self::Dimension => "Dimension",
            Self::CoordSystem => "Axes",
        }
    }
}

/// Default styling applied when creating new vector elements.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefaults {
    pub stroke: StrokeStyle,
    pub start_head: ArrowHeadStyle,
    pub end_head: ArrowHeadStyle,
    pub head_size: f32,
    pub fill: Option<Color>,
    pub font_size: f32,
    pub dimension_mode: DimensionMode,
}

impl Default for ToolDefaults {
    fn default() -> Self {
        Self {
            stroke: StrokeStyle {
                color: Color::RED,
                width: 2.0,
                line_style: LineStyle::Solid,
            },
            start_head: ArrowHeadStyle::None,
            end_head: ArrowHeadStyle::TriangleFilled,
            head_size: 12.0,
            fill: None,
            font_size: 16.0,
            dimension_mode: DimensionMode::Aligned,
        }
    }
}

/// Camera pan and zoom state mapping between scene coordinates and screen pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub pan: egui::Vec2,
    pub zoom: f32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            pan: egui::vec2(400.0, 300.0),
            zoom: 1.0,
        }
    }
}

impl Viewport {
    pub fn world_to_screen(&self, pt: Vec2, canvas_rect: egui::Rect) -> Pos2 {
        let c = canvas_rect.center();
        egui::pos2(
            c.x + (pt.x - self.pan.x) * self.zoom,
            c.y + (pt.y - self.pan.y) * self.zoom,
        )
    }

    pub fn screen_to_world(&self, pos: Pos2, canvas_rect: egui::Rect) -> Vec2 {
        let c = canvas_rect.center();
        Vec2::new(
            (pos.x - c.x) / self.zoom + self.pan.x,
            (pos.y - c.y) / self.zoom + self.pan.y,
        )
    }

    /// Adjusts `pan` and `zoom` so `bounds` fits comfortably inside `canvas_rect`.
    pub fn fit_bounds(&mut self, bounds: Rect, canvas_rect: egui::Rect) {
        let w = bounds.width().max(1.0);
        let h = bounds.height().max(1.0);
        let avail_w = (canvas_rect.width() - 48.0).max(40.0);
        let avail_h = (canvas_rect.height() - 48.0).max(40.0);
        self.zoom = (avail_w / w).min(avail_h / h).clamp(0.1, 16.0);
        let center = bounds.center();
        self.pan = egui::vec2(center.x, center.y);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum ActiveInteraction {
    None,
    Panning,
    DraggingHandle {
        element_id: u64,
        handle_id: HandleId,
        snapshot_pushed: bool,
    },
    DraggingElement {
        element_id: u64,
        last_world: Vec2,
        snapshot_pushed: bool,
    },
    CreatingElement {
        tool: Tool,
        start_world: Vec2,
        current_world: Vec2,
    },
}

/// Interactive canvas state including viewport, selection, and GPU texture cache.
pub struct CanvasState {
    pub viewport: Viewport,
    pub selected_id: Option<u64>,
    pub last_canvas_rect: Option<egui::Rect>,
    texture_cache: HashMap<u64, (usize, TextureHandle)>,
    interaction: ActiveInteraction,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            viewport: Viewport::default(),
            selected_id: None,
            last_canvas_rect: None,
            texture_cache: HashMap::new(),
            interaction: ActiveInteraction::None,
        }
    }
}

impl CanvasState {
    /// Removes cached textures for elements no longer present in the scene.
    pub fn prune_textures(&mut self, scene: &Scene) {
        self.texture_cache
            .retain(|id, _| scene.find_element(*id).is_some());
    }
}

/// Renders the interactive vector/snip canvas and processes pan, zoom, selection,
/// handle dragging, and element creation.
#[allow(clippy::too_many_arguments)]
pub fn show_canvas(
    ui: &mut Ui,
    ctx: &egui::Context,
    scene: &mut Scene,
    state: &mut CanvasState,
    active_tool: &mut Tool,
    defaults: &ToolDefaults,
    mut on_begin_mutation: impl FnMut(&Scene),
) {
    let tool = *active_tool;
    let avail = ui.available_size();
    let (canvas_rect, response) = ui.allocate_exact_size(avail, Sense::click_and_drag());
    state.last_canvas_rect = Some(canvas_rect);

    // Zoom around cursor with scroll wheel.
    if response.hovered() {
        let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.01 {
            let factor = (1.0 + scroll_y * 0.0015).clamp(0.5, 2.0);
            if let Some(hover_pos) = ctx.input(|i| i.pointer.hover_pos()) {
                let before = state.viewport.screen_to_world(hover_pos, canvas_rect);
                state.viewport.zoom = (state.viewport.zoom * factor).clamp(0.1, 16.0);
                let after = state.viewport.screen_to_world(hover_pos, canvas_rect);
                state.viewport.pan += egui::vec2(before.x - after.x, before.y - after.y);
            } else {
                state.viewport.zoom = (state.viewport.zoom * factor).clamp(0.1, 16.0);
            }
        }
    }

    // Handle pointer interaction state machine.
    let shift_held = ui.input(|i| i.modifiers.shift);
    let space_down = ctx.input(|i| i.key_down(egui::Key::Space));
    let middle_down = ctx.input(|i| i.pointer.middle_down());
    let primary_pressed = response.drag_started_by(egui::PointerButton::Primary)
        || (response.clicked_by(egui::PointerButton::Primary)
            && matches!(state.interaction, ActiveInteraction::None));
    let pointer_pos = ctx
        .input(|i| i.pointer.interact_pos().or_else(|| i.pointer.hover_pos()));

    if (response.drag_started_by(egui::PointerButton::Middle)
        || (space_down && response.drag_started_by(egui::PointerButton::Primary)))
        && matches!(state.interaction, ActiveInteraction::None)
    {
        state.interaction = ActiveInteraction::Panning;
    }

    if matches!(state.interaction, ActiveInteraction::Panning) {
        if middle_down || (space_down && ctx.input(|i| i.pointer.primary_down())) {
            let delta = response.drag_delta();
            state.viewport.pan -= delta / state.viewport.zoom;
        } else {
            state.interaction = ActiveInteraction::None;
        }
    } else if let Some(pos) = pointer_pos {
        let world_pos = state.viewport.screen_to_world(pos, canvas_rect);

        // Start interaction on primary press inside canvas.
        if ctx.input(|i| i.pointer.primary_pressed()) && response.hovered() && !space_down {
            if tool == Tool::Select {
                if let Some((el_id, handle_id)) = hit_selected_handle(scene, state, pos, canvas_rect)
                {
                    state.interaction = ActiveInteraction::DraggingHandle {
                        element_id: el_id,
                        handle_id,
                        snapshot_pushed: false,
                    };
                } else {
                    let tol = 8.0 / state.viewport.zoom;
                    if let Some((_layer_id, el_id)) = scene.hit_test_topmost(world_pos, tol) {
                        state.selected_id = Some(el_id);
                        state.interaction = ActiveInteraction::DraggingElement {
                            element_id: el_id,
                            last_world: world_pos,
                            snapshot_pushed: false,
                        };
                    } else {
                        state.selected_id = None;
                    }
                }
            } else if tool == Tool::Text {
                on_begin_mutation(scene);
                let id = scene.add_element(
                    "Text",
                    ElementKind::Text(TextElement {
                        pos: world_pos,
                        text: "Callout".to_string(),
                        font_size: defaults.font_size,
                        color: defaults.stroke.color,
                        bg_color: defaults.fill,
                        padding: 4.0,
                    }),
                );
                state.selected_id = Some(id);
                *active_tool = Tool::Select;
            } else {
                state.interaction = ActiveInteraction::CreatingElement {
                    tool,
                    start_world: world_pos,
                    current_world: world_pos,
                };
            }
        } else if primary_pressed && tool == Tool::Select && response.clicked() {
            let tol = 8.0 / state.viewport.zoom;
            state.selected_id = scene
                .hit_test_topmost(world_pos, tol)
                .map(|(_, el_id)| el_id);
        }

        // Update active drag.
        let primary_down = ctx.input(|i| i.pointer.primary_down());
        let primary_released = ctx.input(|i| i.pointer.primary_released());

        match &mut state.interaction {
            ActiveInteraction::DraggingHandle {
                element_id,
                handle_id,
                snapshot_pushed,
            } => {
                if primary_down {
                    if !*snapshot_pushed {
                        on_begin_mutation(scene);
                        *snapshot_pushed = true;
                    }
                    let id = *element_id;
                    let hid = *handle_id;
                    if let Some(el) = scene.find_element_mut(id) {
                        if !el.locked {
                            let snapped = apply_handle_snap(el, hid, world_pos, shift_held);
                            el.move_handle(hid, snapped);
                            if shift_held {
                                if let ElementKind::Ellipse(e) = &mut el.kind {
                                    let r = match hid {
                                        HandleId::RadiusX => e.radii.x,
                                        HandleId::RadiusY => e.radii.y,
                                        _ => e.radii.x.max(e.radii.y),
                                    };
                                    e.radii = Vec2::new(r, r);
                                }
                            }
                        }
                    }
                }
                if primary_released || !primary_down {
                    state.interaction = ActiveInteraction::None;
                }
            }
            ActiveInteraction::DraggingElement {
                element_id,
                last_world,
                snapshot_pushed,
            } => {
                if primary_down {
                    let delta = world_pos - *last_world;
                    if delta.length_sq() > 1e-6 {
                        if !*snapshot_pushed {
                            on_begin_mutation(scene);
                            *snapshot_pushed = true;
                        }
                        let id = *element_id;
                        if let Some(el) = scene.find_element_mut(id) {
                            if !el.locked {
                                el.translate(delta);
                            }
                        }
                        *last_world = world_pos;
                    }
                }
                if primary_released || !primary_down {
                    state.interaction = ActiveInteraction::None;
                }
            }
            ActiveInteraction::CreatingElement {
                tool: create_tool,
                start_world,
                current_world,
            } => {
                *current_world = apply_creation_snap(*create_tool, *start_world, world_pos, shift_held);
                if primary_released || !primary_down {
                    let dist_px = start_world.distance(*current_world) * state.viewport.zoom;
                    if dist_px >= 4.0 {
                        if let Some((name, kind)) =
                            build_element_from_drag(*create_tool, *start_world, *current_world, defaults)
                        {
                            on_begin_mutation(scene);
                            let id = scene.add_element(name, kind);
                            state.selected_id = Some(id);
                            *active_tool = Tool::Select;
                        }
                    }
                    state.interaction = ActiveInteraction::None;
                }
            }
            ActiveInteraction::None | ActiveInteraction::Panning => {}
        }
    }

    // --- Painting ---
    let painter = ui.painter_at(canvas_rect);
    painter.rect_filled(canvas_rect, 0.0, Color32::from_rgb(32, 34, 40));

    let bounds = scene.auto_canvas_bounds();
    let screen_min = state.viewport.world_to_screen(bounds.min, canvas_rect);
    let screen_max = state.viewport.world_to_screen(bounds.max, canvas_rect);
    let bounds_rect = egui::Rect::from_min_max(screen_min, screen_max);

    // Draw canvas background (solid color or subtle checkerboard).
    let clipped = painter.with_clip_rect(canvas_rect.intersect(bounds_rect));
    if let Some(bg) = scene.background {
        clipped.rect_filled(bounds_rect, 0.0, to_color32(bg));
    } else {
        draw_checkerboard(&clipped, bounds_rect);
    }

    // Dashed auto-bounds outline.
    draw_dashed_rect_outline(
        &painter,
        bounds_rect,
        Color32::from_rgba_unmultiplied(148, 163, 184, 180),
    );

    // Render scene elements bottom-to-top.
    let scene_painter = painter.with_clip_rect(canvas_rect);
    for layer in &scene.layers {
        if !layer.visible {
            continue;
        }
        for el in &layer.elements {
            if !el.visible {
                continue;
            }
            render_element_egui(
                ctx,
                &scene_painter,
                el,
                &state.viewport,
                canvas_rect,
                &mut state.texture_cache,
            );
        }
    }

    // Render live creation preview.
    if let ActiveInteraction::CreatingElement {
        tool: preview_tool,
        start_world,
        current_world,
    } = state.interaction
    {
        if let Some((name, kind)) =
            build_element_from_drag(preview_tool, start_world, current_world, defaults)
        {
            let preview_el = Element {
                id: 0,
                name: name.to_string(),
                visible: true,
                locked: false,
                kind,
            };
            render_element_egui(
                ctx,
                &scene_painter,
                &preview_el,
                &state.viewport,
                canvas_rect,
                &mut state.texture_cache,
            );
        }
    }

    // Render selection bounding box and interactive handles.
    if let Some(sel_id) = state.selected_id {
        if let Some(el) = scene.find_element(sel_id) {
            if el.visible {
                let sel_rect = if let ElementKind::Text(t) = &el.kind {
                    let pos = state.viewport.world_to_screen(t.pos, canvas_rect);
                    let px_size = (t.font_size * state.viewport.zoom).clamp(4.0, 240.0);
                    let galley = scene_painter.layout_no_wrap(
                        if t.text.is_empty() {
                            " ".to_string()
                        } else {
                            t.text.clone()
                        },
                        FontId::proportional(px_size),
                        Color32::WHITE,
                    );
                    let pad = t.padding.max(0.0) * state.viewport.zoom;
                    egui::Rect::from_min_size(pos, galley.size()).expand(pad)
                } else {
                    let bbox = el.bounding_box();
                    let smin = state.viewport.world_to_screen(bbox.min, canvas_rect);
                    let smax = state.viewport.world_to_screen(bbox.max, canvas_rect);
                    egui::Rect::from_min_max(smin, smax)
                };
                draw_dashed_rect_outline(
                    &scene_painter,
                    sel_rect,
                    Color32::from_rgb(59, 130, 246),
                );

                let hovered = pointer_pos;
                for handle in el.handles() {
                    let hpos = state.viewport.world_to_screen(handle.pos, canvas_rect);
                    let is_hot = hovered.is_some_and(|p| p.distance(hpos) <= 9.0);
                    let radius = if is_hot { 6.5 } else { 5.0 };
                    let fill = if is_hot {
                        Color32::from_rgb(59, 130, 246)
                    } else {
                        Color32::WHITE
                    };
                    scene_painter.circle(
                        hpos,
                        radius,
                        fill,
                        Stroke::new(1.75_f32, Color32::from_rgb(37, 99, 235)),
                    );
                }
            }
        }
    }
}

fn hit_selected_handle(
    scene: &Scene,
    state: &CanvasState,
    pointer_pos: Pos2,
    canvas_rect: egui::Rect,
) -> Option<(u64, HandleId)> {
    let sel_id = state.selected_id?;
    let el = scene.find_element(sel_id)?;
    if !el.visible || el.locked {
        return None;
    }
    for h in el.handles() {
        let sp = state.viewport.world_to_screen(h.pos, canvas_rect);
        if sp.distance(pointer_pos) <= 10.0 {
            return Some((el.id, h.id));
        }
    }
    None
}

fn build_element_from_drag(
    tool: Tool,
    start: Vec2,
    end: Vec2,
    defaults: &ToolDefaults,
) -> Option<(&'static str, ElementKind)> {
    let kind = match tool {
        Tool::Select | Tool::Text => return None,
        Tool::Line => (
            "Line",
            ElementKind::Line(LineElement {
                start,
                end,
                stroke: defaults.stroke,
            }),
        ),
        Tool::Arrow => (
            "Arrow",
            ElementKind::Arrow(ArrowElement {
                start,
                end,
                control: None,
                stroke: defaults.stroke,
                start_head: defaults.start_head,
                end_head: defaults.end_head,
                head_size: defaults.head_size,
            }),
        ),
        Tool::LabeledArrow => (
            "Labeled Arrow",
            ElementKind::LabeledArrow(LabeledArrowElement {
                target: start,
                label_pos: end,
                text: "Label".to_string(),
                stroke: defaults.stroke,
                head_style: defaults.end_head,
                head_size: defaults.head_size,
                font_size: defaults.font_size,
                text_color: defaults.stroke.color,
                bg_color: defaults.fill.or(Some(Color::rgba(255, 255, 255, 220))),
                padding: 4.0,
            }),
        ),
        Tool::Curve => {
            let delta = end - start;
            let perp = delta.perp().normalized() * (delta.length() * 0.25);
            let ctrl1 = start.lerp(end, 0.33) + perp;
            let ctrl2 = start.lerp(end, 0.67) - perp;
            (
                "Curve",
                ElementKind::Curve(CurveElement {
                    start,
                    ctrl1,
                    ctrl2,
                    end,
                    stroke: defaults.stroke,
                }),
            )
        }
        Tool::Ellipse => {
            let center = (start + end) * 0.5;
            let radii = Vec2::new(
                ((end.x - start.x).abs() * 0.5).max(2.0),
                ((end.y - start.y).abs() * 0.5).max(2.0),
            );
            (
                "Ellipse",
                ElementKind::Ellipse(EllipseElement {
                    center,
                    radii,
                    stroke: defaults.stroke,
                    fill: defaults.fill,
                }),
            )
        }
        Tool::Rect => {
            let pos = Vec2::new(start.x.min(end.x), start.y.min(end.y));
            let size = Vec2::new(
                (end.x - start.x).abs().max(4.0),
                (end.y - start.y).abs().max(4.0),
            );
            (
                "Rect",
                ElementKind::Rect(RectElement {
                    pos,
                    size,
                    corner_radius: 0.0,
                    stroke: defaults.stroke,
                    fill: defaults.fill,
                }),
            )
        }
        Tool::Dimension => (
            "Dimension",
            ElementKind::Dimension(DimensionElement {
                mode: defaults.dimension_mode,
                p1: start,
                p2: end,
                offset: 24.0,
                label: "Label".to_string(),
                auto_measure: true,
                stroke: defaults.stroke,
                head_style: defaults.end_head,
                head_size: defaults.head_size,
                font_size: defaults.font_size,
                text_color: defaults.stroke.color,
            }),
        ),
        Tool::CoordSystem => {
            let v = end - start;
            let len = v.length().max(24.0);
            let angle_rad = if v.length_sq() > 1e-4 {
                v.y.atan2(v.x)
            } else {
                0.0
            };
            (
                "Coord System",
                ElementKind::CoordSystem(CoordSystemElement {
                    origin: start,
                    angle_rad,
                    x_len: len,
                    y_len: len,
                    x_label: "x".to_string(),
                    y_label: "y".to_string(),
                    origin_label: "O".to_string(),
                    stroke: defaults.stroke,
                    head_style: defaults.end_head,
                    head_size: defaults.head_size,
                    font_size: defaults.font_size,
                    show_grid_ticks: true,
                    show_z: false,
                    z_angle_rad: 135.0_f32.to_radians(),
                    z_len: 90.0,
                    z_label: "Z".to_string(),
                }),
            )
        }
    };
    Some(kind)
}

fn render_element_egui(
    ctx: &egui::Context,
    painter: &egui::Painter,
    el: &Element,
    vp: &Viewport,
    canvas_rect: egui::Rect,
    texture_cache: &mut HashMap<u64, (usize, TextureHandle)>,
) {
    match &el.kind {
        ElementKind::SnipImage(s) => {
            if s.width_px == 0 || s.height_px == 0 {
                return;
            }
            let expected = (s.width_px as usize) * (s.height_px as usize) * 4;
            if s.rgba.len() < expected {
                return;
            }
            let ptr = Arc::as_ptr(&s.rgba) as usize;
            let needs_upload = texture_cache
                .get(&el.id)
                .is_none_or(|(cached_ptr, _)| *cached_ptr != ptr);
            if needs_upload {
                let img = ColorImage::from_rgba_unmultiplied(
                    [s.width_px as usize, s.height_px as usize],
                    &s.rgba[..expected],
                );
                let handle = ctx.load_texture(
                    format!("snip_{}", el.id),
                    img,
                    TextureOptions::LINEAR,
                );
                texture_cache.insert(el.id, (ptr, handle));
            }
            if let Some((_, tex)) = texture_cache.get(&el.id) {
                let p0 = vp.world_to_screen(s.pos, canvas_rect);
                let p1 = vp.world_to_screen(s.pos + s.size, canvas_rect);
                let rect = egui::Rect::from_min_max(p0, p1);
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                let alpha = (s.opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
                painter.image(tex.id(), rect, uv, Color32::from_white_alpha(alpha));
            }
        }
        ElementKind::Line(l) => {
            let p0 = vp.world_to_screen(l.start, canvas_rect);
            let p1 = vp.world_to_screen(l.end, canvas_rect);
            draw_styled_polyline(painter, &[p0, p1], &l.stroke, vp.zoom);
        }
        ElementKind::Arrow(a) => {
            render_arrow_egui(painter, a, vp, canvas_rect);
        }
        ElementKind::Curve(c) => {
            let p0 = vp.world_to_screen(c.start, canvas_rect);
            let p1 = vp.world_to_screen(c.ctrl1, canvas_rect);
            let p2 = vp.world_to_screen(c.ctrl2, canvas_rect);
            let p3 = vp.world_to_screen(c.end, canvas_rect);
            if c.stroke.line_style == LineStyle::Solid {
                let stroke = Stroke::new((c.stroke.width * vp.zoom).max(1.0), to_color32(c.stroke.color));
                painter.add(CubicBezierShape::from_points_stroke(
                    [p0, p1, p2, p3],
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
            } else {
                let pts: Vec<Pos2> = (0..=32)
                    .map(|i| {
                        let t = i as f32 / 32.0;
                        let u = 1.0 - t;
                        let w = c.start * (u * u * u)
                            + c.ctrl1 * (3.0 * u * u * t)
                            + c.ctrl2 * (3.0 * u * t * t)
                            + c.end * (t * t * t);
                        vp.world_to_screen(w, canvas_rect)
                    })
                    .collect();
                draw_styled_polyline(painter, &pts, &c.stroke, vp.zoom);
            }
        }
        ElementKind::Ellipse(e) => {
            let rx = e.radii.x.abs();
            let ry = e.radii.y.abs();
            let pts: Vec<Pos2> = (0..=48)
                .map(|i| {
                    let a = (i as f32 / 48.0) * std::f32::consts::TAU;
                    let w = e.center + Vec2::new(rx * a.cos(), ry * a.sin());
                    vp.world_to_screen(w, canvas_rect)
                })
                .collect();
            if let Some(fill) = e.fill {
                painter.add(PathShape::convex_polygon(
                    pts[..pts.len() - 1].to_vec(),
                    to_color32(fill),
                    Stroke::NONE,
                ));
            }
            if e.stroke.width > 0.0 {
                draw_styled_polyline(painter, &pts, &e.stroke, vp.zoom);
            }
        }
        ElementKind::Rect(r) => {
            let p0 = vp.world_to_screen(r.pos, canvas_rect);
            let p1 = vp.world_to_screen(r.pos + r.size, canvas_rect);
            let screen_rect = egui::Rect::from_min_max(p0, p1);
            let max_cr = (r.size.x.min(r.size.y) * 0.5).max(0.0);
            let cr_world = r.corner_radius.clamp(0.0, max_cr);
            let cr_px = cr_world * vp.zoom;
            if let Some(fill) = r.fill {
                painter.rect_filled(screen_rect, Rounding::same(cr_px), to_color32(fill));
            }
            if r.stroke.width > 0.0 && r.stroke.color.a > 0 {
                if r.stroke.line_style == LineStyle::Solid {
                    let stroke =
                        Stroke::new((r.stroke.width * vp.zoom).max(1.0), to_color32(r.stroke.color));
                    painter.rect_stroke(screen_rect, Rounding::same(cr_px), stroke);
                } else {
                    let pts: Vec<Pos2> = rounded_rect_world_points(r.pos, r.size, cr_world)
                        .into_iter()
                        .map(|w| vp.world_to_screen(w, canvas_rect))
                        .collect();
                    draw_styled_polyline(painter, &pts, &r.stroke, vp.zoom);
                }
            }
        }
        ElementKind::Text(t) => {
            draw_text_egui(
                painter,
                &t.text,
                t.pos,
                t.font_size,
                t.color,
                t.bg_color,
                t.padding,
                vp,
                canvas_rect,
                egui::Align2::LEFT_TOP,
            );
        }
        ElementKind::Dimension(d) => {
            render_dimension_egui(painter, el, d, vp, canvas_rect);
        }
        ElementKind::CoordSystem(cs) => {
            render_coord_system_egui(painter, cs, vp, canvas_rect);
        }
        ElementKind::LabeledArrow(la) => {
            let (shaft_start, shaft_end) = trim_segment_for_heads(
                la.target,
                la.label_pos,
                la.head_style,
                ArrowHeadStyle::None,
                la.head_size,
            );
            draw_styled_polyline(
                painter,
                &[
                    vp.world_to_screen(shaft_start, canvas_rect),
                    vp.world_to_screen(shaft_end, canvas_rect),
                ],
                &la.stroke,
                vp.zoom,
            );
            let dir = (la.target - la.label_pos).normalized();
            draw_arrowhead(
                painter,
                la.target,
                dir,
                la.head_style,
                la.head_size,
                &la.stroke,
                vp,
                canvas_rect,
            );
            draw_text_egui(
                painter,
                &la.text,
                la.label_pos,
                la.font_size,
                la.text_color,
                la.bg_color,
                la.padding,
                vp,
                canvas_rect,
                egui::Align2::CENTER_CENTER,
            );
        }
    }
}

fn render_arrow_egui(
    painter: &egui::Painter,
    a: &ArrowElement,
    vp: &Viewport,
    canvas_rect: egui::Rect,
) {
    let start_dir = match a.control {
        Some(ctrl) if a.start.distance(ctrl) > 1e-3 => (a.start - ctrl).normalized(),
        _ => (a.start - a.end).normalized(),
    };
    let end_dir = match a.control {
        Some(ctrl) if a.end.distance(ctrl) > 1e-3 => (a.end - ctrl).normalized(),
        _ => (a.end - a.start).normalized(),
    };

    let trim_s = arrowhead_trim(a.start_head, a.head_size);
    let trim_e = arrowhead_trim(a.end_head, a.head_size);

    match a.control {
        Some(ctrl) => {
            let approx_len = a.start.distance(ctrl) + ctrl.distance(a.end);
            let (shaft_start, shaft_end) = if approx_len > trim_s + trim_e + 2.0 {
                (a.start - start_dir * trim_s, a.end - end_dir * trim_e)
            } else {
                (a.start, a.end)
            };
            if a.stroke.line_style == LineStyle::Solid {
                let p0 = vp.world_to_screen(shaft_start, canvas_rect);
                let p1 = vp.world_to_screen(ctrl, canvas_rect);
                let p2 = vp.world_to_screen(shaft_end, canvas_rect);
                let stroke = Stroke::new((a.stroke.width * vp.zoom).max(1.0), to_color32(a.stroke.color));
                painter.add(QuadraticBezierShape::from_points_stroke(
                    [p0, p1, p2],
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
            } else {
                let pts: Vec<Pos2> = (0..=24)
                    .map(|i| {
                        let t = i as f32 / 24.0;
                        let u = 1.0 - t;
                        let w = shaft_start * (u * u) + ctrl * (2.0 * u * t) + shaft_end * (t * t);
                        vp.world_to_screen(w, canvas_rect)
                    })
                    .collect();
                draw_styled_polyline(painter, &pts, &a.stroke, vp.zoom);
            }
        }
        None => {
            let (shaft_start, shaft_end) =
                trim_segment_for_heads(a.start, a.end, a.start_head, a.end_head, a.head_size);
            let p0 = vp.world_to_screen(shaft_start, canvas_rect);
            let p1 = vp.world_to_screen(shaft_end, canvas_rect);
            draw_styled_polyline(painter, &[p0, p1], &a.stroke, vp.zoom);
        }
    }

    draw_arrowhead(
        painter,
        a.start,
        start_dir,
        a.start_head,
        a.head_size,
        &a.stroke,
        vp,
        canvas_rect,
    );
    draw_arrowhead(
        painter,
        a.end,
        end_dir,
        a.end_head,
        a.head_size,
        &a.stroke,
        vp,
        canvas_rect,
    );
}

fn render_dimension_egui(
    painter: &egui::Painter,
    el: &Element,
    d: &DimensionElement,
    vp: &Viewport,
    canvas_rect: egui::Rect,
) {
    let ext_stroke = StrokeStyle {
        color: d.stroke.color,
        width: (d.stroke.width * 0.75).max(0.75),
        line_style: LineStyle::Solid,
    };
    let label = el.dimension_display_label();

    let draw_seg = |a: Vec2, b: Vec2, st: &StrokeStyle| {
        let pa = vp.world_to_screen(a, canvas_rect);
        let pb = vp.world_to_screen(b, canvas_rect);
        draw_styled_polyline(painter, &[pa, pb], st, vp.zoom);
    };

    let draw_double = |a: Vec2, b: Vec2| {
        let (sa, sb) = trim_segment_for_heads(a, b, d.head_style, d.head_style, d.head_size);
        draw_seg(sa, sb, &d.stroke);
        let dir = (b - a).normalized();
        if dir.length_sq() > 1e-6 {
            draw_arrowhead(painter, a, -dir, d.head_style, d.head_size, &d.stroke, vp, canvas_rect);
            draw_arrowhead(painter, b, dir, d.head_style, d.head_size, &d.stroke, vp, canvas_rect);
        }
    };

    match d.mode {
        DimensionMode::Aligned => {
            let dir = (d.p2 - d.p1).normalized();
            let n = if dir.length_sq() > 1e-6 {
                dir.perp()
            } else {
                Vec2::new(0.0, 1.0)
            };
            let q1 = d.p1 + n * d.offset;
            let q2 = d.p2 + n * d.offset;
            draw_seg(d.p1, q1, &ext_stroke);
            draw_seg(d.p2, q2, &ext_stroke);
            draw_double(q1, q2);
            draw_text_egui(
                painter,
                &label,
                (q1 + q2) * 0.5 + n * (d.font_size * 0.8),
                d.font_size,
                d.text_color,
                Some(Color::rgba(255, 255, 255, 210)),
                2.0,
                vp,
                canvas_rect,
                egui::Align2::CENTER_CENTER,
            );
        }
        DimensionMode::Horizontal => {
            let y = (d.p1.y + d.p2.y) * 0.5 + d.offset;
            let q1 = Vec2::new(d.p1.x, y);
            let q2 = Vec2::new(d.p2.x, y);
            draw_seg(d.p1, q1, &ext_stroke);
            draw_seg(d.p2, q2, &ext_stroke);
            draw_double(q1, q2);
            draw_text_egui(
                painter,
                &label,
                (q1 + q2) * 0.5 + Vec2::new(0.0, -d.font_size * 0.8),
                d.font_size,
                d.text_color,
                Some(Color::rgba(255, 255, 255, 210)),
                2.0,
                vp,
                canvas_rect,
                egui::Align2::CENTER_CENTER,
            );
        }
        DimensionMode::Vertical => {
            let x = (d.p1.x + d.p2.x) * 0.5 + d.offset;
            let q1 = Vec2::new(x, d.p1.y);
            let q2 = Vec2::new(x, d.p2.y);
            draw_seg(d.p1, q1, &ext_stroke);
            draw_seg(d.p2, q2, &ext_stroke);
            draw_double(q1, q2);
            draw_text_egui(
                painter,
                &label,
                (q1 + q2) * 0.5 + Vec2::new(d.font_size * 0.9, 0.0),
                d.font_size,
                d.text_color,
                Some(Color::rgba(255, 255, 255, 210)),
                2.0,
                vp,
                canvas_rect,
                egui::Align2::CENTER_CENTER,
            );
        }
        DimensionMode::Diameter => {
            draw_double(d.p1, d.p2);
            let dir = (d.p2 - d.p1).normalized();
            let n = if dir.length_sq() > 1e-6 {
                dir.perp()
            } else {
                Vec2::new(0.0, 1.0)
            };
            let mid = (d.p1 + d.p2) * 0.5;
            let elbow = mid + n * d.offset;
            draw_seg(mid, elbow, &ext_stroke);
            draw_text_egui(
                painter,
                &label,
                elbow + n * (d.font_size * 0.6),
                d.font_size,
                d.text_color,
                Some(Color::rgba(255, 255, 255, 210)),
                2.0,
                vp,
                canvas_rect,
                egui::Align2::CENTER_CENTER,
            );
        }
        DimensionMode::LeaderCallout => {
            let shelf = if d.offset.abs() > 1.0 { d.offset } else { 40.0 };
            let shelf_end = d.p2 + Vec2::new(shelf, 0.0);
            let (leader_start, leader_end) = trim_segment_for_heads(
                d.p1,
                d.p2,
                d.head_style,
                ArrowHeadStyle::None,
                d.head_size,
            );
            draw_seg(leader_start, leader_end, &d.stroke);
            draw_seg(d.p2, shelf_end, &d.stroke);
            let tip_dir = (d.p1 - d.p2).normalized();
            draw_arrowhead(
                painter,
                d.p1,
                tip_dir,
                d.head_style,
                d.head_size,
                &d.stroke,
                vp,
                canvas_rect,
            );
            draw_text_egui(
                painter,
                &label,
                (d.p2 + shelf_end) * 0.5 + Vec2::new(0.0, -d.font_size * 0.8),
                d.font_size,
                d.text_color,
                Some(Color::rgba(255, 255, 255, 210)),
                2.0,
                vp,
                canvas_rect,
                egui::Align2::CENTER_CENTER,
            );
        }
    }
}

fn render_coord_system_egui(
    painter: &egui::Painter,
    cs: &CoordSystemElement,
    vp: &Viewport,
    canvas_rect: egui::Rect,
) {
    let (x_dir, y_dir) = coord_axes_dirs(cs.angle_rad);
    let x_tip = cs.origin + x_dir * cs.x_len;
    let y_tip = cs.origin + y_dir * cs.y_len;

    let (xo, xt_trim) = trim_segment_for_heads(
        cs.origin,
        x_tip,
        ArrowHeadStyle::None,
        cs.head_style,
        cs.head_size,
    );
    let (yo, yt_trim) = trim_segment_for_heads(
        cs.origin,
        y_tip,
        ArrowHeadStyle::None,
        cs.head_style,
        cs.head_size,
    );
    draw_styled_polyline(
        painter,
        &[
            vp.world_to_screen(xo, canvas_rect),
            vp.world_to_screen(xt_trim, canvas_rect),
        ],
        &cs.stroke,
        vp.zoom,
    );
    draw_styled_polyline(
        painter,
        &[
            vp.world_to_screen(yo, canvas_rect),
            vp.world_to_screen(yt_trim, canvas_rect),
        ],
        &cs.stroke,
        vp.zoom,
    );

    draw_arrowhead(
        painter,
        x_tip,
        x_dir,
        cs.head_style,
        cs.head_size,
        &cs.stroke,
        vp,
        canvas_rect,
    );
    draw_arrowhead(
        painter,
        y_tip,
        y_dir,
        cs.head_style,
        cs.head_size,
        &cs.stroke,
        vp,
        canvas_rect,
    );

    let bg = Some(Color::rgba(255, 255, 255, 200));

    if cs.show_z {
        let z_dir = coord_z_dir(cs.z_angle_rad);
        let z_tip = cs.origin + z_dir * cs.z_len;
        let (zo, zt_trim) = trim_segment_for_heads(
            cs.origin,
            z_tip,
            ArrowHeadStyle::None,
            cs.head_style,
            cs.head_size,
        );
        draw_styled_polyline(
            painter,
            &[
                vp.world_to_screen(zo, canvas_rect),
                vp.world_to_screen(zt_trim, canvas_rect),
            ],
            &cs.stroke,
            vp.zoom,
        );
        draw_arrowhead(
            painter,
            z_tip,
            z_dir,
            cs.head_style,
            cs.head_size,
            &cs.stroke,
            vp,
            canvas_rect,
        );
        draw_text_egui(
            painter,
            &cs.z_label,
            z_tip + z_dir * (cs.font_size * 0.8),
            cs.font_size,
            cs.stroke.color,
            bg,
            2.0,
            vp,
            canvas_rect,
            egui::Align2::CENTER_CENTER,
        );
    }

    if cs.show_grid_ticks {
        let tick_stroke = StrokeStyle {
            color: cs.stroke.color,
            width: (cs.stroke.width * 0.7).max(0.75),
            line_style: LineStyle::Solid,
        };
        let tick_half = (cs.head_size * 0.35).max(3.0);
        let mut axes = vec![(x_dir, y_dir, cs.x_len), (y_dir, x_dir, cs.y_len)];
        if cs.show_z {
            let z_dir = coord_z_dir(cs.z_angle_rad);
            axes.push((z_dir, z_dir.perp(), cs.z_len));
        }
        for (axis_dir, perp_dir, len) in axes {
            let mut dist = 20.0_f32;
            while dist < len - 8.0 {
                let c = cs.origin + axis_dir * dist;
                let p0 = vp.world_to_screen(c - perp_dir * tick_half, canvas_rect);
                let p1 = vp.world_to_screen(c + perp_dir * tick_half, canvas_rect);
                draw_styled_polyline(painter, &[p0, p1], &tick_stroke, vp.zoom);
                dist += 20.0;
            }
        }
    }

    draw_text_egui(
        painter,
        &cs.x_label,
        x_tip + x_dir * (cs.font_size * 0.8),
        cs.font_size,
        cs.stroke.color,
        bg,
        2.0,
        vp,
        canvas_rect,
        egui::Align2::CENTER_CENTER,
    );
    draw_text_egui(
        painter,
        &cs.y_label,
        y_tip + y_dir * (cs.font_size * 0.8),
        cs.font_size,
        cs.stroke.color,
        bg,
        2.0,
        vp,
        canvas_rect,
        egui::Align2::CENTER_CENTER,
    );
    draw_text_egui(
        painter,
        &cs.origin_label,
        cs.origin - (x_dir + y_dir).normalized() * (cs.font_size * 0.9),
        cs.font_size,
        cs.stroke.color,
        bg,
        2.0,
        vp,
        canvas_rect,
        egui::Align2::CENTER_CENTER,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text_egui(
    painter: &egui::Painter,
    text: &str,
    world_pos: Vec2,
    font_size: f32,
    color: Color,
    bg_color: Option<Color>,
    padding: f32,
    vp: &Viewport,
    canvas_rect: egui::Rect,
    align: egui::Align2,
) {
    if text.is_empty() {
        return;
    }
    let pos = vp.world_to_screen(world_pos, canvas_rect);
    let px_size = (font_size * vp.zoom).clamp(4.0, 240.0);
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(px_size), to_color32(color));
    let rect = align.anchor_size(pos, galley.size());
    if let Some(bg) = bg_color {
        let pad = padding.max(0.0) * vp.zoom;
        painter.rect_filled(rect.expand(pad), Rounding::same(2.0), to_color32(bg));
    }
    painter.galley(rect.min, galley, to_color32(color));
}

/// Draws a polyline in screen coordinates with `Solid`, `Dashed`, `Dotted`, or `DashDot` pattern.
pub fn draw_styled_polyline(
    painter: &egui::Painter,
    pts: &[Pos2],
    style: &StrokeStyle,
    zoom: f32,
) {
    if pts.len() < 2 || style.width <= 0.0 || style.color.a == 0 {
        return;
    }
    let width = (style.width * zoom).max(1.0);
    let color = to_color32(style.color);
    let stroke = Stroke::new(width, color);

    if style.line_style == LineStyle::Solid {
        painter.add(PathShape::line(pts.to_vec(), stroke));
        return;
    }

    let factor = (width * 0.5).max(1.0);
    let pattern: &[f32] = match style.line_style {
        LineStyle::Solid => unreachable!(),
        LineStyle::Dashed => &[8.0 * factor, 6.0 * factor],
        LineStyle::Dotted => &[2.0 * factor, 4.0 * factor],
        LineStyle::DashDot => &[10.0 * factor, 4.0 * factor, 2.0 * factor, 4.0 * factor],
    };

    let mut pat_idx = 0usize;
    let mut pat_rem = pattern[0];
    let mut drawing = true;

    for win in pts.windows(2) {
        let a = win[0];
        let b = win[1];
        let seg_len = a.distance(b);
        if seg_len <= 1e-4 {
            continue;
        }
        let dir = (b - a) / seg_len;
        let mut cursor = 0.0_f32;
        while cursor < seg_len - 1e-4 {
            let step = (seg_len - cursor).min(pat_rem);
            let p0 = a + dir * cursor;
            let p1 = a + dir * (cursor + step);
            if drawing {
                painter.line_segment([p0, p1], stroke);
            }
            cursor += step;
            pat_rem -= step;
            if pat_rem <= 1e-4 {
                pat_idx = (pat_idx + 1) % pattern.len();
                pat_rem = pattern[pat_idx];
                drawing = pat_idx.is_multiple_of(2);
            }
        }
    }
}

/// Draws an arrowhead decoration at `tip_world` pointing in `dir_world`.
#[allow(clippy::too_many_arguments)]
pub fn draw_arrowhead(
    painter: &egui::Painter,
    tip_world: Vec2,
    dir_world: Vec2,
    style: ArrowHeadStyle,
    size_world: f32,
    stroke_style: &StrokeStyle,
    vp: &Viewport,
    canvas_rect: egui::Rect,
) {
    if style == ArrowHeadStyle::None || size_world <= 0.0 || dir_world.length_sq() <= 1e-6 {
        return;
    }
    let dir = dir_world.normalized();
    let perp = dir.perp();
    let half_w = size_world * 0.45;
    let back = tip_world - dir * size_world;

    let tip = vp.world_to_screen(tip_world, canvas_rect);
    let left = vp.world_to_screen(back + perp * half_w, canvas_rect);
    let right = vp.world_to_screen(back - perp * half_w, canvas_rect);

    let color = to_color32(stroke_style.color);
    let stroke = Stroke::new((stroke_style.width * vp.zoom).max(1.0), color);

    match style {
        ArrowHeadStyle::None => {}
        ArrowHeadStyle::TriangleFilled => {
            painter.add(PathShape::convex_polygon(
                vec![tip, left, right],
                color,
                Stroke::NONE,
            ));
        }
        ArrowHeadStyle::TriangleOpen => {
            painter.add(PathShape::closed_line(vec![tip, left, right], stroke));
        }
        ArrowHeadStyle::Vee => {
            painter.add(PathShape::line(vec![left, tip, right], stroke));
        }
        ArrowHeadStyle::Dot => {
            painter.circle_filled(tip, (size_world * 0.35 * vp.zoom).max(2.0), color);
        }
        ArrowHeadStyle::Bar => {
            let b0 = vp.world_to_screen(tip_world - perp * half_w, canvas_rect);
            let b1 = vp.world_to_screen(tip_world + perp * half_w, canvas_rect);
            painter.line_segment([b0, b1], stroke);
        }
        ArrowHeadStyle::Square => {
            let half_s = size_world * 0.375;
            let c0 = vp.world_to_screen(tip_world + dir * half_s + perp * half_s, canvas_rect);
            let c1 = vp.world_to_screen(tip_world + dir * half_s - perp * half_s, canvas_rect);
            let c2 = vp.world_to_screen(tip_world - dir * half_s - perp * half_s, canvas_rect);
            let c3 = vp.world_to_screen(tip_world - dir * half_s + perp * half_s, canvas_rect);
            painter.add(PathShape::convex_polygon(
                vec![c0, c1, c2, c3],
                color,
                Stroke::NONE,
            ));
        }
    }
}

fn draw_checkerboard(painter: &egui::Painter, rect: egui::Rect) {
    let light = Color32::from_rgb(235, 238, 242);
    let dark = Color32::from_rgb(214, 219, 226);
    painter.rect_filled(rect, 0.0, light);

    let cell = 16.0_f32;
    let cols = (rect.width() / cell).ceil().min(200.0) as i32;
    let rows = (rect.height() / cell).ceil().min(200.0) as i32;
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 0 {
                continue;
            }
            let x0 = rect.min.x + c as f32 * cell;
            let y0 = rect.min.y + r as f32 * cell;
            let sq = egui::Rect::from_min_max(
                egui::pos2(x0, y0),
                egui::pos2((x0 + cell).min(rect.max.x), (y0 + cell).min(rect.max.y)),
            );
            painter.rect_filled(sq, 0.0, dark);
        }
    }
}

fn draw_dashed_rect_outline(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let style = StrokeStyle {
        color: Color::rgba(color.r(), color.g(), color.b(), color.a()),
        width: 1.25,
        line_style: LineStyle::Dashed,
    };
    let pts = [
        rect.left_top(),
        rect.right_top(),
        rect.right_bottom(),
        rect.left_bottom(),
        rect.left_top(),
    ];
    draw_styled_polyline(painter, &pts, &style, 1.0);
}

#[inline]
pub fn to_color32(c: Color) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r, c.g, c.b, c.a)
}

/// Snaps `target` around `anchor` to the nearest `step_deg`-degree angle increment,
/// preserving distance from `anchor`.
pub fn snap_point_to_angle(anchor: Vec2, target: Vec2, step_deg: f32) -> Vec2 {
    let v = target - anchor;
    let dist = v.length();
    if dist <= 1e-6 || step_deg <= 0.0 {
        return target;
    }
    let step_rad = step_deg.to_radians();
    let angle = v.y.atan2(v.x);
    let snapped = (angle / step_rad).round() * step_rad;
    anchor + Vec2::new(snapped.cos() * dist, snapped.sin() * dist)
}

fn snap_point_to_square(anchor: Vec2, target: Vec2, min_side: f32) -> Vec2 {
    let d = target - anchor;
    let side = d.x.abs().max(d.y.abs()).max(min_side);
    let sx = if d.x >= 0.0 { 1.0 } else { -1.0 };
    let sy = if d.y >= 0.0 { 1.0 } else { -1.0 };
    anchor + Vec2::new(sx * side, sy * side)
}

fn rounded_rect_world_points(pos: Vec2, size: Vec2, radius: f32) -> Vec<Vec2> {
    let x0 = pos.x;
    let y0 = pos.y;
    let x1 = pos.x + size.x;
    let y1 = pos.y + size.y;
    if radius <= 0.1 {
        return vec![
            Vec2::new(x0, y0),
            Vec2::new(x1, y0),
            Vec2::new(x1, y1),
            Vec2::new(x0, y1),
            Vec2::new(x0, y0),
        ];
    }
    let r = radius.min(size.x * 0.5).min(size.y * 0.5);
    let corners = [
        (Vec2::new(x1 - r, y0 + r), -std::f32::consts::FRAC_PI_2, 0.0),
        (Vec2::new(x1 - r, y1 - r), 0.0, std::f32::consts::FRAC_PI_2),
        (
            Vec2::new(x0 + r, y1 - r),
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
        ),
        (
            Vec2::new(x0 + r, y0 + r),
            std::f32::consts::PI,
            std::f32::consts::PI + std::f32::consts::FRAC_PI_2,
        ),
    ];
    let steps = 6usize;
    let mut pts = Vec::with_capacity(corners.len() * (steps + 1) + 1);
    for (center, a0, a1) in corners {
        for i in 0..=steps {
            let a = a0 + (a1 - a0) * (i as f32 / steps as f32);
            pts.push(center + Vec2::new(a.cos() * r, a.sin() * r));
        }
    }
    if let Some(&first) = pts.first() {
        pts.push(first);
    }
    pts
}

fn apply_creation_snap(tool: Tool, start: Vec2, target: Vec2, shift_held: bool) -> Vec2 {
    if !shift_held {
        return target;
    }
    match tool {
        Tool::Line
        | Tool::Arrow
        | Tool::LabeledArrow
        | Tool::Curve
        | Tool::Dimension
        | Tool::CoordSystem => snap_point_to_angle(start, target, 15.0),
        Tool::Ellipse | Tool::Rect => snap_point_to_square(start, target, 0.0),
        Tool::Select | Tool::Text => target,
    }
}

fn apply_handle_snap(el: &Element, handle_id: HandleId, target: Vec2, shift_held: bool) -> Vec2 {
    if !shift_held {
        return target;
    }
    match &el.kind {
        ElementKind::Line(l) => match handle_id {
            HandleId::Start => snap_point_to_angle(l.end, target, 15.0),
            HandleId::End => snap_point_to_angle(l.start, target, 15.0),
            _ => target,
        },
        ElementKind::Arrow(a) => match handle_id {
            HandleId::Start => snap_point_to_angle(a.end, target, 15.0),
            HandleId::End => snap_point_to_angle(a.start, target, 15.0),
            _ => target,
        },
        ElementKind::LabeledArrow(la) => match handle_id {
            HandleId::Start => snap_point_to_angle(la.label_pos, target, 15.0),
            HandleId::End => snap_point_to_angle(la.target, target, 15.0),
            _ => target,
        },
        ElementKind::Dimension(d) => match handle_id {
            HandleId::P1 | HandleId::Start => snap_point_to_angle(d.p2, target, 15.0),
            HandleId::P2 | HandleId::End => snap_point_to_angle(d.p1, target, 15.0),
            _ => target,
        },
        ElementKind::CoordSystem(cs) => match handle_id {
            HandleId::AxisX | HandleId::AxisY | HandleId::AxisZ | HandleId::Rotate => {
                snap_point_to_angle(cs.origin, target, 15.0)
            }
            _ => target,
        },
        ElementKind::Rect(r) => match handle_id {
            HandleId::CornerSE => snap_point_to_square(r.pos, target, 4.0),
            HandleId::CornerNW => snap_point_to_square(r.pos + r.size, target, 4.0),
            HandleId::CornerNE => {
                snap_point_to_square(Vec2::new(r.pos.x, r.pos.y + r.size.y), target, 4.0)
            }
            HandleId::CornerSW => {
                snap_point_to_square(Vec2::new(r.pos.x + r.size.x, r.pos.y), target, 4.0)
            }
            _ => target,
        },
        _ => target,
    }
}

#[inline]
pub fn from_color32(c: Color32) -> Color {
    Color::rgba(c.r(), c.g(), c.b(), c.a())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snap_point_to_angle_snaps_to_15_degree_increments() {
        let anchor = Vec2::new(100.0, 100.0);
        let dist = 100.0_f32;

        // ~43 deg -> 45 deg
        let a43 = 43.0_f32.to_radians();
        let p43 = anchor + Vec2::new(a43.cos() * dist, a43.sin() * dist);
        let s45 = snap_point_to_angle(anchor, p43, 15.0);
        let expected_45 = anchor + Vec2::new(45.0_f32.to_radians().cos() * dist, 45.0_f32.to_radians().sin() * dist);
        assert!(s45.distance(expected_45) < 1e-3);
        assert!((s45.distance(anchor) - dist).abs() < 1e-3);

        // ~2 deg -> 0 deg
        let a2 = 2.0_f32.to_radians();
        let p2 = anchor + Vec2::new(a2.cos() * dist, a2.sin() * dist);
        let s0 = snap_point_to_angle(anchor, p2, 15.0);
        assert!(s0.distance(anchor + Vec2::new(dist, 0.0)) < 1e-3);
    }
}
