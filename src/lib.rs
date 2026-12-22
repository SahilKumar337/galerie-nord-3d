mod catalog;
mod fallback_3d;
mod liquid_ui;
mod math;
mod physics;
mod renderer;
mod shaders;
mod video_stage;

use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlVideoElement,
    KeyboardEvent, PointerEvent, Response, WheelEvent,
    WebGl2RenderingContext as GL, WebGlContextAttributes, Window,
};

use catalog::{count_in_category, Category, DEVELOPER_TEAM, EXHIBITION_WORKS};
use fallback_3d::{ensure_fallback_cards, sync_fallback_transforms};
use math::{raycast_unit_quad, Mat4, Vec3};
use physics::Spring;
use renderer::{LiquidGlassRenderer, PlateDrawParams, PlateKind};
use video_stage::{swallow_rejection, QualityPref, VideoCatalogState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Overview,
    Index,
    Films,
    About,
}

struct CardMotionState {
    pos_x: Spring,
    pos_y: Spring,
    pos_z: Spring,
    rot_y: Spring,
    rot_x: Spring,
    rot_z: Spring,
    scale_w: Spring,
    scale_h: Spring,
    opacity: Spring,
    hover: Spring,
    expand: Spring,
    curve: Spring,
    current_model: Mat4,
    current_aspect: f32,
}

impl CardMotionState {
    fn new(index: usize) -> Self {
        let work = &EXHIBITION_WORKS[index];
        let rel = index as f32;
        Self {
            pos_x: Spring::new(-1.26 + rel * 0.58, 0.96, 0.40),
            pos_y: Spring::new(-0.44 + rel * 0.22, 0.96, 0.40),
            pos_z: Spring::new(1.65 - rel * 1.06, 0.96, 0.40),
            rot_y: Spring::new(-0.45, 0.96, 0.38),
            rot_x: Spring::new(0.05, 0.96, 0.38),
            rot_z: Spring::new(0.0, 0.96, 0.38),
            scale_w: Spring::new(2.38, 0.96, 0.38),
            scale_h: Spring::new(1.78, 0.96, 0.38),
            opacity: Spring::new(1.0, 0.98, 0.28),
            hover: Spring::new(0.0, 0.95, 0.26),
            expand: Spring::new(0.0, 0.98, 0.36),
            curve: Spring::new(0.0, 0.96, 0.38),
            current_model: Mat4::identity(),
            current_aspect: work.aspect.max(1.25),
        }
    }

    fn new_dev(index: usize) -> Self {
        let dev = &DEVELOPER_TEAM[index];
        let rel = index as f32;
        Self {
            pos_x: Spring::new(0.62 + rel * 0.56, 0.96, 0.40),
            pos_y: Spring::new(-0.22 + rel * 0.24, 0.96, 0.40),
            pos_z: Spring::new(1.35 - rel * 0.72, 0.96, 0.40),
            rot_y: Spring::new(-0.34, 0.96, 0.38),
            rot_x: Spring::new(0.04, 0.96, 0.38),
            rot_z: Spring::new(0.0, 0.96, 0.38),
            scale_w: Spring::new(1.56, 0.96, 0.38),
            scale_h: Spring::new(1.95, 0.96, 0.38),
            opacity: Spring::new(0.0, 0.98, 0.28),
            hover: Spring::new(0.0, 0.95, 0.26),
            expand: Spring::new(0.0, 0.98, 0.36),
            curve: Spring::new(0.0, 0.96, 0.38),
            current_model: Mat4::identity(),
            current_aspect: dev.aspect,
        }
    }
}

struct AppState {
    window: Window,
    document: Document,
    canvas: HtmlCanvasElement,
    renderer: Option<LiquidGlassRenderer>,
    using_fallback_3d: bool,

    width: f32,
    height: f32,
    dpr: f32,
    reduced_motion: bool,
    view_mode: ViewMode,
    previous_stills_mode: ViewMode,
    active_category: Category,

    scroll_spring: Spring,
    end_overscroll: f32,
    films_exit_pull: f32,
    index_mix: Spring,
    cinema_mix: Spring,
    about_mix: Spring,
    expand_mix: Spring,
    zoom_spring: Spring,
    inspect_yaw: Spring,
    inspect_pitch: Spring,

    smooth_ptr_x: Spring,
    smooth_ptr_y: Spring,
    ambient_r: Spring,
    ambient_g: Spring,
    ambient_b: Spring,
    sec_r: Spring,
    sec_g: Spring,
    sec_b: Spring,

    cards: Vec<CardMotionState>,
    dev_cards: Vec<CardMotionState>,
    filtered_indices: Vec<usize>,
    hovered_card: Option<usize>,
    hovered_dev: Option<usize>,
    active_dev_idx: usize,
    dev_orbit: Spring,
    expanded_card: Option<usize>,
    expanded_dev: Option<usize>,
    auth_open: bool,
    header_hidden: bool,
    auth_token: Option<String>,
    auth_handle: Option<String>,
    auth_email: Option<String>,
    auth_comment_count: usize,
    notif_dismissed: bool,
    known_video_slugs: Vec<String>,
    supabase_url: String,
    supabase_anon_key: String,
    last_near_end: bool,
    last_films_glass: bool,
    last_about_glass: bool,
    last_cinema_scroll_y: i32,
    last_progress_key: String,

    video_state: VideoCatalogState,

    pointer_ndc: [f32; 2],
    pointer_inside: bool,
    down_x: f32,
    down_y: f32,
    down_time: f64,
    dragging: bool,
    is_touch_drag: bool,
    drag_vel: f32,
    drag_start_orbit: f32,
    last_drag_x: f32,
    last_drag_y: f32,
    last_drag_ms: f64,
    touch_release_seq: u32,

    cinema_touch_pull_y: f32,
    cinema_pull_spring: Spring,
    last_frame_ms: f64,
    raf_pending: bool,
}

fn try_create_webgl2(canvas: &HtmlCanvasElement) -> Option<GL> {
    let attrs = WebGlContextAttributes::new();
    attrs.set_alpha(false);
    attrs.set_antialias(false);
    attrs.set_preserve_drawing_buffer(true);

    if let Ok(Some(ctx)) = canvas.get_context_with_context_options("webgl2", &attrs) {
        if let Ok(gl) = ctx.dyn_into::<GL>() {
            return Some(gl);
        }
    }
    if let Ok(Some(ctx)) = canvas.get_context("webgl2") {
        if let Ok(gl) = ctx.dyn_into::<GL>() {
            return Some(gl);
        }
    }
    None
}

impl AppState {
    fn new(window: Window, document: Document, canvas: HtmlCanvasElement) -> Self {
        let renderer = try_create_webgl2(&canvas).and_then(|gl| {
            match LiquidGlassRenderer::new(gl) {
                Ok(r) => Some(r),
                Err(msg) => {
                    web_sys::console::warn_1(&JsValue::from_str(&format!(
                        "WebGL2 optical init failed, activating 3D DOM fallback: {}",
                        msg
                    )));
                    None
                }
            }
        });

        let using_fallback_3d = renderer.is_none();
        if using_fallback_3d {
            ensure_fallback_cards(&document);
            let _ = canvas.style().set_property("display", "none");
        }

        let reduced_motion = window
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .map(|mq| mq.matches())
            .unwrap_or(false);

        let filtered_indices: Vec<usize> = (0..EXHIBITION_WORKS.len()).collect();
        let cards = (0..EXHIBITION_WORKS.len()).map(CardMotionState::new).collect();
        let dev_cards = (0..DEVELOPER_TEAM.len()).map(CardMotionState::new_dev).collect();

        let win_w = window.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1440.0) as i32;
        let win_h = window.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(900.0) as i32;
        let width = canvas.client_width().max(win_w).max(320) as f32;
        let height = canvas.client_height().max(win_h).max(320) as f32;
        let max_dim = width.max(height).max(1.0);
        let safe_max = (4096.0 / max_dim).clamp(1.0, 3.5);
        let min_dpr = 2.0_f32.min(safe_max);
        let dpr = (window.device_pixel_ratio() as f32).clamp(min_dpr, safe_max);
        let now = window.performance().map(|p| p.now()).unwrap_or(0.0);

        let init_scroll = if width < 760.0 { 0.0 } else { 0.45 };
        let init_tint = EXHIBITION_WORKS[0].tint_rgb;
        let init_sec = EXHIBITION_WORKS[0].secondary_tint_rgb;
        let saved_token = storage_get(&window, "gn_auth_token");
        let saved_handle = storage_get(&window, "gn_auth_handle");
        let saved_email = storage_get(&window, "gn_auth_email");
        let notif_dismissed = storage_get(&window, "gn_notif_dismissed").is_some();
        let must_sign_in = saved_token.is_none();
        let mut app = Self {
            window,
            document,
            canvas,
            renderer,
            using_fallback_3d,
            width,
            height,
            dpr,
            reduced_motion,
            view_mode: ViewMode::Overview,
            previous_stills_mode: ViewMode::Overview,
            active_category: Category::All,
            scroll_spring: Spring::new(init_scroll, 0.96, 0.36),
            end_overscroll: 0.0,
            films_exit_pull: 0.0,
            index_mix: Spring::new(0.0, 0.98, 0.38),
            cinema_mix: Spring::new(0.0, 0.98, 0.42),
            about_mix: Spring::new(0.0, 0.98, 0.42),
            expand_mix: Spring::new(0.0, 0.98, 0.34),
            zoom_spring: Spring::new(1.0, 0.95, 0.28),
            inspect_yaw: Spring::new(0.0, 0.92, 0.30),
            inspect_pitch: Spring::new(0.0, 0.92, 0.30),
            smooth_ptr_x: Spring::new(0.0, 1.0, 0.19),
            smooth_ptr_y: Spring::new(0.0, 1.0, 0.19),
            ambient_r: Spring::new(init_tint[0], 1.0, 0.90),
            ambient_g: Spring::new(init_tint[1], 1.0, 0.90),
            ambient_b: Spring::new(init_tint[2], 1.0, 0.90),
            sec_r: Spring::new(init_sec[0], 1.0, 0.90),
            sec_g: Spring::new(init_sec[1], 1.0, 0.90),
            sec_b: Spring::new(init_sec[2], 1.0, 0.90),
            cards,
            dev_cards,
            filtered_indices,
            hovered_card: None,
            hovered_dev: None,
            active_dev_idx: 0,
            dev_orbit: Spring::new(0.0, 0.90, 0.44),
            expanded_card: None,
            expanded_dev: None,
            auth_open: must_sign_in,
            header_hidden: false,
            auth_token: saved_token,
            auth_handle: saved_handle,
            auth_email: saved_email,
            auth_comment_count: 0,
            notif_dismissed,
            known_video_slugs: Vec::new(),
            supabase_url: String::new(),
            supabase_anon_key: String::new(),
            last_near_end: false,
            last_films_glass: false,
            last_about_glass: false,
            last_cinema_scroll_y: 0,
            last_progress_key: String::new(),
            video_state: VideoCatalogState::new(),
            pointer_ndc: [0.0, 0.0],
            pointer_inside: false,
            down_x: 0.0,
            down_y: 0.0,
            down_time: 0.0,
            dragging: false,
            is_touch_drag: false,
            drag_vel: 0.0,
            drag_start_orbit: 0.0,
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            last_drag_ms: now,
            touch_release_seq: 0,
            cinema_touch_pull_y: 0.0,
            cinema_pull_spring: Spring::new(0.0, 0.94, 0.24),
            last_frame_ms: now,
            raf_pending: false,
        };

