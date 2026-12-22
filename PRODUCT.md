# Galerie Nord — Optical Liquid Glass 3D Exhibition & 4K Motion Archive (Full-Stack Rust)

## Architecture
- **Frontend (`src/` -> Rust WebAssembly `wasm32-unknown-unknown`):**
  - Multi-pass WebGL2 optical Liquid Glass framebuffer pipeline (`fbo_accum` + half-resolution `fbo_snapshot` via `gl.blitFramebuffer`) with analytical superellipse meniscus normals, Snell refraction, chromatic dispersion, and dynamic specular highlights.
  - Upward spring chapter transition (`cinema_mix`) once scrolling reaches the end of the 12-plate cascade (`Plate 11–12`), sliding cleanly up into the adaptive **4K / HD Motion Archive (`src/video_stage.rs`)** and reversing smoothly back down.
  - Responsive device & Safari engine: Landscape (`16:9`) 4K/HD playback on desktop/laptops, automatic Portrait (`9:16`) switching on phones, bandwidth/DPR auto-selection, `playsinline` + `webkit-playsinline`, safe-area insets, and automatic `webglcontextlost` 3D DOM fallback (`src/fallback_3d.rs`).
- **Backend (`server/src/main.rs` -> `galerie-server.exe`):**
  - Zero-dependency threaded Rust HTTP/1.1 media & static server listening on `0.0.0.0:4173`.
  - Dynamic `GET /api/videos` endpoint auto-scanning `public/videos/` and `dist/videos/` so newly posted videos appear live without re-compiling WASM.
  - RFC 9110 `HTTP 206 Partial Content` byte-range streaming (`Accept-Ranges: bytes`, `Content-Range`, `HEAD` & `GET`) for instant seeking and hardware-accelerated H.264 `+faststart` Safari/iOS/macOS playback.
