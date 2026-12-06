use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use tiny_skia::{
    FillRule, FilterQuality, IntSize, LineCap, LineJoin, Paint, Path as SkiaPath, PathBuilder,
    Pixmap, PixmapPaint, PremultipliedColorU8, Rect as SkiaRect, Stroke, StrokeDash, Transform,
};

use crate::model::{
    arrowhead_trim, coord_axes_dirs, coord_z_dir, trim_segment_for_heads, ArrowElement,
    ArrowHeadStyle, Color, CoordSystemElement, DimensionElement, DimensionMode, Element,
    ElementKind, LineStyle, RectElement, Scene, StrokeStyle, Vec2,
};

/// Configuration controlling auto-resolution scaling and output bounds for PNG/clipboard export.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExportConfig {
    pub auto_scale: bool,
    pub manual_scale: f32,
    pub target_min_stroke_px: f32,
    pub target_min_font_px: f32,
    pub max_scale: f32,
    pub max_dimension_px: u32,
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            auto_scale: true,
            manual_scale: 1.0,
            target_min_stroke_px: 2.5,
            target_min_font_px: 24.0,
            max_scale: 8.0,
            max_dimension_px: 8192,
        }
    }
}

/// Computes `(scale, width_px, height_px)` for exporting `scene`.
/// When `auto_scale` is enabled, boosts resolution so small strokes, labels, and vector features
/// remain sharp while staying within `max_scale` and `max_dimension_px`.
pub fn calculate_auto_scale(scene: &Scene, config: &ExportConfig) -> (f32, u32, u32) {
    let bounds = scene.auto_canvas_bounds();
    let base_w = bounds.width().max(1.0);
    let base_h = bounds.height().max(1.0);
    let max_scale = config.max_scale.max(1.0);

    let mut scale = if !config.auto_scale {
        config.manual_scale.clamp(0.25, max_scale)
    } else {
        let mut required = 1.0_f32;
        for layer in &scene.layers {
            if !layer.visible {
                continue;
            }
            for el in &layer.elements {
                if !el.visible {
                    continue;
                }
                required = required.max(required_element_scale(el, config));
            }
        }
        required.clamp(1.0, max_scale)
    };

    let max_dim = config.max_dimension_px.max(1) as f32;
    let dim_cap_scale = (max_dim / base_w).min(max_dim / base_h);
    if scale > dim_cap_scale {
        scale = dim_cap_scale.max(0.01);
    }

    let width_px = (base_w * scale).round().clamp(1.0, max_dim) as u32;
    let height_px = (base_h * scale).round().clamp(1.0, max_dim) as u32;
    (scale, width_px, height_px)
}

fn required_element_scale(el: &Element, config: &ExportConfig) -> f32 {
    let mut s = 1.0_f32;
    if let Some(min_feat) = el.min_feature_size() {
        if min_feat > 0.0 {
            s = s.max(config.target_min_stroke_px / min_feat);
        }
    }
    match &el.kind {
        ElementKind::Line(l) => {
            if l.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / l.stroke.width);
            }
        }
        ElementKind::Arrow(a) => {
            if a.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / a.stroke.width);
            }
        }
        ElementKind::Curve(c) => {
            if c.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / c.stroke.width);
            }
        }
        ElementKind::Ellipse(e) => {
            if e.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / e.stroke.width);
            }
        }
        ElementKind::Rect(r) => {
            if r.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / r.stroke.width);
            }
        }
        ElementKind::Text(t) => {
            if t.font_size > 0.0 {
                s = s.max(config.target_min_font_px / t.font_size);
            }
        }
        ElementKind::Dimension(d) => {
            if d.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / d.stroke.width);
            }
            if d.font_size > 0.0 {
                s = s.max(config.target_min_font_px / d.font_size);
            }
        }
        ElementKind::CoordSystem(cs) => {
            if cs.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / cs.stroke.width);
            }
            if cs.font_size > 0.0 {
                s = s.max(config.target_min_font_px / cs.font_size);
            }
        }
        ElementKind::LabeledArrow(la) => {
            if la.stroke.width > 0.0 {
                s = s.max(config.target_min_stroke_px / la.stroke.width);
            }
            if la.font_size > 0.0 {
                s = s.max(config.target_min_font_px / la.font_size);
            }
        }
        ElementKind::SnipImage(_) => {}
    }
    s
}

/// Renders all visible layers and elements of `scene` into a premultiplied `tiny_skia::Pixmap`
/// at the given `scale` factor.
pub fn render_scene_to_pixmap(scene: &Scene, scale: f32) -> Result<Pixmap, String> {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let bounds = scene.auto_canvas_bounds();
    let width_px = (bounds.width() * scale).round().max(1.0) as u32;
    let height_px = (bounds.height() * scale).round().max(1.0) as u32;

    let mut pixmap = Pixmap::new(width_px, height_px)
        .ok_or_else(|| format!("Failed to allocate {width_px}x{height_px} pixmap"))?;

    if let Some(bg) = scene.background {
        pixmap.fill(to_skia_color(bg));
    }

    let scene_transform = Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        -bounds.min.x * scale,
        -bounds.min.y * scale,
    );

    for layer in &scene.layers {
        if !layer.visible {
            continue;
        }
        for el in &layer.elements {
            if !el.visible {
                continue;
            }
            render_element(&mut pixmap, el, bounds.min, scale, scene_transform)?;
        }
    }

    Ok(pixmap)
}