        app.resize();
        app.compute_card_targets();
        for c in &mut app.cards {
            c.pos_x.snap(c.pos_x.target);
            c.pos_y.snap(c.pos_y.target);
            c.pos_z.snap(c.pos_z.target);
            c.rot_y.snap(c.rot_y.target);
            c.rot_x.snap(c.rot_x.target);
            c.rot_z.snap(c.rot_z.target);
            c.curve.snap(c.curve.target);
            c.scale_w.snap(c.scale_w.target);
            c.scale_h.snap(c.scale_h.target);
            c.opacity.snap(c.opacity.target);
        }
        for c in &mut app.dev_cards {
            c.pos_x.snap(c.pos_x.target);
            c.pos_y.snap(c.pos_y.target);
            c.pos_z.snap(c.pos_z.target);
            c.rot_y.snap(c.rot_y.target);
            c.rot_x.snap(c.rot_x.target);
            c.rot_z.snap(c.rot_z.target);
            c.curve.snap(c.curve.target);
            c.scale_w.snap(c.scale_w.target);
            c.scale_h.snap(c.scale_h.target);
            c.opacity.snap(c.opacity.target);
        }
        app.sync_hud_dom();
        app.render_once(0.016);
        app
    }

    fn resize(&mut self) {
        let win_w = self.window.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1440.0) as i32;
        let win_h = self.window.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(900.0) as i32;
        let cw = self.canvas.client_width();
        let ch = self.canvas.client_height();
        let client_w = if cw > 10 { cw } else { win_w }.max(1);
        let client_h = if ch > 10 { ch } else { win_h }.max(1);

        let max_dim = (client_w.max(client_h) as f32).max(1.0);
        let safe_max = (4096.0 / max_dim).clamp(1.0, 3.5);
        let min_dpr = 2.0_f32.min(safe_max);
        self.dpr = (self.window.device_pixel_ratio() as f32).clamp(min_dpr, safe_max);
        self.width = client_w as f32;
        self.height = client_h as f32;

        let mut buffer_resized = false;
        if let Some(ref mut r) = self.renderer {
            let buf_w = ((client_w as f32) * self.dpr).round() as u32;
            let buf_h = ((client_h as f32) * self.dpr).round() as u32;
            if self.canvas.width() != buf_w || self.canvas.height() != buf_h {
                self.canvas.set_width(buf_w);
                self.canvas.set_height(buf_h);
                r.ensure_size(buf_w as i32, buf_h as i32);
                buffer_resized = true;
            }
        }
        self.sync_cinema_stage_dom();
        if buffer_resized {
            self.render_once(0.0);
        }
        liquid_ui::wake_zerowing(&self.document, buffer_resized);
    }

    fn camera_params(&self) -> (f32, f32, f32, f32) {
        let aspect = (self.width / self.height.max(1.0)).max(0.35);
        let is_mobile = self.width < 760.0;
        let fov = if is_mobile {
            46.0_f32.to_radians()
        } else {
            37.0_f32.to_radians()
        };
        let cam_z = if is_mobile { 8.2 } else { 7.4 };
        let tan_half_fov = (fov * 0.5).tan();
        let floor_y = if is_mobile { -1.78 } else { -1.66 };
        (cam_z, tan_half_fov, aspect, floor_y)
    }

    fn camera_matrices(&self) -> (Mat4, Mat4) {
        let (cam_z, tan_half_fov, aspect, _) = self.camera_params();
        let fov = tan_half_fov.atan() * 2.0;
        let eye = Vec3::new(0.0, 0.0, cam_z);
        let target = Vec3::new(0.0, 0.0, 0.0);
        let proj = Mat4::perspective(fov, aspect, 0.2, 60.0);
        let view = Mat4::look_at(eye, target, Vec3::new(0.0, 1.0, 0.0));
        (proj.mul(view), view)
    }

    fn rebuild_filter(&mut self, cat: Category) {
        self.active_category = cat;
        self.hovered_card = None;
        self.end_overscroll = 0.0;
        if self.view_mode == ViewMode::Films {
            self.set_mode(self.previous_stills_mode);
        }
        self.filtered_indices = EXHIBITION_WORKS
            .iter()
            .enumerate()
            .filter(|(_, w)| cat == Category::All || w.category == cat)
            .map(|(i, _)| i)
            .collect();

        if self.view_mode == ViewMode::Index || self.width < 760.0 || self.filtered_indices.len() <= 5 {
            self.scroll_spring.target = 0.0;
        } else {
            let max_scroll = (self.filtered_indices.len().saturating_sub(1)) as f32;
            self.scroll_spring.target = 0.45_f32.min(max_scroll);
        }
        self.sync_hud_dom();
    }

    fn max_scroll_for_mode(&self) -> f32 {
        match self.view_mode {
            ViewMode::Index => {
                let count = self.filtered_indices.len();
                if self.width < 760.0 {
                    let rows = ((count + 1) / 2) as f32;
                    ((rows - 3.35).max(0.0) * 1.45).clamp(0.0, 5.0)
                } else {
                    let rows = ((count + 3) / 4) as f32;
                    ((rows - 2.65).max(0.0) * 1.4).clamp(0.0, 2.2)
                }
            }
            ViewMode::Overview | ViewMode::Films | ViewMode::About => {
                (self.filtered_indices.len().saturating_sub(1)) as f32
            }
        }
    }

    fn sync_scroll_feedback(&mut self) {
        let count = self.filtered_indices.len();
        let max_s = self.max_scroll_for_mode();
        let pct = if max_s > 0.05 {
            (self.scroll_spring.value / max_s).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let slot = if count > 0 {
            (self.scroll_spring.value.round().max(0.0) as usize).min(count - 1)
        } else {
            0
        };
        let mode_code = match self.view_mode {
            ViewMode::Overview => 0,
            ViewMode::Index => 1,
            ViewMode::Films => 2,
            ViewMode::About => 3,
        };
        let near_end = self.view_mode == ViewMode::Overview
            && !self.is_any_expanded()
            && count > 0
            && self.scroll_spring.target >= (max_s - 0.65).max(0.0);
        let pct_q = (pct * 1000.0).round() as i32;
        let over_q = (self.end_overscroll * 100.0).round() as i32;
        let hide_bar =
            self.view_mode == ViewMode::Films || self.view_mode == ViewMode::About || self.is_any_expanded();
        let key = format!(
            "{}:{}:{}:{}:{}:{}:{}:{}",
            mode_code,
            self.active_category.id(),
            count,
            slot,
            pct_q,
            over_q,
            if hide_bar { 1 } else { 0 },
            if near_end && !self.auth_open { 1 } else { 0 }
        );
        if key == self.last_progress_key {
            return;
        }
        self.last_progress_key = key;

        if let Some(fill) = self
            .document
            .get_element_by_id("scroll-progress-fill")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = fill.style().set_property("transform", &format!("scaleX({:.4})", pct));
            let _ = fill
                .style()
                .set_property("opacity", if hide_bar || max_s <= 0.05 { "0" } else { "1" });
        }

        if let Some(counter) = self.document.get_element_by_id("spiral-plate-counter") {
            let show_counter = self.view_mode == ViewMode::Overview
                && !self.is_any_expanded()
                && !self.auth_open
                && !near_end
                && count > 0;
            let _ = counter.set_attribute("data-visible", if show_counter { "true" } else { "false" });
            if count > 0 {
                if let Some(lbl) = self.document.get_element_by_id("spiral-plate-counter-text") {
                    let w = &EXHIBITION_WORKS[self.filtered_indices[slot]];
                    lbl.set_text_content(Some(&format!(
                        "{:02} / {:02} · {}",
                        slot + 1,
                        count,
                        w.title.to_uppercase()
                    )));
                }
            }
        }

        if let Some(cue) = self
            .document
            .get_element_by_id("end-scroll-cue")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            if near_end && self.end_overscroll > 0.002 {
                let pull = (self.end_overscroll / 0.14).clamp(0.0, 1.0);
                let lift_px = -pull * 10.0;
                let sc = 1.0 + pull * 0.045;
                if self.width < 760.0 {
                    let _ = cue.style().set_property(
                        "transform",
                        &format!("translate(0, {:.2}px) scale({:.4})", lift_px, sc),
                    );
                } else {
                    let _ = cue.style().set_property(
                        "transform",
                        &format!("translate(-50%, {:.2}px) scale({:.4})", lift_px, sc),
                    );
                }
            } else {
                let _ = cue.style().remove_property("transform");
            }
        }
    }

    fn is_any_expanded(&self) -> bool {
        self.expanded_card.is_some() || self.expanded_dev.is_some()
    }

    fn set_mode(&mut self, mode: ViewMode) {
        if mode != ViewMode::Films && mode != ViewMode::About {
            self.previous_stills_mode = mode;
        }
        self.view_mode = mode;
        self.expanded_card = None;
        self.expanded_dev = None;
        self.hovered_card = None;
        self.hovered_dev = None;
        self.end_overscroll = 0.0;
        self.films_exit_pull = 0.0;
        self.cinema_touch_pull_y = 0.0;
        self.cinema_pull_spring.target = 0.0;

        match mode {
            ViewMode::Overview => {
                self.index_mix.target = 0.0;
                self.cinema_mix.target = 0.0;
                self.about_mix.target = 0.0;
                let max_s = self.max_scroll_for_mode();
                if self.scroll_spring.target > max_s {
                    self.scroll_spring.target = max_s;
                }
            }
            ViewMode::Index => {
                self.index_mix.target = 1.0;
                self.cinema_mix.target = 0.0;
                self.about_mix.target = 0.0;
                self.scroll_spring.target = 0.0;
            }
            ViewMode::Films => {
                self.cinema_mix.target = 1.0;
                self.about_mix.target = 0.0;
                if let Some(c) = self.document.get_element_by_id("cinema-stage") {
                    c.set_scroll_top(0);
                }
            }
            ViewMode::About => {
                self.cinema_mix.target = 0.0;
                self.about_mix.target = 1.0;
            }
        }
        self.expand_mix.target = 0.0;
        self.zoom_spring.target = 1.0;
        self.last_cinema_scroll_y = 0;
        self.header_hidden = false;
        if let Some(hdr) = self.document.get_element_by_id("main-header") {
            let _ = hdr.remove_attribute("data-hidden");
        }
        self.sync_hud_dom();
        self.sync_cinema_stage_dom();
        self.sync_about_transforms();
    }

    fn advance_cascade_or_enter_films(&mut self, delta: f32) {
        if self.is_any_expanded() || self.view_mode == ViewMode::About || self.view_mode == ViewMode::Films {
            return;
        }

        let max_scroll = self.max_scroll_for_mode();
        self.end_overscroll = 0.0;
        self.scroll_spring.target = (self.scroll_spring.target + delta).clamp(0.0, max_scroll);
        self.sync_scroll_feedback();
    }

    fn direct_touch_scroll(&mut self, delta: f32) {
        if self.is_any_expanded() || self.view_mode == ViewMode::About || self.view_mode == ViewMode::Films {
            return;
        }

        let max_scroll = self.max_scroll_for_mode();
        self.end_overscroll = 0.0;
        let next_target = (self.scroll_spring.target + delta).clamp(0.0, max_scroll);
        self.scroll_spring.target = next_target;
        self.scroll_spring.value += (next_target - self.scroll_spring.value) * 0.88;
        self.scroll_spring.velocity = self.drag_vel * 0.55;
        self.sync_scroll_feedback();
    }

    fn enter_films(&mut self) {
        self.set_mode(ViewMode::Films);
    }

    fn return_from_films(&mut self) {
        let restore_mode = self.previous_stills_mode;
        self.set_mode(restore_mode);
        if restore_mode == ViewMode::Overview {
            let max_s = (self.filtered_indices.len().saturating_sub(1)) as f32;
            self.scroll_spring.target = if self.width < 760.0 {
                max_s
            } else {
                (max_s - 0.25).max(0.0)
            };
        }
        self.sync_hud_dom();
    }

    fn sync_cinema_stage_dom(&mut self) {
        self.video_state.sync_dom(
            &self.window,
            &self.document,
            self.width,
            self.height,
            self.dpr,
            self.view_mode == ViewMode::Films || self.cinema_mix.target > 0.5,
        );
        self.sync_cinema_transforms();
    }

    fn sync_cinema_transforms(&mut self) {
        let active = self.view_mode == ViewMode::Films || self.cinema_mix.value > 0.02;
        let mix = self.cinema_mix.value.clamp(0.0, 1.0);
        if let Some(stills) = self
            .document
            .get_element_by_id("stills-viewport")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let offset_pct = -mix * 100.0;
            let scale = 1.0 - mix * 0.035;
            let op = 1.0 - mix * 0.92;
            let _ = stills.style().set_property(
                "transform",
                &format!("translate3d(0, {:.3}%, 0) scale({:.4})", offset_pct, scale),
            );
            let _ = stills.style().set_property("opacity", &format!("{:.3}", op));
            let _ = stills.style().set_property(
                "pointer-events",
                if mix > 0.35 { "none" } else { "auto" },
            );
        }

        if let Some(cinema) = self
            .document
            .get_element_by_id("cinema-stage")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            // Reveal Cinema pavilion cleanly once Stills cascade fades out (`mix > 0.50`)
            let stage_t = ((mix - 0.50) / 0.50).clamp(0.0, 1.0);
            let ease_t = stage_t * stage_t * (3.0 - 2.0 * stage_t);
            let elastic_pull = if !self.reduced_motion && self.view_mode == ViewMode::Films {
                self.cinema_pull_spring.value
            } else {
                0.0
            };
            let y_px = (1.0 - ease_t) * 32.0 + elastic_pull;
            let _ = cinema.style().set_property(
                "transform",
                &format!("translate3d(0, {:.2}px, 0)", y_px),
            );
            let _ = cinema.style().set_property("opacity", &format!("{:.3}", ease_t));
            let active_str = if active { "true" } else { "false" };
            if cinema.get_attribute("data-active").as_deref() != Some(active_str) {
                let _ = cinema.set_attribute("data-active", active_str);
            }
            let hidden_str = if self.view_mode == ViewMode::Films { "false" } else { "true" };
            if cinema.get_attribute("aria-hidden").as_deref() != Some(hidden_str) {
                let _ = cinema.set_attribute("aria-hidden", hidden_str);
            }
        }
        let is_films_glass = self.cinema_mix.value >= 0.52;
        if is_films_glass != self.last_films_glass {
            self.last_films_glass = is_films_glass;
            self.refresh_glass_panes();
        }
    }

    fn sync_about_transforms(&mut self) {
        let active = self.view_mode == ViewMode::About || self.about_mix.value > 0.02;
        let mix = self.about_mix.value.clamp(0.0, 1.0);
        let stage_t = ((mix - 0.35) / 0.65).clamp(0.0, 1.0);
        let mut ease_t = stage_t * stage_t * (3.0 - 2.0 * stage_t);
        if self.expanded_dev.is_some() {
            ease_t *= (1.0 - self.expand_mix.value * 1.4).clamp(0.0, 1.0);
        }

        if let Some(about_el) = self
            .document
            .get_element_by_id("about-stage")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let y_px = (1.0 - ease_t) * 28.0;
            let _ = about_el.style().set_property(
                "transform",
                &format!("translate3d(0, {:.2}px, 0)", y_px),
            );
            let _ = about_el
                .style()
                .set_property("opacity", &format!("{:.3}", ease_t));
            let active_str = if active { "true" } else { "false" };
            if about_el.get_attribute("data-active").as_deref() != Some(active_str) {
                let _ = about_el.set_attribute("data-active", active_str);
            }
            let interactive_str = if self.view_mode == ViewMode::About && self.expanded_dev.is_none() {
                "true"
            } else {
                "false"
            };
            if about_el.get_attribute("data-interactive").as_deref() != Some(interactive_str) {
                let _ = about_el.set_attribute("data-interactive", interactive_str);
            }
            let hidden_str = if self.view_mode == ViewMode::About && self.expanded_dev.is_none() {
                "false"
            } else {
                "true"
            };
            if about_el.get_attribute("aria-hidden").as_deref() != Some(hidden_str) {
                let _ = about_el.set_attribute("aria-hidden", hidden_str);
            }
        }

        let is_about_glass = self.about_mix.value >= 0.45;
        if is_about_glass != self.last_about_glass {
            self.last_about_glass = is_about_glass;
            self.refresh_glass_panes();
        }
    }

    fn refresh_glass_panes(&self) {
        let is_films_glass = self.cinema_mix.value >= 0.52;
        let is_about_glass = self.about_mix.value >= 0.45;
        let dock_visible = !(self.is_any_expanded() || self.auth_open || is_about_glass);
        let hover_vis = !self.is_any_expanded()
            && !is_films_glass
            && (self.hovered_card.is_some() || (is_about_glass && self.hovered_dev.is_some()));
        liquid_ui::sync_active_glass_panes(
            &self.document,
            is_films_glass,
            is_about_glass,
            !self.header_hidden,
            dock_visible,
            false,
            hover_vis,
            self.is_any_expanded(),
            self.auth_open,
        );
    }

    fn rotate_dev_orbit_to(&mut self, target_idx: usize) {
        let n = DEVELOPER_TEAM.len() as i32;
        let cur_idx = self.active_dev_idx as i32;
        let mut diff = (target_idx as i32) - cur_idx;
        if diff > n / 2 {
            diff -= n;
        } else if diff < -(n / 2) {
            diff += n;
        }
        self.active_dev_idx = target_idx % DEVELOPER_TEAM.len();
        self.dev_orbit.target += diff as f32;
        self.sync_about_dev_label();
    }

    fn sync_about_dev_label(&self) {
        if let Some(el) = self.document.get_element_by_id("about-active-dev") {
            let d = &DEVELOPER_TEAM[self.active_dev_idx.min(DEVELOPER_TEAM.len() - 1)];
            el.set_text_content(Some(&format!(
                "{} / {:02} · {}",
                d.number,
                DEVELOPER_TEAM.len(),
                d.name.to_uppercase()
            )));
        }
    }

    fn sync_auth_dom(&self) {
        let signed_in = self.auth_token.is_some() && self.auth_handle.is_some();
        if let Some(sheet) = self.document.get_element_by_id("auth-sheet") {
            let _ = sheet.set_attribute("data-open", if self.auth_open { "true" } else { "false" });
            let _ = sheet.set_attribute("aria-hidden", if self.auth_open { "false" } else { "true" });
        }
        if let Some(btn) = self.document.get_element_by_id("btn-auth-trigger") {
            let _ = btn.class_list().toggle_with_force("is-active", self.auth_open);
        }
        if let Some(lbl) = self.document.get_element_by_id("auth-btn-label") {
            lbl.set_text_content(Some(&if signed_in {
                format!("@{}", self.auth_handle.as_deref().unwrap_or("Viewer"))
            } else {
                "SIGN IN".to_string()
            }));
        }
        if let Some(status) = self.document.get_element_by_id("comments-auth-status") {
            status.set_text_content(Some(&if signed_in {
                format!("Commenting as @{}", self.auth_handle.as_deref().unwrap_or("Viewer"))
            } else {
                "Sign in from the top bar to comment".to_string()
            }));
        }
        if let Some(out_v) = self
            .document
            .get_element_by_id("auth-signed-out-view")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            out_v.set_hidden(signed_in);
        }
        if let Some(in_v) = self
            .document
            .get_element_by_id("auth-signed-in-view")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            in_v.set_hidden(!signed_in);
        }
        if let Some(handle_el) = self.document.get_element_by_id("auth-current-handle") {
            handle_el.set_text_content(Some(&format!(
                "@{}",
                self.auth_handle.as_deref().unwrap_or("Viewer")
            )));
        }
        if let Some(close_btn) = self
            .document
            .get_element_by_id("btn-close-auth")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            close_btn.set_hidden(!signed_in);
        }
        if let Some(kicker) = self.document.get_element_by_id("auth-sheet-kicker") {
            kicker.set_text_content(Some(if signed_in {
                "YOUR PROFILE · ANONYMOUS ALIAS"
            } else {
                "SIGN IN · REQUIRED TO ENTER"
            }));
        }
        if let Some(title) = self.document.get_element_by_id("auth-sheet-title") {
            title.set_text_content(Some(if signed_in {
                "Your Account & Privacy"
            } else {
                "Join the Conversation"
            }));
        }
        if let Some(copy) = self.document.get_element_by_id("auth-sheet-copy") {
            copy.set_text_content(Some(if signed_in {
                "Your personal email stays private. Other visitors only see your anonymous handle."
            } else {
                "Sign in with Google or your email to continue. You receive an auto-assigned anonymous handle so other viewers only see your alias—never your personal details."
            }));
        }
        if let Some(av) = self.document.get_element_by_id("profile-avatar") {
            let initial = self
                .auth_handle
                .as_deref()
                .and_then(|h| h.chars().next())
                .unwrap_or('V')
                .to_uppercase()
                .to_string();
            av.set_text_content(Some(&initial));
        }
        if let Some(em) = self.document.get_element_by_id("profile-email") {
            em.set_text_content(Some(self.auth_email.as_deref().unwrap_or("Verified")));
        }
        if let Some(cc) = self.document.get_element_by_id("profile-comment-count") {
            cc.set_text_content(Some(&self.auth_comment_count.to_string()));
        }
        let perm = notification_permission(&self.window);
        let need_notif_gate = signed_in
            && !self.auth_open
            && !self.notif_dismissed
            && perm != "granted"
            && perm != "unsupported";
        if let Some(nsheet) = self.document.get_element_by_id("notif-sheet") {
            let _ = nsheet.set_attribute("data-open", if need_notif_gate { "true" } else { "false" });
            let _ = nsheet.set_attribute("aria-hidden", if need_notif_gate { "false" } else { "true" });
        }
        if let Some(copy) = self.document.get_element_by_id("notif-gate-copy") {
            copy.set_text_content(Some(if perm == "denied" {
                "Notifications are currently blocked in your browser. Open the lock or site-settings icon in your address bar, set Notifications to Allow, and click Recheck Permission."
            } else {
                "Allow notifications so you receive an instant alert whenever a new vlog is published. Please allow notifications to continue."
            }));
        }
        if let Some(allow_btn) = self
            .document
            .get_element_by_id("btn-gate-allow-notif")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            allow_btn.set_hidden(perm == "denied");
        }
        if let Some(recheck_btn) = self
            .document
            .get_element_by_id("btn-gate-recheck-notif")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            recheck_btn.set_hidden(perm != "denied");
        }
        if let Some(ns) = self.document.get_element_by_id("profile-notif-status") {
            let txt = match perm.as_str() {
                "granted" => "Enabled — you'll be notified on new vlogs",
                "denied" => "Blocked in browser settings",
                "unsupported" => "Not supported in this browser",
                _ => "Off — tap Allow for new vlog alerts",
            };
            ns.set_text_content(Some(txt));
        }
        if let Some(nb) = self
            .document
            .get_element_by_id("btn-enable-notif")
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            nb.set_hidden(perm == "granted" || perm == "unsupported");
        }
    }

    fn open_inspect(&mut self, idx: usize) {
        self.expanded_dev = None;
        self.expanded_card = Some(idx);
        self.expand_mix.target = 1.0;
        self.zoom_spring.target = 1.0;
        self.inspect_yaw.snap(0.0);
        self.inspect_pitch.snap(0.0);
        self.sync_hud_dom();
    }

    fn open_inspect_dev(&mut self, idx: usize) {
        self.expanded_card = None;
        self.expanded_dev = Some(idx);
        self.expand_mix.target = 1.0;
        self.zoom_spring.target = 1.0;
        self.inspect_yaw.snap(0.0);
        self.inspect_pitch.snap(0.0);
        self.sync_hud_dom();
        self.sync_about_transforms();
    }

    fn close_inspect(&mut self) {
        self.expanded_card = None;
        self.expanded_dev = None;
        self.expand_mix.target = 0.0;
        self.zoom_spring.target = 1.0;
        self.inspect_yaw.target = 0.0;
        self.inspect_pitch.target = 0.0;
        self.sync_hud_dom();
        self.sync_about_transforms();
    }

    fn step_inspect(&mut self, delta: isize) {
        if let Some(curr_dev) = self.expanded_dev {
            let len = DEVELOPER_TEAM.len() as isize;
            let next_dev = ((curr_dev as isize) + delta).rem_euclid(len) as usize;
            self.open_inspect_dev(next_dev);
            return;
        }
        let Some(curr) = self.expanded_card else {
            return;
        };
        if self.filtered_indices.is_empty() {
            return;
        }
        let pos = self
            .filtered_indices
            .iter()
            .position(|&x| x == curr)
            .unwrap_or(0) as isize;
        let len = self.filtered_indices.len() as isize;
        let next_pos = (pos + delta).rem_euclid(len) as usize;
        let next_idx = self.filtered_indices[next_pos];
        self.open_inspect(next_idx);
    }

    fn enter_fallback_3d(&mut self) {
        self.using_fallback_3d = true;
        self.renderer = None;
        ensure_fallback_cards(&self.document);
        let _ = self.canvas.style().set_property("display", "none");
        sync_fallback_transforms(
            &self.document,
            true,
            self.view_mode == ViewMode::Index,
            self.scroll_spring.value,
            &self.filtered_indices,
            self.hovered_card,
            self.expanded_card,
            self.width,
            self.inspect_yaw.value,
            self.inspect_pitch.value,
            self.zoom_spring.value,
        );
    }

    fn try_restore_webgl2(&mut self) {
        if let Some(gl) = try_create_webgl2(&self.canvas) {
            if let Ok(r) = LiquidGlassRenderer::new(gl) {
                self.renderer = Some(r);
                self.using_fallback_3d = false;
                let _ = self.canvas.style().set_property("display", "block");
                if let Some(host) = self.document.get_element_by_id("fallback-stage") {
                    let _ = host.set_attribute("data-active", "false");
                }
                self.resize();
            }
        }
    }

    fn compute_card_targets(&mut self) {
        let is_mobile = self.width < 760.0;
        let (cam_z, tan_half_fov, aspect, _) = self.camera_params();

        for (i, work) in EXHIBITION_WORKS.iter().enumerate() {
            let slot_pos = self.filtered_indices.iter().position(|&x| x == i);
            let card = &mut self.cards[i];

            if self.expanded_card == Some(i) {
                card.expand.target = 1.0;
                card.hover.target = 0.0;
                card.opacity.target = 1.0;

                let target_z = 2.15_f32;
                let vis_h = 2.0 * (cam_z - target_z).max(1.0) * tan_half_fov;
                let vis_w = vis_h * aspect;
                let (max_w, max_h, target_y) = if is_mobile {
                    (vis_w * 0.92, vis_h * 0.54, vis_h * 0.075)
                } else {
                    (vis_w * 0.62, vis_h * 0.56, vis_h * 0.04)
                };
                let target_aspect = work.aspect;
                let (w, h) = if max_h * target_aspect > max_w {
                    (max_w, max_w / target_aspect)
                } else {
                    (max_h * target_aspect, max_h)
                };

                card.scale_w.target = w;
                card.scale_h.target = h;
                card.pos_x.target = 0.0;
                card.pos_y.target = target_y;
                card.pos_z.target = target_z;
                card.rot_y.target = self.inspect_yaw.value;
                card.rot_x.target = self.inspect_pitch.value;
                card.rot_z.target = 0.0;
                card.curve.target = 0.0;
                continue;
            }

            card.expand.target = 0.0;

            let Some(slot) = slot_pos else {
                card.opacity.target = 0.0;
                card.pos_z.target = -14.0;
                card.hover.target = 0.0;
                continue;
            };

            let any_expanded = self.expanded_card.is_some();
            if any_expanded {
                card.opacity.target = 0.0;
                card.hover.target = 0.0;
            }

            match self.view_mode {
                ViewMode::Overview | ViewMode::Films | ViewMode::About => {
                    let rel = (slot as f32) - self.scroll_spring.value;
                    let is_hovered = self.hovered_card == Some(i)
                        && !any_expanded
                        && self.view_mode != ViewMode::About;
                    card.hover.target = if is_hovered { 1.0 } else { 0.0 };

                    // Keep hover shift purely subtle upward & forward (never sideways) so raycast stays locked without flicker
                    let hover_lift_y = if is_hovered { 0.075 } else { 0.0 };
                    let hover_lift_z = if is_hovered { 0.26 } else { 0.0 };
                    let hover_tilt_y = if is_hovered { 0.06 } else { 0.0 };

                    if is_mobile {
                        // Airy 3D Helical Spiral Ribbon tailored for portrait mobile screens
                        let theta = rel * 1.18;
                        let (sin_t, cos_t) = theta.sin_cos();
                        let intro_shift = 0.36 * (1.0 - (self.scroll_spring.value / 1.6).clamp(0.0, 1.0));
                        let base_y = 0.26 + intro_shift;

                        card.scale_w.target = 1.30;
                        card.scale_h.target = 0.94;
                        card.pos_x.target = 0.96 * sin_t;
                        card.pos_y.target = base_y - rel * 0.68 + hover_lift_y;
                        card.pos_z.target = 0.50 + 1.24 * cos_t + hover_lift_z;
                        card.rot_y.target = sin_t * 0.94 + hover_tilt_y;
                        card.rot_x.target = 0.09 - cos_t * 0.05;
                        card.rot_z.target = -sin_t * 0.16;
                        card.curve.target = 0.72;
                    } else {
                        card.scale_w.target = 2.38;
                        card.scale_h.target = 1.78;
                        card.pos_x.target = -1.26 + rel * 0.58;
                        card.pos_y.target = -0.44 + rel * 0.22 + hover_lift_y;
                        card.pos_z.target = 1.65 - rel * 1.06 + hover_lift_z;
                        card.rot_y.target = -0.45 + hover_tilt_y;
                        card.rot_x.target = 0.05;
                        card.rot_z.target = 0.0;
                        card.curve.target = 0.0;
                    }

                    if !any_expanded {
                        card.opacity.target = if is_mobile {
                            let theta = rel * 1.18;
                            let depth_fac = 0.82 + 0.18 * ((theta.cos() + 1.0) * 0.5).clamp(0.0, 1.0);
                            let upper_fade = if rel < -2.05 {
                                (1.0 + (rel + 2.05) * 1.15).clamp(0.0, 1.0)
                            } else {
                                1.0
                            };
                            let lower_fade = if rel > 2.65 {
                                (1.0 - (rel - 2.65) * 1.10).clamp(0.0, 1.0)
                            } else {
                                1.0
                            };
                            upper_fade * lower_fade * depth_fac
                        } else {
                            let front_fade = if rel < -0.95 {
                                (1.0 + (rel + 0.95) * 0.85).clamp(0.0, 1.0)
                            } else {
                                1.0
                            };
                            let far_fade = if rel > 6.8 {
                                (1.0 - (rel - 6.8) * 0.32).clamp(0.0, 1.0)
                            } else {
                                1.0
                            };
                            front_fade * far_fade
                        };
                    }
                }
                ViewMode::Index => {
                    let cols = if is_mobile { 2 } else { 4 };
                    let count = self.filtered_indices.len();
                    let rows = (count + cols - 1) / cols;
                    let col = slot % cols;
                    let row = slot / cols;

                    let (cw, ch, gap_x, gap_y, center_y, scroll_scale) = if is_mobile {
                        (1.08, 0.81, 0.14, 0.09, 2.48, 0.62)
                    } else {
                        (1.36, 1.02, 0.22, 0.22, 0.06, 0.45)
                    };

                    let total_w = (cols as f32) * cw + ((cols - 1) as f32) * gap_x;
                    let total_h = (rows as f32) * ch + ((rows - 1) as f32) * gap_y;

                    let x = -total_w * 0.5 + cw * 0.5 + (col as f32) * (cw + gap_x);
                    let scroll_y_offset = self.scroll_spring.value * scroll_scale;
                    let anchor_top = if is_mobile {
                        center_y
                    } else {
                        total_h * 0.5 + center_y
                    };
                    let y = anchor_top - ch * 0.5 - (row as f32) * (ch + gap_y) + scroll_y_offset;

                    let is_hovered = self.hovered_card == Some(i) && !any_expanded;
                    card.hover.target = if is_hovered { 1.0 } else { 0.0 };
                    card.scale_w.target = cw;
                    card.scale_h.target = ch;
                    card.pos_x.target = x;
                    card.pos_y.target = y;
                    card.pos_z.target = if is_hovered { 0.24 } else { 0.0 };
                    card.rot_y.target = if is_hovered {
                        self.smooth_ptr_x.value * 0.07
                    } else {
                        0.0
                    };
                    card.rot_x.target = if is_hovered {
                        -self.smooth_ptr_y.value * 0.06
                    } else {
                        0.0
                    };
                    card.rot_z.target = 0.0;
                    card.curve.target = 0.0;
                    if !any_expanded {
                        card.opacity.target = 1.0;
                    }
                }
            }
        }

        // Developer 3D Optical Glass Portraits (rendered via the exact same WebGL2 glass engine)
        let about_active = self.view_mode == ViewMode::About || self.about_mix.target > 0.5;
        let any_dev_expanded = self.expanded_dev.is_some();
        for (i, dev) in DEVELOPER_TEAM.iter().enumerate() {
            let card = &mut self.dev_cards[i];
            if self.expanded_dev == Some(i) {
                card.expand.target = 1.0;
                card.hover.target = 0.0;
                card.opacity.target = 1.0;

                let target_z = 2.15_f32;
                let vis_h = 2.0 * (cam_z - target_z).max(1.0) * tan_half_fov;
                let vis_w = vis_h * aspect;
                let (max_w, max_h, target_y) = if is_mobile {
                    (vis_w * 0.90, vis_h * 0.52, vis_h * 0.08)
                } else {
                    (vis_w * 0.58, vis_h * 0.56, vis_h * 0.04)
                };
                let target_aspect = dev.aspect;
                let (w, h) = if max_h * target_aspect > max_w {
                    (max_w, max_w / target_aspect)
                } else {
                    (max_h * target_aspect, max_h)
                };

                card.scale_w.target = w;
                card.scale_h.target = h;
                card.pos_x.target = 0.0;
                card.pos_y.target = target_y;
                card.pos_z.target = target_z;
                card.rot_y.target = self.inspect_yaw.value;
                card.rot_x.target = self.inspect_pitch.value;
                card.rot_z.target = 0.0;
                card.curve.target = 0.0;
                continue;
            }

            card.expand.target = 0.0;
            if !about_active || any_dev_expanded || self.expanded_card.is_some() {
                card.opacity.target = 0.0;
                card.hover.target = 0.0;
                continue;
            }

            let is_hovered = self.hovered_dev == Some(i);
            card.hover.target = if is_hovered { 1.0 } else { 0.0 };
            let hover_lift_y = if is_hovered { 0.08 } else { 0.0 };
            let hover_lift_z = if is_hovered { 0.34 } else { 0.0 };

            // Steady 3D showcase: all 3 developer portraits remain clearly visible and still
            // on hover; hovering gently pops the card forward without moving the others.
            let step_angle = std::f32::consts::TAU / (DEVELOPER_TEAM.len() as f32);
            let theta = (i as f32 - self.dev_orbit.value) * step_angle;
            let (sin_t, cos_t) = theta.sin_cos();
            let front_t = ((cos_t + 1.0) * 0.5).clamp(0.0, 1.0);

            if is_mobile {
                let mob_scale = (aspect / 0.46).clamp(0.84, 1.30);
                card.scale_w.target = (1.02 + front_t * 0.62) * mob_scale;
                card.scale_h.target = (1.30 + front_t * 0.78) * mob_scale;
                card.pos_x.target = sin_t * 1.16 * mob_scale;
                card.pos_y.target = 0.84 + front_t * 0.14 + hover_lift_y;
                card.pos_z.target = 0.68 + cos_t * 1.12 + hover_lift_z;
                card.rot_y.target = -sin_t * 0.36;
                card.rot_x.target = 0.04;
                card.rot_z.target = 0.0;
                card.curve.target = 0.14 * (1.0 - front_t);
            } else {
                card.scale_w.target = 1.18 + front_t * 0.56;
                card.scale_h.target = 1.48 + front_t * 0.70;
                card.pos_x.target = 1.28 + sin_t * 1.38;
                card.pos_y.target = -0.10 + front_t * 0.18 + hover_lift_y;
                card.pos_z.target = 0.30 + cos_t * 1.38 + hover_lift_z;
                card.rot_y.target = -0.14 - sin_t * 0.34;
                card.rot_x.target = 0.03;
                card.rot_z.target = 0.0;
                card.curve.target = 0.0;
            }
            card.opacity.target = 0.82 + front_t * 0.18;
        }
    }

    fn step_physics(&mut self, dt: f32) -> bool {
        let mut active = false;
        let scroll_moved = self.scroll_spring.step(dt, self.reduced_motion);
        active |= scroll_moved;
        active |= self.index_mix.step(dt, self.reduced_motion);
        let cinema_moved = self.cinema_mix.step(dt, self.reduced_motion);
        let about_moved = self.about_mix.step(dt, self.reduced_motion);
        let orbit_moved = self.dev_orbit.step(dt, self.reduced_motion);
        let pull_moved = self.cinema_pull_spring.step(dt, self.reduced_motion);
        active |= cinema_moved || about_moved || orbit_moved || pull_moved;
        let expand_moved = self.expand_mix.step(dt, self.reduced_motion);
        active |= expand_moved;
        active |= self.zoom_spring.step(dt, self.reduced_motion);
        active |= self.inspect_yaw.step(dt, self.reduced_motion);
        active |= self.inspect_pitch.step(dt, self.reduced_motion);

        if cinema_moved || pull_moved {
            self.sync_cinema_transforms();
        }
        if about_moved || (self.expanded_dev.is_some() && expand_moved) {
            self.sync_about_transforms();
        }
        if scroll_moved {
            self.sync_scroll_feedback();
        }

        // Smooth museum skylight pointer lag + continuous multi-plate ambient tint springs
        self.smooth_ptr_x.target = if self.pointer_inside {
            self.pointer_ndc[0]
        } else {
            0.0
        };
        self.smooth_ptr_y.target = if self.pointer_inside {
            self.pointer_ndc[1]
        } else {
            0.0
        };
        active |= self.smooth_ptr_x.step(dt, self.reduced_motion);
        active |= self.smooth_ptr_y.step(dt, self.reduced_motion);

        let palette_for = |idx: usize| -> ([f32; 3], [f32; 3]) {
            if let Some(ref r) = self.renderer {
                r.plate_palette(idx)
            } else {
                let w = &EXHIBITION_WORKS[idx];
                (w.tint_rgb, w.secondary_tint_rgb)
            }
        };

        let dev_palette_for = |idx: usize| -> ([f32; 3], [f32; 3]) {
            if let Some(ref r) = self.renderer {
                r.dev_palette(idx)
            } else {
                let d = &DEVELOPER_TEAM[idx];
                (d.tint_rgb, d.secondary_tint_rgb)
            }
        };

        let ((tr, tg, tb), (sr, sg, sb)) = if let Some(exp_dev) = self.expanded_dev {
            let (k, s) = dev_palette_for(exp_dev);
            ((k[0], k[1], k[2]), (s[0], s[1], s[2]))
        } else if self.view_mode == ViewMode::About {
            let idx = self.hovered_dev.unwrap_or(0);
            let (k, s) = dev_palette_for(idx);
            ((k[0], k[1], k[2]), (s[0], s[1], s[2]))
        } else if let Some(exp_idx) = self.expanded_card {
            let (k, s) = palette_for(exp_idx);
            ((k[0], k[1], k[2]), (s[0], s[1], s[2]))
        } else if !self.filtered_indices.is_empty() {
            let max_idx = (self.filtered_indices.len() - 1) as f32;
            let pos = self.scroll_spring.value.clamp(0.0, max_idx);
            let i0 = (pos.floor() as usize).min(self.filtered_indices.len() - 1);
            let i1 = (pos.ceil() as usize).min(self.filtered_indices.len() - 1);
            let f = pos - pos.floor();
            let smooth_f = f * f * (3.0 - 2.0 * f);
            let (k0, s0) = palette_for(self.filtered_indices[i0]);
            let (k1, s1) = palette_for(self.filtered_indices[i1]);
            (
                (
                    k0[0] + (k1[0] - k0[0]) * smooth_f,
                    k0[1] + (k1[1] - k0[1]) * smooth_f,
                    k0[2] + (k1[2] - k0[2]) * smooth_f,
                ),
                (
                    s0[0] + (s1[0] - s0[0]) * smooth_f,
                    s0[1] + (s1[1] - s0[1]) * smooth_f,
                    s0[2] + (s1[2] - s0[2]) * smooth_f,
                ),
            )
        } else {
            let (k, s) = palette_for(0);
            ((k[0], k[1], k[2]), (s[0], s[1], s[2]))
        };
        self.ambient_r.target = tr;
        self.ambient_g.target = tg;
        self.ambient_b.target = tb;
        self.sec_r.target = sr;
        self.sec_g.target = sg;
        self.sec_b.target = sb;
        active |= self.ambient_r.step(dt, self.reduced_motion);
        active |= self.ambient_g.step(dt, self.reduced_motion);
        active |= self.ambient_b.step(dt, self.reduced_motion);
        active |= self.sec_r.step(dt, self.reduced_motion);
        active |= self.sec_g.step(dt, self.reduced_motion);
        active |= self.sec_b.step(dt, self.reduced_motion);

        // Skip stepping WebGL card springs once off-screen inside Films view
        if self.cinema_mix.value > 0.995 && self.cinema_mix.target > 0.9 {
            return active;
        }

        self.compute_card_targets();

        let touch_fast = self.dragging && self.is_touch_drag && !self.is_any_expanded() && self.view_mode != ViewMode::About;
        let pos_resp = if touch_fast { 0.16 } else { 0.40 };
        let rot_resp = if touch_fast { 0.17 } else { 0.38 };
        let hover_resp = if self.is_touch_drag { 0.16 } else { 0.26 };

        for card in &mut self.cards {
            card.pos_x.response = pos_resp;
            card.pos_y.response = pos_resp;
            card.pos_z.response = pos_resp;
            card.rot_y.response = rot_resp;
            card.rot_x.response = rot_resp;
            card.rot_z.response = rot_resp;
            card.scale_w.response = rot_resp;
            card.scale_h.response = rot_resp;
            card.curve.response = rot_resp;
            card.hover.response = hover_resp;

            active |= card.pos_x.step(dt, self.reduced_motion);
            active |= card.pos_y.step(dt, self.reduced_motion);
            active |= card.pos_z.step(dt, self.reduced_motion);
            active |= card.rot_y.step(dt, self.reduced_motion);
            active |= card.rot_x.step(dt, self.reduced_motion);
            active |= card.rot_z.step(dt, self.reduced_motion);
            active |= card.scale_w.step(dt, self.reduced_motion);
            active |= card.scale_h.step(dt, self.reduced_motion);
            active |= card.opacity.step(dt, self.reduced_motion);
            active |= card.hover.step(dt, self.reduced_motion);
            active |= card.expand.step(dt, self.reduced_motion);
            active |= card.curve.step(dt, self.reduced_motion);

            card.current_aspect = (card.scale_w.value / card.scale_h.value.max(0.01)).max(0.35);
            card.current_model = Mat4::translation(
                card.pos_x.value,
                card.pos_y.value,
                card.pos_z.value,
            )
            .mul(Mat4::rotation_y(card.rot_y.value))
            .mul(Mat4::rotation_x(card.rot_x.value))
            .mul(Mat4::rotation_z(card.rot_z.value))
            .mul(Mat4::scale(card.scale_w.value, card.scale_h.value, 1.0));
        }

        for card in &mut self.dev_cards {
            active |= card.pos_x.step(dt, self.reduced_motion);
            active |= card.pos_y.step(dt, self.reduced_motion);
            active |= card.pos_z.step(dt, self.reduced_motion);
            active |= card.rot_y.step(dt, self.reduced_motion);
            active |= card.rot_x.step(dt, self.reduced_motion);
            active |= card.rot_z.step(dt, self.reduced_motion);
            active |= card.scale_w.step(dt, self.reduced_motion);
            active |= card.scale_h.step(dt, self.reduced_motion);
            active |= card.opacity.step(dt, self.reduced_motion);
            active |= card.hover.step(dt, self.reduced_motion);
            active |= card.expand.step(dt, self.reduced_motion);
            active |= card.curve.step(dt, self.reduced_motion);

            card.current_aspect = (card.scale_w.value / card.scale_h.value.max(0.01)).max(0.35);
            card.current_model = Mat4::translation(
                card.pos_x.value,
                card.pos_y.value,
                card.pos_z.value,
            )
            .mul(Mat4::rotation_y(card.rot_y.value))
            .mul(Mat4::rotation_x(card.rot_x.value))
            .mul(Mat4::rotation_z(card.rot_z.value))
            .mul(Mat4::scale(card.scale_w.value, card.scale_h.value, 1.0));
        }

        active
    }

    fn update_raycast_hover(&mut self) {
        if self.using_fallback_3d || self.cinema_mix.value > 0.35 {
            return;
        }
        if !self.pointer_inside || self.is_any_expanded() {
            if self.hovered_card.is_some() || self.hovered_dev.is_some() {
                self.hovered_card = None;
                self.hovered_dev = None;
                let _ = self.canvas.style().set_property("cursor", "default");
                self.sync_hud_dom();
            }
            return;
        }

        let (view_proj, _) = self.camera_matrices();
        let Some(vp_inv) = view_proj.inverse() else {
            return;
        };

        if self.view_mode == ViewMode::About {
            let mut best: Option<(usize, f32)> = None;
            for (i, card) in self.dev_cards.iter().enumerate() {
                if card.opacity.value < 0.25 {
                    continue;
                }
                if let Some(dist) = raycast_unit_quad(
                    self.pointer_ndc[0],
                    self.pointer_ndc[1],
                    vp_inv,
                    card.current_model,
                ) {
                    let biased_dist = if self.hovered_dev == Some(i) {
                        dist - 0.40
                    } else {
                        dist
                    };
                    if best.map(|(_, d)| biased_dist < d).unwrap_or(true) {
                        best = Some((i, biased_dist));
                    }
                }
            }
            let next_dev = best.map(|(i, _)| i);
            let orbit_settled = (self.dev_orbit.target - self.dev_orbit.value).abs() < 0.08;
            if let Some(dev_idx) = next_dev {
                if !self.is_touch_drag
                    && !self.dragging
                    && dev_idx != self.active_dev_idx
                    && orbit_settled
                    && self.hovered_dev != Some(dev_idx)
                {
                    self.rotate_dev_orbit_to(dev_idx);
                }
            }
            if next_dev != self.hovered_dev || self.hovered_card.is_some() {
                self.hovered_card = None;
                self.hovered_dev = next_dev;
                let cursor = if next_dev.is_some() { "pointer" } else { "default" };
                let _ = self.canvas.style().set_property("cursor", cursor);
                self.sync_hud_dom();
            }
            return;
        }

        let is_mobile_spiral = self.width < 760.0 && self.view_mode == ViewMode::Overview;
        let mut best: Option<(usize, f32)> = None;
        for (i, card) in self.cards.iter().enumerate() {
            if card.opacity.value < 0.25 || (is_mobile_spiral && card.pos_z.value < 0.05) {
                continue;
            }
            if let Some(dist) =
                raycast_unit_quad(self.pointer_ndc[0], self.pointer_ndc[1], vp_inv, card.current_model)
            {
                // Keep hysteresis lock on currently hovered card so overlapping seams never flicker
                let biased_dist = if self.hovered_card == Some(i) {
                    dist - 0.40
                } else {
                    dist
                };
                if best.map(|(_, d)| biased_dist < d).unwrap_or(true) {
                    best = Some((i, biased_dist));
                }
            }
        }

        let next_hover = best.map(|(i, _)| i);
        if next_hover != self.hovered_card || self.hovered_dev.is_some() {
            self.hovered_dev = None;
            self.hovered_card = next_hover;
            let cursor = if next_hover.is_some() { "pointer" } else { "grab" };
            let _ = self.canvas.style().set_property("cursor", cursor);
            self.sync_hud_dom();
        }
    }

    fn render_once(&mut self, dt: f32) -> bool {
        let animating = self.step_physics(dt);

        let (film_tint, film_sec) = match self
            .video_state
            .items
            .get(self.video_state.active_index)
            .map(|v| v.slug.as_str())
        {
            Some(s) if s.contains("emerald") || s.contains("dichroic") => {
                ([0.24, 0.68, 0.52], [0.76, 0.72, 0.62])
            }
            Some(s) if s.contains("amber") || s.contains("prism") || s.contains("solis") => {
                ([0.92, 0.46, 0.14], [0.40, 0.58, 0.80])
            }
            _ => ([0.46, 0.68, 0.84], [0.22, 0.27, 0.34]),
        };
        let now_s = self.window.performance().map(|p| p.now() * 0.001).unwrap_or(0.0);

        // Save 100% GPU WebGL2 card-stack work while scrolled cleanly up into Motion Films
        if self.cinema_mix.value > 0.995 && self.cinema_mix.target > 0.9 {
            liquid_ui::push_backdrop_to_zerowing(
                &self.document,
                &self.canvas,
                self.using_fallback_3d,
                self.width,
                self.height,
                self.dpr,
                self.cinema_mix.value,
                now_s,
                film_tint,
                film_sec,
            );
            return animating;
        }

        if self.using_fallback_3d {
            sync_fallback_transforms(
                &self.document,
                true,
                self.view_mode == ViewMode::Index,
                self.scroll_spring.value,
                &self.filtered_indices,
                self.hovered_card,
                self.expanded_card,
                self.width,
                self.inspect_yaw.value,
                self.inspect_pitch.value,
                self.zoom_spring.value,
            );
            liquid_ui::push_backdrop_to_zerowing(
                &self.document,
                &self.canvas,
                true,
                self.width,
                self.height,
                self.dpr,
                self.cinema_mix.value,
                now_s,
                film_tint,
                film_sec,
            );
            return animating;
        }

        let (view_proj, _) = self.camera_matrices();
        let (cam_z, tan_half_fov, aspect, floor_y) = self.camera_params();

        let ambient_tint = Vec3::new(
            self.ambient_r.value,
            self.ambient_g.value,
            self.ambient_b.value,
        );
        let secondary_tint = Vec3::new(
            self.sec_r.value,
            self.sec_g.value,
            self.sec_b.value,
        );
        // Fade Stills cards cleanly out during first half of glide up to Cinema or About so plates never collide mid-transition
        let stills_fade = (1.0 - self.cinema_mix.value * 2.1).clamp(0.0, 1.0)
            * (1.0 - self.about_mix.value * 2.1).clamp(0.0, 1.0);
        let floor_shadow_alpha = ((1.0 - self.index_mix.value) * (1.0 - self.cinema_mix.value * 2.1).clamp(0.0, 1.0)).clamp(0.0, 1.0);
        let about_fade = ((self.about_mix.value - 0.25) / 0.75).clamp(0.0, 1.0);

        let build_draw_param = |kind: PlateKind,
                                c: &CardMotionState,
                                fade: f32,
                                art_zoom: f32|
         -> PlateDrawParams {
            let shadow_model = Mat4::translation(
                c.pos_x.value + 0.08,
                c.pos_y.value - 0.10,
                c.pos_z.value - 0.04,
            )
            .mul(Mat4::rotation_y(c.rot_y.value))
            .mul(Mat4::rotation_x(c.rot_x.value))
            .mul(Mat4::scale(c.scale_w.value * 1.14, c.scale_h.value * 1.14, 1.0));

            let card_bottom_y = c.pos_y.value - c.scale_h.value * 0.5;
            let floor_elevation = (card_bottom_y - floor_y).max(0.02);
            let mid_height = (c.pos_y.value - floor_y).max(0.2);

            let sx = c.pos_x.value + mid_height * 0.14;
            let sz = c.pos_z.value - mid_height * 0.11;
            let spread = 1.0 + floor_elevation * 0.24;
            let shadow_w = c.scale_w.value * 1.18 * spread;
            let shadow_d = (c.scale_h.value * 0.36 + mid_height * 0.26) * spread;
            let floor_shadow_aspect = (shadow_w / shadow_d.max(0.01)).clamp(0.4, 5.0);

            let floor_shadow_model = Mat4::translation(sx, floor_y + 0.002, sz)
                .mul(Mat4::rotation_y(c.rot_y.value))
                .mul(Mat4::rotation_x(-std::f32::consts::FRAC_PI_2))
                .mul(Mat4::scale(shadow_w, shadow_d, 1.0));

            PlateDrawParams {
                kind,
                model: c.current_model,
                shadow_model,
                floor_shadow_model,
                floor_elevation,
                floor_shadow_aspect,
                floor_shadow_opacity: floor_shadow_alpha,
                depth_key: c.pos_z.value,
                opacity: c.opacity.value * fade,
                hover: c.hover.value,
                expand: c.expand.value,
                card_aspect: c.current_aspect,
                curve: c.curve.value,
                art_zoom,
            }
        };

        let mut draw_list: Vec<PlateDrawParams> = self
            .cards
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let zoom = if self.expanded_card == Some(i) {
                    self.zoom_spring.value.clamp(1.0, 2.40)
                } else {
                    1.0
                };
                build_draw_param(PlateKind::Exhibition(i), c, stills_fade, zoom)
            })
            .collect();

        if about_fade > 0.005 {
            for (i, c) in self.dev_cards.iter().enumerate() {
                let zoom = if self.expanded_dev == Some(i) {
                    self.zoom_spring.value.clamp(1.0, 2.40)
                } else {
                    1.0
                };
                draw_list.push(build_draw_param(
                    PlateKind::Developer(i),
                    c,
                    about_fade,
                    zoom,
                ));
            }
        }

        if let Some(ref mut renderer) = self.renderer {
            renderer.render_frame(
                view_proj,
                [self.smooth_ptr_x.value, self.smooth_ptr_y.value],
                ambient_tint,
                secondary_tint,
                self.index_mix.value,
                self.expand_mix.value,
                cam_z,
                tan_half_fov,
                aspect,
                floor_y,
                draw_list,
            );
        }

        liquid_ui::push_backdrop_to_zerowing(
            &self.document,
            &self.canvas,
            false,
            self.width,
            self.height,
            self.dpr,
            self.cinema_mix.value,
            now_s,
            film_tint,
            film_sec,
        );

        animating
    }

    fn sync_hud_dom(&mut self) {
        if let Ok(btns) = self.document.query_selector_all("[data-mode]") {
            for idx in 0..btns.length() {
                if let Some(node) = btns.item(idx) {
                    if let Ok(el) = node.dyn_into::<Element>() {
                        let m = el.get_attribute("data-mode").unwrap_or_default();
                        let active = (m == "overview" && self.view_mode == ViewMode::Overview)
                            || (m == "index" && self.view_mode == ViewMode::Index)
                            || (m == "films" && self.view_mode == ViewMode::Films)
                            || (m == "about" && self.view_mode == ViewMode::About);
                        let _ = el.class_list().toggle_with_force("is-active", active);
                        let _ = el.set_attribute("aria-pressed", if active { "true" } else { "false" });
                    }
                }
            }
        }

        if let Ok(btns) = self.document.query_selector_all("[data-category]") {
            for idx in 0..btns.length() {
                if let Some(node) = btns.item(idx) {
                    if let Ok(el) = node.dyn_into::<Element>() {
                        let c = el.get_attribute("data-category").unwrap_or_default();
                        let active = c == self.active_category.id();
                        let _ = el.class_list().toggle_with_force("is-active", active);
                        let _ = el.set_attribute("aria-pressed", if active { "true" } else { "false" });
                    }
                }
            }
        }

        if let (Some(dock), Some(switch_el)) = (
            self.document
                .query_selector(".hud-bottom-left")
                .ok()
                .flatten(),
            self.document.get_element_by_id("main-mode-switch"),
        ) {
            if self.view_mode == ViewMode::Films {
                if let Some(anchor) = self.document.get_element_by_id("cinema-dock-anchor") {
                    let already_docked = switch_el
                        .parent_element()
                        .map(|p| p.id() == "cinema-dock-anchor")
                        .unwrap_or(false);
                    if !already_docked {
                        let _ = anchor.append_child(&switch_el);
                    }
                }
            } else {
                let already_fixed = switch_el
                    .parent_element()
                    .map(|p| p.class_list().contains("hud-bottom-left"))
                    .unwrap_or(false);
                if !already_fixed {
                    let _ = dock.append_child(&switch_el);
                }
            }
            let hide_dock = self.is_any_expanded()
                || self.auth_open
                || self.view_mode == ViewMode::About
                || self.view_mode == ViewMode::Films;
            let _ = dock.set_attribute("data-hidden", if hide_dock { "true" } else { "false" });
            let align = if self.view_mode == ViewMode::Films { "left" } else { "center" };
            let _ = dock.set_attribute("data-dock-align", align);
        }

        // Keep end-scroll cue hidden so scrolling past the last card never pushes to Videos
        if let Some(end_cue) = self.document.get_element_by_id("end-scroll-cue") {
            let _ = end_cue.set_attribute("data-visible", "false");
        }

        if let Some(pill) = self.document.get_element_by_id("hover-telemetry") {
            if !self.is_any_expanded() && self.view_mode != ViewMode::Films {
                if let Some(h_dev) = self.hovered_dev {
                    let d = &DEVELOPER_TEAM[h_dev];
                    if let Some(label) = self.document.get_element_by_id("hover-telemetry-text") {
                        label.set_text_content(Some(&format!(
                            "{} — {} · {}",
                            d.number, d.name, d.role
                        )));
                    }
                    let _ = pill.class_list().add_1("is-visible");
                } else if let Some(h) = self.hovered_card {
                    let title = if h == 0 && !self.video_state.items.is_empty() {
                        self.video_state.items[0].title.as_str()
                    } else {
                        EXHIBITION_WORKS[h].title
                    };
                    if let Some(label) = self.document.get_element_by_id("hover-telemetry-text") {
                        label.set_text_content(Some(title));
                    }
                    let _ = pill.class_list().add_1("is-visible");
                } else {
                    let _ = pill.class_list().remove_1("is-visible");
                }
            } else {
                let _ = pill.class_list().remove_1("is-visible");
            }
        }

        if let Some(inspect_hud) = self.document.get_element_by_id("inspect-overlay") {
            if let Some(exp_dev) = self.expanded_dev {
                let d = &DEVELOPER_TEAM[exp_dev];
                let _ = inspect_hud.set_attribute("data-open", "true");
                let _ = inspect_hud.set_attribute("aria-hidden", "false");
                if let Some(el) = self.document.get_element_by_id("inspect-num") {
                    el.set_text_content(Some(&format!("PORTRAIT {} · DEVELOPER", d.number)));
                }
                if let Some(el) = self.document.get_element_by_id("inspect-title") {
                    el.set_text_content(Some(d.name));
                }
                if let Some(el) = self.document.get_element_by_id("inspect-meta") {
                    el.set_text_content(Some(d.role));
                }
                if let Some(el) = self.document.get_element_by_id("inspect-note") {
                    el.set_text_content(Some(d.note));
                }
            } else if let Some(exp_idx) = self.expanded_card {
                let w = &EXHIBITION_WORKS[exp_idx];
                let _ = inspect_hud.set_attribute("data-open", "true");
                let _ = inspect_hud.set_attribute("aria-hidden", "false");
                if let Some(el) = self.document.get_element_by_id("inspect-num") {
                    el.set_text_content(Some(&format!("PLATE {} · {}", w.number, w.room)));
                }
                if let Some(el) = self.document.get_element_by_id("inspect-title") {
                    el.set_text_content(Some(w.title));
                }
                if let Some(el) = self.document.get_element_by_id("inspect-meta") {
                    el.set_text_content(Some(&format!(
                        "{}, {} · {} · {}",
                        w.artist, w.year, w.medium, w.dimensions
                    )));
                }
                if let Some(el) = self.document.get_element_by_id("inspect-note") {
                    el.set_text_content(Some(w.note));
                }
            } else {
                let _ = inspect_hud.set_attribute("data-open", "false");
                let _ = inspect_hud.set_attribute("aria-hidden", "true");
            }
        }

        self.sync_auth_dom();
        self.sync_about_dev_label();

        self.last_films_glass = self.cinema_mix.value >= 0.52;
        self.last_about_glass = self.about_mix.value >= 0.45;
        self.last_near_end = self.view_mode == ViewMode::Overview
            && !self.is_any_expanded()
            && self.scroll_spring.target >= ((self.filtered_indices.len().saturating_sub(1)) as f32 - 0.65).max(0.0);
        self.refresh_glass_panes();
        self.sync_scroll_feedback();
    }
}

