use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, Document, Element, HtmlCanvasElement};

/// Allocates active `glass` attributes strictly across currently visible UI chrome so we never
/// exceed `@zerowing/liquid-glass`'s 16-pane hardware shader budget while keeping every
/// active nav bar, capsule switch, filter pill, scrubber, button, and sheet ray-traced.
pub fn sync_active_glass_panes(
    document: &Document,
    is_films_mode: bool,
    is_about_mode: bool,
    header_visible: bool,
    dock_visible: bool,
    end_cue_visible: bool,
    hover_visible: bool,
    inspect_open: bool,
    auth_open: bool,
) {
    let set_glass = |el: Option<Element>, on: bool| {
        if let Some(el) = el {
            let has = el.has_attribute("glass");
            if on && !has {
                let _ = el.set_attribute("glass", "");
            } else if !on && has {
                let _ = el.remove_attribute("glass");
            }
        }
    };

    // Keep Header Capsule + its nested nav/auth droplet capsules ray-traced cleanly so scroll slides never flash
    let header_glass = header_visible || is_films_mode;
    set_glass(document.get_element_by_id("main-header"), header_glass);
    if let Ok(navs) = document.query_selector_all("#main-header .grid-cell--nav") {
        for i in 0..navs.length() {
            if let Some(el) = navs.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let vis = header_glass && el.get_bounding_client_rect().width() > 1.0;
                set_glass(Some(el), vis);
            }
        }
    }
    set_glass(document.get_element_by_id("main-mode-switch"), dock_visible);

    let is_in_cinema_band = |el: &Element| -> bool {
        let r = el.get_bounding_client_rect();
        r.height() > 1.0 && r.width() > 1.0
    };

    // Elevate the active tab inside each segmented switch as a second overlapping glass lens
    if let Ok(btns) = document.query_selector_all(".liquid-switch__btn") {
        for i in 0..btns.length() {
            if let Some(el) = btns.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let in_quality = el
                    .closest(".cinema-quality")
                    .ok()
                    .flatten()
                    .is_some();
                let active = el.class_list().contains("is-active");
                let visible = if in_quality {
                    is_films_mode && !auth_open && is_in_cinema_band(&el)
                } else {
                    dock_visible
                };
                set_glass(Some(el), visible && active);
            }
        }
    }

    set_glass(
        document.get_element_by_id("end-scroll-cue"),
        end_cue_visible && !is_films_mode && !is_about_mode,
    );
    set_glass(
        document.get_element_by_id("hover-telemetry"),
        hover_visible && !is_films_mode,
    );

    // About Stage glass card, back button, & portrait carousel arrows
    let about_card_visible = is_about_mode && !inspect_open && !auth_open;
    set_glass(document.get_element_by_id("about-card"), about_card_visible);
    set_glass(
        document
            .query_selector("#about-stage [data-action='back-from-about']")
            .ok()
            .flatten(),
        about_card_visible,
    );
    if let Ok(navs) = document.query_selector_all("#about-stage .about-nav-btn") {
        for i in 0..navs.length() {
            if let Some(el) = navs.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                set_glass(Some(el), about_card_visible);
            }
        }
    }

    // Inspect Sheet & action buttons
    set_glass(document.get_element_by_id("inspect-card"), inspect_open);
    if let Ok(btns) = document.query_selector_all("#inspect-overlay .liquid-action") {
        for i in 0..btns.length() {
            if let Some(el) = btns.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                set_glass(Some(el), inspect_open);
            }
        }
    }

    // Auth Modal (crisp frosted surface, no transparent glass wash)
    set_glass(document.get_element_by_id("auth-panel"), false);
    set_glass(
        document
            .query_selector("#auth-sheet [data-action='close-auth']")
            .ok()
            .flatten(),
        false,
    );

    // Cinema Stage controls & pills: ray-trace visible controls dynamically within the 16-pane budget
    let cinema_chrome = is_films_mode && !auth_open;
    let mut active_panes: usize = 0;
    if header_visible {
        active_panes += 1;
        if let Ok(navs) = document.query_selector_all("#main-header .grid-cell--nav") {
            for i in 0..navs.length() {
                if let Some(el) = navs.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                    if el.get_bounding_client_rect().width() > 1.0 {
                        active_panes += 1;
                    }
                }
            }
        }
    }
    if dock_visible {
        active_panes += 2;
    }

    let try_cinema_glass = |active_panes: &mut usize, el_opt: Option<Element>| -> bool {
        let on = cinema_chrome
            && *active_panes < 16
            && el_opt.as_ref().map(|e| is_in_cinema_band(e)).unwrap_or(false);
        set_glass(el_opt, on);
        if on {
            *active_panes += 1;
        }
        on
    };

    let quality_on = try_cinema_glass(&mut active_panes, document.query_selector(".cinema-quality").ok().flatten());
    if quality_on {
        if let Ok(qbtns) = document.query_selector_all(".cinema-quality .liquid-switch__btn.is-active") {
            if let Some(qel) = qbtns.item(0).and_then(|n| n.dyn_into::<Element>().ok()) {
                if qel.has_attribute("glass") && active_panes < 16 {
                    active_panes += 1;
                } else {
                    set_glass(Some(qel), false);
                }
            }
        }
    }
    try_cinema_glass(
        &mut active_panes,
        document
            .query_selector("[data-action='back-to-stills']")
            .ok()
            .flatten(),
    );
    try_cinema_glass(
        &mut active_panes,
        document
            .query_selector(".cinema-scrubber-bar")
            .ok()
            .flatten(),
    );
    try_cinema_glass(&mut active_panes, document.get_element_by_id("btn-video-play"));
    try_cinema_glass(&mut active_panes, document.get_element_by_id("btn-video-mute"));
    try_cinema_glass(
        &mut active_panes,
        document
            .query_selector("[data-action='video-fullscreen']")
            .ok()
            .flatten(),
    );

    // Reserve slots for visible Comments / Description / Comment button before extra playlist pills
    let reserve_slots = if cinema_chrome {
        let c_vis = document
            .get_element_by_id("cinema-comments")
            .map(|e| is_in_cinema_band(&e))
            .unwrap_or(false);
        let b_vis = document
            .query_selector(".comment-send-btn")
            .ok()
            .flatten()
            .map(|e| is_in_cinema_band(&e))
            .unwrap_or(false);
        let d_vis = document
            .get_element_by_id("cinema-description-box")
            .map(|e| is_in_cinema_band(&e))
            .unwrap_or(false);
        (if c_vis { 1 } else { 0 }) + (if b_vis { 1 } else { 0 }) + (if d_vis { 1 } else { 0 })
    } else {
        0
    };

    if let Ok(pills) = document.query_selector_all("#cinema-playlist .film-pill") {
        for i in 0..pills.length() {
            if let Some(el) = pills.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                let allow_pill = cinema_chrome
                    && active_panes + reserve_slots < 16
                    && is_in_cinema_band(&el);
                if allow_pill {
                    active_panes += 1;
                }
                set_glass(Some(el), allow_pill);
            }
        }
    }

    try_cinema_glass(&mut active_panes, document.get_element_by_id("cinema-comments"));
    try_cinema_glass(&mut active_panes, document.query_selector(".comment-send-btn").ok().flatten());
    try_cinema_glass(&mut active_panes, document.get_element_by_id("cinema-description-box"));
}