fn render_element(
    pixmap: &mut Pixmap,
    el: &Element,
    origin: Vec2,
    scale: f32,
    xform: Transform,
) -> Result<(), String> {
    match &el.kind {
        ElementKind::SnipImage(s) => {
            if s.width_px == 0 || s.height_px == 0 || s.opacity <= 0.0 {
                return Ok(());
            }
            let expected = (s.width_px as usize) * (s.height_px as usize) * 4;
            if s.rgba.len() < expected {
                return Err(format!(
                    "SnipImage '{}' RGBA buffer too small ({} < {})",
                    el.name,
                    s.rgba.len(),
                    expected
                ));
            }
            let premul = premultiply_rgba(&s.rgba[..expected]);
            let size = IntSize::from_wh(s.width_px, s.height_px)
                .ok_or_else(|| "Invalid SnipImage dimensions".to_string())?;
            let src = Pixmap::from_vec(premul, size)
                .ok_or_else(|| "Failed to build source Pixmap".to_string())?;

            let sx = (s.size.x / s.width_px as f32) * scale;
            let sy = (s.size.y / s.height_px as f32) * scale;
            let tx = (s.pos.x - origin.x) * scale;
            let ty = (s.pos.y - origin.y) * scale;
            let img_xform = Transform::from_row(sx, 0.0, 0.0, sy, tx, ty);
            let paint = PixmapPaint {
                opacity: s.opacity.clamp(0.0, 1.0),
                quality: FilterQuality::Bilinear,
                ..PixmapPaint::default()
            };
            pixmap.draw_pixmap(0, 0, src.as_ref(), &paint, img_xform, None);
        }
        ElementKind::Line(l) => {
            let mut pb = PathBuilder::new();
            pb.move_to(l.start.x, l.start.y);
            pb.line_to(l.end.x, l.end.y);
            if let Some(path) = pb.finish() {
                stroke_path(pixmap, &path, &l.stroke, xform);
            }
        }
        ElementKind::Arrow(a) => {
            render_arrow(pixmap, a, xform);
        }
        ElementKind::Curve(c) => {
            let mut pb = PathBuilder::new();
            pb.move_to(c.start.x, c.start.y);
            pb.cubic_to(c.ctrl1.x, c.ctrl1.y, c.ctrl2.x, c.ctrl2.y, c.end.x, c.end.y);
            if let Some(path) = pb.finish() {
                stroke_path(pixmap, &path, &c.stroke, xform);
            }
        }
        ElementKind::Ellipse(e) => {
            let rx = e.radii.x.abs();
            let ry = e.radii.y.abs();
            if let Some(oval) =
                SkiaRect::from_xywh(e.center.x - rx, e.center.y - ry, rx * 2.0, ry * 2.0)
            {
                if let Some(path) = PathBuilder::from_oval(oval) {
                    if let Some(fill) = e.fill {
                        let paint = paint_from_color(fill);
                        pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
                    }
                    if e.stroke.width > 0.0 {
                        stroke_path(pixmap, &path, &e.stroke, xform);
                    }
                }
            }
        }
        ElementKind::Rect(r) => {
            if let Some(path) = build_rect_path(r) {
                if let Some(fill) = r.fill {
                    let paint = paint_from_color(fill);
                    pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
                }
                if r.stroke.width > 0.0 {
                    stroke_path(pixmap, &path, &r.stroke, xform);
                }
            }
        }
        ElementKind::Text(t) => {
            draw_text_box(
                pixmap,
                &t.text,
                t.pos,
                t.font_size,
                t.color,
                t.bg_color,
                t.padding,
                origin,
                scale,
                xform,
            );
        }
        ElementKind::Dimension(d) => {
            render_dimension(pixmap, el, d, origin, scale, xform);
        }
        ElementKind::CoordSystem(cs) => {
            render_coord_system(pixmap, cs, origin, scale, xform);
        }
        ElementKind::LabeledArrow(la) => {
            let (shaft_start, shaft_end) = trim_segment_for_heads(
                la.target,
                la.label_pos,
                la.head_style,
                ArrowHeadStyle::None,
                la.head_size,
            );
            let cap = if la.head_style != ArrowHeadStyle::None {
                LineCap::Butt
            } else {
                LineCap::Round
            };
            draw_segment_with_cap(pixmap, shaft_start, shaft_end, &la.stroke, cap, xform);
            let dir = (la.target - la.label_pos).normalized();
            draw_arrowhead(
                pixmap,
                la.target,
                dir,
                la.head_style,
                la.head_size,
                &la.stroke,
                xform,
            );
            draw_centered_label_with_bg(
                pixmap,
                &la.text,
                la.label_pos,
                la.font_size,
                la.text_color,
                la.bg_color,
                la.padding,
                origin,
                scale,
                xform,
            );
        }
    }
    Ok(())
}

