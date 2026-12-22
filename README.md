# Bhraman — Personal 3D Liquid Glass Vlog & Visual Archive

**Bhraman** is a private, full-stack **Rust** (WebAssembly + WebGL2 + standalone HTTP/1.1 Range server) personal vlog and visual essay platform—built for special ones, free from social algorithms, ads, and tracking.

## Features

- **Pure-Rust WebGL2 Optical Glass Engine (`src/`)**: Multi-pass offscreen refraction, analytical superellipse bevel catchlights, subtle chromatic dispersion, and grounded studio floor shadows.
- **Responsive 3D Layouts**:
  - **Desktop (`>= 760px`)**: Diagonal spatial cascade (`OVERVIEW`), 4-column architectural `INDEX`, and full-bleed `VIDEOS` player.
  - **Mobile (`< 760px`)**: Touch-driven 3D helical spiral ribbon, 2-column `INDEX`, and portrait-aware `VIDEOS`.
- **4K / 1080p HD / SD Adaptive Video Player + Fullscreen Controls**:
  - Defaults to **4K**, with timeline scrubbing, mute/unmute + **volume slider**, and a Liquid Glass **Settings** quality menu inside fullscreen.
  - Video description, upload date/time, and YouTube-style comments directly below each video.
- **Supabase Auth (Google + Email) & Anonymous Public Handles**:
  - Visitors sign in via Google OAuth or Email Link and receive an auto-assigned anonymous `@handle` so other viewers never see personal details.
  - Includes a **User Profile** view and opt-in **New Vlog Browser Notifications**.
- **About & 3D Creator Showcase**:
  - Editorial story and interactive 3D optical glass portraits for **Divyadeep Mishra**, **Sahil Kumar**, and **Aniket Gupta**.
- **Creator-Only Dashboard (`/dashboard`)**:
  - Protected by `CREATOR_KEY` to publish vlogs (from local files or Hugging Face / R2 URLs), manage/delete videos, and moderate all comments.

## Project Structure

```text
.
├── Dockerfile                 # Multi-stage Rust + Trunk container build
├── Trunk.toml                 # Trunk WASM build configuration
├── index.html                 # App shell & Liquid Glass HUD
├── public/
│   ├── artworks/              # Vlog cover art & Coming Soon cards
│   ├── dashboard.html         # Creator-only dashboard (/dashboard)
│   ├── developers/            # Team portraits for About 3D showcase
│   ├── fonts/                 # Self-hosted Hanken Grotesk & Fragment Mono
│   └── videos/                # Video manifest.json & local streams
├── server/
│   ├── Cargo.toml             # Zero-dependency Rust HTTP/1.1 Range & API server
│   └── src/main.rs
└── src/                       # Rust WASM WebGL2 frontend
```

## Local Setup

1. **Install prerequisites:**
   - Rust (`wasm32-unknown-unknown` target) + `trunk`
   - Node.js & npm (`npm install` for `@zerowing/liquid-glass`)

2. **Configure `.env`:**
   ```env
   SUPABASE_URL=https://your-project.supabase.co
   SUPABASE_ANON_KEY=your_publishable_key
   SUPABASE_SERVICE_ROLE_KEY=your_secret_key
   CREATOR_KEY=your_dashboard_password
   ```

3. **Build & Run:**
   ```bash
   npm install
   trunk build --release
   cargo run --manifest-path server/Cargo.toml --release
   ```
   - App: `http://localhost:4173/`
   - Creator Dashboard: `http://localhost:4173/dashboard`

## Deployment

Deploy directly with the included [`Dockerfile`](Dockerfile) on **Render**, **Fly.io**, or **Railway**:
- Set `SUPABASE_URL`, `SUPABASE_ANON_KEY`, `SUPABASE_SERVICE_ROLE_KEY`, and `CREATOR_KEY` as environment variables.
- Add your live `https://...` URL to **Supabase → Authentication → URL Configuration** (`Site URL` and `Redirect URLs`).
