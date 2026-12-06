use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::model::Scene;

/// Current `.callout` file schema version.
pub const CANVAS_FILE_VERSION: u32 = 1;

/// Serializable `.callout` project file wrapper.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanvasFile {
    pub version: u32,
    pub scene: Scene,
}

/// Saves `scene` as a versioned JSON `.callout` file at `path`.
pub fn save_canvas_file(scene: &Scene, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| {
                format!(
                    "Failed to create directory '{}': {e}",
                    parent.display()
                )
            })?;
        }
    }
    let file = CanvasFile {
        version: CANVAS_FILE_VERSION,
        scene: scene.clone(),
    };
    let json = serde_json::to_string_pretty(&file)
        .map_err(|e| format!("Failed to serialize canvas file: {e}"))?;
    std::fs::write(path, json)
        .map_err(|e| format!("Failed to write '{}': {e}", path.display()))?;
    Ok(())
}

/// Loads a `.callout` file from `path`, validating the schema version and layer invariants.
pub fn load_canvas_file(path: &Path) -> Result<Scene, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
    let file: CanvasFile = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse '{}': {e}", path.display()))?;
    if file.version != CANVAS_FILE_VERSION {
        return Err(format!(
            "Unsupported .callout file version {} (expected {})",
            file.version, CANVAS_FILE_VERSION
        ));
    }
    if file.scene.layers.is_empty() {
        return Err("Canvas file contains no layers".to_string());
    }
    Ok(file.scene)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::model::{
        ArrowElement, ArrowHeadStyle, Color, CoordSystemElement, ElementKind, LineStyle,
        SnipImageElement, StrokeStyle, Vec2,
    };

    #[test]
    fn round_trip_save_and_load_canvas_file_preserves_snip_and_vectors() {
        let mut scene = Scene::new();
        scene.canvas_padding = 32.0;
        scene.background = Some(Color::WHITE);

        // 3x2 RGBA image (24 bytes) + 1x1 (4 bytes) to exercise base64 lengths.
        let rgba_bytes: Vec<u8> = (0..24u8).map(|i| i.wrapping_mul(11)).collect();
        scene.add_element(
            "Snip 3x2",
            ElementKind::SnipImage(SnipImageElement {
                pos: Vec2::new(12.5, 24.0),
                size: Vec2::new(300.0, 200.0),
                width_px: 3,
                height_px: 2,
                rgba: Arc::new(rgba_bytes),
                opacity: 0.85,
                lock_aspect: true,
            }),
        );

        let overlay_layer = scene.add_layer("Annotations");
        scene.add_element(
            "Curved Arrow",
            ElementKind::Arrow(ArrowElement {
                start: Vec2::new(10.0, 20.0),
                end: Vec2::new(180.0, 90.0),
                control: Some(Vec2::new(95.0, -15.0)),
                stroke: StrokeStyle {
                    color: Color::RED,
                    width: 3.0,
                    line_style: LineStyle::DashDot,
                },
                start_head: ArrowHeadStyle::Dot,
                end_head: ArrowHeadStyle::TriangleFilled,
                head_size: 14.0,
            }),
        );
        scene.add_element(
            "3D Axes",
            ElementKind::CoordSystem(CoordSystemElement {
                origin: Vec2::new(150.0, 150.0),
                angle_rad: 0.25,
                x_len: 100.0,
                y_len: 80.0,
                x_label: "X".into(),
                y_label: "Y".into(),
                origin_label: "O".into(),
                stroke: StrokeStyle::default(),
                head_style: ArrowHeadStyle::Vee,
                head_size: 10.0,
                font_size: 16.0,
                show_grid_ticks: true,
                show_z: true,
                z_angle_rad: 2.35,
                z_len: 95.0,
                z_label: "Z".into(),
            }),
        );
        assert_eq!(scene.active_layer_id, overlay_layer);

        let test_path = std::env::temp_dir().join(format!(
            "callout_roundtrip_test_{}.callout",
            std::process::id()
        ));
        save_canvas_file(&scene, &test_path).expect("save .callout");
        let loaded = load_canvas_file(&test_path).expect("load .callout");
        let _ = std::fs::remove_file(&test_path);

        assert_eq!(loaded, scene);
    }
}