fn build_rect_path(r: &RectElement) -> Option<SkiaPath> {
    let w = r.size.x.abs();
    let h = r.size.y.abs();
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let x0 = r.pos.x;
    let y0 = r.pos.y;
    let max_cr = (w.min(h) * 0.5).max(0.0);
    let cr = r.corner_radius.clamp(0.0, max_cr);
    if cr <= 0.1 {
        return SkiaRect::from_xywh(x0, y0, w, h).map(PathBuilder::from_rect);
    }

    let x1 = x0 + w;
    let y1 = y0 + h;
    let k = cr * 0.5522848;
    let mut pb = PathBuilder::new();
    pb.move_to(x0 + cr, y0);
    pb.line_to(x1 - cr, y0);
    pb.cubic_to(x1 - cr + k, y0, x1, y0 + cr - k, x1, y0 + cr);
    pb.line_to(x1, y1 - cr);
    pb.cubic_to(x1, y1 - cr + k, x1 - cr + k, y1, x1 - cr, y1);
    pb.line_to(x0 + cr, y1);
    pb.cubic_to(x0 + cr - k, y1, x0, y1 - cr + k, x0, y1 - cr);
    pb.line_to(x0, y0 + cr);
    pb.cubic_to(x0, y0 + cr - k, x0 + cr - k, y0, x0 + cr, y0);
    pb.close();
    pb.finish()
}

fn render_arrow(pixmap: &mut Pixmap, a: &ArrowElement, xform: Transform) {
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
    let has_head = a.start_head != ArrowHeadStyle::None || a.end_head != ArrowHeadStyle::None;
    let cap = if has_head { LineCap::Butt } else { LineCap::Round };

    let mut pb = PathBuilder::new();
    match a.control {
        Some(ctrl) => {
            let approx_len = a.start.distance(ctrl) + ctrl.distance(a.end);
            let (shaft_start, shaft_end) = if approx_len > trim_s + trim_e + 2.0 {
                (a.start - start_dir * trim_s, a.end - end_dir * trim_e)
            } else {
                (a.start, a.end)
            };
            pb.move_to(shaft_start.x, shaft_start.y);
            pb.quad_to(ctrl.x, ctrl.y, shaft_end.x, shaft_end.y);
        }
        None => {
            let (shaft_start, shaft_end) =
                trim_segment_for_heads(a.start, a.end, a.start_head, a.end_head, a.head_size);
            pb.move_to(shaft_start.x, shaft_start.y);
            pb.line_to(shaft_end.x, shaft_end.y);
        }
    }
    if let Some(path) = pb.finish() {
        stroke_path_with_cap(pixmap, &path, &a.stroke, cap, xform);
    }

    draw_arrowhead(
        pixmap,
        a.start,
        start_dir,
        a.start_head,
        a.head_size,
        &a.stroke,
        xform,
    );
    draw_arrowhead(
        pixmap,
        a.end,
        end_dir,
        a.end_head,
        a.head_size,
        &a.stroke,
        xform,
    );
}

fn render_dimension(
    pixmap: &mut Pixmap,
    el: &Element,
    d: &DimensionElement,
    origin: Vec2,
    scale: f32,
    xform: Transform,
) {
    let ext_stroke = StrokeStyle {
        color: d.stroke.color,
        width: (d.stroke.width * 0.75).max(0.75),
        line_style: LineStyle::Solid,
    };
    let label = el.dimension_display_label();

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
            draw_segment(pixmap, d.p1, q1, &ext_stroke, xform);
            draw_segment(pixmap, d.p2, q2, &ext_stroke, xform);
            draw_double_arrow_segment(pixmap, q1, q2, &d.stroke, d.head_style, d.head_size, xform);
            draw_centered_label(
                pixmap,
                &label,
                (q1 + q2) * 0.5 + n * (d.font_size * 0.8),
                d.font_size,
                d.text_color,
                origin,
                scale,
                xform,
            );
        }
        DimensionMode::Horizontal => {
            let y = (d.p1.y + d.p2.y) * 0.5 + d.offset;
            let q1 = Vec2::new(d.p1.x, y);
            let q2 = Vec2::new(d.p2.x, y);
            draw_segment(pixmap, d.p1, q1, &ext_stroke, xform);
            draw_segment(pixmap, d.p2, q2, &ext_stroke, xform);
            draw_double_arrow_segment(pixmap, q1, q2, &d.stroke, d.head_style, d.head_size, xform);
            draw_centered_label(
                pixmap,
                &label,
                (q1 + q2) * 0.5 + Vec2::new(0.0, -d.font_size * 0.8),
                d.font_size,
                d.text_color,
                origin,
                scale,
                xform,
            );
        }
        DimensionMode::Vertical => {
            let x = (d.p1.x + d.p2.x) * 0.5 + d.offset;
            let q1 = Vec2::new(x, d.p1.y);
            let q2 = Vec2::new(x, d.p2.y);
            draw_segment(pixmap, d.p1, q1, &ext_stroke, xform);
            draw_segment(pixmap, d.p2, q2, &ext_stroke, xform);
            draw_double_arrow_segment(pixmap, q1, q2, &d.stroke, d.head_style, d.head_size, xform);
            draw_centered_label(
                pixmap,
                &label,
                (q1 + q2) * 0.5 + Vec2::new(d.font_size * 0.9, 0.0),
                d.font_size,
                d.text_color,
                origin,
                scale,
                xform,
            );
        }
        DimensionMode::Diameter => {
            draw_double_arrow_segment(
                pixmap,
                d.p1,
                d.p2,
                &d.stroke,
                d.head_style,
                d.head_size,
                xform,
            );
            let dir = (d.p2 - d.p1).normalized();
            let n = if dir.length_sq() > 1e-6 {
                dir.perp()
            } else {
                Vec2::new(0.0, 1.0)
            };
            let mid = (d.p1 + d.p2) * 0.5;
            let elbow = mid + n * d.offset;
            draw_segment(pixmap, mid, elbow, &ext_stroke, xform);
            draw_centered_label(
                pixmap,
                &label,
                elbow + n * (d.font_size * 0.6),
                d.font_size,
                d.text_color,
                origin,
                scale,
                xform,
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
            let cap = if d.head_style != ArrowHeadStyle::None {
                LineCap::Butt
            } else {
                LineCap::Round
            };
            draw_segment_with_cap(pixmap, leader_start, leader_end, &d.stroke, cap, xform);
            draw_segment(pixmap, d.p2, shelf_end, &d.stroke, xform);
            let tip_dir = (d.p1 - d.p2).normalized();
            draw_arrowhead(
                pixmap,
                d.p1,
                tip_dir,
                d.head_style,
                d.head_size,
                &d.stroke,
                xform,
            );
            draw_centered_label(
                pixmap,
                &label,
                (d.p2 + shelf_end) * 0.5 + Vec2::new(0.0, -d.font_size * 0.8),
                d.font_size,
                d.text_color,
                origin,
                scale,
                xform,
            );
        }
    }
}

