# Galerie Nord — Optical Liquid Glass 3D Exhibition & 4K Motion Archive

A full-stack **Rust** (WebAssembly + WebGL2 + standalone HTTP Range server) interactive 3D exhibition gallery featuring a desktop diagonal glass cascade, a mobile curved 3D helical spiral, ray-traced `@zerowing/liquid-glass` UI chrome, grounded studio floor shadows, and an upward-scroll adaptive **4K / 1080p HD / 9:16 Portrait Motion Archive**.

[**View source on GitHub**](https://github.com/SahilKumar337/galerie-nord-3d) · [**Architecture Notes**](ARCHITECTURE.md) · [**Artwork Provenance**](public/artworks/PROVENANCE.md)

<p align="center">
  <img src="docs/previews/desktop-overview.png" alt="Desktop 3D cascading glass exhibition" width="48%" />
  <img src="docs/previews/desktop-cinema-4k.png" alt="Desktop 4K landscape screening pavilion" width="48%" />
</p>
<p align="center">
  <img src="docs/previews/mobile-spiral.png" alt="Mobile 3D helical spiral with cylindrical curvature" width="28%" />
  <img src="docs/previews/mobile-cinema-portrait.png" alt="Mobile 9:16 portrait motion archive" width="28%" />
</p>

## Key Features

- **Pure-Rust WebGL2 Optical Glass Engine (`src/`)**: Multi-pass offscreen refraction (`fbo_accum` + `fbo_snapshot`), analytical superellipse bevel catchlights, subtle chromatic dispersion, palette-extracted multi-tone studio backdrops (`BG_FRAG`), and elevated perspective floor shadows (`FLOOR_SHADOW_FRAG`).
- **Device-Specific 3D Spatial Layouts**:
  - **Desktop / Laptop (`>= 760px`)**: Diagonal spatial cascade (`Overview`), 4-column flat architectural grid (`Index`), and full-bleed `Inspect` mode with wheel/button zoom (`1.0x–2.4x`) and subtle tilt-to-refract inspection.
  - **Mobile (`< 760px`)**: Touch-driven **3D helical spiral ribbon** with vertex-shader cylindrical curvature (`u_curve`), depth sorting, nearest-card touch detent, 2-column `Index` grid, live plate counter capsule, and portrait-aware `Inspect`.
- **Ray-Traced Liquid Glass UI (`@zerowing/liquid-glass`)**: Single unified crystal-clear light theme layered above the 3D scene via dynamic glass pane budgeting (`src/liquid_ui.rs`) plus `webglcontextlost` CSS 3D fallback (`src/fallback_3d.rs`).
- **Scroll-Up Adaptive 4K / HD Motion Archive (`src/video_stage.rs`)**:
  - Scrolling past Plate `12` smoothly glides upward into `#cinema-stage`.
  - Automatically serves `16:9` UHD/HD streams on desktop and `9:16` Portrait streams on mobile screens, honoring `AUTO | 4K | HD` selection, network conditions (`navigator.connection`), Safari `playsinline`, and subtle wheel/trackpad/touch pull-down exit back to Plates.
- **Zero-Dependency Rust HTTP/1.1 Range Server (`server/src/main.rs`)**:
  - Serves the static `dist/` WASM bundle and live `public/videos/` assets with `HTTP 206 Partial Content` byte-range streaming (`GET` and `HEAD`).
  - Dynamic `GET /api/videos` endpoint auto-discovers newly added `.mp4` / `.mov` / `.webm` files and merges metadata from `public/videos/manifest.json` without recompiling the frontend.

## Architecture & Source Guide

For detailed notes on the multi-pass shader pipeline, cylindrical vertex curvature math, WWDC18-style 4-substep springs, and Safari range streaming, see:

- [`ARCHITECTURE.md`](ARCHITECTURE.md) — Shader passes, spring physics tuning, input normalization, and video streaming details.
- [`DESIGN.md`](DESIGN.md) — Color polarity, contrast floor, and self-hosted typography tokens (`public/fonts/`).
- [`PRODUCT.md`](PRODUCT.md) — Product & full-stack overview.
- [`public/artworks/PROVENANCE.md`](public/artworks/PROVENANCE.md) — Plate-to-image mapping and synthetic exhibition catalog notes.

## Project Structure

```text
.
├── ARCHITECTURE.md               # Deep technical & shader/physics notes
├── Cargo.toml                    # Rust WASM crate & web-sys feature manifest
├── DESIGN.md                     # Visual tokens & self-hosted font spec
├── PRODUCT.md                    # Architectural summary
├── README.md
├── Trunk.toml                    # Trunk build & static copy config
├── index.html                    # App shell hosting <liquid-glass> & HUD
├── package.json                  # @zerowing/liquid-glass dependency
├── public/
│   ├── artworks/                 # Self-hosted 12 exhibition plates + PROVENANCE.md
│   ├── fonts/                    # Self-hosted Hanken Grotesk & Fragment Mono woff2
│   └── videos/                   # 4K / HD Landscape & Portrait MP4s + manifest.json
├── server/
│   ├── Cargo.toml                # Standalone Rust HTTP/1.1 server crate
│   └── src/main.rs               # 0.0.0.0:4173 server, /api/videos & HTTP 206 Range
├── src/
│   ├── catalog.rs                # 12 exhibition works & categories
│   ├── fallback_3d.rs            # Non-WebGL CSS 3D fallback stage
│   ├── lib.rs                    # AppState, spiral/cascade targets, input & DOM sync
│   ├── liquid_ui.rs              # @zerowing/liquid-glass pane budget & backdrop bridge
│   ├── math.rs                   # Vec3, Mat4 transforms & ray-quad picking
│   ├── physics.rs                # 4-substep damped springs
│   ├── renderer.rs               # WebGL2 multi-pass FBO, 14x1 ribbon VAO & palette extractor
│   ├── shaders.rs                # GLSL ES 3.00 shaders (CARD_VERT, CARD_FRAG, BG_FRAG, FLOOR_SHADOW_FRAG)
│   └── video_stage.rs            # Device-aware 4K/HD/Portrait stream resolver & player DOM
└── styles/
    └── gallery.css               # Responsive layout, safe-area insets & reduced-motion CSS
```

## Prerequisites

- **Rust toolchain** with the WebAssembly target:
  ```bash
  rustup target add wasm32-unknown-unknown
  ```
- **Trunk** (WASM bundler):
  ```bash
  cargo install trunk
  ```
- **Node.js & npm** (to fetch `@zerowing/liquid-glass` into `node_modules/`).

## Build & Run Locally

1. Clone this repository:
   ```bash
   git clone https://github.com/SahilKumar337/galerie-nord-3d.git
   cd galerie-nord-3d
   ```

2. Install frontend dependency (`@zerowing/liquid-glass`):
   ```bash
   npm install
   ```
   *(On Windows PowerShell if execution policy blocks `npm`, use `npm.cmd install`.)*

3. Build the Rust WebAssembly bundle into `dist/`:
   ```bash
   trunk build --release
   ```

4. Build and start the Rust HTTP Range media server on port `4173`:
   ```bash
   cargo run --manifest-path server/Cargo.toml --release
   ```

5. Open in your browser:
   - **Desktop / Laptop:** `http://localhost:4173/`
   - **Phone on the same Wi-Fi LAN:** `http://<your-computer-lan-ip>:4173/` (ensure firewall allows inbound TCP port `4173`, and explicitly use `http://` rather than `https://`).

### Environment & Dependencies
- **Bind Address Override:** Set `BIND_ADDR=127.0.0.1:4173` (default `0.0.0.0:4173`).
- **Offline Assets:** All fonts (`public/fonts/`), exhibition artworks (`public/artworks/`), and film streams (`public/videos/`) are self-hosted; no external runtime API keys or CDNs are required.
- **Note on GitHub Pages:** Because video auto-discovery (`GET /api/videos`) and byte-range media streaming run via the Rust HTTP server in `server/src/main.rs`, hosting only static files without a backend will fall back to static entries unless `public/` paths are deployed to a host supporting full static `dist/` + video range requests.

## Design, License & Attribution

- Original Rust WebGL2 implementation built independently for *Galerie Nord*. Desktop/mobile spatial layouts study tactile glass refraction decks and 3D spiral portfolio choreography cleanly from first principles with no affiliation implied.
- Uses [`@zerowing/liquid-glass`](https://github.com/MuhammadaliMS/liquid-glass) (installed via `package.json`) for DOM glass ray-tracing.
- [`package.json`](package.json) declares `"license": "ISC"`; check asset licensing in [`public/artworks/PROVENANCE.md`](public/artworks/PROVENANCE.md) before redistributing media assets.