/// Wakes `<liquid-glass>` without redundantly re-running blur scene passes on scroll frames.
pub fn wake_zerowing(document: &Document, force_scene_redraw: bool) {
    let Some(host) = document.get_element_by_id("app-glass") else {
        return;
    };
    let fid = js_sys::Reflect::get(&host, &JsValue::from_str("frameId"))
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);

    let _ = js_sys::Reflect::set(&host, &JsValue::from_str("onScreen"), &JsValue::TRUE);
    if force_scene_redraw {
        let _ = js_sys::Reflect::set(&host, &JsValue::from_str("sceneDirty"), &JsValue::TRUE);
        let _ = js_sys::Reflect::set(&host, &JsValue::from_str("lastSignature"), &JsValue::from_str(""));
    }

    if fid <= 0.0 {
        if !document.hidden() {
            if let Ok(start_fn) = js_sys::Reflect::get(&host, &JsValue::from_str("start")) {
                if let Ok(f) = start_fn.dyn_into::<js_sys::Function>() {
                    let _ = f.call0(&host);
                }
            }
        } else {
            let now = web_sys::window()
                .and_then(|w| w.performance())
                .map(|p| p.now())
                .unwrap_or(0.0);
            if let Ok(frame_fn) = js_sys::Reflect::get(&host, &JsValue::from_str("frame")) {
                if let Ok(f) = frame_fn.dyn_into::<js_sys::Function>() {
                    let _ = f.call1(&host, &JsValue::from_f64(now));
                }
            }
            if let Ok(stop_fn) = js_sys::Reflect::get(&host, &JsValue::from_str("stop")) {
                if let Ok(f) = stop_fn.dyn_into::<js_sys::Function>() {
                    let _ = f.call0(&host);
                }
            }
        }
    }
}