fn render_coord_system(
    pixmap: &mut Pixmap,
    cs: &CoordSystemElement,
    origin: Vec2,
    scale: f32,
    xform: Transform,
) {
    let (x_dir, y_dir) = coord_axes_dirs(cs.angle_rad);
    let x_tip = cs.origin + x_dir * cs.x_len;
    let y_tip = cs.origin + y_dir * cs.y_len;

    let cap = if cs.head_style != ArrowHeadStyle::None {
        LineCap::Butt
    } else {
        LineCap::Round
    };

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
    draw_segment_with_cap(pixmap, xo, xt_trim, &cs.stroke, cap, xform);
    draw_segment_with_cap(pixmap, yo, yt_trim, &cs.stroke, cap, xform);
    draw_arrowhead(
        pixmap,
        x_tip,
        x_dir,
        cs.head_style,
        cs.head_size,
        &cs.stroke,
        xform,
    );
    draw_arrowhead(
        pixmap,
        y_tip,
        y_dir,
        cs.head_style,
        cs.head_size,
        &cs.stroke,
        xform,
    );

    let color = cs.stroke.color;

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
        draw_segment_with_cap(pixmap, zo, zt_trim, &cs.stroke, cap, xform);
        draw_arrowhead(
            pixmap,
            z_tip,
            z_dir,
            cs.head_style,
            cs.head_size,
            &cs.stroke,
            xform,
        );
        draw_centered_label(
            pixmap,
            &cs.z_label,
            z_tip + z_dir * (cs.font_size * 0.8),
            cs.font_size,
            color,
            origin,
            scale,
            xform,
        );
    }

    if cs.show_grid_ticks {
        let tick_stroke = StrokeStyle {
            color: cs.stroke.color,
            width: (cs.stroke.width * 0.7).max(0.75),
            line_style: LineStyle::Solid,
        };
        let tick_half = (cs.head_size * 0.35).max(3.0);
        let step = 20.0_f32;
        draw_axis_ticks(
            pixmap,
            cs.origin,
            x_dir,
            y_dir,
            cs.x_len,
            step,
            tick_half,
            &tick_stroke,
            xform,
        );
        draw_axis_ticks(
            pixmap,
            cs.origin,
            y_dir,
            x_dir,
            cs.y_len,
            step,
            tick_half,
            &tick_stroke,
            xform,
        );
        if cs.show_z {
            let z_dir = coord_z_dir(cs.z_angle_rad);
            draw_axis_ticks(
                pixmap,
                cs.origin,
                z_dir,
                z_dir.perp(),
                cs.z_len,
                step,
                tick_half,
                &tick_stroke,
                xform,
            );
        }
    }

    draw_centered_label(
        pixmap,
        &cs.x_label,
        x_tip + x_dir * (cs.font_size * 0.8),
        cs.font_size,
        color,
        origin,
        scale,
        xform,
    );
    draw_centered_label(
        pixmap,
        &cs.y_label,
        y_tip + y_dir * (cs.font_size * 0.8),
        cs.font_size,
        color,
        origin,
        scale,
        xform,
    );
    draw_centered_label(
        pixmap,
        &cs.origin_label,
        cs.origin - (x_dir + y_dir).normalized() * (cs.font_size * 0.9),
        cs.font_size,
        color,
        origin,
        scale,
        xform,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_axis_ticks(
    pixmap: &mut Pixmap,
    origin: Vec2,
    axis_dir: Vec2,
    perp_dir: Vec2,
    length: f32,
    step: f32,
    tick_half: f32,
    stroke: &StrokeStyle,
    xform: Transform,
) {
    let mut dist = step;
    while dist < length - step * 0.4 {
        let center = origin + axis_dir * dist;
        draw_segment(
            pixmap,
            center - perp_dir * tick_half,
            center + perp_dir * tick_half,
            stroke,
            xform,
        );
        dist += step;
    }
}

fn draw_segment(
    pixmap: &mut Pixmap,
    a: Vec2,
    b: Vec2,
    stroke: &StrokeStyle,
    xform: Transform,
) {
    draw_segment_with_cap(pixmap, a, b, stroke, LineCap::Round, xform);
}

fn draw_segment_with_cap(
    pixmap: &mut Pixmap,
    a: Vec2,
    b: Vec2,
    stroke: &StrokeStyle,
    line_cap: LineCap,
    xform: Transform,
) {
    let mut pb = PathBuilder::new();
    pb.move_to(a.x, a.y);
    pb.line_to(b.x, b.y);
    if let Some(path) = pb.finish() {
        stroke_path_with_cap(pixmap, &path, stroke, line_cap, xform);
    }
}

fn draw_double_arrow_segment(
    pixmap: &mut Pixmap,
    a: Vec2,
    b: Vec2,
    stroke: &StrokeStyle,
    head_style: ArrowHeadStyle,
    head_size: f32,
    xform: Transform,
) {
    let (sa, sb) = trim_segment_for_heads(a, b, head_style, head_style, head_size);
    let cap = if head_style != ArrowHeadStyle::None {
        LineCap::Butt
    } else {
        LineCap::Round
    };
    draw_segment_with_cap(pixmap, sa, sb, stroke, cap, xform);
    let dir = (b - a).normalized();
    if dir.length_sq() > 1e-6 {
        draw_arrowhead(pixmap, a, -dir, head_style, head_size, stroke, xform);
        draw_arrowhead(pixmap, b, dir, head_style, head_size, stroke, xform);
    }
}

fn draw_arrowhead(
    pixmap: &mut Pixmap,
    tip: Vec2,
    dir: Vec2,
    style: ArrowHeadStyle,
    size: f32,
    stroke: &StrokeStyle,
    xform: Transform,
) {
    if style == ArrowHeadStyle::None || size <= 0.0 || dir.length_sq() <= 1e-6 {
        return;
    }
    let dir = dir.normalized();
    let perp = dir.perp();
    let half_w = size * 0.45;
    let back = tip - dir * size;

    match style {
        ArrowHeadStyle::None => {}
        ArrowHeadStyle::TriangleFilled => {
            let mut pb = PathBuilder::new();
            pb.move_to(tip.x, tip.y);
            pb.line_to(back.x + perp.x * half_w, back.y + perp.y * half_w);
            pb.line_to(back.x - perp.x * half_w, back.y - perp.y * half_w);
            pb.close();
            if let Some(path) = pb.finish() {
                let paint = paint_from_color(stroke.color);
                pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
            }
        }
        ArrowHeadStyle::TriangleOpen => {
            let mut pb = PathBuilder::new();
            pb.move_to(tip.x, tip.y);
            pb.line_to(back.x + perp.x * half_w, back.y + perp.y * half_w);
            pb.line_to(back.x - perp.x * half_w, back.y - perp.y * half_w);
            pb.close();
            if let Some(path) = pb.finish() {
                let solid = StrokeStyle {
                    line_style: LineStyle::Solid,
                    ..*stroke
                };
                stroke_path(pixmap, &path, &solid, xform);
            }
        }
        ArrowHeadStyle::Vee => {
            let mut pb = PathBuilder::new();
            pb.move_to(back.x + perp.x * half_w, back.y + perp.y * half_w);
            pb.line_to(tip.x, tip.y);
            pb.line_to(back.x - perp.x * half_w, back.y - perp.y * half_w);
            if let Some(path) = pb.finish() {
                let solid = StrokeStyle {
                    line_style: LineStyle::Solid,
                    ..*stroke
                };
                stroke_path(pixmap, &path, &solid, xform);
            }
        }
        ArrowHeadStyle::Dot => {
            let r = size * 0.35;
            if let Some(oval) = SkiaRect::from_xywh(tip.x - r, tip.y - r, r * 2.0, r * 2.0) {
                if let Some(path) = PathBuilder::from_oval(oval) {
                    let paint = paint_from_color(stroke.color);
                    pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
                }
            }
        }
        ArrowHeadStyle::Bar => {
            let solid = StrokeStyle {
                line_style: LineStyle::Solid,
                ..*stroke
            };
            draw_segment(
                pixmap,
                tip - perp * half_w,
                tip + perp * half_w,
                &solid,
                xform,
            );
        }
        ArrowHeadStyle::Square => {
            let half_s = size * 0.375;
            let c0 = tip + dir * half_s + perp * half_s;
            let c1 = tip + dir * half_s - perp * half_s;
            let c2 = tip - dir * half_s - perp * half_s;
            let c3 = tip - dir * half_s + perp * half_s;
            let mut pb = PathBuilder::new();
            pb.move_to(c0.x, c0.y);
            pb.line_to(c1.x, c1.y);
            pb.line_to(c2.x, c2.y);
            pb.line_to(c3.x, c3.y);
            pb.close();
            if let Some(path) = pb.finish() {
                let paint = paint_from_color(stroke.color);
                pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
            }
        }
    }
}

fn stroke_path(pixmap: &mut Pixmap, path: &SkiaPath, style: &StrokeStyle, xform: Transform) {
    stroke_path_with_cap(pixmap, path, style, LineCap::Round, xform);
}

fn stroke_path_with_cap(
    pixmap: &mut Pixmap,
    path: &SkiaPath,
    style: &StrokeStyle,
    line_cap: LineCap,
    xform: Transform,
) {
    if style.width <= 0.0 || style.color.a == 0 {
        return;
    }
    let paint = paint_from_color(style.color);
    let mut stroke = Stroke {
        width: style.width,
        line_cap,
        line_join: LineJoin::Round,
        ..Stroke::default()
    };
    let factor = (style.width * 0.5).max(1.0);
    stroke.dash = match style.line_style {
        LineStyle::Solid => None,
        LineStyle::Dashed => StrokeDash::new(vec![8.0 * factor, 6.0 * factor], 0.0),
        LineStyle::Dotted => StrokeDash::new(vec![2.0 * factor, 4.0 * factor], 0.0),
        LineStyle::DashDot => {
            StrokeDash::new(vec![10.0 * factor, 4.0 * factor, 2.0 * factor, 4.0 * factor], 0.0)
        }
    };
    pixmap.stroke_path(path, &paint, &stroke, xform, None);
}

#[inline]
fn to_skia_color(c: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(c.r, c.g, c.b, c.a)
}

fn paint_from_color(c: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(to_skia_color(c));
    paint.anti_alias = true;
    paint
}

fn premultiply_rgba(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for px in rgba.chunks_exact(4) {
        let a = px[3] as u16;
        let r = ((px[0] as u16 * a + 127) / 255) as u8;
        let g = ((px[1] as u16 * a + 127) / 255) as u8;
        let b = ((px[2] as u16 * a + 127) / 255) as u8;
        out.extend_from_slice(&[r, g, b, px[3]]);
    }
    out
}

fn unpremultiply_rgba(premul: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(premul.len());
    for px in premul.chunks_exact(4) {
        let a = px[3];
        if a == 0 {
            out.extend_from_slice(&[0, 0, 0, 0]);
        } else if a == 255 {
            out.extend_from_slice(px);
        } else {
            let a16 = a as u16;
            let r = ((px[0] as u16 * 255 + a16 / 2) / a16).min(255) as u8;
            let g = ((px[1] as u16 * 255 + a16 / 2) / a16).min(255) as u8;
            let b = ((px[2] as u16 * 255 + a16 / 2) / a16).min(255) as u8;
            out.extend_from_slice(&[r, g, b, a]);
        }
    }
    out
}

fn system_font() -> Option<&'static fontdue::Font> {
    static FONT: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    FONT.get_or_init(|| {
        const CANDIDATES: &[&str] = &[
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
            r"C:\Windows\Fonts\calibri.ttf",
            "/System/Library/Fonts/SFNS.ttf",
            "/System/Library/Fonts/Helvetica.ttc",
            "/Library/Fonts/Arial.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
        ];
        for path in CANDIDATES {
            if let Ok(bytes) = std::fs::read(path) {
                if let Ok(font) = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
                {
                    return Some(font);
                }
            }
        }
        None
    })
    .as_ref()
}