fn schedule_frame(state: Rc<RefCell<AppState>>) {
    let win_opt = {
        let Ok(mut s) = state.try_borrow_mut() else {
            return;
        };
        if s.raf_pending {
            return;
        }
        s.raf_pending = true;
        s.last_frame_ms = s.window.performance().map(|p| p.now()).unwrap_or(0.0);
        s.window.clone()
    };

    let state_tick = state.clone();
    let cb: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let cb_clone = cb.clone();

    *cb.borrow_mut() = Some(Closure::wrap(Box::new(move |now_ms: f64| {
        let mut should_continue = false;
        let mut win_next: Option<Window> = None;
        if let Ok(mut s) = state_tick.try_borrow_mut() {
            let dt = ((now_ms - s.last_frame_ms) * 0.001).clamp(0.001, 1.0 / 15.0) as f32;
            s.last_frame_ms = now_ms;
            if !s.dragging {
                if !s.is_touch_drag {
                    s.update_raycast_hover();
                }
            } else if s.is_touch_drag && s.view_mode != ViewMode::About {
                s.update_raycast_hover();
            }
            let active = s.render_once(dt);
            should_continue = active || s.dragging;
            if should_continue {
                win_next = Some(s.window.clone());
            } else {
                s.raf_pending = false;
            }
        }
        if should_continue {
            if let Some(ref w) = win_next {
                if let Some(ref f) = *cb_clone.borrow() {
                    let _ = w.request_animation_frame(f.as_ref().unchecked_ref());
                }
            }
        } else {
            let _ = cb_clone.borrow_mut().take();
        }
    }) as Box<dyn FnMut(f64)>));

    {
        let borrow = cb.borrow();
        if let Some(ref f) = *borrow {
            let _ = win_opt.request_animation_frame(f.as_ref().unchecked_ref());
        }
    }
}

