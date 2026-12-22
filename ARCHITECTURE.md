# Architecture & Technical Notes

This document explains how the WebGL2 renderer, spring physics, `@zerowing/liquid-glass` UI bridge, mobile 3D helical spiral, and Rust HTTP Range media backend fit together.

## 1. Two-Chapter Spatial Pipeline (`Overview` -> `Films`)

1. **Lower Chapter — WebGL2 Exhibition Stage (`src/renderer.rs`, `src/shaders.rs`, `src/lib.rs`)**:
   - **Multi-pass Offscreen Refraction**: Every frame renders the 4-pole artwork-synced background gradient and floor surface (`BG_FRAG`), perspective floor drop shadows (`FLOOR_SHADOW_FRAG`), back-to-front per-card drop shadows (`SHADOW_FRAG`), and optical glass plates (`CARD_FRAG`) into `fbo_accum`, blitting `fbo_snapshot` at half resolution for refraction beneath foreground glass panes.
   - **Crystal-Clear Transmission**: Glass clarity stays high (`0.76` in cascade to `0.99` in Inspect) with sharp grazing highlights (`spec`, `rim_sheen`, `edge_stroke`) and chromatic dispersion along signed-distance superellipse bevel normals (`sd_round_box`, `sd_grad`), avoiding hazy milky blurs.
   - **Runtime Color Extraction (`extract_image_palette`)**: On image load, a `16x16` offscreen `<canvas>` samples decoded artwork pixels into balanced primary/secondary ambient colors with chroma boosting and an achromatic guard so near-black plates (`plate-04.jpg`, `plate-05.jpg`) do not tint cool blue.
   - **Grounded Floor Shadows (`floor_y`)**: Each plate projects an oval penumbra and colored caustic band onto the studio floor plane (`floor_y = -1.66` desktop, `-1.78` mobile) scaled by vertical elevation above the floor.

2. **Responsive Gallery Geometries (`compute_card_targets` in `src/lib.rs`)**:
   - **Laptop / Desktop (`width >= 760px`)**: Isometric-inspired diagonal glass cascade (`scale_w = 2.38`, `rot_y = -0.45`).
   - **Mobile (`width < 760px`)**: 3D helical spiral ribbon (`theta = rel * 1.18`, `radius_x = 0.96`, `radius_z = 1.24`, `pitch_y = 0.68`, `curve = 0.72`). Cards bend around the X axis in `CARD_VERT` (`bend = u_curve * (0.10 - a_pos.x * a_pos.x)`) across a `14x1` subdivided column VAO (`build_ribbon_vao`), while flat floor shadows, desktop cards, Index tiles, and Inspect plates use the `4`-vertex `quad_vao` fast path.
   - **Inspect (`expanded_card`) & Index (`ViewMode::Index`)**: Springs flatten `curve.target` back to `0.0` cleanly. Index mode uses `max_scroll_for_mode()` clamping so cards stay within the visible viewport on both 4-column desktop and 2-column mobile grids.

3. **Interruptible Physics & Input (`src/physics.rs`, `src/lib.rs`)**:
   - All pose, opacity, zoom, inspect tilt, and chapter-transition variables use 4-substep springs (`Spring::step`, clamped `dt <= 0.040s`) operating directly on live `value` + `velocity` so every interaction reverses cleanly mid-flight.
   - Wheel events normalize `deltaMode` (`PIXEL`, `LINE * 24`, `PAGE * 360`). Touch drags compute inertia velocity on `pointerup` with nearest-plate detent snapping in mobile spiral Overview.
   - Scrolling past the final plate (`end_overscroll >= 0.14`) slides `stills-viewport` upward (`cinema_mix`) and transitions smoothly into `#cinema-stage`. Accumulated upward trackpad ticks (`films_exit_pull`) or a downward touch swipe (`> 64px` on mobile `#cinema-stage`, with elastic `cinema_pull_spring` preview under `64px`) returns smoothly to the end of the Stills stack.

4. **Hybrid WebGL `<liquid-glass>` HUD (`src/liquid_ui.rs`, `index.html`)**:
   - UI capsules (`#main-header`, `#main-mode-switch`, `#stills-filters`, `#inspect-card`, `.studio-sheet__panel`, cinema pills) are hosted inside `<liquid-glass id="app-glass">`.
   - `sync_active_glass_panes()` dynamically toggles the `glass` attribute strictly on visible chrome so simultaneous glass panes remain under `@zerowing/liquid-glass`'s 16-pane shader budget.
   - In Stills mode, `push_backdrop_to_zerowing()` passes the live `#liquid-stage` WebGL canvas as source texture. Once scrolled cleanly into Cinema (`cinema_mix >= 0.50`), it switches to a palette-cached `#lg-backdrop-canvas` (`data-cache-key`) to avoid expensive per-frame WebGL-to-2D readbacks while playing video.

5. **WebGL Fallback (`src/fallback_3d.rs`)**:
   - Handles `webglcontextlost` / `webglcontextrestored` events and software-restricted environments by rendering CSS 3D cards inside `#fallback-stage`.

## 2. Rust Media Server & Streaming (`server/src/main.rs`, `src/video_stage.rs`)

- **Auto-Discovery (`GET /api/videos`)**: Scans `public/videos/` and `dist/videos/` paired with optional metadata from `manifest.json`, grouping `-landscape-4k`, `-landscape-hd`, `-portrait-4k`, `-portrait-hd`, and poster files by film slug.
- **RFC 9110 Byte-Range Streaming**: Parses `Range: bytes=start-end` headers (`GET` and `HEAD`), returning `HTTP 206 Partial Content` (`Accept-Ranges: bytes`, `Content-Range`, `Access-Control-Allow-Origin: *`) for instant seeking and iOS/macOS Safari inline playback (`playsinline`, `webkit-playsinline="true"`).
- **Adaptive Frontend Selection (`resolve_optimal_stream`)**: Chooses `16:9` Landscape on desktop/landscape windows vs `9:16` Portrait under `768px` (or portrait aspect `< 0.95`), and selects `4K` vs `1080p HD` based on `QualityPref`, DPR-scaled pixels, and `navigator.connection` (`saveData` / `effectiveType`).