fn measure_text_px(font: &fontdue::Font, text: &str, font_size_px: f32) -> (f32, f32, f32) {
    let line_height = font
        .horizontal_line_metrics(font_size_px)
        .map(|m| m.new_line_size)
        .unwrap_or(font_size_px * 1.25);
    let ascent = font
        .horizontal_line_metrics(font_size_px)
        .map(|m| m.ascent)
        .unwrap_or(font_size_px * 0.8);

    let mut max_w = 0.0_f32;
    let mut line_count = 0usize;
    for line in text.split('\n') {
        line_count += 1;
        let mut w = 0.0_f32;
        for ch in line.chars() {
            w += font.metrics(ch, font_size_px).advance_width;
        }
        max_w = max_w.max(w);
    }
    let total_h = (line_count.max(1) as f32) * line_height;
    (max_w, total_h, ascent)
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_label(
    pixmap: &mut Pixmap,
    text: &str,
    center: Vec2,
    font_size: f32,
    color: Color,
    origin: Vec2,
    scale: f32,
    xform: Transform,
) {
    draw_centered_label_with_bg(
        pixmap,
        text,
        center,
        font_size,
        color,
        Some(Color::rgba(255, 255, 255, 210)),
        2.0,
        origin,
        scale,
        xform,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_centered_label_with_bg(
    pixmap: &mut Pixmap,
    text: &str,
    center: Vec2,
    font_size: f32,
    color: Color,
    bg_color: Option<Color>,
    padding: f32,
    origin: Vec2,
    scale: f32,
    xform: Transform,
) {
    if text.is_empty() {
        return;
    }
    let (w_scene, h_scene) = if let Some(font) = system_font() {
        let (w_px, h_px, _) = measure_text_px(font, text, (font_size * scale).max(1.0));
        (w_px / scale, h_px / scale)
    } else {
        (text.chars().count() as f32 * font_size * 0.58, font_size * 1.25)
    };
    let top_left = Vec2::new(center.x - w_scene * 0.5, center.y - h_scene * 0.5);
    draw_text_box(
        pixmap,
        text,
        top_left,
        font_size,
        color,
        bg_color,
        padding,
        origin,
        scale,
        xform,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text_box(
    pixmap: &mut Pixmap,
    text: &str,
    pos: Vec2,
    font_size: f32,
    color: Color,
    bg_color: Option<Color>,
    padding: f32,
    origin: Vec2,
    scale: f32,
    xform: Transform,
) {
    let font_size_px = (font_size * scale).max(1.0);
    let pad = padding.max(0.0);

    let (w_scene, h_scene) = if let Some(font) = system_font() {
        let (w_px, h_px, _) = measure_text_px(font, text, font_size_px);
        (w_px / scale, h_px / scale)
    } else {
        let lines = text.split('\n').count().max(1) as f32;
        let cols = text
            .split('\n')
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(1)
            .max(1) as f32;
        (cols * font_size * 0.58, lines * font_size * 1.25)
    };

    if let Some(bg) = bg_color {
        if let Some(rect) = SkiaRect::from_xywh(
            pos.x - pad,
            pos.y - pad,
            w_scene + pad * 2.0,
            h_scene + pad * 2.0,
        ) {
            let path = PathBuilder::from_rect(rect);
            let paint = paint_from_color(bg);
            pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
        }
    }

    let Some(font) = system_font() else {
        return;
    };

    let (_, _, ascent) = measure_text_px(font, text, font_size_px);
    let line_height = font
        .horizontal_line_metrics(font_size_px)
        .map(|m| m.new_line_size)
        .unwrap_or(font_size_px * 1.25);

    let start_x = (pos.x - origin.x) * scale;
    let start_y = (pos.y - origin.y) * scale;

    let pix_w = pixmap.width() as i32;
    let pix_h = pixmap.height() as i32;
    let pixels = pixmap.pixels_mut();

    for (line_idx, line) in text.split('\n').enumerate() {
        let mut cursor_x = start_x;
        let baseline_y = start_y + ascent + (line_idx as f32) * line_height;

        for ch in line.chars() {
            let (metrics, bitmap) = font.rasterize(ch, font_size_px);
            let gx0 = (cursor_x + metrics.xmin as f32).round() as i32;
            let gy0 = (baseline_y - metrics.height as f32 - metrics.ymin as f32).round() as i32;

            for row in 0..metrics.height {
                let py = gy0 + row as i32;
                if py < 0 || py >= pix_h {
                    continue;
                }
                for col in 0..metrics.width {
                    let px = gx0 + col as i32;
                    if px < 0 || px >= pix_w {
                        continue;
                    }
                    let cov = bitmap[row * metrics.width + col];
                    if cov == 0 {
                        continue;
                    }
                    let src_a = (cov as f32 / 255.0) * (color.a as f32 / 255.0);
                    let idx = (py as usize) * (pix_w as usize) + (px as usize);
                    blend_premul_pixel(&mut pixels[idx], color, src_a);
                }
            }
            cursor_x += metrics.advance_width;
        }
    }
}

#[inline]
fn blend_premul_pixel(dst: &mut PremultipliedColorU8, color: Color, src_a: f32) {
    let inv = 1.0 - src_a;
    let sr = (color.r as f32) * src_a;
    let sg = (color.g as f32) * src_a;
    let sb = (color.b as f32) * src_a;
    let sa = 255.0 * src_a;

    let out_r = (sr + dst.red() as f32 * inv).round().clamp(0.0, 255.0) as u8;
    let out_g = (sg + dst.green() as f32 * inv).round().clamp(0.0, 255.0) as u8;
    let out_b = (sb + dst.blue() as f32 * inv).round().clamp(0.0, 255.0) as u8;
    let out_a = (sa + dst.alpha() as f32 * inv).round().clamp(0.0, 255.0) as u8;

    if let Some(p) = PremultipliedColorU8::from_rgba(out_r, out_g, out_b, out_a) {
        *dst = p;
    }
}

/// Un-premultiplies a `tiny_skia::Pixmap` and encodes it as PNG bytes.
pub fn encode_pixmap_to_png(pixmap: &Pixmap) -> Result<Vec<u8>, String> {
    let rgba = unpremultiply_rgba(pixmap.data());
    let mut out = Vec::new();
    let encoder = PngEncoder::new(&mut out);
    encoder
        .write_image(
            &rgba,
            pixmap.width(),
            pixmap.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("Failed to encode PNG: {e}"))?;
    Ok(out)
}

/// Renders `scene` at its computed export scale and copies the image to the OS clipboard.
pub fn copy_scene_to_clipboard(
    scene: &Scene,
    config: &ExportConfig,
) -> Result<(f32, u32, u32), String> {
    let (scale, _, _) = calculate_auto_scale(scene, config);
    let pixmap = render_scene_to_pixmap(scene, scale)?;
    let w = pixmap.width();
    let h = pixmap.height();
    let rgba = unpremultiply_rgba(pixmap.data());

    let mut clipboard =
        arboard::Clipboard::new().map_err(|e| format!("Failed to open clipboard: {e}"))?;
    clipboard
        .set_image(arboard::ImageData {
            width: w as usize,
            height: h as usize,
            bytes: Cow::Owned(rgba),
        })
        .map_err(|e| format!("Failed to copy image to clipboard: {e}"))?;

    Ok((scale, w, h))
}

/// Returns the default directory for saving exported PNGs (`Downloads`, then `Home`, then `.`).
pub fn default_save_dir() -> PathBuf {
    if let Some(dirs) = directories::UserDirs::new() {
        if let Some(dl) = dirs.download_dir() {
            return dl.to_path_buf();
        }
        return dirs.home_dir().to_path_buf();
    }
    PathBuf::from(".")
}

/// Renders `scene` and writes `callout-YYYYMMDD-HHMMSS.png` inside `dir`.
pub fn save_scene_png(
    scene: &Scene,
    config: &ExportConfig,
    dir: &Path,
) -> Result<(PathBuf, f32, u32, u32), String> {
    let (scale, _, _) = calculate_auto_scale(scene, config);
    let pixmap = render_scene_to_pixmap(scene, scale)?;
    let w = pixmap.width();
    let h = pixmap.height();
    let png = encode_pixmap_to_png(&pixmap)?;

    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Failed to create output directory '{}': {e}", dir.display()))?;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("callout-{stamp}.png"));
    std::fs::write(&path, &png)
        .map_err(|e| format!("Failed to write '{}': {e}", path.display()))?;

    Ok((path, scale, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{EllipseElement, LineElement, TextElement};

    #[test]
    fn calculate_auto_scale_boosts_small_features_and_clamps() {
        let mut scene = Scene::new();
        scene.canvas_padding = 0.0;
        scene.add_element(
            "Tiny Stroke",
            ElementKind::Line(LineElement {
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(500.0, 400.0),
                stroke: StrokeStyle {
                    color: Color::BLACK,
                    width: 0.5,
                    line_style: LineStyle::Solid,
                },
            }),
        );
        scene.add_element(
            "Small Label",
            ElementKind::Text(TextElement {
                pos: Vec2::new(10.0, 10.0),
                text: "Note".into(),
                font_size: 8.0,
                color: Color::BLACK,
                bg_color: None,
                padding: 2.0,
            }),
        );

        let config = ExportConfig::default();
        let (scale, w, h) = calculate_auto_scale(&scene, &config);
        // 2.5 / 0.5 = 5.0x > 24.0 / 8.0 = 3.0x
        assert!((scale - 5.0).abs() < 1e-3);
        assert!(w >= 2500);
        assert!(h >= 2000);

        // Large canvas clamps scale to stay within max_dimension_px.
        scene.add_element(
            "Wide",
            ElementKind::Line(LineElement {
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(4096.0, 100.0),
                stroke: StrokeStyle {
                    color: Color::BLACK,
                    width: 0.5,
                    line_style: LineStyle::Solid,
                },
            }),
        );
        let (clamped_scale, cw, ch) = calculate_auto_scale(&scene, &config);
        assert!(clamped_scale <= 2.01);
        assert!(cw <= config.max_dimension_px);
        assert!(ch <= config.max_dimension_px);
    }

    #[test]
    fn render_scene_to_pixmap_and_encode_png_succeeds() {
        let mut scene = Scene::new();
        scene.background = Some(Color::WHITE);
        scene.add_element(
            "Circle",
            ElementKind::Ellipse(EllipseElement {
                center: Vec2::new(100.0, 100.0),
                radii: Vec2::new(40.0, 30.0),
                stroke: StrokeStyle {
                    color: Color::RED,
                    width: 2.0,
                    line_style: LineStyle::Dashed,
                },
                fill: Some(Color::rgba(37, 99, 235, 128)),
            }),
        );
        scene.add_element(
            "Arrow",
            ElementKind::Arrow(ArrowElement {
                start: Vec2::new(20.0, 20.0),
                end: Vec2::new(160.0, 140.0),
                control: Some(Vec2::new(120.0, 30.0)),
                stroke: StrokeStyle::default(),
                start_head: ArrowHeadStyle::Dot,
                end_head: ArrowHeadStyle::TriangleFilled,
                head_size: 10.0,
            }),
        );

        let pixmap = render_scene_to_pixmap(&scene, 2.0).expect("render pixmap");
        assert!(pixmap.width() > 0 && pixmap.height() > 0);
        let png = encode_pixmap_to_png(&pixmap).expect("encode png");
        // PNG magic header
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
    }
}