fn wire_category_counts(document: &Document) {
    if let Ok(nodes) = document.query_selector_all("[data-category]") {
        for i in 0..nodes.length() {
            if let Some(el) = nodes.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let id = el.get_attribute("data-category").unwrap_or_default();
                let cat = Category::from_id(&id);
                let count = count_in_category(cat);
                el.set_inner_html(&format!(
                    "<span>{}</span><sup>{}</sup>",
                    cat.label().to_uppercase(),
                    count
                ));
            }
        }
    }
}

/// Fetches live video catalog from Rust server `/api/videos` (with fallback `/videos/manifest.json`)
/// so newly posted videos on the server appear automatically without re-compiling WASM.
fn fetch_server_videos(state: Rc<RefCell<AppState>>) {
    let window = { state.borrow().window.clone() };
    let promise = window.fetch_with_str("/api/videos");
    let st_ok = state.clone();
    let st_err = state.clone();

    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            if resp.ok() {
                if let Ok(text_promise) = resp.text() {
                    let st_text = st_ok.clone();
                    let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                        if let Some(json_str) = txt.as_string() {
                            if let Ok(mut s) = st_text.try_borrow_mut() {
                                s.video_state.parse_and_update(&json_str);
                                let new_slugs: Vec<String> =
                                    s.video_state.items.iter().map(|v| v.slug.clone()).collect();
                                if !s.known_video_slugs.is_empty() {
                                    for item in &s.video_state.items {
                                        if !s.known_video_slugs.contains(&item.slug) {
                                            fire_vlog_notification(
                                                &s.window,
                                                &item.title,
                                                &item.poster_landscape,
                                            );
                                        }
                                    }
                                }
                                s.known_video_slugs = new_slugs;
                                s.sync_cinema_stage_dom();
                                s.last_progress_key.clear();
                                s.sync_scroll_feedback();
                            }
                            fetch_comments_for_active(st_text.clone());
                        }
                    }) as Box<dyn FnMut(JsValue)>);
                    let _ = text_promise.then(&on_text);
                    on_text.forget();
                    return;
                }
            }
        }
        fetch_static_manifest(st_ok.clone());
    }) as Box<dyn FnMut(JsValue)>);

    let on_fail = Closure::wrap(Box::new(move |_err: JsValue| {
        fetch_static_manifest(st_err.clone());
    }) as Box<dyn FnMut(JsValue)>);

    let _ = promise.then2(&on_resp, &on_fail);
    on_resp.forget();
    on_fail.forget();
}

