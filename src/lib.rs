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
    KeyboardEvent, PointerEvent, Response, TouchEvent, WheelEvent,
    WebGl2RenderingContext as GL, WebGlContextAttributes, Window,
};

use catalog::{count_in_category, Category, EXHIBITION_WORKS};
use fallback_3d::{ensure_fallback_cards, sync_fallback_transforms};
use math::{raycast_unit_quad, Mat4, Vec3};
use physics::Spring;
use renderer::{LiquidGlassRenderer, PlateDrawParams};
use video_stage::{swallow_rejection, QualityPref, VideoCatalogState};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewMode {
    Overview,
    Index,
    Films,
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
    filtered_indices: Vec<usize>,
    hovered_card: Option<usize>,
    expanded_card: Option<usize>,
    info_panel_open: bool,
    last_near_end: bool,
    last_films_glass: bool,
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
    last_drag_x: f32,
    last_drag_y: f32,
    last_drag_ms: f64,

    cinema_touch_start_y: Option<f32>,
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

        let win_w = window.inner_width().ok().and_then(|v| v.as_f64()).unwrap_or(1440.0) as i32;
        let win_h = window.inner_height().ok().and_then(|v| v.as_f64()).unwrap_or(900.0) as i32;
        let width = canvas.client_width().max(win_w).max(320) as f32;
        let height = canvas.client_height().max(win_h).max(320) as f32;
        let dpr = (window.device_pixel_ratio() as f32).clamp(1.0, 1.5);
        let now = window.performance().map(|p| p.now()).unwrap_or(0.0);

        let init_scroll = if width < 760.0 { 0.0 } else { 0.45 };
        let init_tint = EXHIBITION_WORKS[0].tint_rgb;
        let init_sec = EXHIBITION_WORKS[0].secondary_tint_rgb;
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
            expand_mix: Spring::new(0.0, 0.98, 0.34),
            zoom_spring: Spring::new(1.0, 0.95, 0.28),
            inspect_yaw: Spring::new(0.0, 0.92, 0.30),
            inspect_pitch: Spring::new(0.0, 0.92, 0.30),
            smooth_ptr_x: Spring::new(0.0, 1.0, 0.42),
            smooth_ptr_y: Spring::new(0.0, 1.0, 0.42),
            ambient_r: Spring::new(init_tint[0], 1.0, 0.90),
            ambient_g: Spring::new(init_tint[1], 1.0, 0.90),
            ambient_b: Spring::new(init_tint[2], 1.0, 0.90),
            sec_r: Spring::new(init_sec[0], 1.0, 0.90),
            sec_g: Spring::new(init_sec[1], 1.0, 0.90),
            sec_b: Spring::new(init_sec[2], 1.0, 0.90),
            cards,
            filtered_indices,
            hovered_card: None,
            expanded_card: None,
            info_panel_open: false,
            last_near_end: false,
            last_films_glass: false,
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
            last_drag_x: 0.0,
            last_drag_y: 0.0,
            last_drag_ms: now,
            cinema_touch_start_y: None,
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

        let max_dpr = if client_w < 760 { 1.25 } else { 1.5 };
        self.dpr = (self.window.device_pixel_ratio() as f32).clamp(1.0, max_dpr);
        self.width = client_w as f32;
        self.height = client_h as f32;

        if let Some(ref mut r) = self.renderer {
            let buf_w = ((client_w as f32) * self.dpr).round() as u32;
            let buf_h = ((client_h as f32) * self.dpr).round() as u32;
            self.canvas.set_width(buf_w);
            self.canvas.set_height(buf_h);
            r.ensure_size(buf_w as i32, buf_h as i32);
        }
        self.sync_cinema_stage_dom();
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
            ViewMode::Overview | ViewMode::Films => {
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
        };
        let near_end = self.view_mode == ViewMode::Overview
            && self.expanded_card.is_none()
            && count > 0
            && self.scroll_spring.target >= (max_s - 0.65).max(0.0);
        let pct_q = (pct * 1000.0).round() as i32;
        let over_q = (self.end_overscroll * 100.0).round() as i32;
        let hide_bar = self.view_mode == ViewMode::Films || self.expanded_card.is_some();
        let key = format!(
            "{}:{}:{}:{}:{}:{}:{}:{}",
            mode_code,
            self.active_category.id(),
            count,
            slot,
            pct_q,
            over_q,
            if hide_bar { 1 } else { 0 },
            if near_end && !self.info_panel_open { 1 } else { 0 }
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

        if let Some(meta) = self.document.get_element_by_id("header-works-meta") {
            let text = if self.view_mode == ViewMode::Overview && self.expanded_card.is_none() && count > 0 {
                let w = &EXHIBITION_WORKS[self.filtered_indices[slot]];
                format!("PLATE {:02} / {:02} · {}", slot + 1, count, w.room.to_uppercase())
            } else {
                format!(
                    "{} · {} WORKS · {} FILMS",
                    self.active_category.label().to_uppercase(),
                    count,
                    self.video_state.items.len().max(1)
                )
            };
            meta.set_text_content(Some(&text));
        }

        if let Some(counter) = self.document.get_element_by_id("spiral-plate-counter") {
            let show_counter = self.view_mode == ViewMode::Overview
                && self.expanded_card.is_none()
                && !self.info_panel_open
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

    fn set_mode(&mut self, mode: ViewMode) {
        if mode != ViewMode::Films {
            self.previous_stills_mode = mode;
        }
        self.view_mode = mode;
        self.expanded_card = None;
        self.hovered_card = None;
        self.end_overscroll = 0.0;
        self.films_exit_pull = 0.0;
        self.cinema_touch_pull_y = 0.0;
        self.cinema_pull_spring.target = 0.0;

        match mode {
            ViewMode::Overview => {
                self.index_mix.target = 0.0;
                self.cinema_mix.target = 0.0;
                let max_s = self.max_scroll_for_mode();
                if self.scroll_spring.target > max_s {
                    self.scroll_spring.target = max_s;
                }
            }
            ViewMode::Index => {
                self.index_mix.target = 1.0;
                self.cinema_mix.target = 0.0;
                self.scroll_spring.target = 0.0;
            }
            ViewMode::Films => {
                self.cinema_mix.target = 1.0;
            }
        }
        self.expand_mix.target = 0.0;
        self.zoom_spring.target = 1.0;
        self.sync_hud_dom();
        self.sync_cinema_stage_dom();
    }

    fn advance_cascade_or_enter_films(&mut self, delta: f32) {
        if self.expanded_card.is_some() {
            return;
        }
        if self.view_mode == ViewMode::Films {
            // Smoothly accumulate upward wheel/trackpad exit pull in Cinema before gliding back to Plates
            if delta < 0.0 {
                self.films_exit_pull += -delta;
                if self.films_exit_pull >= 0.20 {
                    self.films_exit_pull = 0.0;
                    self.return_from_films();
                } else {
                    self.cinema_pull_spring.target =
                        (self.films_exit_pull / 0.20).clamp(0.0, 1.0) * 18.0 + self.cinema_touch_pull_y * 0.38;
                }
            } else {
                if self.films_exit_pull > 0.0 {
                    self.films_exit_pull = (self.films_exit_pull - delta * 1.5).max(0.0);
                    self.cinema_pull_spring.target =
                        (self.films_exit_pull / 0.20).clamp(0.0, 1.0) * 18.0 + self.cinema_touch_pull_y * 0.38;
                }
            }
            return;
        }

        let max_scroll = self.max_scroll_for_mode();
        if self.view_mode == ViewMode::Overview && delta > 0.0 && self.scroll_spring.target >= max_scroll - 0.15 {
            self.scroll_spring.target = max_scroll;
            self.end_overscroll += delta;
            if self.end_overscroll >= 0.14 {
                self.scroll_spring.target = max_scroll;
                self.set_mode(ViewMode::Films);
            } else {
                let near_end = self.scroll_spring.target >= (max_scroll - 0.65).max(0.0);
                if near_end != self.last_near_end {
                    self.last_near_end = near_end;
                    self.sync_hud_dom();
                }
                self.sync_scroll_feedback();
            }
            return;
        }

        if delta < 0.0 && self.end_overscroll > 0.0 {
            self.end_overscroll = (self.end_overscroll + delta).max(0.0);
        }
        self.scroll_spring.target = (self.scroll_spring.target + delta).clamp(0.0, max_scroll);
        let near_end = self.view_mode == ViewMode::Overview
            && self.expanded_card.is_none()
            && self.scroll_spring.target >= (max_scroll - 0.65).max(0.0);
        if near_end != self.last_near_end {
            self.last_near_end = near_end;
            self.sync_hud_dom();
        }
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
            let filters_hidden =
                self.view_mode == ViewMode::Films || self.cinema_mix.target > 0.5 || self.expanded_card.is_some() || self.info_panel_open;
            let max_s = (self.filtered_indices.len().saturating_sub(1)) as f32;
            let near_end = self.view_mode == ViewMode::Overview
                && self.expanded_card.is_none()
                && self.scroll_spring.target >= (max_s - 0.65).max(0.0);
            let hover_vis = self.expanded_card.is_none() && !is_films_glass && self.hovered_card.is_some();
            liquid_ui::sync_active_glass_panes(
                &self.document,
                is_films_glass,
                filters_hidden,
                near_end,
                hover_vis,
                self.expanded_card.is_some(),
                self.info_panel_open,
            );
        }
    }

    fn open_inspect(&mut self, idx: usize) {
        self.expanded_card = Some(idx);
        self.expand_mix.target = 1.0;
        self.zoom_spring.target = 1.0;
        self.inspect_yaw.snap(0.0);
        self.inspect_pitch.snap(0.0);
        self.sync_hud_dom();
    }

    fn close_inspect(&mut self) {
        self.expanded_card = None;
        self.expand_mix.target = 0.0;
        self.zoom_spring.target = 1.0;
        self.inspect_yaw.target = 0.0;
        self.inspect_pitch.target = 0.0;
        self.sync_hud_dom();
    }

    fn step_inspect(&mut self, delta: isize) {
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
                ViewMode::Overview | ViewMode::Films => {
                    let rel = (slot as f32) - self.scroll_spring.value;
                    let is_hovered = self.hovered_card == Some(i) && !any_expanded;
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
    }

    fn step_physics(&mut self, dt: f32) -> bool {
        let mut active = false;
        let scroll_moved = self.scroll_spring.step(dt, self.reduced_motion);
        active |= scroll_moved;
        active |= self.index_mix.step(dt, self.reduced_motion);
        let cinema_moved = self.cinema_mix.step(dt, self.reduced_motion);
        let pull_moved = self.cinema_pull_spring.step(dt, self.reduced_motion);
        active |= cinema_moved || pull_moved;
        active |= self.expand_mix.step(dt, self.reduced_motion);
        active |= self.zoom_spring.step(dt, self.reduced_motion);
        active |= self.inspect_yaw.step(dt, self.reduced_motion);
        active |= self.inspect_pitch.step(dt, self.reduced_motion);

        if cinema_moved || pull_moved {
            self.sync_cinema_transforms();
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

        let ((tr, tg, tb), (sr, sg, sb)) = if let Some(exp_idx) = self.expanded_card {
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

        for card in &mut self.cards {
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
        if !self.pointer_inside || self.expanded_card.is_some() {
            if self.hovered_card.is_some() {
                self.hovered_card = None;
                let _ = self.canvas.style().set_property("cursor", "default");
                self.sync_hud_dom();
            }
            return;
        }

        let (view_proj, _) = self.camera_matrices();
        let Some(vp_inv) = view_proj.inverse() else {
            return;
        };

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
        if next_hover != self.hovered_card {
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
        // Fade Stills cards cleanly out during first half of glide up to Cinema so text & video never collide mid-transition
        let stills_fade = (1.0 - self.cinema_mix.value * 2.1).clamp(0.0, 1.0);
        let floor_shadow_alpha = ((1.0 - self.index_mix.value) * stills_fade).clamp(0.0, 1.0);

        let draw_list: Vec<PlateDrawParams> = self
            .cards
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let shadow_model = Mat4::translation(
                    c.pos_x.value + 0.08,
                    c.pos_y.value - 0.10,
                    c.pos_z.value - 0.04,
                )
                .mul(Mat4::rotation_y(c.rot_y.value))
                .mul(Mat4::rotation_x(c.rot_x.value))
                .mul(Mat4::scale(c.scale_w.value * 1.14, c.scale_h.value * 1.14, 1.0));

                // Cast perspective floor shadow projected downward onto unified floor (`y = floor_y`)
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
                    index: i,
                    model: c.current_model,
                    shadow_model,
                    floor_shadow_model,
                    floor_elevation,
                    floor_shadow_aspect,
                    floor_shadow_opacity: floor_shadow_alpha,
                    depth_key: c.pos_z.value,
                    opacity: c.opacity.value * stills_fade,
                    hover: c.hover.value,
                    expand: c.expand.value,
                    card_aspect: c.current_aspect,
                    curve: c.curve.value,
                    art_zoom: if self.expanded_card == Some(i) {
                        self.zoom_spring.value.clamp(1.0, 2.40)
                    } else {
                        1.0
                    },
                }
            })
            .collect();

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
                            || (m == "films" && self.view_mode == ViewMode::Films);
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

        if let Some(filters_hud) = self.document.get_element_by_id("stills-filters") {
            let hide = self.view_mode == ViewMode::Films || self.expanded_card.is_some() || self.info_panel_open;
            let _ = filters_hud.set_attribute("data-hidden", if hide { "true" } else { "false" });
        }

        if let Some(dock) = self
            .document
            .query_selector(".hud-bottom-left")
            .ok()
            .flatten()
        {
            let hide_dock = self.expanded_card.is_some() || self.info_panel_open;
            let _ = dock.set_attribute("data-hidden", if hide_dock { "true" } else { "false" });
        }

        // Show upward "Motion Archive" transition pill cleanly when reaching Plates 11-12 at end of Overview!
        if let Some(end_cue) = self.document.get_element_by_id("end-scroll-cue") {
            let max_s = (self.filtered_indices.len().saturating_sub(1)) as f32;
            let near_end = self.view_mode == ViewMode::Overview
                && self.expanded_card.is_none()
                && self.scroll_spring.target >= (max_s - 0.65).max(0.0);
            let _ = end_cue.set_attribute("data-visible", if near_end { "true" } else { "false" });
        }

        if let Some(pill) = self.document.get_element_by_id("hover-telemetry") {
            if self.expanded_card.is_none() && self.view_mode != ViewMode::Films {
                if let Some(h) = self.hovered_card {
                    let w = &EXHIBITION_WORKS[h];
                    if let Some(label) = self.document.get_element_by_id("hover-telemetry-text") {
                        label.set_text_content(Some(&format!(
                            "{} — {} · {}",
                            w.number, w.title, w.dimensions
                        )));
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
            if let Some(exp_idx) = self.expanded_card {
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

        if let Some(studio_el) = self.document.get_element_by_id("exhibition-sheet") {
            let _ = studio_el.set_attribute(
                "data-open",
                if self.info_panel_open { "true" } else { "false" },
            );
            let _ = studio_el.set_attribute(
                "aria-hidden",
                if self.info_panel_open { "false" } else { "true" },
            );
        }

        let is_films_glass = self.cinema_mix.value >= 0.52;
        self.last_films_glass = is_films_glass;
        let filters_hidden =
            self.view_mode == ViewMode::Films || self.cinema_mix.target > 0.5 || self.expanded_card.is_some() || self.info_panel_open;
        let max_s = (self.filtered_indices.len().saturating_sub(1)) as f32;
        let near_end = self.view_mode == ViewMode::Overview
            && self.expanded_card.is_none()
            && self.scroll_spring.target >= (max_s - 0.65).max(0.0);
        self.last_near_end = near_end;
        let hover_vis = self.expanded_card.is_none() && !is_films_glass && self.hovered_card.is_some();
        liquid_ui::sync_active_glass_panes(
            &self.document,
            is_films_glass,
            filters_hidden,
            near_end,
            hover_vis,
            self.expanded_card.is_some(),
            self.info_panel_open,
        );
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
            if !s.is_touch_drag && !s.dragging {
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
                                s.sync_cinema_stage_dom();
                                s.last_progress_key.clear();
                                s.sync_scroll_feedback();
                            }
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
                                s.sync_cinema_stage_dom();
                                s.last_progress_key.clear();
                                s.sync_scroll_feedback();
                            }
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
                    liquid_ui::ensure_zerowing_alive(&s.document);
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

                    if s.expanded_card.is_some() {
                        s.inspect_yaw.target =
                            (s.inspect_yaw.target + dx * 0.0055).clamp(-0.55, 0.55);
                        s.inspect_pitch.target =
                            (s.inspect_pitch.target - dy * 0.0055).clamp(-0.42, 0.42);
                    } else {
                        let gain = if is_touch { 0.022 } else { 0.010 };
                        let delta_scroll = -dy * gain - dx * (gain * 0.5);
                        let inst_vel = (delta_scroll / dt_s).clamp(-14.0, 14.0);
                        s.drag_vel = s.drag_vel * 0.55 + inst_vel * 0.45;
                        s.advance_cascade_or_enter_films(delta_scroll);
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
            if let Ok(mut s) = st.try_borrow_mut() {
                let _ = s.canvas.set_pointer_capture(e.pointer_id());
                s.is_touch_drag = e.pointer_type() == "touch";
                s.drag_vel = 0.0;
                s.down_x = e.client_x() as f32;
                s.down_y = e.client_y() as f32;
                s.last_drag_x = s.down_x;
                s.last_drag_y = s.down_y;
                let now = s.window.performance().map(|p| p.now()).unwrap_or(0.0);
                s.down_time = now;
                s.last_drag_ms = now;
                s.dragging = true;
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(PointerEvent)>);
        canvas.add_event_listener_with_callback("pointerdown", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 5. Pointer Up
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: PointerEvent| {
            if let Ok(mut s) = st.try_borrow_mut() {
                s.dragging = false;
                let dx = e.client_x() as f32 - s.down_x;
                let dy = e.client_y() as f32 - s.down_y;
                let elapsed = s.window.performance().map(|p| p.now()).unwrap_or(0.0) - s.down_time;
                let tap_limit = if s.is_touch_drag { 16.0 } else { 7.0 };

                if (dx * dx + dy * dy).sqrt() < tap_limit && elapsed < 500.0 {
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

                    if s.expanded_card.is_some() {
                        let (vp, _) = s.camera_matrices();
                        let hit_expanded =
                            if let (Some(inv), Some(exp)) = (vp.inverse(), s.expanded_card) {
                                raycast_unit_quad(
                                    s.pointer_ndc[0],
                                    s.pointer_ndc[1],
                                    inv,
                                    s.cards[exp].current_model,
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
                        if let Some(hit) = s.hovered_card {
                            s.open_inspect(hit);
                        }
                    }
                } else if s.expanded_card.is_none() && s.view_mode != ViewMode::Films {
                    let glide = (s.drag_vel * 0.24).clamp(-3.2, 3.2);
                    if glide.abs() > 0.05 {
                        s.advance_cascade_or_enter_films(glide);
                        s.scroll_spring.velocity += s.drag_vel * 0.35;
                    }
                    let max_scroll = s.max_scroll_for_mode();
                    let mut clamped = s.scroll_spring.target.clamp(0.0, max_scroll);
                    if s.is_touch_drag
                        && s.width < 760.0
                        && s.view_mode == ViewMode::Overview
                        && s.end_overscroll <= 0.01
                    {
                        clamped = clamped.round().clamp(0.0, max_scroll);
                    }
                    s.scroll_spring.target = clamped;
                }

                if s.is_touch_drag {
                    s.pointer_inside = false;
                    s.hovered_card = None;
                }
                s.drag_vel = 0.0;
            }
            schedule_frame(st.clone());
        }) as Box<dyn FnMut(PointerEvent)>);
        canvas.add_event_listener_with_callback("pointerup", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    // 6. Touch Swipe inside Cinema Stage to pull back down cleanly to Images on Mobile / Safari iOS
    if let Some(cinema_el) = document.get_element_by_id("cinema-stage") {
        let st = state.clone();
        let cb_start = Closure::wrap(Box::new(move |e: TouchEvent| {
            let skip_interactive = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|el| el.closest("button, input, a, .cinema-playlist, .cinema-scrubber-bar").ok().flatten())
                .is_some();
            if skip_interactive {
                return;
            }
            if let Some(t) = e.touches().get(0) {
                if let Ok(mut s) = st.try_borrow_mut() {
                    s.cinema_touch_start_y = Some(t.client_y() as f32);
                    s.cinema_touch_pull_y = 0.0;
                }
            }
        }) as Box<dyn FnMut(TouchEvent)>);
        let touch_opts = web_sys::AddEventListenerOptions::new();
        touch_opts.set_passive(true);
        cinema_el.add_event_listener_with_callback_and_add_event_listener_options(
            "touchstart",
            cb_start.as_ref().unchecked_ref(),
            &touch_opts,
        )?;
        cb_start.forget();

        let st2 = state.clone();
        let cb_move = Closure::wrap(Box::new(move |e: TouchEvent| {
            if let Some(t) = e.touches().get(0) {
                let mut need_frame = false;
                if let Ok(mut s) = st2.try_borrow_mut() {
                    if let Some(start_y) = s.cinema_touch_start_y {
                        let dy = (t.client_y() as f32 - start_y).max(0.0);
                        if dy > 64.0 {
                            s.cinema_touch_start_y = None;
                            s.cinema_touch_pull_y = 0.0;
                            s.cinema_pull_spring.snap(0.0);
                            s.return_from_films();
                            need_frame = true;
                        } else if dy > 4.0 {
                            s.cinema_touch_pull_y = dy;
                            s.cinema_pull_spring.target = dy * 0.38;
                            need_frame = true;
                        }
                    }
                }
                if need_frame {
                    schedule_frame(st2.clone());
                }
            }
        }) as Box<dyn FnMut(TouchEvent)>);
        cinema_el.add_event_listener_with_callback_and_add_event_listener_options(
            "touchmove",
            cb_move.as_ref().unchecked_ref(),
            &touch_opts,
        )?;
        cb_move.forget();

        let st3 = state.clone();
        let cb_end = Closure::wrap(Box::new(move |_e: TouchEvent| {
            let mut need_frame = false;
            if let Ok(mut s) = st3.try_borrow_mut() {
                if s.cinema_touch_pull_y > 0.0 || s.cinema_pull_spring.target > 0.0 {
                    s.cinema_touch_start_y = None;
                    s.cinema_touch_pull_y = 0.0;
                    s.cinema_pull_spring.target = 0.0;
                    need_frame = true;
                } else {
                    s.cinema_touch_start_y = None;
                }
            }
            if need_frame {
                schedule_frame(st3.clone());
            }
        }) as Box<dyn FnMut(TouchEvent)>);
        cinema_el.add_event_listener_with_callback_and_add_event_listener_options(
            "touchend",
            cb_end.as_ref().unchecked_ref(),
            &touch_opts,
        )?;
        cinema_el.add_event_listener_with_callback_and_add_event_listener_options(
            "touchcancel",
            cb_end.as_ref().unchecked_ref(),
            &touch_opts,
        )?;
        cb_end.forget();
    }

    // 7. Wheel -> normalizes pixels/lines/pages across browsers, advances cascade, or exits Cinema smoothly
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: WheelEvent| {
            e.prevent_default();
            if let Ok(mut s) = st.try_borrow_mut() {
                let mode_scale = match e.delta_mode() {
                    1 => 24.0,
                    2 => 360.0,
                    _ => 1.0,
                };
                let dy = (e.delta_y() as f32) * mode_scale;
                let dx = (e.delta_x() as f32) * mode_scale;
                if s.expanded_card.is_some() {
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
                if let Some(scrub) = doc_clone
                    .get_element_by_id("cinema-scrubber")
                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                {
                    scrub.set_value(&format!("{:.2}", pct));
                }
                if let Some(time_el) = doc_clone.get_element_by_id("cinema-time") {
                    time_el.set_text_content(Some(&format!(
                        "{:02}:{:02} / {:02}:{:02}",
                        (cur as u32) / 60,
                        (cur as u32) % 60,
                        (dur as u32) / 60,
                        (dur as u32) % 60,
                    )));
                }
            }
        }) as Box<dyn FnMut()>);
        video_el.add_event_listener_with_callback("timeupdate", cb.as_ref().unchecked_ref())?;
        cb.forget();
    }

    if let Some(scrub_el) = document.get_element_by_id("cinema-scrubber") {
        let doc_c = document.clone();
        let cb = Closure::wrap(Box::new(move || {
            if let (Some(scrub), Some(vid)) = (
                doc_c
                    .get_element_by_id("cinema-scrubber")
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

    // 9. Keyboard shortcuts
    {
        let st = state.clone();
        let cb = Closure::wrap(Box::new(move |e: KeyboardEvent| {
            if let Ok(mut s) = st.try_borrow_mut() {
                match e.key().as_str() {
                    "Escape" => {
                        if s.expanded_card.is_some() {
                            s.close_inspect();
                        } else if s.info_panel_open {
                            s.info_panel_open = false;
                            s.sync_hud_dom();
                        } else if s.view_mode == ViewMode::Films {
                            s.return_from_films();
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
                        if s.expanded_card.is_some() {
                            s.step_inspect(1);
                        } else if s.view_mode == ViewMode::Films {
                            if !s.video_state.items.is_empty() {
                                s.video_state.active_index =
                                    (s.video_state.active_index + 1) % s.video_state.items.len();
                                s.video_state.is_playing = true;
                                s.sync_cinema_stage_dom();
                            }
                        } else {
                            s.advance_cascade_or_enter_films(1.0);
                        }
                    }
                    "ArrowLeft" | "ArrowUp" => {
                        if s.expanded_card.is_some() {
                            s.step_inspect(-1);
                        } else if s.view_mode == ViewMode::Films {
                            s.return_from_films();
                        } else {
                            s.advance_cascade_or_enter_films(-1.0);
                        }
                    }
                    "+" | "=" if s.expanded_card.is_some() => {
                        s.zoom_spring.target = (s.zoom_spring.target + 0.22).clamp(1.0, 2.40);
                    }
                    "-" if s.expanded_card.is_some() => {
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
                        s.open_inspect(idx);
                    }
                } else if let Some(film_str) = btn.get_attribute("data-film-index") {
                    if let Ok(fidx) = film_str.parse::<usize>() {
                        if fidx < s.video_state.items.len() {
                            s.video_state.active_index = fidx;
                            s.video_state.is_playing = true;
                            s.sync_cinema_stage_dom();
                        }
                    }
                } else if let Some(q_id) = btn.get_attribute("data-quality") {
                    s.video_state.quality = QualityPref::from_id(&q_id);
                    s.sync_cinema_stage_dom();
                } else if let Some(mode) = btn.get_attribute("data-mode") {
                    match mode.as_str() {
                        "index" => s.set_mode(ViewMode::Index),
                        "films" => s.enter_films(),
                        _ => s.set_mode(ViewMode::Overview),
                    }
                } else if let Some(cat_id) = btn.get_attribute("data-category") {
                    s.rebuild_filter(Category::from_id(&cat_id));
                } else if let Some(action) = btn.get_attribute("data-action") {
                    match action.as_str() {
                        "enter-films" => s.enter_films(),
                        "back-to-stills" => s.return_from_films(),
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
                            s.sync_cinema_stage_dom();
                        }
                        "video-fullscreen" => {
                            if let Some(v) = s.document.get_element_by_id("cinema-video") {
                                // Try standard requestFullscreen first, then Safari webkitEnterFullscreen
                                if v.request_fullscreen().is_err() {
                                    if let Ok(f) = js_sys::Reflect::get(&v, &JsValue::from_str("webkitEnterFullscreen")) {
                                        if let Some(func) = f.dyn_ref::<js_sys::Function>() {
                                            let _ = func.call0(&v);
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
                        "toggle-studio" => {
                            s.info_panel_open = !s.info_panel_open;
                            s.sync_hud_dom();
                        }
                        "close-studio" => {
                            s.info_panel_open = false;
                            s.sync_hud_dom();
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
