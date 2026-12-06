use xcap::Monitor;

/// Raw RGBA8 screenshot buffer captured from one or more displays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapturedScreen {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Captures the entire virtual desktop across all connected monitors into one RGBA8 buffer.
pub fn capture_virtual_screen() -> Result<CapturedScreen, String> {
    let monitors = Monitor::all().map_err(|e| format!("Failed to enumerate monitors: {e}"))?;
    if monitors.is_empty() {
        return Err("No monitors detected".to_string());
    }

    let mut captures = Vec::with_capacity(monitors.len());
    for monitor in &monitors {
        let img = monitor
            .capture_image()
            .map_err(|e| format!("Failed to capture monitor '{}': {e}", monitor.name()))?;
        captures.push((monitor.x(), monitor.y(), img));
    }

    if captures.len() == 1 {
        let (_, _, img) = captures.into_iter().next().expect("checked len == 1");
        return Ok(CapturedScreen {
            width: img.width(),
            height: img.height(),
            rgba: img.into_raw(),
        });
    }

    let min_x = captures.iter().map(|(x, _, _)| *x).min().unwrap_or(0);
    let min_y = captures.iter().map(|(_, y, _)| *y).min().unwrap_or(0);
    let max_x = captures
        .iter()
        .map(|(x, _, img)| *x + img.width() as i32)
        .max()
        .unwrap_or(0);
    let max_y = captures
        .iter()
        .map(|(_, y, img)| *y + img.height() as i32)
        .max()
        .unwrap_or(0);

    let total_w = (max_x - min_x).max(1) as u32;
    let total_h = (max_y - min_y).max(1) as u32;
    let mut canvas = vec![0u8; (total_w as usize) * (total_h as usize) * 4];

    for (mx, my, img) in captures {
        let src_w = img.width() as usize;
        let src_h = img.height() as usize;
        let dst_x = (mx - min_x).max(0) as usize;
        let dst_y = (my - min_y).max(0) as usize;
        let raw = img.as_raw();

        for row in 0..src_h {
            let ty = dst_y + row;
            if ty >= total_h as usize {
                break;
            }
            let copy_cols = src_w.min((total_w as usize).saturating_sub(dst_x));
            let src_start = row * src_w * 4;
            let dst_start = (ty * (total_w as usize) + dst_x) * 4;
            let byte_len = copy_cols * 4;
            canvas[dst_start..dst_start + byte_len]
                .copy_from_slice(&raw[src_start..src_start + byte_len]);
        }
    }

    Ok(CapturedScreen {
        width: total_w,
        height: total_h,
        rgba: canvas,
    })
}

/// Crops an axis-aligned pixel sub-rectangle from a `CapturedScreen`.
/// Returns `None` if the requested region is empty or starts outside the source bounds.
pub fn crop_rgba(
    screen: &CapturedScreen,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> Option<CapturedScreen> {
    if w == 0 || h == 0 || x >= screen.width || y >= screen.height {
        return None;
    }
    let expected_len = (screen.width as usize).checked_mul(screen.height as usize)?.checked_mul(4)?;
    if screen.rgba.len() < expected_len {
        return None;
    }

    let cw = w.min(screen.width - x);
    let ch = h.min(screen.height - y);
    let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];

    for row in 0..ch as usize {
        let src_row = y as usize + row;
        let src_start = (src_row * screen.width as usize + x as usize) * 4;
        let dst_start = row * cw as usize * 4;
        let row_bytes = cw as usize * 4;
        out[dst_start..dst_start + row_bytes]
            .copy_from_slice(&screen.rgba[src_start..src_start + row_bytes]);
    }

    Some(CapturedScreen {
        width: cw,
        height: ch,
        rgba: out,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_rgba_extracts_subrect_and_handles_invalid_bounds() {
        let mut rgba = Vec::with_capacity(4 * 4 * 4);
        for y in 0..4u8 {
            for x in 0..4u8 {
                rgba.extend_from_slice(&[x, y, x + y, 255]);
            }
        }
        let screen = CapturedScreen {
            width: 4,
            height: 4,
            rgba,
        };

        assert_eq!(crop_rgba(&screen, 0, 0, 0, 2), None);
        assert_eq!(crop_rgba(&screen, 4, 0, 1, 1), None);

        let cropped = crop_rgba(&screen, 1, 2, 2, 2).expect("valid crop");
        assert_eq!(cropped.width, 2);
        assert_eq!(cropped.height, 2);
        assert_eq!(
            cropped.rgba,
            vec![
                1, 2, 3, 255, 2, 2, 4, 255, // row y=2, x=1..2
                1, 3, 4, 255, 2, 3, 5, 255, // row y=3, x=1..2
            ]
        );

        // Region extending past right/bottom edge is clamped cleanly.
        let clamped = crop_rgba(&screen, 3, 3, 10, 10).expect("clamped crop");
        assert_eq!(clamped.width, 1);
        assert_eq!(clamped.height, 1);
        assert_eq!(clamped.rgba, vec![3, 3, 6, 255]);
    }
}