fn fetch_static_manifest(state: Rc<RefCell<AppState>>) {
    let window = { state.borrow().window.clone() };
    let promise = window.fetch_with_str("/videos/manifest.json");
    let st_ok = state.clone();
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            if resp.ok() {
                if let Ok(text_promise) = resp.text() {
                    let st_text = st_ok.clone();
                    let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                        if let Some(json_str) = txt.as_string() {
                            if let Ok(mut s) = st_text.try_borrow_mut() {
                                s.video_state.parse_and_update(&json_str);
                                let new_slugs: Vec<String> =
                                    s.video_state.items.iter().map(|v| v.slug.clone()).collect();
                                if !s.known_video_slugs.is_empty() {
                                    for item in &s.video_state.items {
                                        if !s.known_video_slugs.contains(&item.slug) {
                                            fire_vlog_notification(
                                                &s.window,
                                                &item.title,
                                                &item.poster_landscape,
                                            );
                                        }
                                    }
                                }
                                s.known_video_slugs = new_slugs;
                                s.sync_cinema_stage_dom();
                                s.last_progress_key.clear();
                                s.sync_scroll_feedback();
                            }
                            fetch_comments_for_active(st_text.clone());
                        }
                    }) as Box<dyn FnMut(JsValue)>);
                    let _ = text_promise.then(&on_text);
                    on_text.forget();
                }
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then(&on_resp);
    on_resp.forget();
}

fn storage_get(window: &Window, key: &str) -> Option<String> {
    let ls = js_sys::Reflect::get(window, &JsValue::from_str("localStorage")).ok()?;
    if ls.is_null() || ls.is_undefined() {
        return None;
    }
    let get_fn = js_sys::Reflect::get(&ls, &JsValue::from_str("getItem"))
        .ok()?
        .dyn_into::<js_sys::Function>()
        .ok()?;
    get_fn
        .call1(&ls, &JsValue::from_str(key))
        .ok()?
        .as_string()
        .filter(|s| !s.is_empty())
}

fn storage_set(window: &Window, key: &str, val: &str) {
    if let Ok(ls) = js_sys::Reflect::get(window, &JsValue::from_str("localStorage")) {
        if let Ok(set_fn) = js_sys::Reflect::get(&ls, &JsValue::from_str("setItem"))
            .and_then(|v| v.dyn_into::<js_sys::Function>())
        {
            let _ = set_fn.call2(&ls, &JsValue::from_str(key), &JsValue::from_str(val));
        }
    }
}

fn storage_remove(window: &Window, key: &str) {
    if let Ok(ls) = js_sys::Reflect::get(window, &JsValue::from_str("localStorage")) {
        if let Ok(rm_fn) = js_sys::Reflect::get(&ls, &JsValue::from_str("removeItem"))
            .and_then(|v| v.dyn_into::<js_sys::Function>())
        {
            let _ = rm_fn.call1(&ls, &JsValue::from_str(key));
        }
    }
}

