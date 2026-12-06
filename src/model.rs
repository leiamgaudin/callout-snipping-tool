use std::ops::{Add, AddAssign, Div, Mul, MulAssign, Neg, Sub, SubAssign};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// 2D point or vector in scene-space coordinates (logical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    #[inline]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }

    #[inline]
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }

    /// Returns a unit-length vector, or `Vec2::ZERO` if the length is negligible.
    #[inline]
    pub fn normalized(self) -> Self {
        let len = self.length();
        if len > 1e-6 {
            Self::new(self.x / len, self.y / len)
        } else {
            Self::ZERO
        }
    }

    /// Returns the perpendicular vector rotated 90 degrees (`(-y, x)`).
    #[inline]
    pub fn perp(self) -> Self {
        Self::new(-self.y, self.x)
    }

    #[inline]
    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    pub fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }

    /// Rotates the vector by `angle_rad` radians.
    #[inline]
    pub fn rotate(self, angle_rad: f32) -> Self {
        let (s, c) = angle_rad.sin_cos();
        Self::new(self.x * c - self.y * s, self.x * s + self.y * c)
    }

    #[inline]
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self::new(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }
}

impl Add for Vec2 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl AddAssign for Vec2 {
    #[inline]
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
    }
}

impl Sub for Vec2 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl SubAssign for Vec2 {
    #[inline]
    fn sub_assign(&mut self, rhs: Self) {
        self.x -= rhs.x;
        self.y -= rhs.y;
    }
}

impl Neg for Vec2 {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.x, -self.y)
    }
}

impl Mul<f32> for Vec2 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f32) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

impl Mul<Vec2> for f32 {
    type Output = Vec2;
    #[inline]
    fn mul(self, rhs: Vec2) -> Vec2 {
        Vec2::new(self * rhs.x, self * rhs.y)
    }
}

impl MulAssign<f32> for Vec2 {
    #[inline]
    fn mul_assign(&mut self, rhs: f32) {
        self.x *= rhs;
        self.y *= rhs;
    }
}

impl Div<f32> for Vec2 {
    type Output = Self;
    #[inline]
    fn div(self, rhs: f32) -> Self {
        Self::new(self.x / rhs, self.y / rhs)
    }
}

/// Axis-aligned bounding rectangle in scene space.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    /// Constructs a normalized `Rect` enclosing any two corner points.
    pub fn from_points(a: Vec2, b: Vec2) -> Self {
        Self {
            min: Vec2::new(a.x.min(b.x), a.y.min(b.y)),
            max: Vec2::new(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    pub fn width(&self) -> f32 {
        (self.max.x - self.min.x).max(0.0)
    }

    pub fn height(&self) -> f32 {
        (self.max.y - self.min.y).max(0.0)
    }

    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    pub fn union(&self, other: &Self) -> Self {
        Self {
            min: Vec2::new(self.min.x.min(other.min.x), self.min.y.min(other.min.y)),
            max: Vec2::new(self.max.x.max(other.max.x), self.max.y.max(other.max.y)),
        }
    }

    pub fn expand(&self, pad: f32) -> Self {
        Self {
            min: Vec2::new(self.min.x - pad, self.min.y - pad),
            max: Vec2::new(self.max.x + pad, self.max.y + pad),
        }
    }

    pub fn contains(&self, pt: Vec2) -> bool {
        pt.x >= self.min.x && pt.x <= self.max.x && pt.y >= self.min.y && pt.y <= self.max.y
    }
}

/// RGBA8 color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);
    pub const RED: Self = Self::rgb(220, 38, 38);
    pub const BLUE: Self = Self::rgb(37, 99, 235);
    pub const GREEN: Self = Self::rgb(22, 163, 74);
    pub const YELLOW: Self = Self::rgb(234, 179, 8);
    pub const ORANGE: Self = Self::rgb(234, 88, 12);
    pub const CYAN: Self = Self::rgb(6, 182, 212);
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);

    #[inline]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[inline]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
}

/// Dash pattern for stroked vector elements.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
    DashDot,
}

/// Endpoint decoration for arrows, dimensions, and coordinate axes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ArrowHeadStyle {
    None,
    #[default]
    TriangleFilled,
    TriangleOpen,
    Vee,
    Dot,
    Bar,
    Square,
}

/// Stroke appearance for vector geometry.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StrokeStyle {
    pub color: Color,
    pub width: f32,
    pub line_style: LineStyle,
}

impl Default for StrokeStyle {
    fn default() -> Self {
        Self {
            color: Color::RED,
            width: 2.0,
            line_style: LineStyle::Solid,
        }
    }
}

/// Measurement mode for dimension callouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DimensionMode {
    #[default]
    Aligned,
    Horizontal,
    Vertical,
    Diameter,
    LeaderCallout,
}

/// Captured screen snippet image element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SnipImageElement {
    pub pos: Vec2,
    pub size: Vec2,
    pub width_px: u32,
    pub height_px: u32,
    #[serde(with = "serde_arc_bytes")]
    pub rgba: Arc<Vec<u8>>,
    pub opacity: f32,
    pub lock_aspect: bool,
}

/// Straight line segment element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineElement {
    pub start: Vec2,
    pub end: Vec2,
    pub stroke: StrokeStyle,
}

/// Straight or quadratic-curved arrow element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArrowElement {
    pub start: Vec2,
    pub end: Vec2,
    pub control: Option<Vec2>,
    pub stroke: StrokeStyle,
    pub start_head: ArrowHeadStyle,
    pub end_head: ArrowHeadStyle,
    pub head_size: f32,
}

/// Cubic Bézier curve element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurveElement {
    pub start: Vec2,
    pub ctrl1: Vec2,
    pub ctrl2: Vec2,
    pub end: Vec2,
    pub stroke: StrokeStyle,
}

/// Axis-aligned ellipse or circle element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EllipseElement {
    pub center: Vec2,
    pub radii: Vec2,
    pub stroke: StrokeStyle,
    pub fill: Option<Color>,
}

/// Axis-aligned rectangle (optionally rounded) element.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RectElement {
    pub pos: Vec2,
    pub size: Vec2,
    #[serde(default)]
    pub corner_radius: f32,
    pub stroke: StrokeStyle,
    pub fill: Option<Color>,
}

/// Text annotation element with optional background pill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextElement {
    pub pos: Vec2,
    pub text: String,
    pub font_size: f32,
    pub color: Color,
    pub bg_color: Option<Color>,
    pub padding: f32,
}

/// CAD-style dimension or leader callout element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DimensionElement {
    pub mode: DimensionMode,
    pub p1: Vec2,
    pub p2: Vec2,
    pub offset: f32,
    pub label: String,
    pub auto_measure: bool,
    pub stroke: StrokeStyle,
    pub head_style: ArrowHeadStyle,
    pub head_size: f32,
    pub font_size: f32,
    pub text_color: Color,
}

/// Arrow with an arrowhead on `target` and an editable text label centered at `label_pos`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabeledArrowElement {
    pub target: Vec2,
    pub label_pos: Vec2,
    pub text: String,
    pub stroke: StrokeStyle,
    pub head_style: ArrowHeadStyle,
    pub head_size: f32,
    pub font_size: f32,
    pub text_color: Color,
    pub bg_color: Option<Color>,
    pub padding: f32,
}

/// Rotatable 2D/3D coordinate system axes element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoordSystemElement {
    pub origin: Vec2,
    pub angle_rad: f32,
    pub x_len: f32,
    pub y_len: f32,
    pub x_label: String,
    pub y_label: String,
    pub origin_label: String,
    pub stroke: StrokeStyle,
    pub head_style: ArrowHeadStyle,
    pub head_size: f32,
    pub font_size: f32,
    pub show_grid_ticks: bool,
    pub show_z: bool,
    pub z_angle_rad: f32,
    pub z_len: f32,
    pub z_label: String,
}

/// Variant payload for any element in the scene graph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ElementKind {
    SnipImage(SnipImageElement),
    Line(LineElement),
    Arrow(ArrowElement),
    Curve(CurveElement),
    Ellipse(EllipseElement),
    Rect(RectElement),
    Text(TextElement),
    Dimension(DimensionElement),
    CoordSystem(CoordSystemElement),
    LabeledArrow(LabeledArrowElement),
}

/// Identifier for interactive control handles on an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandleId {
    Start,
    End,
    Control1,
    Control2,
    Center,
    RadiusX,
    RadiusY,
    CornerNW,
    CornerNE,
    CornerSW,
    CornerSE,
    P1,
    P2,
    DimOffset,
    Origin,
    AxisX,
    AxisY,
    AxisZ,
    Rotate,
    Move,
}

/// Interactive handle exposed by an element in scene coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Handle {
    pub id: HandleId,
    pub pos: Vec2,
    pub label: &'static str,
}

/// Scene graph node with visibility, locking, and geometry/styling data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Element {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub kind: ElementKind,
}

