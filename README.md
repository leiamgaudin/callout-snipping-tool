# Callout Snipping Tool

A fast, lightweight, cross-platform (Windows, macOS, Linux) screen snipping and vector annotation tool built in Rust.

Designed as a supercharged alternative to the Windows Snipping Tool and pixel-flattened editors—every annotation stays **fully editable** on a dynamic vector canvas, with built-in tools for engineering callouts, dimensioning, and coordinate systems.

## Planned Features

- **Fully Editable Vector Canvas**: All elements (arrows, lines, curves, ellipses, text, snips) remain selectable, movable, and editable—never flattened or locked in place after deselection.
- **Screen Snipping**: Capture a rectangular region directly from your screen and drop it onto the canvas as an editable layer.
- **Layers**: Organize screenshots, callouts, and annotations across layers.
- **Customizable Shapes & Lines**:
  - Arrows with configurable arrowheads, line styles (solid, dashed, dotted), and thickness.
  - Lines and curves with customizable stroke style and thickness.
  - Ellipse tool with customizable fill, border style, and thickness.
- **Engineering Dimensioning Tool**: CAD-style dimension arrows with movable anchor points for labeling hole diameters, gap widths, and feature measurements.
- **Coordinate System Tool**: Orientable, labelable coordinate axes with arrows and custom axis labels.
- **Auto-Resizing Canvas**: Canvas bounds automatically expand/adjust as you move or add elements.
- **Smart Clipboard PNG Export**: Copies the composition to the clipboard as a PNG with automatic resolution scaling—automatically boosting export DPI when annotations are small relative to the main canvas so details stay sharp.
- **Quick Save**: One-click save to your `Downloads` folder by default, with a dropdown to switch to any custom output folder.

## Tech Stack (Planned)

- **Language**: Rust
- **UI & Canvas**: `eframe` / `egui`
- **2D Vector Rendering & High-DPI Export**: `tiny-skia` / `skia`
- **Cross-Platform Screen Capture**: `xcap`
- **Clipboard & Native Dialogs**: `arboard`, `rfd`

## Status

🚧 **Initial repository setup** — Rust project scaffolding and core architecture coming next.

## License

MIT