/// Dispatches a synthetic `pointerleave` event on `<liquid-glass>` after touch lift.
pub fn dispatch_glass_pointer_leave(document: &Document) {
    let Some(host) = document.get_element_by_id("app-glass") else {
        return;
    };
    if let Ok(ev) = web_sys::PointerEvent::new("pointerleave") {
        let _ = host.dispatch_event(&ev);
    } else if let Ok(ev) = web_sys::Event::new("pointerleave") {
        let _ = host.dispatch_event(&ev);
    }
    wake_zerowing(document, false);
}

/// Feeds either the live 3D Rust WebGL2 exhibition canvas (`#liquid-stage`) or a composite
/// Stills-to-Cinema daylight studio optical canvas into `<liquid-glass>` (`@zerowing/liquid-glass`),
/// so every `[glass]` pane refracts real pixels through the WebGL solid-slab ray-tracer.
pub fn push_backdrop_to_zerowing(
    document: &Document,
    still_canvas: &HtmlCanvasElement,
    using_fallback_3d: bool,
    width: f32,
    height: f32,
    dpr: f32,
    cinema_mix: f32,
    time_s: f64,
    accent_rgb: [f32; 3],
    secondary_rgb: [f32; 3],
) {
    let Some(host) = document.get_element_by_id("app-glass") else {
        return;
    };

    let Ok(renderer) = js_sys::Reflect::get(&host, &JsValue::from_str("renderer")) else {
        return;
    };
    if renderer.is_null() || renderer.is_undefined() {
        return;
    }

    if host.get_attribute("data-zerowing-ready").as_deref() != Some("true") {
        let _ = host.set_attribute("data-zerowing-ready", "true");
    }

    // Keep animatedScene false so <liquid-glass> renders smoothly on-demand from Rust RAF + pointer/pill movement
    // without stalling mobile GPUs by re-uploading textures when idle.
    let _ = js_sys::Reflect::set(&host, &JsValue::from_str("animatedScene"), &JsValue::FALSE);

    let set_source_fn = js_sys::Reflect::get(&renderer, &JsValue::from_str("setSource"))
        .ok()
        .and_then(|v| v.dyn_into::<js_sys::Function>().ok());
    let Some(set_source) = set_source_fn else {
        return;
    };

    if cinema_mix < 0.50 && !using_fallback_3d {
        if let Some(comp_el) = document.get_element_by_id("lg-backdrop-canvas") {
            let _ = comp_el.set_attribute("data-source-mode", "stills");
        }
        let sw = (still_canvas.width() as f64).max(1.0);
        let sh = (still_canvas.height() as f64).max(1.0);
        let _ = set_source.call3(
            &renderer,
            still_canvas.as_ref(),
            &JsValue::from_f64(sw),
            &JsValue::from_f64(sh),
        );
        wake_zerowing(document, true);
        return;
    }

    // Cinema stage multi-tone daylight silk backdrop cached onto #lg-backdrop-canvas.
    // Redraws ONLY when dimensions or film color palette changes — ZERO per-frame 2D/WebGL readback!
    let Some(comp_el) = document.get_element_by_id("lg-backdrop-canvas") else {
        return;
    };
    let Ok(comp_canvas) = comp_el.dyn_into::<HtmlCanvasElement>() else {
        return;
    };

    let scale = dpr.clamp(2.0, 3.5);
    let cw = (width * scale).round().max(64.0) as u32;
    let ch = (height * scale).round().max(64.0) as u32;
    let fw = cw as f64;
    let fh = ch as f64;

    let ar = (accent_rgb[0] * 255.0).round() as u8;
    let ag = (accent_rgb[1] * 255.0).round() as u8;
    let ab = (accent_rgb[2] * 255.0).round() as u8;
    let sr = (secondary_rgb[0] * 255.0).round() as u8;
    let sg = (secondary_rgb[1] * 255.0).round() as u8;
    let sb = (secondary_rgb[2] * 255.0).round() as u8;

    let cache_key = format!("{}x{}:{},{},{}:{},{},{}", cw, ch, ar, ag, ab, sr, sg, sb);
    let _ = time_s;
    let _ = still_canvas;

    let mut source_changed = comp_canvas.get_attribute("data-source-mode").as_deref() != Some("cinema");
    if comp_canvas.get_attribute("data-cache-key").as_deref() != Some(&cache_key) {
        source_changed = true;
        if comp_canvas.width() != cw || comp_canvas.height() != ch {
            comp_canvas.set_width(cw);
            comp_canvas.set_height(ch);
        }

        if let Some(ctx) = comp_canvas
            .get_context("2d")
            .ok()
            .flatten()
            .and_then(|c| c.dyn_into::<CanvasRenderingContext2d>().ok())
        {
            let base_r = (238.0 + accent_rgb[0] * 14.0).round() as u8;
            let base_g = (240.0 + accent_rgb[1] * 12.0).round() as u8;
            let base_b = (244.0 + accent_rgb[2] * 10.0).round() as u8;
            ctx.set_fill_style_str(&format!("rgb({},{},{})", base_r, base_g, base_b));
            ctx.fill_rect(0.0, 0.0, fw, fh);

            // Top-left primary film glow
            let w1x = fw * 0.16;
            let w1y = fh * 0.14;
            if let Ok(grad) = ctx.create_radial_gradient(w1x, w1y, 10.0, w1x, w1y, fw.max(fh) * 0.68) {
                let _ = grad.add_color_stop(0.0, &format!("rgba({},{},{},0.52)", ar, ag, ab));
                let _ = grad.add_color_stop(0.55, &format!("rgba({},{},{},0.22)", ar, ag, ab));
                let _ = grad.add_color_stop(1.0, &format!("rgba({},{},{},0)", base_r, base_g, base_b));
                ctx.set_fill_style_canvas_gradient(&grad);
                ctx.fill_rect(0.0, 0.0, fw, fh);
            }

            // Bottom-right secondary contrasting wave
            let w2x = fw * 0.84;
            let w2y = fh * 0.86;
            if let Ok(grad2) = ctx.create_radial_gradient(w2x, w2y, 10.0, w2x, w2y, fw.max(fh) * 0.68) {
                let _ = grad2.add_color_stop(0.0, &format!("rgba({},{},{},0.48)", sr, sg, sb));
                let _ = grad2.add_color_stop(0.58, &format!("rgba({},{},{},0.20)", ar, ag, ab));
                let _ = grad2.add_color_stop(1.0, &format!("rgba({},{},{},0)", base_r, base_g, base_b));
                ctx.set_fill_style_canvas_gradient(&grad2);
                ctx.fill_rect(0.0, 0.0, fw, fh);
            }

            // Subtle architectural studio gridlines so ray-traced glass curved bevels visibly bend geometry
            let step = 180.0 * (scale as f64);
            ctx.set_stroke_style_str("rgba(14, 16, 20, 0.065)");
            ctx.set_line_width(1.0);
            ctx.begin_path();
            let mut gx = step;
            while gx < fw {
                ctx.move_to(gx, 0.0);
                ctx.line_to(gx, fh);
                gx += step;
            }
            let mut gy = step;
            while gy < fh {
                ctx.move_to(0.0, gy);
                ctx.line_to(fw, gy);
                gy += step;
            }
            ctx.stroke();

            let _ = comp_canvas.set_attribute("data-cache-key", &cache_key);
        }
    }

    if source_changed {
        let _ = comp_canvas.set_attribute("data-source-mode", "cinema");
        let _ = set_source.call3(
            &renderer,
            comp_canvas.as_ref(),
            &JsValue::from_f64(fw),
            &JsValue::from_f64(fh),
        );
        wake_zerowing(document, true);
    }
}