impl Element {
    /// Returns the axis-aligned bounding box of this element in scene space.
    pub fn bounding_box(&self) -> Rect {
        match &self.kind {
            ElementKind::SnipImage(s) => Rect::from_points(s.pos, s.pos + s.size),
            ElementKind::Line(l) => {
                Rect::from_points(l.start, l.end).expand(l.stroke.width * 0.5)
            }
            ElementKind::Arrow(a) => {
                let head_pad = if a.start_head != ArrowHeadStyle::None
                    || a.end_head != ArrowHeadStyle::None
                {
                    a.head_size
                } else {
                    0.0
                };
                let pad = (a.stroke.width * 0.5).max(head_pad);
                let bounds = match a.control {
                    Some(ctrl) => bbox_from_samples(24, |t| eval_quad_bezier(a.start, ctrl, a.end, t)),
                    None => Rect::from_points(a.start, a.end),
                };
                bounds.expand(pad)
            }
            ElementKind::Curve(c) => {
                bbox_from_samples(32, |t| eval_cubic_bezier(c.start, c.ctrl1, c.ctrl2, c.end, t))
                    .expand(c.stroke.width * 0.5)
            }
            ElementKind::Ellipse(e) => {
                let r = Vec2::new(e.radii.x.abs(), e.radii.y.abs());
                Rect::from_points(e.center - r, e.center + r).expand(e.stroke.width * 0.5)
            }
            ElementKind::Rect(r) => {
                Rect::from_points(r.pos, r.pos + r.size).expand(r.stroke.width * 0.5)
            }
            ElementKind::Text(t) => text_bounding_box(t),
            ElementKind::Dimension(d) => dimension_bounding_box(d),
            ElementKind::CoordSystem(cs) => coord_system_bounding_box(cs),
            ElementKind::LabeledArrow(la) => {
                let head_pad = if la.head_style != ArrowHeadStyle::None {
                    la.head_size
                } else {
                    0.0
                };
                let pad = (la.stroke.width * 0.5).max(head_pad);
                Rect::from_points(la.target, la.label_pos)
                    .expand(pad)
                    .union(&labeled_arrow_text_rect(la))
            }
        }
    }

    /// Returns the smallest characteristic vector feature size for auto-resolution scaling,
    /// or `None` for unscaled raster snips.
    pub fn min_feature_size(&self) -> Option<f32> {
        match &self.kind {
            ElementKind::SnipImage(s) => {
                if s.width_px == 0 || s.height_px == 0 {
                    return None;
                }
                let sx = (s.size.x / s.width_px as f32).abs();
                let sy = (s.size.y / s.height_px as f32).abs();
                if (sx - 1.0).abs() > 1e-3 || (sy - 1.0).abs() > 1e-3 {
                    min_positive(&[sx, sy])
                } else {
                    None
                }
            }
            ElementKind::Line(l) => min_positive(&[l.stroke.width, l.start.distance(l.end)]),
            ElementKind::Arrow(a) => {
                let head = if a.start_head != ArrowHeadStyle::None
                    || a.end_head != ArrowHeadStyle::None
                {
                    a.head_size
                } else {
                    0.0
                };
                min_positive(&[a.stroke.width, head, a.start.distance(a.end)])
            }
            ElementKind::Curve(c) => min_positive(&[c.stroke.width]),
            ElementKind::Ellipse(e) => {
                min_positive(&[e.stroke.width, e.radii.x.abs(), e.radii.y.abs()])
            }
            ElementKind::Rect(r) => {
                min_positive(&[r.stroke.width, r.size.x.abs(), r.size.y.abs()])
            }
            ElementKind::Text(t) => min_positive(&[t.font_size * 0.5]),
            ElementKind::Dimension(d) => min_positive(&[d.stroke.width, d.font_size * 0.5]),
            ElementKind::CoordSystem(cs) => {
                let mut features = [cs.stroke.width, cs.font_size * 0.5, cs.x_len.abs(), cs.y_len.abs(), 0.0];
                if cs.show_z {
                    features[4] = cs.z_len.abs();
                }
                min_positive(&features)
            }
            ElementKind::LabeledArrow(la) => {
                let head = if la.head_style != ArrowHeadStyle::None {
                    la.head_size
                } else {
                    0.0
                };
                min_positive(&[
                    la.stroke.width,
                    head,
                    la.font_size * 0.5,
                    la.target.distance(la.label_pos),
                ])
            }
        }
    }

    /// Translates the element in scene space by `delta`.
    pub fn translate(&mut self, delta: Vec2) {
        match &mut self.kind {
            ElementKind::SnipImage(s) => s.pos += delta,
            ElementKind::Line(l) => {
                l.start += delta;
                l.end += delta;
            }
            ElementKind::Arrow(a) => {
                a.start += delta;
                a.end += delta;
                if let Some(c) = &mut a.control {
                    *c += delta;
                }
            }
            ElementKind::Curve(c) => {
                c.start += delta;
                c.ctrl1 += delta;
                c.ctrl2 += delta;
                c.end += delta;
            }
            ElementKind::Ellipse(e) => e.center += delta,
            ElementKind::Rect(r) => r.pos += delta,
            ElementKind::Text(t) => t.pos += delta,
            ElementKind::Dimension(d) => {
                d.p1 += delta;
                d.p2 += delta;
            }
            ElementKind::CoordSystem(cs) => cs.origin += delta,
            ElementKind::LabeledArrow(la) => {
                la.target += delta;
                la.label_pos += delta;
            }
        }
    }

    /// Tests whether `pt` hits the element within `tolerance` scene units.
    pub fn hit_test(&self, pt: Vec2, tolerance: f32) -> bool {
        let tol = tolerance.max(0.0);
        match &self.kind {
            ElementKind::SnipImage(s) => {
                Rect::from_points(s.pos, s.pos + s.size).expand(tol).contains(pt)
            }
            ElementKind::Line(l) => {
                dist_point_to_segment(pt, l.start, l.end) <= tol + l.stroke.width * 0.5
            }
            ElementKind::Arrow(a) => {
                let threshold = tol + a.stroke.width * 0.5;
                let curve_hit = match a.control {
                    Some(ctrl) => {
                        dist_point_to_samples(pt, 24, |t| eval_quad_bezier(a.start, ctrl, a.end, t))
                            <= threshold
                    }
                    None => dist_point_to_segment(pt, a.start, a.end) <= threshold,
                };
                if curve_hit {
                    return true;
                }
                let head_tol = tol + a.head_size * 0.5;
                (a.start_head != ArrowHeadStyle::None && pt.distance(a.start) <= head_tol)
                    || (a.end_head != ArrowHeadStyle::None && pt.distance(a.end) <= head_tol)
            }
            ElementKind::Curve(c) => {
                dist_point_to_samples(pt, 32, |t| {
                    eval_cubic_bezier(c.start, c.ctrl1, c.ctrl2, c.end, t)
                }) <= tol + c.stroke.width * 0.5
            }
            ElementKind::Ellipse(e) => hit_test_ellipse(e, pt, tol),
            ElementKind::Rect(r) => hit_test_rect(r, pt, tol),
            ElementKind::Text(t) => text_bounding_box(t).expand(tol).contains(pt),
            ElementKind::Dimension(d) => hit_test_dimension(d, pt, tol),
            ElementKind::CoordSystem(cs) => hit_test_coord_system(cs, pt, tol),
            ElementKind::LabeledArrow(la) => {
                let shaft_hit = dist_point_to_segment(pt, la.target, la.label_pos)
                    <= tol + la.stroke.width * 0.5;
                let head_hit = la.head_style != ArrowHeadStyle::None
                    && pt.distance(la.target) <= tol + la.head_size * 0.5;
                shaft_hit || head_hit || labeled_arrow_text_rect(la).expand(tol).contains(pt)
            }
        }
    }