fn json_escape_client(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn html_escape_client(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn extract_json_str_client(obj: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let kp = obj.find(&needle)?;
    let after = &obj[kp + needle.len()..];
    let cp = after.find(':')?;
    let rest = after[cp + 1..].trim_start();
    if !rest.starts_with('"') {
        return None;
    }
    let body = &rest[1..];
    let mut out = String::new();
    let mut esc = false;
    for ch in body.chars() {
        if esc {
            out.push(ch);
            esc = false;
        } else if ch == '\\' {
            esc = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

fn set_feedback(doc: &Document, id: &str, msg: &str) {
    if let Some(el) = doc.get_element_by_id(id) {
        el.set_text_content(Some(msg));
    }
}

fn render_comments_from_json(doc: &Document, json_text: &str) {
    let Some(list_el) = doc.get_element_by_id("comments-list") else {
        return;
    };
    let mut html = String::new();
    let mut count = 0usize;
    let mut idx = json_text.find("\"comments\"").unwrap_or(0);
    while let Some(pos) = json_text[idx..].find('{') {
        let obj_start = idx + pos;
        let Some(end_rel) = json_text[obj_start..].find('}') else {
            break;
        };
        let obj = &json_text[obj_start..=obj_start + end_rel];
        idx = obj_start + end_rel + 1;
        if let (Some(handle), Some(text)) = (
            extract_json_str_client(obj, "handle"),
            extract_json_str_client(obj, "text"),
        ) {
            count += 1;
            html.push_str(&format!(
                r#"<div class="comment-item"><div class="comment-item__meta"><span>@{}</span></div><p class="comment-item__text">{}</p></div>"#,
                html_escape_client(&handle),
                html_escape_client(&text)
            ));
        }
    }
    if count == 0 {
        html.push_str(r#"<p class="comments-empty">No comments yet. Start the conversation.</p>"#);
    }
    list_el.set_inner_html(&html);
    if let Some(heading) = doc.get_element_by_id("comments-heading") {
        heading.set_text_content(Some(&format!("COMMENTS ({})", count)));
    }
}

fn fetch_comments_for_active(state: Rc<RefCell<AppState>>) {
    let (window, doc, slug) = {
        let s = state.borrow();
        let slug = s
            .video_state
            .items
            .get(s.video_state.active_index)
            .map(|v| v.slug.clone())
            .unwrap_or_default();
        (s.window.clone(), s.document.clone(), slug)
    };
    if slug.is_empty() {
        return;
    }
    let url = format!("/api/comments?slug={}", slug);
    let promise = window.fetch_with_str(&url);
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            if resp.ok() {
                if let Ok(text_promise) = resp.text() {
                    let doc_c = doc.clone();
                    let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                        if let Some(json_str) = txt.as_string() {
                            render_comments_from_json(&doc_c, &json_str);
                        }
                    }) as Box<dyn FnMut(JsValue)>);
                    let _ = text_promise.then(&on_text);
                    on_text.forget();
                }
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then(&on_resp);
    on_resp.forget();
}

fn notification_permission(window: &Window) -> String {
    let Ok(notif) = js_sys::Reflect::get(window, &JsValue::from_str("Notification")) else {
        return "unsupported".into();
    };
    if notif.is_null() || notif.is_undefined() {
        return "unsupported".into();
    }
    js_sys::Reflect::get(&notif, &JsValue::from_str("permission"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_else(|| "default".into())
}

fn request_notification_permission(state: Rc<RefCell<AppState>>) {
    let window = { state.borrow().window.clone() };
    let Ok(notif) = js_sys::Reflect::get(&window, &JsValue::from_str("Notification")) else {
        return;
    };
    let Ok(req_fn) = js_sys::Reflect::get(&notif, &JsValue::from_str("requestPermission"))
        .and_then(|v| v.dyn_into::<js_sys::Function>())
    else {
        return;
    };
    if let Ok(prom_val) = req_fn.call0(&notif) {
        if let Ok(prom) = prom_val.dyn_into::<js_sys::Promise>() {
            let st_ok = state.clone();
            let cb = Closure::wrap(Box::new(move |_: JsValue| {
                if let Ok(s) = st_ok.try_borrow() {
                    s.sync_auth_dom();
                }
            }) as Box<dyn FnMut(JsValue)>);
            let _ = prom.then(&cb);
            cb.forget();
        }
    }
}

fn fire_vlog_notification(window: &Window, title: &str, poster: &str) {
    if notification_permission(window) != "granted" {
        return;
    }
    let Ok(notif_ctor) = js_sys::Reflect::get(window, &JsValue::from_str("Notification"))
        .and_then(|v| v.dyn_into::<js_sys::Function>())
    else {
        return;
    };
    let opts = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&opts, &JsValue::from_str("body"), &JsValue::from_str(title));
    if !poster.is_empty() {
        let _ = js_sys::Reflect::set(&opts, &JsValue::from_str("icon"), &JsValue::from_str(poster));
    }
    let args = js_sys::Array::of2(&JsValue::from_str("New Vlog Published"), &opts);
    let _ = js_sys::Reflect::construct(&notif_ctor, &args);
}

fn fetch_user_profile(state: Rc<RefCell<AppState>>) {
    let (window, token) = {
        let s = state.borrow();
        (s.window.clone(), s.auth_token.clone())
    };
    let Some(tok) = token else {
        return;
    };
    let init = web_sys::RequestInit::new();
    init.set_method("GET");
    let headers = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &headers,
        &JsValue::from_str("Authorization"),
        &JsValue::from_str(&format!("Bearer {}", tok)),
    );
    init.set_headers(&headers);
    let promise = window.fetch_with_str_and_init("/api/auth/me", &init);
    let st_ok = state.clone();
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            let status = resp.status();
            if status == 401 {
                if let Ok(mut s) = st_ok.try_borrow_mut() {
                    storage_remove(&s.window, "gn_auth_token");
                    storage_remove(&s.window, "gn_auth_handle");
                    storage_remove(&s.window, "gn_auth_email");
                    s.auth_token = None;
                    s.auth_handle = None;
                    s.auth_email = None;
                    s.auth_open = true;
                    s.sync_hud_dom();
                }
                return;
            }
            if resp.ok() {
                if let Ok(tp) = resp.text() {
                    let st_t = st_ok.clone();
                    let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                        let s_txt = txt.as_string().unwrap_or_default();
                        if let Ok(mut s) = st_t.try_borrow_mut() {
                            if let Some(h) = extract_json_str_client(&s_txt, "handle") {
                                storage_set(&s.window, "gn_auth_handle", &h);
                                s.auth_handle = Some(h);
                            }
                            if let Some(em) = extract_json_str_client(&s_txt, "email") {
                                storage_set(&s.window, "gn_auth_email", &em);
                                s.auth_email = Some(em);
                            }
                            if let Some(cnt_pos) = s_txt.find("\"commentCount\":") {
                                let digits: String = s_txt[cnt_pos + 15..]
                                    .chars()
                                    .skip_while(|c| c.is_whitespace())
                                    .take_while(|c| c.is_ascii_digit())
                                    .collect();
                                if let Ok(n) = digits.parse::<usize>() {
                                    s.auth_comment_count = n;
                                }
                            }
                            s.sync_auth_dom();
                        }
                    }) as Box<dyn FnMut(JsValue)>);
                    let _ = tp.then(&on_text);
                    on_text.forget();
                }
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then(&on_resp);
    on_resp.forget();
}

fn fetch_public_config(state: Rc<RefCell<AppState>>) {
    let window = { state.borrow().window.clone() };
    let promise = window.fetch_with_str("/api/config");
    let st_ok = state.clone();
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            if resp.ok() {
                if let Ok(tp) = resp.text() {
                    let st_t = st_ok.clone();
                    let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                        let s_txt = txt.as_string().unwrap_or_default();
                        if let Ok(mut s) = st_t.try_borrow_mut() {
                            if let Some(u) = extract_json_str_client(&s_txt, "supabaseUrl") {
                                s.supabase_url = u;
                            }
                            if let Some(k) = extract_json_str_client(&s_txt, "supabaseAnonKey") {
                                s.supabase_anon_key = k;
                            }
                        }
                    }) as Box<dyn FnMut(JsValue)>);
                    let _ = tp.then(&on_text);
                    on_text.forget();
                }
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then(&on_resp);
    on_resp.forget();
}

fn check_oauth_hash_callback(state: Rc<RefCell<AppState>>) {
    let (window, doc, hash) = {
        let s = state.borrow();
        let loc = js_sys::Reflect::get(&s.window, &JsValue::from_str("location")).ok();
        let h = loc
            .and_then(|l| js_sys::Reflect::get(&l, &JsValue::from_str("hash")).ok())
            .and_then(|v| v.as_string())
            .unwrap_or_default();
        (s.window.clone(), s.document.clone(), h)
    };
    if !hash.contains("access_token=") {
        return;
    }
    let clean = hash.trim_start_matches('#');
    let mut access_token = None;
    for pair in clean.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == "access_token" && !v.is_empty() {
                access_token = Some(v.to_string());
                break;
            }
        }
    }
    let Some(sb_tok) = access_token else {
        return;
    };

    // Strip #access_token=... from the URL bar right away
    if let Ok(hist) = js_sys::Reflect::get(&window, &JsValue::from_str("history")) {
        if let Ok(replace_fn) = js_sys::Reflect::get(&hist, &JsValue::from_str("replaceState"))
            .and_then(|v| v.dyn_into::<js_sys::Function>())
        {
            let _ = replace_fn.call3(&hist, &JsValue::NULL, &JsValue::from_str(""), &JsValue::from_str("/"));
        }
    }

    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    let headers = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &headers,
        &JsValue::from_str("Authorization"),
        &JsValue::from_str(&format!("Bearer {}", sb_tok)),
    );
    init.set_headers(&headers);

    let promise = window.fetch_with_str_and_init("/api/auth/supabase", &init);
    let st_ok = state.clone();
    let doc_ok = doc.clone();
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            let ok = resp.ok();
            if let Ok(tp) = resp.text() {
                let st_t = st_ok.clone();
                let doc_t = doc_ok.clone();
                let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                    let s_txt = txt.as_string().unwrap_or_default();
                    if ok {
                        if let (Some(token), Some(handle)) = (
                            extract_json_str_client(&s_txt, "token"),
                            extract_json_str_client(&s_txt, "handle"),
                        ) {
                            let email = extract_json_str_client(&s_txt, "email");
                            if let Ok(mut s) = st_t.try_borrow_mut() {
                                storage_set(&s.window, "gn_auth_token", &token);
                                storage_set(&s.window, "gn_auth_handle", &handle);
                                if let Some(ref em) = email {
                                    storage_set(&s.window, "gn_auth_email", em);
                                }
                                s.auth_token = Some(token);
                                s.auth_handle = Some(handle);
                                s.auth_email = email;
                                s.auth_open = false;
                                s.sync_hud_dom();
                            }
                            set_feedback(&doc_t, "auth-feedback", "");
                            set_feedback(&doc_t, "comment-feedback", "");
                            if notification_permission(&st_t.borrow().window) == "default" {
                                request_notification_permission(st_t.clone());
                            }
                        }
                    } else {
                        set_feedback(&doc_t, "auth-feedback", "Google sign-in verification failed.");
                    }
                }) as Box<dyn FnMut(JsValue)>);
                let _ = tp.then(&on_text);
                on_text.forget();
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then(&on_resp);
    on_resp.forget();
}

