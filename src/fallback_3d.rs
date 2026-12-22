use wasm_bindgen::JsCast;
use web_sys::{Document, Element};

use crate::catalog::EXHIBITION_WORKS;

/// Renders & updates a real 3D CSS-perspective cascading Liquid Glass gallery inside `#fallback-stage`
/// if a visitor's browser has WebGL2 disabled, blocked by corporate policy, or software-restricted.
pub fn ensure_fallback_cards(document: &Document) {
    let Some(host) = document.get_element_by_id("fallback-stage") else {
        return;
    };
    if host.child_element_count() > 0 {
        return;
    }

    let mut html = String::new();
    for (i, work) in EXHIBITION_WORKS.iter().enumerate() {
        html.push_str(&format!(
            r#"<button type="button" class="fb-card" data-fb-card="{idx}" aria-label="Inspect {title}">
                <img src="{img}" alt="{title} by {artist}" loading="lazy" />
                <span class="fb-card__bevel" aria-hidden="true"></span>
            </button>"#,
            idx = i,
            title = work.title,
            img = work.image_url,
            artist = work.artist,
        ));
    }
    host.set_inner_html(&html);
}

#[allow(clippy::too_many_arguments)]
pub fn sync_fallback_transforms(
    document: &Document,
    active: bool,
    is_index: bool,
    scroll_val: f32,
    filtered_indices: &[usize],
    hovered: Option<usize>,
    expanded: Option<usize>,
    width: f32,
    yaw_inspect: f32,
    pitch_inspect: f32,
    zoom_inspect: f32,
) {
    let Some(host) = document.get_element_by_id("fallback-stage") else {
        return;
    };
    let _ = host.set_attribute("data-active", if active { "true" } else { "false" });
    if !active {
        return;
    }

    let is_mobile = width < 760.0;

    for i in 0..EXHIBITION_WORKS.len() {
        let sel = format!("[data-fb-card=\"{}\"]", i);
        let Ok(Some(el)) = host.query_selector(&sel) else {
            continue;
        };
        let Ok(html_el) = el.dyn_into::<web_sys::HtmlElement>() else {
            continue;
        };
        let style = html_el.style();

        if expanded == Some(i) {
            let scale = zoom_inspect;
            let _ = style.set_property("opacity", "1");
            let _ = style.set_property("pointer-events", "auto");
            let _ = style.set_property("z-index", "40");
            let _ = style.set_property(
                "transform",
                &format!(
                    "translate3d(-50%, -56%, 220px) rotateY({:.2}deg) rotateX({:.2}deg) scale({:.3})",
                    yaw_inspect.to_degrees(),
                    pitch_inspect.to_degrees(),
                    if is_mobile { scale * 1.15 } else { scale * 1.48 }
                ),
            );
            continue;
        }

        let Some(slot) = filtered_indices.iter().position(|&x| x == i) else {
            let _ = style.set_property("opacity", "0");
            let _ = style.set_property("pointer-events", "none");
            continue;
        };

        if expanded.is_some() {
            let _ = style.set_property("opacity", "0");
            let _ = style.set_property("pointer-events", "none");
            continue;
        }

        let _ = style.set_property("pointer-events", "auto");

        if is_index {
            let cols = if is_mobile { 2usize } else { 4usize };
            let col = slot % cols;
            let row = slot / cols;
            let cw = if is_mobile { 155.0 } else { 220.0 };
            let ch = cw * 0.75;
            let gap = if is_mobile { 16.0 } else { 24.0 };
            let total_w = (cols as f32) * cw + ((cols - 1) as f32) * gap;
            let offset_x = -total_w * 0.5 + cw * 0.5 + (col as f32) * (cw + gap);
            let rows = (filtered_indices.len() + cols - 1) / cols;
            let total_h = (rows as f32) * ch + ((rows - 1) as f32) * gap;
            let start_y = if is_mobile { -220.0 } else { -total_h * 0.5 };
            let offset_y = start_y + ch * 0.5 + (row as f32) * (ch + gap) - scroll_val * 60.0;

            let lift = if hovered == Some(i) { 45.0 } else { 0.0 };
            let _ = style.set_property("opacity", "1");
            let _ = style.set_property("z-index", if hovered == Some(i) { "25" } else { "10" });
            let _ = style.set_property(
                "transform",
                &format!(
                    "translate3d(calc(-50% + {:.1}px), calc(-50% + {:.1}px), {:.1}px) scale({:.3})",
                    offset_x,
                    offset_y,
                    lift,
                    if is_mobile { 0.52 } else { 0.70 }
                ),
            );
        } else {
            let rel = (slot as f32) - scroll_val;
            let tx = if is_mobile {
                -70.0 + rel * 44.0
            } else {
                -220.0 + rel * 92.0
            };
            let ty = if is_mobile {
                120.0 - rel * 62.0
            } else {
                105.0 - rel * 44.0
            };
            let tz = 180.0 - rel * 120.0;
            let hover_shift = if hovered == Some(i) { -24.0 } else { 0.0 };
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
            let op = (front_fade * far_fade).clamp(0.0, 1.0);
            let z_idx = 30 - (slot as i32);

            let _ = style.set_property("opacity", &format!("{:.3}", op));
            let _ = style.set_property("z-index", &z_idx.to_string());
            let _ = style.set_property(
                "transform",
                &format!(
                    "translate3d(calc(-50% + {:.1}px), calc(-50% + {:.1}px), {:.1}px) rotateY(-25deg) rotateX(3deg) scale({:.3})",
                    tx,
                    ty + hover_shift,
                    tz,
                    if is_mobile { 0.76 } else { 1.0 }
                ),
            );
        }
    }
    let _ = Element::from(host);
}