    /// Returns the interactive editing handles for this element.
    pub fn handles(&self) -> Vec<Handle> {
        match &self.kind {
            ElementKind::SnipImage(s) => four_corner_handles(s.pos, s.size),
            ElementKind::Line(l) => vec![
                Handle {
                    id: HandleId::Start,
                    pos: l.start,
                    label: "Start",
                },
                Handle {
                    id: HandleId::End,
                    pos: l.end,
                    label: "End",
                },
                Handle {
                    id: HandleId::Move,
                    pos: (l.start + l.end) * 0.5,
                    label: "Move",
                },
            ],
            ElementKind::Arrow(a) => vec![
                Handle {
                    id: HandleId::Start,
                    pos: a.start,
                    label: "Start",
                },
                Handle {
                    id: HandleId::Control1,
                    pos: a.control.unwrap_or_else(|| (a.start + a.end) * 0.5),
                    label: "Bend",
                },
                Handle {
                    id: HandleId::End,
                    pos: a.end,
                    label: "End",
                },
            ],
            ElementKind::Curve(c) => vec![
                Handle {
                    id: HandleId::Start,
                    pos: c.start,
                    label: "Start",
                },
                Handle {
                    id: HandleId::Control1,
                    pos: c.ctrl1,
                    label: "Control 1",
                },
                Handle {
                    id: HandleId::Control2,
                    pos: c.ctrl2,
                    label: "Control 2",
                },
                Handle {
                    id: HandleId::End,
                    pos: c.end,
                    label: "End",
                },
            ],
            ElementKind::Ellipse(e) => vec![
                Handle {
                    id: HandleId::Center,
                    pos: e.center,
                    label: "Center",
                },
                Handle {
                    id: HandleId::RadiusX,
                    pos: e.center + Vec2::new(e.radii.x.abs(), 0.0),
                    label: "Radius X",
                },
                Handle {
                    id: HandleId::RadiusY,
                    pos: e.center + Vec2::new(0.0, e.radii.y.abs()),
                    label: "Radius Y",
                },
            ],
            ElementKind::Rect(r) => four_corner_handles(r.pos, r.size),
            ElementKind::Text(t) => vec![Handle {
                id: HandleId::Move,
                pos: t.pos,
                label: "Move",
            }],
            ElementKind::Dimension(d) => {
                let geom = DimensionGeometry::compute(d);
                vec![
                    Handle {
                        id: HandleId::P1,
                        pos: d.p1,
                        label: "Point 1",
                    },
                    Handle {
                        id: HandleId::P2,
                        pos: d.p2,
                        label: "Point 2",
                    },
                    Handle {
                        id: HandleId::DimOffset,
                        pos: geom.offset_handle,
                        label: "Offset",
                    },
                ]
            }
            ElementKind::CoordSystem(cs) => {
                let (x_dir, y_dir) = coord_axes_dirs(cs.angle_rad);
                let rot_dist = (cs.x_len.abs().min(cs.y_len.abs()) * 0.45).max(20.0);
                let rot_dir = (x_dir + y_dir).normalized();
                let mut handles = vec![
                    Handle {
                        id: HandleId::Origin,
                        pos: cs.origin,
                        label: "Origin",
                    },
                    Handle {
                        id: HandleId::AxisX,
                        pos: cs.origin + x_dir * cs.x_len,
                        label: "X Axis",
                    },
                    Handle {
                        id: HandleId::AxisY,
                        pos: cs.origin + y_dir * cs.y_len,
                        label: "Y Axis",
                    },
                    Handle {
                        id: HandleId::Rotate,
                        pos: cs.origin + rot_dir * rot_dist,
                        label: "Rotate",
                    },
                ];
                if cs.show_z {
                    let z_dir = coord_z_dir(cs.z_angle_rad);
                    handles.push(Handle {
                        id: HandleId::AxisZ,
                        pos: cs.origin + z_dir * cs.z_len,
                        label: "Z Axis",
                    });
                }
                handles
            }
            ElementKind::LabeledArrow(la) => vec![
                Handle {
                    id: HandleId::Start,
                    pos: la.target,
                    label: "Target",
                },
                Handle {
                    id: HandleId::End,
                    pos: la.label_pos,
                    label: "Label",
                },
            ],
        }
    }

    /// Moves a specific handle to `new_pos`, updating the underlying geometry.
    pub fn move_handle(&mut self, id: HandleId, new_pos: Vec2) {
        match &mut self.kind {
            ElementKind::SnipImage(s) => match id {
                HandleId::Move | HandleId::Center => s.pos = new_pos - s.size * 0.5,
                HandleId::CornerNW | HandleId::CornerNE | HandleId::CornerSW | HandleId::CornerSE => {
                    let aspect = if s.lock_aspect && s.width_px > 0 && s.height_px > 0 {
                        Some(s.width_px as f32 / s.height_px as f32)
                    } else {
                        None
                    };
                    resize_box_corner(&mut s.pos, &mut s.size, id, new_pos, 16.0, aspect);
                }
                _ => {}
            },
            ElementKind::Line(l) => match id {
                HandleId::Start => l.start = new_pos,
                HandleId::End => l.end = new_pos,
                HandleId::Move => {
                    let delta = new_pos - (l.start + l.end) * 0.5;
                    l.start += delta;
                    l.end += delta;
                }
                _ => {}
            },
            ElementKind::Arrow(a) => match id {
                HandleId::Start => a.start = new_pos,
                HandleId::End => a.end = new_pos,
                HandleId::Control1 => a.control = Some(new_pos),
                HandleId::Move => {
                    let delta = new_pos - (a.start + a.end) * 0.5;
                    a.start += delta;
                    a.end += delta;
                    if let Some(c) = &mut a.control {
                        *c += delta;
                    }
                }
                _ => {}
            },
            ElementKind::Curve(c) => match id {
                HandleId::Start => c.start = new_pos,
                HandleId::Control1 => c.ctrl1 = new_pos,
                HandleId::Control2 => c.ctrl2 = new_pos,
                HandleId::End => c.end = new_pos,
                HandleId::Move => {
                    let delta = new_pos - (c.start + c.end) * 0.5;
                    c.start += delta;
                    c.ctrl1 += delta;
                    c.ctrl2 += delta;
                    c.end += delta;
                }
                _ => {}
            },
            ElementKind::Ellipse(e) => match id {
                HandleId::Center | HandleId::Move => e.center = new_pos,
                HandleId::RadiusX => e.radii.x = (new_pos.x - e.center.x).abs().max(1.0),
                HandleId::RadiusY => e.radii.y = (new_pos.y - e.center.y).abs().max(1.0),
                _ => {}
            },
            ElementKind::Rect(r) => match id {
                HandleId::Move | HandleId::Center => r.pos = new_pos - r.size * 0.5,
                HandleId::CornerNW | HandleId::CornerNE | HandleId::CornerSW | HandleId::CornerSE => {
                    resize_box_corner(&mut r.pos, &mut r.size, id, new_pos, 4.0, None);
                }
                _ => {}
            },
            ElementKind::Text(t) => {
                if matches!(id, HandleId::Move | HandleId::Origin | HandleId::Center) {
                    t.pos = new_pos;
                }
            }
            ElementKind::Dimension(d) => match id {
                HandleId::P1 | HandleId::Start => d.p1 = new_pos,
                HandleId::P2 | HandleId::End => d.p2 = new_pos,
                HandleId::DimOffset => {
                    d.offset = match d.mode {
                        DimensionMode::Aligned => {
                            let u = (d.p2 - d.p1).normalized();
                            let n = if u.length_sq() > 1e-6 {
                                u.perp()
                            } else {
                                Vec2::new(0.0, 1.0)
                            };
                            (new_pos - (d.p1 + d.p2) * 0.5).dot(n)
                        }
                        DimensionMode::Horizontal => new_pos.y - (d.p1.y + d.p2.y) * 0.5,
                        DimensionMode::Vertical => new_pos.x - (d.p1.x + d.p2.x) * 0.5,
                        DimensionMode::Diameter => {
                            let u = (d.p2 - d.p1).normalized();
                            let n = if u.length_sq() > 1e-6 {
                                u.perp()
                            } else {
                                Vec2::new(0.0, 1.0)
                            };
                            (new_pos - (d.p1 + d.p2) * 0.5).dot(n)
                        }
                        DimensionMode::LeaderCallout => new_pos.x - d.p2.x,
                    };
                }
                HandleId::Move => {
                    let delta = new_pos - (d.p1 + d.p2) * 0.5;
                    d.p1 += delta;
                    d.p2 += delta;
                }
                _ => {}
            },
            ElementKind::CoordSystem(cs) => match id {
                HandleId::Origin | HandleId::Move => cs.origin = new_pos,
                HandleId::AxisX => {
                    let v = new_pos - cs.origin;
                    let len = v.length();
                    if len > 1e-3 {
                        cs.angle_rad = v.y.atan2(v.x);
                        cs.x_len = len.max(8.0);
                    }
                }
                HandleId::AxisY => {
                    let (_, y_dir) = coord_axes_dirs(cs.angle_rad);
                    let v = new_pos - cs.origin;
                    cs.y_len = v.dot(y_dir).max(8.0);
                }
                HandleId::AxisZ => {
                    let v = new_pos - cs.origin;
                    let len = v.length();
                    if len > 1e-3 {
                        cs.z_angle_rad = v.y.atan2(v.x);
                        cs.z_len = len.max(20.0);
                    }
                }
                HandleId::Rotate => {
                    let v = new_pos - cs.origin;
                    if v.length() > 1e-3 {
                        let new_angle = v.y.atan2(v.x) + std::f32::consts::FRAC_PI_4;
                        let delta = new_angle - cs.angle_rad;
                        cs.angle_rad = new_angle;
                        cs.z_angle_rad += delta;
                    }
                }
                _ => {}
            },
            ElementKind::LabeledArrow(la) => match id {
                HandleId::Start => la.target = new_pos,
                HandleId::End => la.label_pos = new_pos,
                HandleId::Move => {
                    let delta = new_pos - (la.target + la.label_pos) * 0.5;
                    la.target += delta;
                    la.label_pos += delta;
                }
                _ => {}
            },
        }
    }