fn start_google_oauth(state: Rc<RefCell<AppState>>) {
    let (window, doc, sb_url) = {
        let s = state.borrow();
        (s.window.clone(), s.document.clone(), s.supabase_url.clone())
    };
    if sb_url.is_empty() {
        set_feedback(&doc, "auth-feedback", "Supabase URL not configured in .env yet.");
        return;
    }
    let origin = js_sys::Reflect::get(&window, &JsValue::from_str("location"))
        .ok()
        .and_then(|l| js_sys::Reflect::get(&l, &JsValue::from_str("origin")).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_else(|| "http://localhost:4173".to_string());
    let auth_url = format!(
        "{}/auth/v1/authorize?provider=google&redirect_to={}/",
        sb_url.trim_end_matches('/'),
        origin
    );
    if let Ok(loc) = js_sys::Reflect::get(&window, &JsValue::from_str("location")) {
        let _ = js_sys::Reflect::set(&loc, &JsValue::from_str("href"), &JsValue::from_str(&auth_url));
    }
}

fn submit_auth_login(state: Rc<RefCell<AppState>>) {
    let (window, doc, identifier, sb_url, sb_key) = {
        let s = state.borrow();
        let val = s
            .document
            .get_element_by_id("auth-identifier-input")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            .map(|i| i.value().trim().to_string())
            .unwrap_or_default();
        (
            s.window.clone(),
            s.document.clone(),
            val,
            s.supabase_url.clone(),
            s.supabase_anon_key.clone(),
        )
    };
    if !identifier.contains('@') || identifier.len() < 5 {
        set_feedback(&doc, "auth-feedback", "Please enter a valid email address.");
        return;
    }
    // Real email verification via Supabase Magic Link when configured
    if !sb_url.is_empty() && !sb_key.is_empty() {
        set_feedback(&doc, "auth-feedback", "Sending verification link…");
        let origin = js_sys::Reflect::get(&window, &JsValue::from_str("location"))
            .ok()
            .and_then(|l| js_sys::Reflect::get(&l, &JsValue::from_str("origin")).ok())
            .and_then(|v| v.as_string())
            .unwrap_or_else(|| "http://localhost:4173".to_string());
        let otp_url = format!("{}/auth/v1/otp", sb_url.trim_end_matches('/'));
        let body = format!(
            "{{\"email\":\"{}\",\"create_user\":true,\"options\":{{\"emailRedirectTo\":\"{}/\"}}}}",
            json_escape_client(&identifier),
            json_escape_client(&origin)
        );
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        init.set_body(&JsValue::from_str(&body));
        let headers = js_sys::Object::new();
        let _ = js_sys::Reflect::set(&headers, &JsValue::from_str("Content-Type"), &JsValue::from_str("application/json"));
        let _ = js_sys::Reflect::set(&headers, &JsValue::from_str("apikey"), &JsValue::from_str(&sb_key));
        init.set_headers(&headers);

        let promise = window.fetch_with_str_and_init(&otp_url, &init);
        let doc_ok = doc.clone();
        let doc_err = doc.clone();
        let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
            if let Ok(resp) = val.dyn_into::<Response>() {
                if resp.ok() {
                    set_feedback(&doc_ok, "auth-feedback", "Check your email inbox and click the sign-in link.");
                } else {
                    set_feedback(&doc_ok, "auth-feedback", "Could not send link. Try again or use Google.");
                }
            }
        }) as Box<dyn FnMut(JsValue)>);
        let on_fail = Closure::wrap(Box::new(move |_e: JsValue| {
            set_feedback(&doc_err, "auth-feedback", "Could not reach Supabase Auth.");
        }) as Box<dyn FnMut(JsValue)>);
        let _ = promise.then2(&on_resp, &on_fail);
        on_resp.forget();
        on_fail.forget();
        return;
    }
    set_feedback(&doc, "auth-feedback", "Signing in…");
    let body = format!("{{\"identifier\":\"{}\"}}", json_escape_client(&identifier));
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_body(&JsValue::from_str(&body));
    let headers = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &headers,
        &JsValue::from_str("Content-Type"),
        &JsValue::from_str("application/json"),
    );
    init.set_headers(&headers);

    let promise = window.fetch_with_str_and_init("/api/auth/login", &init);
    let st_ok = state.clone();
    let doc_ok = doc.clone();
    let doc_err = doc.clone();
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            let ok = resp.ok();
            if let Ok(tp) = resp.text() {
                let st_t = st_ok.clone();
                let doc_t = doc_ok.clone();
                let on_text = Closure::wrap(Box::new(move |txt: JsValue| {
                    let s_txt = txt.as_string().unwrap_or_default();
                    if ok {
                        if let (Some(token), Some(handle)) = (
                            extract_json_str_client(&s_txt, "token"),
                            extract_json_str_client(&s_txt, "handle"),
                        ) {
                            let email = extract_json_str_client(&s_txt, "email");
                            if let Ok(mut s) = st_t.try_borrow_mut() {
                                storage_set(&s.window, "gn_auth_token", &token);
                                storage_set(&s.window, "gn_auth_handle", &handle);
                                if let Some(ref em) = email {
                                    storage_set(&s.window, "gn_auth_email", em);
                                }
                                s.auth_token = Some(token);
                                s.auth_handle = Some(handle);
                                s.auth_email = email;
                                s.auth_open = false;
                                s.sync_hud_dom();
                            }
                            set_feedback(&doc_t, "auth-feedback", "");
                            set_feedback(&doc_t, "comment-feedback", "");
                            if notification_permission(&st_t.borrow().window) == "default" {
                                request_notification_permission(st_t.clone());
                            }
                        }
                    } else {
                        let err = extract_json_str_client(&s_txt, "error")
                            .unwrap_or_else(|| "Sign-in failed. Please try again.".into());
                        set_feedback(&doc_t, "auth-feedback", &err);
                    }
                }) as Box<dyn FnMut(JsValue)>);
                let _ = tp.then(&on_text);
                on_text.forget();
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let on_fail = Closure::wrap(Box::new(move |_e: JsValue| {
        set_feedback(&doc_err, "auth-feedback", "Could not reach server.");
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then2(&on_resp, &on_fail);
    on_resp.forget();
    on_fail.forget();
}

fn submit_auth_logout(state: Rc<RefCell<AppState>>) {
    let (window, token) = {
        let mut s = state.borrow_mut();
        storage_remove(&s.window, "gn_auth_token");
        storage_remove(&s.window, "gn_auth_handle");
        storage_remove(&s.window, "gn_auth_email");
        let tok = s.auth_token.take();
        s.auth_handle = None;
        s.auth_email = None;
        s.auth_comment_count = 0;
        s.auth_open = true;
        s.sync_hud_dom();
        (s.window.clone(), tok)
    };
    if let Some(tok) = token {
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        let headers = js_sys::Object::new();
        let _ = js_sys::Reflect::set(
            &headers,
            &JsValue::from_str("Authorization"),
            &JsValue::from_str(&format!("Bearer {}", tok)),
        );
        init.set_headers(&headers);
        let p = window.fetch_with_str_and_init("/api/auth/logout", &init);
        swallow_rejection(p);
    }
}

fn submit_comment(state: Rc<RefCell<AppState>>) {
    let (window, doc, slug, token, text) = {
        let mut s = state.borrow_mut();
        let tok = s.auth_token.clone();
        if tok.is_none() {
            s.auth_open = true;
            s.sync_hud_dom();
            set_feedback(&s.document, "auth-feedback", "Please sign in first to comment.");
            return;
        }
        let slug = s
            .video_state
            .items
            .get(s.video_state.active_index)
            .map(|v| v.slug.clone())
            .unwrap_or_default();
        let text = s
            .document
            .get_element_by_id("comment-input")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            .map(|i| i.value().trim().to_string())
            .unwrap_or_default();
        (s.window.clone(), s.document.clone(), slug, tok.unwrap_or_default(), text)
    };
    if text.is_empty() {
        set_feedback(&doc, "comment-feedback", "Write something before posting.");
        return;
    }
    set_feedback(&doc, "comment-feedback", "Posting…");
    let body = format!(
        "{{\"slug\":\"{}\",\"text\":\"{}\"}}",
        json_escape_client(&slug),
        json_escape_client(&text)
    );
    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_body(&JsValue::from_str(&body));
    let headers = js_sys::Object::new();
    let _ = js_sys::Reflect::set(
        &headers,
        &JsValue::from_str("Content-Type"),
        &JsValue::from_str("application/json"),
    );
    let _ = js_sys::Reflect::set(
        &headers,
        &JsValue::from_str("Authorization"),
        &JsValue::from_str(&format!("Bearer {}", token)),
    );
    init.set_headers(&headers);

    let promise = window.fetch_with_str_and_init("/api/comments", &init);
    let st_ok = state.clone();
    let doc_ok = doc.clone();
    let doc_err = doc.clone();
    let on_resp = Closure::wrap(Box::new(move |val: JsValue| {
        if let Ok(resp) = val.dyn_into::<Response>() {
            if resp.ok() {
                if let Some(input) = doc_ok
                    .get_element_by_id("comment-input")
                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                {
                    input.set_value("");
                }
                set_feedback(&doc_ok, "comment-feedback", "Posted.");
                if let Ok(mut s) = st_ok.try_borrow_mut() {
                    s.auth_comment_count += 1;
                    s.sync_auth_dom();
                }
                fetch_comments_for_active(st_ok.clone());
            } else {
                set_feedback(&doc_ok, "comment-feedback", "Please sign in again to post.");
            }
        }
    }) as Box<dyn FnMut(JsValue)>);
    let on_fail = Closure::wrap(Box::new(move |_e: JsValue| {
        set_feedback(&doc_err, "comment-feedback", "Could not reach server.");
    }) as Box<dyn FnMut(JsValue)>);
    let _ = promise.then2(&on_resp, &on_fail);
    on_resp.forget();
    on_fail.forget();
}

#[wasm_bindgen(start)]
pub fn start() -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("No global window")?;
    let document = window.document().ok_or("No document")?;

    wire_category_counts(&document);

    let canvas = document
        .get_element_by_id("liquid-stage")
        .ok_or("Missing #liquid-stage canvas")?
        .dyn_into::<HtmlCanvasElement>()?;

    let state = Rc::new(RefCell::new(AppState::new(
        window.clone(),
        document.clone(),
        canvas.clone(),
    )));

    // Bind live canvas backdrop as soon as `@zerowing/liquid-glass` defines `<liquid-glass>`
    if let Ok(ce) = js_sys::Reflect::get(&window, &JsValue::from_str("customElements")) {
        if let Ok(wd) = js_sys::Reflect::get(&ce, &JsValue::from_str("whenDefined")) {
            if let Some(wd_fn) = wd.dyn_ref::<js_sys::Function>() {
                if let Ok(prom_val) = wd_fn.call1(&ce, &JsValue::from_str("liquid-glass")) {
                    if let Ok(prom) = prom_val.dyn_into::<js_sys::Promise>() {
                        let st_ready = state.clone();
                        let on_ready = Closure::wrap(Box::new(move |_: JsValue| {
                            schedule_frame(st_ready.clone());
                        }) as Box<dyn FnMut(JsValue)>);
                        let _ = prom.then(&on_ready);
                        on_ready.forget();
                    }
                }
            }
        }
    }

    // Load public Supabase config, refresh profile, & handle OAuth / Email link redirect callback
    fetch_public_config(state.clone());
    fetch_user_profile(state.clone());
    check_oauth_hash_callback(state.clone());

    // Fetch live posted films immediately + poll cleanly for new uploads while viewing
    fetch_server_videos(state.clone());
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move || {
            fetch_server_videos(st.clone());
        }) as Box<dyn FnMut()>);
        let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            30000,
        );
        cb.forget();
    }

    // 0. WebGL Context Loss & Restoration
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::Event| {
            e.prevent_default();
            if let Ok(mut s) = st.try_borrow_mut() {
                web_sys::console::warn_1(&JsValue::from_str(
                    "WebGL2 context lost — switching smoothly to 3D DOM fallback",
                ));
                s.enter_fallback_3d();
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(web_sys::Event)>);
        canvas.add_event_listener_with_callback("webglcontextlost", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |_e: web_sys::Event| {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.try_restore_webgl2();
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(web_sys::Event)>);
        canvas.add_event_listener_with_callback("webglcontextrestored", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.resize();
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut()>);
        document.add_event_listener_with_callback("visibilitychange", cb.as_ref().unchecked_ref())?;
        window.add_event_listener_with_callback("focus", cb.as_ref().unchecked_ref())?;
        window.add_event_listener_with_callback("pageshow", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 1. Progressive decoded artwork watcher + resize guarantee
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move || {
            let need = if let Ok(mut s) = st.try_borrow_mut() {
                let mut check_loss = false;
                if let Some(ref r) = s.renderer {
                    let _ = r;
                    check_loss = !s.using_fallback_3d;
                }
                let need_zerowing_bind = s
                    .document
                    .get_element_by_id("app-glass")
                    .and_then(|e| e.get_attribute("data-zerowing-ready"))
                    .is_none();
                if need_zerowing_bind {
                    true
                } else if check_loss
                    && s.canvas
                        .get_context("webgl2")
                        .ok()
                        .flatten()
                        .and_then(|c| c.dyn_into::<GL>().ok())
                        .map(|g| g.is_context_lost())
                        .unwrap_or(false)
                {
                    s.enter_fallback_3d();
                    true
                } else {
                    if s.canvas.client_width() > 0
                        && ((s.canvas.client_width() as f32 - s.width).abs() > 2.0
                            || (s.canvas.client_height() as f32 - s.height).abs() > 2.0)
                    {
                        s.resize();
                        true
                    } else if let Some(ref r) = s.renderer {
                        r.consume_dirty()
                    } else {
                        false
                    }
                }
            } else {
                false
            };
            if need {
                schedule_frame(st.clone());
            }
        }) as Box<dyn FnMut()>);
        let _ = window.set_interval_with_callback_and_timeout_and_arguments_0(
            cb.as_ref().unchecked_ref(),
            90,
        );
        cb.forget();
    }

    // 2. Window resize (auto switches landscape/portrait videos seamlessly!)
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.resize();
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut()>);
        window.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 3. Global Window Pointer Move (reactive Liquid Glass rims + 3D parallax & inertial drag)
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: PointerEvent| {
            if let Ok(mut s) = st.try_borrow_mut() {
                let cx = e.client_x() as f32;
                let cy = e.client_y() as f32;
                let is_touch = e.pointer_type() == "touch";
                let rect = s.canvas.get_bounding_client_rect();
                let rw = if rect.width() > 1.0 { rect.width() as f32 } else { s.width.max(1.0) };
                let rh = if rect.height() > 1.0 { rect.height() as f32 } else { s.height.max(1.0) };
                let nx = ((cx - rect.left() as f32) / rw) * 2.0 - 1.0;
                let ny = -(((cy - rect.top() as f32) / rh) * 2.0 - 1.0);
                if !is_touch || s.dragging {
                    s.pointer_ndc = [nx, ny];
                    s.pointer_inside = true;
                }

                if s.dragging {
                    let dx = cx - s.last_drag_x;
                    let dy = cy - s.last_drag_y;
                    let now = s.window.performance().map(|p| p.now()).unwrap_or(0.0);
                    let dt_s = ((now - s.last_drag_ms) * 0.001).clamp(0.004, 0.08) as f32;
                    s.last_drag_x = cx;
                    s.last_drag_y = cy;
                    s.last_drag_ms = now;

                    if s.is_any_expanded() {
                        s.inspect_yaw.target =
                            (s.inspect_yaw.target + dx * 0.0055).clamp(-0.55, 0.55);
                        s.inspect_pitch.target =
                            (s.inspect_pitch.target - dy * 0.0055).clamp(-0.42, 0.42);
                    } else if s.view_mode == ViewMode::About {
                        let sensitivity = 1.0 / (s.width * 0.40).clamp(150.0, 340.0);
                        let delta_orbit = -dx * sensitivity;
                        let inst_vel = (delta_orbit / dt_s).clamp(-10.0, 10.0);
                        s.drag_vel = s.drag_vel * 0.55 + inst_vel * 0.45;
                        s.dev_orbit.target += delta_orbit;
                        s.dev_orbit.value += delta_orbit * 0.62;
                        let n = DEVELOPER_TEAM.len() as isize;
                        let nearest = (s.dev_orbit.target.round() as isize).rem_euclid(n) as usize;
                        if nearest != s.active_dev_idx {
                            s.active_dev_idx = nearest;
                            s.sync_about_dev_label();
                        }
                        s.hovered_dev = Some(nearest);
                    } else {
                        let gain = if is_touch {
                            (2.85 / s.height.max(520.0)).clamp(0.0058, 0.0096)
                        } else {
                            0.010
                        };
                        let delta_scroll = -dy * gain - dx * (gain * 0.5);
                        let inst_vel = (delta_scroll / dt_s).clamp(-14.0, 14.0);
                        s.drag_vel = s.drag_vel * 0.55 + inst_vel * 0.45;
                        if is_touch {
                            s.direct_touch_scroll(delta_scroll);
                        } else {
                            s.advance_cascade_or_enter_films(delta_scroll);
                        }
                    }
                }
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(PointerEvent)>);
        window.add_event_listener_with_callback("pointermove", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 4. Pointer Down
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: PointerEvent| {
            if e.pointer_type() != "touch" && e.button() > 0 {
                return;
            }
            if let Ok(mut s) = st.try_borrow_mut() {
                let is_touch = e.pointer_type() == "touch";
                s.is_touch_drag = is_touch;
                s.touch_release_seq = s.touch_release_seq.wrapping_add(1);
                s.drag_vel = 0.0;
                s.drag_start_orbit = s.dev_orbit.target;
                s.down_x = e.client_x() as f32;
                s.down_y = e.client_y() as f32;
                s.last_drag_x = s.down_x;
                s.last_drag_y = s.down_y;
                let now = s.window.performance().map(|p| p.now()).unwrap_or(0.0);
                s.down_time = now;
                s.last_drag_ms = now;
                s.dragging = true;

                let rect = s.canvas.get_bounding_client_rect();
                let rw = if rect.width() > 1.0 { rect.width() as f32 } else { s.width.max(1.0) };
                let rh = if rect.height() > 1.0 { rect.height() as f32 } else { s.height.max(1.0) };
                s.pointer_ndc = [
                    ((s.down_x - rect.left() as f32) / rw) * 2.0 - 1.0,
                    -(((s.down_y - rect.top() as f32) / rh) * 2.0 - 1.0),
                ];
                s.pointer_inside = true;
                if is_touch && !s.is_any_expanded() && s.view_mode != ViewMode::About {
                    s.update_raycast_hover();
                }
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(PointerEvent)>);
        canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 5. Window Pointer Up & Pointer Cancel (supports full 1:1 release + liquid-glass smooth fade)
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: PointerEvent| {
            let is_touch_ev = e.pointer_type() == "touch";
            let is_cancel = e.type_() == "pointercancel";
            let mut schedule_glass_leave: Option<(Window, u32)> = None;

            if let Ok(mut s) = st.try_borrow_mut() {
                if s.dragging {
                    s.dragging = false;
                    let dx = e.client_x() as f32 - s.down_x;
                    let dy = e.client_y() as f32 - s.down_y;
                    let elapsed = s.window.performance().map(|p| p.now()).unwrap_or(0.0) - s.down_time;
                    let tap_limit = if s.is_touch_drag { 16.0 } else { 7.0 };

                    if !is_cancel && (dx * dx + dy * dy).sqrt() < tap_limit && elapsed < 500.0 {
                        let cx = e.client_x() as f32;
                        let cy = e.client_y() as f32;
                        let rect = s.canvas.get_bounding_client_rect();
                        let rw = if rect.width() > 1.0 { rect.width() as f32 } else { s.width.max(1.0) };
                        let rh = if rect.height() > 1.0 { rect.height() as f32 } else { s.height.max(1.0) };
                        s.pointer_ndc = [
                            ((cx - rect.left() as f32) / rw) * 2.0 - 1.0,
                            -(((cy - rect.top() as f32) / rh) * 2.0 - 1.0),
                        ];
                        s.pointer_inside = true;

                        if s.is_any_expanded() {
                            let (vp, _) = s.camera_matrices();
                            let active_model = if let Some(exp) = s.expanded_card {
                                Some(s.cards[exp].current_model)
                            } else if let Some(exp_dev) = s.expanded_dev {
                                Some(s.dev_cards[exp_dev].current_model)
                            } else {
                                None
                            };
                            let hit_expanded = if let (Some(inv), Some(model)) = (vp.inverse(), active_model) {
                                raycast_unit_quad(
                                    s.pointer_ndc[0],
                                    s.pointer_ndc[1],
                                    inv,
                                    model,
                                )
                                .is_some()
                            } else {
                                false
                            };
                            if !hit_expanded {
                                s.close_inspect();
                            }
                        } else {
                            s.update_raycast_hover();
                            if let Some(hit_dev) = s.hovered_dev {
                                if s.is_touch_drag && hit_dev != s.active_dev_idx {
                                    s.rotate_dev_orbit_to(hit_dev);
                                } else {
                                    s.open_inspect_dev(hit_dev);
                                }
                            } else if let Some(hit) = s.hovered_card {
                                if hit == 0 {
                                    s.video_state.active_index = 0;
                                    s.video_state.is_playing = true;
                                    s.enter_films();
                                    drop(s);
                                    fetch_comments_for_active(st.clone());
                                    schedule_frame(st.clone());
                                    return;
                                }
                            }
                        }
                    } else if !s.is_any_expanded() && s.view_mode == ViewMode::About {
                        let base = s.dev_orbit.target;
                        let snapped = if !is_cancel && s.drag_vel.abs() > 0.55 {
                            let proj = base + (s.drag_vel * 0.22).clamp(-0.90, 0.90);
                            let mut r = proj.round();
                            if (r - s.drag_start_orbit.round()).abs() < 0.5 {
                                r += s.drag_vel.signum();
                            }
                            r
                        } else {
                            base.round()
                        };
                        s.dev_orbit.target = snapped;
                        if !is_cancel {
                            s.dev_orbit.velocity = (s.drag_vel * 0.65).clamp(-6.0, 6.0);
                        }
                        let n = DEVELOPER_TEAM.len() as isize;
                        s.active_dev_idx = (snapped as isize).rem_euclid(n) as usize;
                        s.sync_about_dev_label();
                    } else if !s.is_any_expanded() && s.view_mode != ViewMode::Films && s.view_mode != ViewMode::About {
                        let glide = (s.drag_vel * 0.28).clamp(-3.2, 3.2);
                        if glide.abs() > 0.05 {
                            s.advance_cascade_or_enter_films(glide);
                            s.scroll_spring.velocity = s.drag_vel * 0.55;
                        }
                        let max_scroll = s.max_scroll_for_mode();
                        let mut clamped = s.scroll_spring.target.clamp(0.0, max_scroll);
                        if s.is_touch_drag
                            && s.width < 760.0
                            && s.view_mode == ViewMode::Overview
                            && s.end_overscroll <= 0.01
                        {
                            let biased = if s.drag_vel > 0.35 {
                                clamped + 0.26
                            } else if s.drag_vel < -0.35 {
                                clamped - 0.26
                            } else {
                                clamped
                            };
                            clamped = biased.round().clamp(0.0, max_scroll);
                        }
                        s.scroll_spring.target = clamped;
                    }

                    if s.is_touch_drag {
                        s.pointer_inside = false;
                        s.hovered_card = None;
                        s.hovered_dev = None;
                    }
                    s.drag_vel = 0.0;
                }

                if is_touch_ev {
                    s.touch_release_seq = s.touch_release_seq.wrapping_add(1);
                    schedule_glass_leave = Some((s.window.clone(), s.touch_release_seq));
                }
            }

            if let Some((win, seq)) = schedule_glass_leave {
                let st_leave = st.clone();
                let leave_cb = Closure::once(move || {
                    if let Ok(s) = st_leave.try_borrow() {
                        if !s.dragging && s.touch_release_seq == seq {
                            liquid_ui::dispatch_glass_pointer_leave(&s.document);
                        }
                    }
                });
                let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                    leave_cb.as_ref().unchecked_ref(),
                    165,
                );
                leave_cb.forget();
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(PointerEvent)>);
        window.add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())?;
        window.add_event_listener_with_callback("pointercancel", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 6. Native 120Hz compositor scrolling for Videos pavilion
    // (updates only header visibility on threshold crossings — zero blur/glass churn per pixel)
    if let Some(cinema_el) = document.get_element_by_id("cinema-stage") {
        let st = state.clone();
        let cinema_c = cinema_el.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let Ok(mut s) = st.try_borrow_mut() {
                if s.view_mode != ViewMode::Films {
                    return;
                }
                let y = cinema_c.scroll_top();
                let hide_threshold = if s.width < 760.0 { 10 } else { 12 };
                let show_threshold = if s.width < 760.0 { 6 } else { 8 };
                if y > hide_threshold && !s.header_hidden {
                    s.header_hidden = true;
                    if let Some(hdr) = s.document.get_element_by_id("main-header") {
                        let _ = hdr.set_attribute("data-hidden", "true");
                    }
                } else if y <= show_threshold && s.header_hidden {
                    s.header_hidden = false;
                    if let Some(hdr) = s.document.get_element_by_id("main-header") {
                        let _ = hdr.remove_attribute("data-hidden");
                    }
                }
                s.last_cinema_scroll_y = y;
                liquid_ui::wake_zerowing(&s.document, false);
            }
        }) as Box<dyn FnMut()>);
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(true);
        cinema_el.add_event_listener_with_callback_and_add_event_listener_options(
            "scroll",
            cb.as_ref().unchecked_ref(),
            &opts,
        )?;
        cb.forget();
    }

    // 7. Wheel -> normalizes pixels/lines/pages across browsers on the 3D gallery stage;
    // lets Videos, About, and Sign-In modal scroll natively without jumping pages!
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: WheelEvent| {
            if let Ok(mut s) = st.try_borrow_mut() {
                if s.view_mode == ViewMode::Films || s.view_mode == ViewMode::About || s.auth_open {
                    return;
                }
                e.prevent_default();
                let mode_scale = match e.delta_mode() {
                    1 => 24.0,
                    2 => 360.0,
                    _ => 1.0,
                };
                let dy = (e.delta_y() as f32) * mode_scale;
                let dx = (e.delta_x() as f32) * mode_scale;
                if s.is_any_expanded() {
                    s.zoom_spring.target = (s.zoom_spring.target - dy * 0.0014).clamp(1.0, 2.40);
                } else {
                    let gain = if s.view_mode == ViewMode::Index { 0.0038 } else { 0.0054 };
                    let step = (dy + dx * 0.55) * gain;
                    s.advance_cascade_or_enter_films(step);
                }
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(WheelEvent)>);
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        let doc_target: &web_sys::EventTarget = document.as_ref();
        doc_target.add_event_listener_with_callback_and_add_event_listener_options(
            "wheel",
            cb.as_ref().unchecked_ref(),
            &opts,
        )?;
        cb.forget();
    }

    // 8. Video Progress Sync Loop & Interactive Scrubber
    if let Some(video_el) = document
        .get_element_by_id("cinema-video")
        .and_then(|e| e.dyn_into::<HtmlVideoElement>().ok())
    {
        let doc_clone = document.clone();
        let v_clone = video_el.clone();
        let cb = Closure::wrap(Box::new(move || {
            let cur = v_clone.current_time();
            let dur = v_clone.duration();
            if dur.is_finite() && dur > 0.0 {
                let pct = (cur / dur * 100.0).clamp(0.0, 100.0);
                let pct_str = format!("{:.2}", pct);
                for id in ["cinema-scrubber", "fs-scrubber"] {
                    if let Some(scrub) = doc_clone
                        .get_element_by_id(id)
                        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                    {
                        scrub.set_value(&pct_str);
                    }
                }
                let time_str = format!(
                    "{:02}:{:02} / {:02}:{:02}",
                    (cur as u32) / 60,
                    (cur as u32) % 60,
                    (dur as u32) / 60,
                    (dur as u32) % 60,
                );
                for id in ["cinema-time", "fs-time"] {
                    if let Some(time_el) = doc_clone.get_element_by_id(id) {
                        time_el.set_text_content(Some(&time_str));
                    }
                }
            }
        }) as Box<dyn FnMut()>);
        video_el.add_event_listener_with_callback("timeupdate", cb.as_ref().unchecked_ref())?;
        cb.forget();

        // Hide buffering poster overlay once video starts playing / has frames ready
        for ev in ["canplay", "playing"] {
            let doc_ev = document.clone();
            let cb_ev = Closure::wrap(Box::new(move || {
                if let Some(ov) = doc_ev.get_element_by_id("cinema-loading-overlay") {
                    let _ = ov.set_attribute("data-loading", "false");
                }
            }) as Box<dyn FnMut()>);
            video_el.add_event_listener_with_callback(ev, cb_ev.as_ref().unchecked_ref())?;
            cb_ev.forget();
        }
        {
            let doc_w = document.clone();
            let cb_w = Closure::wrap(Box::new(move || {
                if let Some(ov) = doc_w.get_element_by_id("cinema-loading-overlay") {
                    let _ = ov.set_attribute("data-loading", "true");
                }
            }) as Box<dyn FnMut()>);
            video_el.add_event_listener_with_callback("waiting", cb_w.as_ref().unchecked_ref())?;
            cb_w.forget();
        }
    }

    for scrub_id in ["cinema-scrubber", "fs-scrubber"] {
        if let Some(scrub_el) = document.get_element_by_id(scrub_id) {
            let doc_c = document.clone();
            let id_owned = scrub_id.to_string();
            let cb = Closure::wrap(Box::new(move || {
                if let (Some(scrub), Some(vid)) = (
                    doc_c
                        .get_element_by_id(&id_owned)
                        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok()),
                    doc_c
                        .get_element_by_id("cinema-video")
                        .and_then(|e| e.dyn_into::<HtmlVideoElement>().ok()),
                ) {
                    if let Ok(pct) = scrub.value().parse::<f64>() {
                        let dur = vid.duration();
                        if dur.is_finite() && dur > 0.0 {
                            vid.set_current_time((pct / 100.0) * dur);
                        }
                    }
                }
            }) as Box<dyn FnMut()>);
            scrub_el.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    for vol_id in ["cinema-volume", "fs-volume"] {
        if let Some(vol_el) = document.get_element_by_id(vol_id) {
            let st_v = state.clone();
            let id_owned = vol_id.to_string();
            let cb = Closure::wrap(Box::new(move || {
                if let Ok(mut s) = st_v.try_borrow_mut() {
                    if let Some(inp) = s
                        .document
                        .get_element_by_id(&id_owned)
                        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                    {
                        if let Ok(v) = inp.value().parse::<f64>() {
                            let clamped = v.clamp(0.0, 1.0);
                            s.video_state.is_muted = clamped <= 0.001;
                            if clamped > 0.001 {
                                s.video_state.volume = clamped;
                            }
                            s.sync_cinema_stage_dom();
                        }
                    }
                }
            }) as Box<dyn FnMut()>);
            vol_el.add_event_listener_with_callback("input", cb.as_ref().unchecked_ref())?;
            cb.forget();
        }
    }

    // 9. Keyboard shortcuts (handle Enter in inputs; skip gallery shortcuts while typing)
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: KeyboardEvent| {
            let input_id = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .filter(|el| {
                    let tag = el.tag_name();
                    tag.eq_ignore_ascii_case("INPUT") || tag.eq_ignore_ascii_case("TEXTAREA")
                })
                .map(|el| el.id());
            if let Some(id) = input_id {
                if e.key() == "Enter" {
                    e.prevent_default();
                    if id == "comment-input" {
                        submit_comment(st.clone());
                    } else if id == "auth-identifier-input" {
                        submit_auth_login(st.clone());
                    }
                    return;
                }
                if e.key() != "Escape" {
                    return;
                }
            }
            if let Ok(mut s) = st.try_borrow_mut() {
                match e.key().as_str() {
                    "Escape" => {
                        if s.is_any_expanded() {
                            s.close_inspect();
                        } else if s.auth_open && s.auth_token.is_some() {
                            s.auth_open = false;
                            s.sync_hud_dom();
                        } else if s.view_mode == ViewMode::Films {
                            s.return_from_films();
                        } else if s.view_mode == ViewMode::About {
                            let prev = s.previous_stills_mode;
                            s.set_mode(prev);
                        }
                    }
                    " " if s.view_mode == ViewMode::Films => {
                        e.prevent_default();
                        s.video_state.is_playing = !s.video_state.is_playing;
                        if let Some(v) = s
                            .document
                            .get_element_by_id("cinema-video")
                            .and_then(|x| x.dyn_into::<HtmlVideoElement>().ok())
                        {
                            if s.video_state.is_playing {
                                if let Ok(p) = v.play() {
                                    swallow_rejection(p);
                                }
                            } else {
                                let _ = v.pause();
                            }
                        }
                        s.sync_cinema_stage_dom();
                    }
                    "ArrowRight" | "ArrowDown" => {
                        if s.is_any_expanded() {
                            s.step_inspect(1);
                        } else if s.view_mode == ViewMode::Films {
                            if !s.video_state.items.is_empty() {
                                s.video_state.active_index =
                                    (s.video_state.active_index + 1) % s.video_state.items.len();
                                s.video_state.is_playing = true;
                                s.sync_cinema_stage_dom();
                            }
                        } else if s.view_mode != ViewMode::About {
                            s.advance_cascade_or_enter_films(1.0);
                        }
                    }
                    "ArrowLeft" | "ArrowUp" => {
                        if s.is_any_expanded() {
                            s.step_inspect(-1);
                        } else if s.view_mode == ViewMode::Films {
                            s.return_from_films();
                        } else if s.view_mode != ViewMode::About {
                            s.advance_cascade_or_enter_films(-1.0);
                        }
                    }
                    "+" | "=" if s.is_any_expanded() => {
                        s.zoom_spring.target = (s.zoom_spring.target + 0.22).clamp(1.0, 2.40);
                    }
                    "-" if s.is_any_expanded() => {
                        s.zoom_spring.target = (s.zoom_spring.target - 0.22).clamp(1.0, 2.40);
                    }
                    _ => {}
                }
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(KeyboardEvent)>);
        window.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 10. Unified Click Delegation (Mode switcher, Filters, Inspect, Films, Playback, Fullscreen)
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: web_sys::MouseEvent| {
            let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            // Close fullscreen quality menu when clicking anywhere outside it or its toggle button
            if let Some(menu) = target
                .owner_document()
                .and_then(|d| d.get_element_by_id("fs-settings-menu"))
            {
                if menu.get_attribute("data-open").as_deref() == Some("true") {
                    let inside_menu = target.closest("#fs-settings-menu, [data-action='toggle-fs-settings']")
                        .ok()
                        .flatten()
                        .is_some();
                    if !inside_menu {
                        let _ = menu.set_attribute("data-open", "false");
                    }
                }
            }
            let btn_opt = target
                .closest("[data-action], [data-mode], [data-category], [data-fb-card], [data-film-index], [data-quality]")
                .ok()
                .flatten();
            let Some(btn) = btn_opt else {
                return;
            };

            if let Ok(mut s) = st.try_borrow_mut() {
                if let Some(fb_idx_str) = btn.get_attribute("data-fb-card") {
                    if let Ok(idx) = fb_idx_str.parse::<usize>() {
                        if idx == 0 {
                            s.video_state.active_index = 0;
                            s.video_state.is_playing = true;
                            s.enter_films();
                            drop(s);
                            fetch_comments_for_active(st.clone());
                            schedule_frame(st.clone());
                        }
                        return;
                    }
                } else if let Some(film_str) = btn.get_attribute("data-film-index") {
                    if let Ok(fidx) = film_str.parse::<usize>() {
                        if fidx < s.video_state.items.len() {
                            s.video_state.active_index = fidx;
                            s.video_state.is_playing = true;
                            s.sync_cinema_stage_dom();
                            drop(s);
                            fetch_comments_for_active(st.clone());
                            schedule_frame(st.clone());
                            return;
                        }
                    }
                } else if let Some(q_id) = btn.get_attribute("data-quality") {
                    s.video_state.quality = QualityPref::from_id(&q_id);
                    if let Some(menu) = s.document.get_element_by_id("fs-settings-menu") {
                        let _ = menu.set_attribute("data-open", "false");
                    }
                    s.sync_cinema_stage_dom();
                } else if let Some(mode) = btn.get_attribute("data-mode") {
                    match mode.as_str() {
                        "index" => s.set_mode(ViewMode::Index),
                        "films" => {
                            s.video_state.active_index = 0;
                            s.enter_films();
                            if let Some(c) = s.document.get_element_by_id("cinema-stage") {
                                c.set_scroll_top(0);
                            }
                            drop(s);
                            fetch_comments_for_active(st.clone());
                            schedule_frame(st.clone());
                            return;
                        }
                        "about" => s.set_mode(ViewMode::About),
                        _ => s.set_mode(ViewMode::Overview),
                    }
                } else if let Some(cat_id) = btn.get_attribute("data-category") {
                    s.rebuild_filter(Category::from_id(&cat_id));
                } else if let Some(action) = btn.get_attribute("data-action") {
                    match action.as_str() {
                        "enter-films" => {
                            s.enter_films();
                            if let Some(c) = s.document.get_element_by_id("cinema-stage") {
                                c.set_scroll_top(0);
                            }
                            drop(s);
                            fetch_comments_for_active(st.clone());
                            schedule_frame(st.clone());
                            return;
                        }
                        "back-to-stills" => s.return_from_films(),
                        "back-from-about" => {
                            let prev = s.previous_stills_mode;
                            s.set_mode(prev);
                        }
                        "video-play-toggle" => {
                            s.video_state.is_playing = !s.video_state.is_playing;
                            if let Some(v) = s
                                .document
                                .get_element_by_id("cinema-video")
                                .and_then(|x| x.dyn_into::<HtmlVideoElement>().ok())
                            {
                                if s.video_state.is_playing {
                                    if let Ok(p) = v.play() {
                                        swallow_rejection(p);
                                    }
                                } else {
                                    let _ = v.pause();
                                }
                            }
                            s.sync_cinema_stage_dom();
                        }
                        "video-mute-toggle" => {
                            s.video_state.is_muted = !s.video_state.is_muted;
                            if !s.video_state.is_muted && s.video_state.volume <= 0.05 {
                                s.video_state.volume = 0.8;
                            }
                            s.sync_cinema_stage_dom();
                        }
                        "toggle-fs-settings" => {
                            if let Some(menu) = s.document.get_element_by_id("fs-settings-menu") {
                                let is_open = menu.get_attribute("data-open").as_deref() == Some("true");
                                let _ = menu.set_attribute("data-open", if is_open { "false" } else { "true" });
                                let _ = btn.set_attribute("aria-expanded", if is_open { "false" } else { "true" });
                            }
                        }
                        "video-fullscreen" => {
                            if s.document.fullscreen_element().is_some() {
                                s.document.exit_fullscreen();
                            } else if let Some(frame) = s.document.get_element_by_id("cinema-frame") {
                                if frame.request_fullscreen().is_err() {
                                    if let Some(v) = s.document.get_element_by_id("cinema-video") {
                                        if let Ok(f) = js_sys::Reflect::get(&v, &JsValue::from_str("webkitEnterFullscreen")) {
                                            if let Some(func) = f.dyn_ref::<js_sys::Function>() {
                                                let _ = func.call0(&v);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        "video-refresh" => {
                            drop(s);
                            fetch_server_videos(st.clone());
                            return;
                        }
                        "close-inspect" => s.close_inspect(),
                        "prev-inspect" => s.step_inspect(-1),
                        "next-inspect" => s.step_inspect(1),
                        "zoom-in" => {
                            s.zoom_spring.target = (s.zoom_spring.target + 0.24).clamp(1.0, 2.40)
                        }
                        "zoom-out" => {
                            s.zoom_spring.target = (s.zoom_spring.target - 0.24).clamp(1.0, 2.40)
                        }
                        "toggle-auth" => {
                            if s.auth_token.is_some() {
                                s.auth_open = !s.auth_open;
                                s.sync_hud_dom();
                            } else {
                                s.auth_open = true;
                                s.sync_hud_dom();
                            }
                        }
                        "close-auth" => {
                            if s.auth_token.is_some() {
                                s.auth_open = false;
                                s.sync_hud_dom();
                            }
                        }
                        "enable-notifications" => {
                            drop(s);
                            request_notification_permission(st.clone());
                            return;
                        }
                        "dismiss-notifications" => {
                            storage_set(&s.window, "gn_notif_dismissed", "1");
                            s.notif_dismissed = true;
                            s.sync_auth_dom();
                        }
                        "recheck-notifications" => {
                            s.sync_auth_dom();
                        }
                        "auth-google" => {
                            drop(s);
                            start_google_oauth(st.clone());
                            return;
                        }
                        "submit-auth" => {
                            drop(s);
                            submit_auth_login(st.clone());
                            return;
                        }
                        "logout-auth" => {
                            drop(s);
                            submit_auth_logout(st.clone());
                            return;
                        }
                        "post-comment" => {
                            drop(s);
                            submit_comment(st.clone());
                            return;
                        }
                        "prev-dev" => {
                            let len = DEVELOPER_TEAM.len();
                            let prev = (s.active_dev_idx + len - 1) % len;
                            s.rotate_dev_orbit_to(prev);
                        }
                        "next-dev" => {
                            let next = (s.active_dev_idx + 1) % DEVELOPER_TEAM.len();
                            s.rotate_dev_orbit_to(next);
                        }
                        "scroll-reset" => {
                            s.close_inspect();
                            s.set_mode(ViewMode::Overview);
                            s.rebuild_filter(Category::All);
                            s.scroll_spring.target = if s.width < 760.0 { 0.0 } else { 0.45 };
                            s.sync_scroll_feedback();
                        }
                        _ => {}
                    }
                }
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(web_sys::MouseEvent)>);
        document.add_event_listener_with_callback("click", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    schedule_frame(state);
    Ok(())
}