    /// Formats the displayed label for `Dimension` elements (using `auto_measure` when enabled).
    pub fn dimension_display_label(&self) -> String {
        let ElementKind::Dimension(d) = &self.kind else {
            return String::new();
        };
        if !d.auto_measure {
            return d.label.clone();
        }
        let measured = match d.mode {
            DimensionMode::Aligned | DimensionMode::Diameter | DimensionMode::LeaderCallout => {
                d.p1.distance(d.p2)
            }
            DimensionMode::Horizontal => (d.p2.x - d.p1.x).abs(),
            DimensionMode::Vertical => (d.p2.y - d.p1.y).abs(),
        };
        match d.mode {
            DimensionMode::Diameter => format!("Ø {:.1} px", measured),
            _ => format!("{:.1} px", measured),
        }
    }
}

/// Ordered layer of scene elements (rendered bottom-to-top).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub elements: Vec<Element>,
}

/// Retained-mode vector scene graph containing layers, elements, and canvas settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub layers: Vec<Layer>,
    pub active_layer_id: u64,
    pub next_id: u64,
    pub canvas_padding: f32,
    pub background: Option<Color>,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    /// Creates a new scene with a single default `"Layer 1"`.
    pub fn new() -> Self {
        Self {
            layers: vec![Layer {
                id: 1,
                name: "Layer 1".to_string(),
                visible: true,
                locked: false,
                elements: Vec::new(),
            }],
            active_layer_id: 1,
            next_id: 2,
            canvas_padding: 20.0,
            background: None,
        }
    }

    /// Computes the union bounding box of all visible elements in visible layers,
    /// expanded by `canvas_padding`, or a default `800x600` rectangle when empty.
    pub fn auto_canvas_bounds(&self) -> Rect {
        let mut combined: Option<Rect> = None;
        for layer in &self.layers {
            if !layer.visible {
                continue;
            }
            for el in &layer.elements {
                if !el.visible {
                    continue;
                }
                let bbox = el.bounding_box();
                combined = Some(match combined {
                    Some(acc) => acc.union(&bbox),
                    None => bbox,
                });
            }
        }
        match combined {
            Some(rect) => rect.expand(self.canvas_padding.max(0.0)),
            None => Rect::from_points(Vec2::ZERO, Vec2::new(800.0, 600.0)),
        }
    }

    fn alloc_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Adds an element to the active layer and returns its newly assigned ID.
    pub fn add_element(&mut self, name: impl Into<String>, kind: ElementKind) -> u64 {
        let id = self.alloc_id();
        let el = Element {
            id,
            name: name.into(),
            visible: true,
            locked: false,
            kind,
        };
        let active_id = self.active_layer_id;
        if let Some(layer) = self.layers.iter_mut().find(|l| l.id == active_id) {
            layer.elements.push(el);
        } else if let Some(layer) = self.layers.first_mut() {
            layer.elements.push(el);
        }
        id
    }

    pub fn find_element(&self, id: u64) -> Option<&Element> {
        self.layers
            .iter()
            .flat_map(|l| l.elements.iter())
            .find(|e| e.id == id)
    }

    pub fn find_element_mut(&mut self, id: u64) -> Option<&mut Element> {
        self.layers
            .iter_mut()
            .flat_map(|l| l.elements.iter_mut())
            .find(|e| e.id == id)
    }

    pub fn remove_element(&mut self, id: u64) -> bool {
        for layer in &mut self.layers {
            if let Some(pos) = layer.elements.iter().position(|e| e.id == id) {
                layer.elements.remove(pos);
                return true;
            }
        }
        false
    }

    /// Searches visible, unlocked layers and elements from top to bottom,
    /// returning `(layer_id, element_id)` for the topmost hit.
    pub fn hit_test_topmost(&self, pt: Vec2, tolerance: f32) -> Option<(u64, u64)> {
        for layer in self.layers.iter().rev() {
            if !layer.visible || layer.locked {
                continue;
            }
            for el in layer.elements.iter().rev() {
                if !el.visible || el.locked {
                    continue;
                }
                if el.hit_test(pt, tolerance) {
                    return Some((layer.id, el.id));
                }
            }
        }
        None
    }

    /// Appends a new layer at the top of the stack and makes it active.
    pub fn add_layer(&mut self, name: impl Into<String>) -> u64 {
        let id = self.alloc_id();
        self.layers.push(Layer {
            id,
            name: name.into(),
            visible: true,
            locked: false,
            elements: Vec::new(),
        });
        self.active_layer_id = id;
        id
    }

    /// Removes a layer by ID while guaranteeing at least one layer remains.
    pub fn remove_layer(&mut self, id: u64) -> bool {
        if self.layers.len() <= 1 {
            return false;
        }
        let Some(pos) = self.layers.iter().position(|l| l.id == id) else {
            return false;
        };
        self.layers.remove(pos);
        if self.active_layer_id == id {
            let fallback_idx = pos.min(self.layers.len() - 1);
            self.active_layer_id = self.layers[fallback_idx].id;
        }
        true
    }

    /// Moves a layer one step closer to the top of the stack.
    pub fn move_layer_up(&mut self, id: u64) -> bool {
        let Some(pos) = self.layers.iter().position(|l| l.id == id) else {
            return false;
        };
        if pos + 1 >= self.layers.len() {
            return false;
        }
        self.layers.swap(pos, pos + 1);
        true
    }

    /// Moves a layer one step closer to the bottom of the stack.
    pub fn move_layer_down(&mut self, id: u64) -> bool {
        let Some(pos) = self.layers.iter().position(|l| l.id == id) else {
            return false;
        };
        if pos == 0 {
            return false;
        }
        self.layers.swap(pos, pos - 1);
        true
    }

    /// Moves a layer to `target_index` (clamped to valid range). Returns `true` if moved.
    pub fn move_layer_to(&mut self, layer_id: u64, target_index: usize) -> bool {
        let Some(pos) = self.layers.iter().position(|l| l.id == layer_id) else {
            return false;
        };
        let target = target_index.min(self.layers.len() - 1);
        if pos == target {
            return false;
        }
        let layer = self.layers.remove(pos);
        self.layers.insert(target, layer);
        true
    }

    /// Moves `element_id` from its current layer onto the top of `target_layer_id`.
    /// Returns `true` if moved.
    pub fn move_element_to_layer(&mut self, element_id: u64, target_layer_id: u64) -> bool {
        if !self.layers.iter().any(|l| l.id == target_layer_id) {
            return false;
        }
        let mut found: Option<(usize, usize)> = None;
        for (li, layer) in self.layers.iter().enumerate() {
            if let Some(ei) = layer.elements.iter().position(|e| e.id == element_id) {
                if layer.id == target_layer_id {
                    return false;
                }
                found = Some((li, ei));
                break;
            }
        }
        let Some((src_li, src_ei)) = found else {
            return false;
        };
        let el = self.layers[src_li].elements.remove(src_ei);
        if let Some(target_layer) = self.layers.iter_mut().find(|l| l.id == target_layer_id) {
            target_layer.elements.push(el);
            return true;
        }
        false
    }
}

/// Base64 serde helper for `Arc<Vec<u8>>` pixel buffers.
mod serde_arc_bytes {
    use std::sync::Arc;

    use serde::{de, Deserializer, Serializer};

    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    pub fn serialize<S>(bytes: &Arc<Vec<u8>>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&encode_base64(bytes))
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<Arc<Vec<u8>>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s: String = serde::Deserialize::deserialize(deserializer)?;
        decode_base64(&s)
            .map(Arc::new)
            .map_err(de::Error::custom)
    }

    fn encode_base64(data: &[u8]) -> String {
        let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
        for chunk in data.chunks(3) {
            let b0 = chunk[0] as u32;
            let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
            let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
            out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((n >> 6) & 0x3F) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(n & 0x3F) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
        let cleaned: Vec<u8> = input.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        if cleaned.is_empty() {
            return Ok(Vec::new());
        }
        if !cleaned.len().is_multiple_of(4) {
            return Err("Invalid base64 length".to_string());
        }
        let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
        for chunk in cleaned.chunks_exact(4) {
            let mut vals = [0u32; 4];
            let mut pad = 0usize;
            for (i, &b) in chunk.iter().enumerate() {
                if b == b'=' {
                    if i < 2 || (i == 2 && chunk[3] != b'=') {
                        return Err("Invalid base64 padding".to_string());
                    }
                    pad += 1;
                    vals[i] = 0;
                } else {
                    if pad > 0 {
                        return Err("Unexpected character after base64 padding".to_string());
                    }
                    vals[i] = decode_b64_char(b)? as u32;
                }
            }
            let n = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
            out.push(((n >> 16) & 0xFF) as u8);
            if pad < 2 {
                out.push(((n >> 8) & 0xFF) as u8);
            }
            if pad < 1 {
                out.push((n & 0xFF) as u8);
            }
        }
        Ok(out)
    }

    fn decode_b64_char(b: u8) -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("Invalid base64 byte: {b}")),
        }
    }
}

// --- Geometry Helpers ---

fn min_positive(values: &[f32]) -> Option<f32> {
    values
        .iter()
        .copied()
        .filter(|v| v.is_finite() && *v > 0.0)
        .reduce(f32::min)
}

#[inline]
fn eval_quad_bezier(p0: Vec2, p1: Vec2, p2: Vec2, t: f32) -> Vec2 {
    let u = 1.0 - t;
    p0 * (u * u) + p1 * (2.0 * u * t) + p2 * (t * t)
}

#[inline]
fn eval_cubic_bezier(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let u = 1.0 - t;
    let u2 = u * u;
    let t2 = t * t;
    p0 * (u2 * u) + p1 * (3.0 * u2 * t) + p2 * (3.0 * u * t2) + p3 * (t2 * t)
}

fn bbox_from_samples(steps: usize, eval: impl Fn(f32) -> Vec2) -> Rect {
    let first = eval(0.0);
    let mut rect = Rect::from_points(first, first);
    for i in 1..=steps {
        let pt = eval(i as f32 / steps as f32);
        rect = rect.union(&Rect::from_points(pt, pt));
    }
    rect
}

fn dist_point_to_segment(pt: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq <= 1e-8 {
        return pt.distance(a);
    }
    let t = ((pt - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    pt.distance(a + ab * t)
}

fn dist_point_to_samples(pt: Vec2, steps: usize, eval: impl Fn(f32) -> Vec2) -> f32 {
    let mut prev = eval(0.0);
    let mut best = f32::INFINITY;
    for i in 1..=steps {
        let curr = eval(i as f32 / steps as f32);
        best = best.min(dist_point_to_segment(pt, prev, curr));
        prev = curr;
    }
    best
}

fn hit_test_ellipse(e: &EllipseElement, pt: Vec2, tol: f32) -> bool {
    let rx = e.radii.x.abs();
    let ry = e.radii.y.abs();
    if rx <= 1e-4 && ry <= 1e-4 {
        return pt.distance(e.center) <= tol + e.stroke.width * 0.5;
    }
    if e.fill.is_some() && rx > 1e-4 && ry > 1e-4 {
        let nx = (pt.x - e.center.x) / rx;
        let ny = (pt.y - e.center.y) / ry;
        if nx * nx + ny * ny <= 1.0 {
            return true;
        }
    }
    let dist = dist_point_to_samples(pt, 48, |t| {
        let angle = t * std::f32::consts::TAU;
        e.center + Vec2::new(rx * angle.cos(), ry * angle.sin())
    });
    dist <= tol + e.stroke.width * 0.5
}

fn hit_test_rect(r: &RectElement, pt: Vec2, tol: f32) -> bool {
    let rect = Rect::from_points(r.pos, r.pos + r.size);
    if r.fill.is_some() && rect.contains(pt) {
        return true;
    }
    let nw = rect.min;
    let ne = Vec2::new(rect.max.x, rect.min.y);
    let se = rect.max;
    let sw = Vec2::new(rect.min.x, rect.max.y);
    let threshold = tol + r.stroke.width * 0.5;
    dist_point_to_segment(pt, nw, ne) <= threshold
        || dist_point_to_segment(pt, ne, se) <= threshold
        || dist_point_to_segment(pt, se, sw) <= threshold
        || dist_point_to_segment(pt, sw, nw) <= threshold
}

fn approx_char_width_factor(ch: char) -> f32 {
    match ch {
        'i' | 'l' | 'I' | '!' | '|' | '.' | ',' | ':' | ';' | '\'' | '`' => 0.25,
        'f' | 'j' | 'r' | 't' | '(' | ')' | '[' | ']' | ' ' => 0.34,
        'm' | 'w' | 'M' | 'W' | '@' | '%' => 0.72,
        c if c.is_uppercase() => 0.58,
        _ => 0.48,
    }
}

fn text_dimensions(text: &str, font_size: f32) -> (f32, f32) {
    let mut lines = 0usize;
    let mut max_width_units = 0.0_f32;
    for line in text.split('\n') {
        lines += 1;
        let line_units: f32 = line.chars().map(approx_char_width_factor).sum();
        max_width_units = max_width_units.max(line_units);
    }
    let lines = lines.max(1) as f32;
    let w = max_width_units.max(0.5) * font_size;
    let h = lines * font_size * 1.22;
    (w, h)
}

fn text_bounding_box(t: &TextElement) -> Rect {
    let (w, h) = text_dimensions(&t.text, t.font_size);
    let pad = t.padding.max(0.0);
    Rect::from_points(t.pos - Vec2::new(pad, pad), t.pos + Vec2::new(w + pad, h + pad))
}

fn labeled_arrow_text_rect(la: &LabeledArrowElement) -> Rect {
    let (w, h) = text_dimensions(&la.text, la.font_size);
    let pad = la.padding.max(0.0);
    let half = Vec2::new(w * 0.5 + pad, h * 0.5 + pad);
    Rect::from_points(la.label_pos - half, la.label_pos + half)
}

struct DimensionGeometry {
    segments: [(Vec2, Vec2); 3],
    segment_count: usize,
    offset_handle: Vec2,
    label_anchor: Vec2,
}

impl DimensionGeometry {
    fn compute(d: &DimensionElement) -> Self {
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
                let mid = (q1 + q2) * 0.5;
                Self {
                    segments: [(d.p1, q1), (d.p2, q2), (q1, q2)],
                    segment_count: 3,
                    offset_handle: mid,
                    label_anchor: mid,
                }
            }
            DimensionMode::Horizontal => {
                let y = (d.p1.y + d.p2.y) * 0.5 + d.offset;
                let q1 = Vec2::new(d.p1.x, y);
                let q2 = Vec2::new(d.p2.x, y);
                let mid = (q1 + q2) * 0.5;
                Self {
                    segments: [(d.p1, q1), (d.p2, q2), (q1, q2)],
                    segment_count: 3,
                    offset_handle: mid,
                    label_anchor: mid,
                }
            }
            DimensionMode::Vertical => {
                let x = (d.p1.x + d.p2.x) * 0.5 + d.offset;
                let q1 = Vec2::new(x, d.p1.y);
                let q2 = Vec2::new(x, d.p2.y);
                let mid = (q1 + q2) * 0.5;
                Self {
                    segments: [(d.p1, q1), (d.p2, q2), (q1, q2)],
                    segment_count: 3,
                    offset_handle: mid,
                    label_anchor: mid,
                }
            }
            DimensionMode::Diameter => {
                let dir = (d.p2 - d.p1).normalized();
                let n = if dir.length_sq() > 1e-6 {
                    dir.perp()
                } else {
                    Vec2::new(0.0, 1.0)
                };
                let mid = (d.p1 + d.p2) * 0.5;
                let handle = mid + n * d.offset;
                Self {
                    segments: [(d.p1, d.p2), (mid, handle), (Vec2::ZERO, Vec2::ZERO)],
                    segment_count: 2,
                    offset_handle: handle,
                    label_anchor: handle,
                }
            }
            DimensionMode::LeaderCallout => {
                let shelf = if d.offset.abs() > 1.0 { d.offset } else { 40.0 };
                let shelf_end = d.p2 + Vec2::new(shelf, 0.0);
                Self {
                    segments: [(d.p1, d.p2), (d.p2, shelf_end), (Vec2::ZERO, Vec2::ZERO)],
                    segment_count: 2,
                    offset_handle: shelf_end,
                    label_anchor: (d.p2 + shelf_end) * 0.5,
                }
            }
        }
    }
}

fn dimension_bounding_box(d: &DimensionElement) -> Rect {
    let geom = DimensionGeometry::compute(d);
    let mut rect = Rect::from_points(d.p1, d.p2);
    for &(a, b) in &geom.segments[..geom.segment_count] {
        rect = rect.union(&Rect::from_points(a, b));
    }
    let label_pad = d.font_size * 0.6;
    let label_rect = Rect::from_points(
        geom.label_anchor - Vec2::new(label_pad, label_pad),
        geom.label_anchor + Vec2::new(label_pad, label_pad),
    );
    rect.union(&label_rect)
        .expand((d.stroke.width * 0.5).max(d.head_size))
}

fn hit_test_dimension(d: &DimensionElement, pt: Vec2, tol: f32) -> bool {
    let geom = DimensionGeometry::compute(d);
    let threshold = tol + d.stroke.width * 0.5;
    for &(a, b) in &geom.segments[..geom.segment_count] {
        if dist_point_to_segment(pt, a, b) <= threshold {
            return true;
        }
    }
    pt.distance(geom.label_anchor) <= tol + d.font_size * 0.75
}

/// Returns the inward trim distance along a shaft so the stroke stops cleanly at the arrowhead base.
#[inline]
pub fn arrowhead_trim(head: ArrowHeadStyle, head_size: f32) -> f32 {
    if head_size <= 0.0 {
        return 0.0;
    }
    match head {
        ArrowHeadStyle::None => 0.0,
        ArrowHeadStyle::TriangleFilled => head_size * 0.85,
        ArrowHeadStyle::TriangleOpen | ArrowHeadStyle::Vee => head_size * 0.95,
        ArrowHeadStyle::Dot => head_size * 0.25,
        ArrowHeadStyle::Bar => 0.0,
        ArrowHeadStyle::Square => head_size * 0.4,
    }
}

/// Trims a straight segment `(start, end)` inward from each end by the respective arrowhead trim,
/// preserving full length if the segment is too short.
#[inline]
pub fn trim_segment_for_heads(
    start: Vec2,
    end: Vec2,
    start_head: ArrowHeadStyle,
    end_head: ArrowHeadStyle,
    head_size: f32,
) -> (Vec2, Vec2) {
    let len = start.distance(end);
    let trim_s = arrowhead_trim(start_head, head_size);
    let trim_e = arrowhead_trim(end_head, head_size);
    if len > trim_s + trim_e + 2.0 && len > 1e-6 {
        let dir = (end - start) / len;
        (start + dir * trim_s, end - dir * trim_e)
    } else {
        (start, end)
    }
}

fn four_corner_handles(pos: Vec2, size: Vec2) -> Vec<Handle> {
    vec![
        Handle {
            id: HandleId::CornerNW,
            pos,
            label: "Resize NW",
        },
        Handle {
            id: HandleId::CornerNE,
            pos: Vec2::new(pos.x + size.x, pos.y),
            label: "Resize NE",
        },
        Handle {
            id: HandleId::CornerSW,
            pos: Vec2::new(pos.x, pos.y + size.y),
            label: "Resize SW",
        },
        Handle {
            id: HandleId::CornerSE,
            pos: pos + size,
            label: "Resize SE",
        },
    ]
}

fn resize_box_corner(
    pos: &mut Vec2,
    size: &mut Vec2,
    corner: HandleId,
    new_pos: Vec2,
    min_dim: f32,
    aspect: Option<f32>,
) {
    let (anchor, sx, sy) = match corner {
        HandleId::CornerSE => (*pos, 1.0_f32, 1.0_f32),
        HandleId::CornerNW => (*pos + *size, -1.0, -1.0),
        HandleId::CornerNE => (Vec2::new(pos.x, pos.y + size.y), 1.0, -1.0),
        HandleId::CornerSW => (Vec2::new(pos.x + size.x, pos.y), -1.0, 1.0),
        _ => return,
    };

    let raw_w = ((new_pos.x - anchor.x) * sx).max(min_dim);
    let raw_h = ((new_pos.y - anchor.y) * sy).max(min_dim);

    let (w, h) = if let Some(aspect) = aspect {
        let (mut w, mut h) = if (raw_w / aspect) >= raw_h {
            (raw_w, raw_w / aspect)
        } else {
            (raw_h * aspect, raw_h)
        };
        if w < min_dim {
            w = min_dim;
            h = w / aspect;
        }
        if h < min_dim {
            h = min_dim;
            w = h * aspect;
        }
        (w, h)
    } else {
        (raw_w, raw_h)
    };

    pos.x = if sx > 0.0 { anchor.x } else { anchor.x - w };
    pos.y = if sy > 0.0 { anchor.y } else { anchor.y - h };
    *size = Vec2::new(w, h);
}

/// Returns `(x_dir, y_dir)` unit vectors for a 2D coordinate frame in screen space (Y-up at `angle = 0`).
#[inline]
pub fn coord_axes_dirs(angle_rad: f32) -> (Vec2, Vec2) {
    let x_dir = Vec2::new(1.0, 0.0).rotate(angle_rad);
    let y_dir = Vec2::new(0.0, -1.0).rotate(angle_rad);
    (x_dir, y_dir)
}

/// Returns the unit direction vector for the 3rd (Z) axis of a coordinate system.
#[inline]
pub fn coord_z_dir(z_angle_rad: f32) -> Vec2 {
    Vec2::new(z_angle_rad.cos(), z_angle_rad.sin())
}

fn coord_system_bounding_box(cs: &CoordSystemElement) -> Rect {
    let (x_dir, y_dir) = coord_axes_dirs(cs.angle_rad);
    let x_tip = cs.origin + x_dir * cs.x_len;
    let y_tip = cs.origin + y_dir * cs.y_len;
    let pad = (cs.stroke.width * 0.5)
        .max(cs.head_size)
        .max(cs.font_size);
    let mut rect = Rect::from_points(cs.origin, x_tip).union(&Rect::from_points(cs.origin, y_tip));
    if cs.show_z {
        let z_tip = cs.origin + coord_z_dir(cs.z_angle_rad) * cs.z_len;
        rect = rect.union(&Rect::from_points(cs.origin, z_tip));
    }
    rect.expand(pad)
}

fn hit_test_coord_system(cs: &CoordSystemElement, pt: Vec2, tol: f32) -> bool {
    let (x_dir, y_dir) = coord_axes_dirs(cs.angle_rad);
    let x_tip = cs.origin + x_dir * cs.x_len;
    let y_tip = cs.origin + y_dir * cs.y_len;
    let threshold = tol + cs.stroke.width * 0.5;
    if dist_point_to_segment(pt, cs.origin, x_tip) <= threshold
        || dist_point_to_segment(pt, cs.origin, y_tip) <= threshold
        || pt.distance(cs.origin) <= tol + cs.head_size * 0.5
    {
        return true;
    }
    if cs.show_z {
        let z_tip = cs.origin + coord_z_dir(cs.z_angle_rad) * cs.z_len;
        if dist_point_to_segment(pt, cs.origin, z_tip) <= threshold {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_canvas_bounds_updates_when_elements_move() {
        let mut scene = Scene::new();
        scene.canvas_padding = 10.0;

        // Empty scene falls back to default 800x600.
        let empty = scene.auto_canvas_bounds();
        assert_eq!(empty.min, Vec2::ZERO);
        assert_eq!(empty.max, Vec2::new(800.0, 600.0));

        let id = scene.add_element(
            "Line 1",
            ElementKind::Line(LineElement {
                start: Vec2::new(100.0, 100.0),
                end: Vec2::new(200.0, 150.0),
                stroke: StrokeStyle {
                    color: Color::BLACK,
                    width: 2.0,
                    line_style: LineStyle::Solid,
                },
            }),
        );

        let b1 = scene.auto_canvas_bounds();
        assert_eq!(b1.min, Vec2::new(89.0, 89.0));
        assert_eq!(b1.max, Vec2::new(211.0, 161.0));

        // Expand by moving element further out.
        scene
            .find_element_mut(id)
            .unwrap()
            .translate(Vec2::new(300.0, 200.0));
        let b2 = scene.auto_canvas_bounds();
        assert_eq!(b2.min, Vec2::new(389.0, 289.0));
        assert_eq!(b2.max, Vec2::new(511.0, 361.0));

        // Shrink back when moved near origin.
        scene
            .find_element_mut(id)
            .unwrap()
            .translate(Vec2::new(-350.0, -250.0));
        let b3 = scene.auto_canvas_bounds();
        assert_eq!(b3.min, Vec2::new(39.0, 39.0));
        assert_eq!(b3.max, Vec2::new(161.0, 111.0));
    }

    #[test]
    fn hit_test_topmost_respects_layer_order_visibility_and_lock() {
        let mut scene = Scene::new();
        let bottom_layer = scene.active_layer_id;
        let bottom_id = scene.add_element(
            "Bottom Rect",
            ElementKind::SnipImage(SnipImageElement {
                pos: Vec2::new(0.0, 0.0),
                size: Vec2::new(100.0, 100.0),
                width_px: 100,
                height_px: 100,
                rgba: Arc::new(Vec::new()),
                opacity: 1.0,
                lock_aspect: true,
            }),
        );

        let top_layer = scene.add_layer("Top Layer");
        let top_id = scene.add_element(
            "Top Rect",
            ElementKind::SnipImage(SnipImageElement {
                pos: Vec2::new(20.0, 20.0),
                size: Vec2::new(80.0, 80.0),
                width_px: 80,
                height_px: 80,
                rgba: Arc::new(Vec::new()),
                opacity: 1.0,
                lock_aspect: true,
            }),
        );

        let pt = Vec2::new(50.0, 50.0);
        // Top layer wins initially.
        assert_eq!(scene.hit_test_topmost(pt, 2.0), Some((top_layer, top_id)));

        // Lock top layer -> falls through to bottom layer.
        scene.layers.iter_mut().find(|l| l.id == top_layer).unwrap().locked = true;
        assert_eq!(scene.hit_test_topmost(pt, 2.0), Some((bottom_layer, bottom_id)));

        // Unlock top layer, hide top element -> falls through to bottom layer.
        scene.layers.iter_mut().find(|l| l.id == top_layer).unwrap().locked = false;
        scene.find_element_mut(top_id).unwrap().visible = false;
        assert_eq!(scene.hit_test_topmost(pt, 2.0), Some((bottom_layer, bottom_id)));

        // Hide bottom layer -> nothing hit.
        scene.layers.iter_mut().find(|l| l.id == bottom_layer).unwrap().visible = false;
        assert_eq!(scene.hit_test_topmost(pt, 2.0), None);
    }

    #[test]
    fn handles_and_move_handle_for_vector_elements() {
        // Arrow
        let mut arrow = Element {
            id: 1,
            name: "Arrow".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Arrow(ArrowElement {
                start: Vec2::new(0.0, 0.0),
                end: Vec2::new(100.0, 0.0),
                control: None,
                stroke: StrokeStyle::default(),
                start_head: ArrowHeadStyle::None,
                end_head: ArrowHeadStyle::TriangleFilled,
                head_size: 10.0,
            }),
        };
        assert_eq!(arrow.handles().len(), 3);
        arrow.move_handle(HandleId::Control1, Vec2::new(50.0, -40.0));
        arrow.move_handle(HandleId::End, Vec2::new(120.0, 10.0));
        if let ElementKind::Arrow(a) = &arrow.kind {
            assert_eq!(a.control, Some(Vec2::new(50.0, -40.0)));
            assert_eq!(a.end, Vec2::new(120.0, 10.0));
        } else {
            panic!("expected Arrow");
        }

        // Curve
        let mut curve = Element {
            id: 2,
            name: "Curve".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Curve(CurveElement {
                start: Vec2::new(0.0, 0.0),
                ctrl1: Vec2::new(30.0, -50.0),
                ctrl2: Vec2::new(70.0, 50.0),
                end: Vec2::new(100.0, 0.0),
                stroke: StrokeStyle::default(),
            }),
        };
        assert_eq!(curve.handles().len(), 4);
        curve.move_handle(HandleId::Control2, Vec2::new(80.0, 60.0));
        if let ElementKind::Curve(c) = &curve.kind {
            assert_eq!(c.ctrl2, Vec2::new(80.0, 60.0));
        } else {
            panic!("expected Curve");
        }

        // Ellipse
        let mut ellipse = Element {
            id: 3,
            name: "Ellipse".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Ellipse(EllipseElement {
                center: Vec2::new(50.0, 50.0),
                radii: Vec2::new(30.0, 20.0),
                stroke: StrokeStyle::default(),
                fill: None,
            }),
        };
        assert_eq!(ellipse.handles().len(), 3);
        ellipse.move_handle(HandleId::RadiusX, Vec2::new(100.0, 50.0));
        ellipse.move_handle(HandleId::RadiusY, Vec2::new(50.0, 85.0));
        if let ElementKind::Ellipse(e) = &ellipse.kind {
            assert!((e.radii.x - 50.0).abs() < 1e-4);
            assert!((e.radii.y - 35.0).abs() < 1e-4);
        } else {
            panic!("expected Ellipse");
        }

        // Dimension
        let mut dim = Element {
            id: 4,
            name: "Dim".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Dimension(DimensionElement {
                mode: DimensionMode::Diameter,
                p1: Vec2::new(10.0, 20.0),
                p2: Vec2::new(50.0, 20.0),
                offset: 15.0,
                label: String::new(),
                auto_measure: true,
                stroke: StrokeStyle::default(),
                head_style: ArrowHeadStyle::TriangleFilled,
                head_size: 8.0,
                font_size: 14.0,
                text_color: Color::BLACK,
            }),
        };
        assert_eq!(dim.dimension_display_label(), "Ø 40.0 px");
        dim.move_handle(HandleId::P2, Vec2::new(52.3, 20.0));
        assert_eq!(dim.dimension_display_label(), "Ø 42.3 px");
        dim.move_handle(HandleId::DimOffset, Vec2::new(31.15, 45.0));
        if let ElementKind::Dimension(d) = &dim.kind {
            assert!((d.offset - 25.0).abs() < 1e-4);
        } else {
            panic!("expected Dimension");
        }

        // CoordSystem
        let mut cs = Element {
            id: 5,
            name: "Coords".into(),
            visible: true,
            locked: false,
            kind: ElementKind::CoordSystem(CoordSystemElement {
                origin: Vec2::new(100.0, 100.0),
                angle_rad: 0.0,
                x_len: 80.0,
                y_len: 80.0,
                x_label: "x".into(),
                y_label: "y".into(),
                origin_label: "O".into(),
                stroke: StrokeStyle::default(),
                head_style: ArrowHeadStyle::TriangleFilled,
                head_size: 8.0,
                font_size: 14.0,
                show_grid_ticks: true,
                show_z: false,
                z_angle_rad: 135.0_f32.to_radians(),
                z_len: 90.0,
                z_label: "Z".into(),
            }),
        };
        assert_eq!(cs.handles().len(), 4);
        cs.move_handle(HandleId::AxisX, Vec2::new(100.0, 200.0));
        cs.move_handle(HandleId::AxisY, Vec2::new(220.0, 100.0));
        if let ElementKind::CoordSystem(c) = &cs.kind {
            assert!((c.angle_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-4);
            assert!((c.x_len - 100.0).abs() < 1e-4);
            assert!((c.y_len - 120.0).abs() < 1e-4);
        } else {
            panic!("expected CoordSystem");
        }
    }

    #[test]
    fn min_feature_size_reports_expected_values() {
        let snip = Element {
            id: 1,
            name: "Snip".into(),
            visible: true,
            locked: false,
            kind: ElementKind::SnipImage(SnipImageElement {
                pos: Vec2::ZERO,
                size: Vec2::new(100.0, 50.0),
                width_px: 100,
                height_px: 50,
                rgba: Arc::new(Vec::new()),
                opacity: 1.0,
                lock_aspect: true,
            }),
        };
        assert_eq!(snip.min_feature_size(), None);

        let thin_line = Element {
            id: 2,
            name: "Thin Line".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Line(LineElement {
                start: Vec2::ZERO,
                end: Vec2::new(100.0, 0.0),
                stroke: StrokeStyle {
                    color: Color::BLACK,
                    width: 0.75,
                    line_style: LineStyle::Solid,
                },
            }),
        };
        assert_eq!(thin_line.min_feature_size(), Some(0.75));

        let small_text = Element {
            id: 3,
            name: "Small Text".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Text(TextElement {
                pos: Vec2::ZERO,
                text: "A".into(),
                font_size: 8.0,
                color: Color::BLACK,
                bg_color: None,
                padding: 2.0,
            }),
        };
        assert_eq!(small_text.min_feature_size(), Some(4.0));
    }

    #[test]
    fn snip_four_corner_resizing_respects_aspect_lock_and_free_mode() {
        let mut snip = Element {
            id: 10,
            name: "Snip".into(),
            visible: true,
            locked: false,
            kind: ElementKind::SnipImage(SnipImageElement {
                pos: Vec2::new(100.0, 100.0),
                size: Vec2::new(200.0, 100.0),
                width_px: 200,
                height_px: 100,
                rgba: Arc::new(Vec::new()),
                opacity: 1.0,
                lock_aspect: true,
            }),
        };

        assert_eq!(snip.handles().len(), 4);

        // Resize SE with aspect locked (2:1): anchor stays at (100, 100).
        snip.move_handle(HandleId::CornerSE, Vec2::new(400.0, 200.0));
        if let ElementKind::SnipImage(s) = &snip.kind {
            assert_eq!(s.pos, Vec2::new(100.0, 100.0));
            assert!((s.size.x - 300.0).abs() < 1e-3);
            assert!((s.size.y - 150.0).abs() < 1e-3);
        } else {
            panic!("expected SnipImage");
        }

        // Resize NW with aspect locked: anchor stays at SE (400, 250).
        snip.move_handle(HandleId::CornerNW, Vec2::new(200.0, 150.0));
        if let ElementKind::SnipImage(s) = &snip.kind {
            assert!((s.pos.x + s.size.x - 400.0).abs() < 1e-3);
            assert!((s.pos.y + s.size.y - 250.0).abs() < 1e-3);
            assert!((s.size.x / s.size.y - 2.0).abs() < 1e-3);
        } else {
            panic!("expected SnipImage");
        }

        // Unlock aspect and resize NE + SW freely, clamping to minimum 16x16.
        if let ElementKind::SnipImage(s) = &mut snip.kind {
            s.lock_aspect = false;
            s.pos = Vec2::new(100.0, 100.0);
            s.size = Vec2::new(200.0, 100.0);
        }
        snip.move_handle(HandleId::CornerNE, Vec2::new(350.0, 50.0));
        if let ElementKind::SnipImage(s) = &snip.kind {
            // SW corner (100, 200) stays fixed.
            assert_eq!(s.pos, Vec2::new(100.0, 50.0));
            assert_eq!(s.size, Vec2::new(250.0, 150.0));
        }
        snip.move_handle(HandleId::CornerSW, Vec2::new(345.0, 55.0));
        if let ElementKind::SnipImage(s) = &snip.kind {
            // Clamped to min 16x16 with NE (350, 50) fixed.
            assert_eq!(s.size, Vec2::new(16.0, 16.0));
            assert_eq!(s.pos, Vec2::new(334.0, 50.0));
        }
    }

    #[test]
    fn coord_system_third_axis_z_handle_and_triad_rotation() {
        let z0 = 135.0_f32.to_radians();
        let mut cs = Element {
            id: 11,
            name: "3D Coords".into(),
            visible: true,
            locked: false,
            kind: ElementKind::CoordSystem(CoordSystemElement {
                origin: Vec2::new(100.0, 100.0),
                angle_rad: 0.0,
                x_len: 80.0,
                y_len: 80.0,
                x_label: "X".into(),
                y_label: "Y".into(),
                origin_label: "O".into(),
                stroke: StrokeStyle::default(),
                head_style: ArrowHeadStyle::TriangleFilled,
                head_size: 10.0,
                font_size: 14.0,
                show_grid_ticks: false,
                show_z: true,
                z_angle_rad: z0,
                z_len: 90.0,
                z_label: "Z".into(),
            }),
        };

        let handles = cs.handles();
        assert_eq!(handles.len(), 5);
        assert!(handles.iter().any(|h| h.id == HandleId::AxisZ));

        // Drag Z handle straight down by 60 px (clamped >= 20, sets angle to +PI/2).
        cs.move_handle(HandleId::AxisZ, Vec2::new(100.0, 160.0));
        if let ElementKind::CoordSystem(c) = &cs.kind {
            assert!((c.z_len - 60.0).abs() < 1e-3);
            assert!((c.z_angle_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        } else {
            panic!("expected CoordSystem");
        }

        // Rotating via HandleId::Rotate rotates both angle_rad and z_angle_rad together.
        // Placing Rotate handle at (140, 140) sets angle_rad = PI/4 + PI/4 = PI/2.
        cs.move_handle(HandleId::Rotate, Vec2::new(140.0, 140.0));
        if let ElementKind::CoordSystem(c) = &cs.kind {
            assert!((c.angle_rad - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
            assert!((c.z_angle_rad - std::f32::consts::PI).abs() < 1e-3);
        } else {
            panic!("expected CoordSystem");
        }
    }

    #[test]
    fn move_layer_to_reorders_layers_and_clamps_index() {
        let mut scene = Scene::new();
        let l1 = scene.active_layer_id;
        let l2 = scene.add_layer("Layer 2");
        let l3 = scene.add_layer("Layer 3");
        assert_eq!(
            scene.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![l1, l2, l3]
        );

        assert!(scene.move_layer_to(l3, 0));
        assert_eq!(
            scene.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![l3, l1, l2]
        );

        // Same index returns false.
        assert!(!scene.move_layer_to(l3, 0));
        // Unknown layer returns false.
        assert!(!scene.move_layer_to(999, 1));
        // Out-of-bounds target index clamps to top.
        assert!(scene.move_layer_to(l3, 99));
        assert_eq!(
            scene.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
            vec![l1, l2, l3]
        );
    }

    #[test]
    fn move_element_to_layer_transfers_element_safely() {
        let mut scene = Scene::new();
        let l1 = scene.active_layer_id;
        let el_id = scene.add_element(
            "Line",
            ElementKind::Line(LineElement {
                start: Vec2::ZERO,
                end: Vec2::new(10.0, 10.0),
                stroke: StrokeStyle::default(),
            }),
        );
        let l2 = scene.add_layer("Layer 2");

        // Moving to same layer or missing layer returns false without deleting element.
        assert!(!scene.move_element_to_layer(el_id, l1));
        assert!(!scene.move_element_to_layer(el_id, 999));
        assert!(scene.find_element(el_id).is_some());

        // Move from l1 -> l2.
        assert!(scene.move_element_to_layer(el_id, l2));
        assert!(scene.layers[0].elements.is_empty());
        assert_eq!(scene.layers[1].elements.len(), 1);
        assert_eq!(scene.layers[1].elements[0].id, el_id);
    }

    #[test]
    fn rect_element_hit_test_and_four_corner_resizing() {
        let mut rect = Element {
            id: 20,
            name: "Rect".into(),
            visible: true,
            locked: false,
            kind: ElementKind::Rect(RectElement {
                pos: Vec2::new(10.0, 20.0),
                size: Vec2::new(100.0, 60.0),
                corner_radius: 4.0,
                stroke: StrokeStyle {
                    color: Color::RED,
                    width: 2.0,
                    line_style: LineStyle::Solid,
                },
                fill: None,
            }),
        };

        // Outline only: center does NOT hit, edge hits, outside misses.
        assert!(!rect.hit_test(Vec2::new(60.0, 50.0), 2.0));
        assert!(rect.hit_test(Vec2::new(10.0, 50.0), 2.0));
        assert!(rect.hit_test(Vec2::new(60.0, 80.0), 2.0));
        assert!(!rect.hit_test(Vec2::new(200.0, 200.0), 2.0));

        // Filled: center hits!
        if let ElementKind::Rect(r) = &mut rect.kind {
            r.fill = Some(Color::BLUE);
        }
        assert!(rect.hit_test(Vec2::new(60.0, 50.0), 2.0));

        // 4 handles and resizing from each corner.
        assert_eq!(rect.handles().len(), 4);
        rect.move_handle(HandleId::CornerSE, Vec2::new(130.0, 100.0));
        if let ElementKind::Rect(r) = &rect.kind {
            assert_eq!(r.pos, Vec2::new(10.0, 20.0));
            assert_eq!(r.size, Vec2::new(120.0, 80.0));
        }

        // Resize NW: SE (130, 100) stays anchored.
        rect.move_handle(HandleId::CornerNW, Vec2::new(30.0, 40.0));
        if let ElementKind::Rect(r) = &rect.kind {
            assert_eq!(r.pos, Vec2::new(30.0, 40.0));
            assert_eq!(r.size, Vec2::new(100.0, 60.0));
        }

        // Resize NE and clamp to min 4.0 px when pulled past SW.
        rect.move_handle(HandleId::CornerNE, Vec2::new(10.0, 120.0));
        if let ElementKind::Rect(r) = &rect.kind {
            // SW was (30, 100) -> clamped size (4, 4), pos = (30, 96).
            assert_eq!(r.size, Vec2::new(4.0, 4.0));
            assert_eq!(r.pos, Vec2::new(30.0, 96.0));
        }
    }

    #[test]
    fn labeled_arrow_handles_hit_test_and_square_trim() {
        assert!((arrowhead_trim(ArrowHeadStyle::Square, 10.0) - 4.0).abs() < 1e-4);

        let mut la = Element {
            id: 30,
            name: "Labeled Arrow".into(),
            visible: true,
            locked: false,
            kind: ElementKind::LabeledArrow(LabeledArrowElement {
                target: Vec2::new(10.0, 20.0),
                label_pos: Vec2::new(110.0, 20.0),
                text: "Callout".into(),
                stroke: StrokeStyle::default(),
                head_style: ArrowHeadStyle::Square,
                head_size: 10.0,
                font_size: 16.0,
                text_color: Color::BLACK,
                bg_color: Some(Color::WHITE),
                padding: 4.0,
            }),
        };

        let handles = la.handles();
        assert_eq!(handles.len(), 2);
        assert_eq!(handles[0].id, HandleId::Start);
        assert_eq!(handles[0].pos, Vec2::new(10.0, 20.0));
        assert_eq!(handles[1].id, HandleId::End);
        assert_eq!(handles[1].pos, Vec2::new(110.0, 20.0));

        // Hits shaft midpoint and label box, misses far away.
        assert!(la.hit_test(Vec2::new(60.0, 20.0), 2.0));
        assert!(la.hit_test(Vec2::new(115.0, 22.0), 1.0));
        assert!(!la.hit_test(Vec2::new(60.0, 80.0), 2.0));

        // Move handles.
        la.move_handle(HandleId::Start, Vec2::new(30.0, 40.0));
        la.move_handle(HandleId::End, Vec2::new(150.0, 80.0));
        if let ElementKind::LabeledArrow(inner) = &la.kind {
            assert_eq!(inner.target, Vec2::new(30.0, 40.0));
            assert_eq!(inner.label_pos, Vec2::new(150.0, 80.0));
        } else {
            panic!("expected LabeledArrow");
        }
    }
}
