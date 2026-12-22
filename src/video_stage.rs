use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use web_sys::{Document, Element, HtmlElement, HtmlVideoElement, Window};

/// Attaches a shared no-op rejection handler so rapid `load()` / Safari autoplay
/// transitions never surface unhandled `AbortError` / `NotAllowedError` promise rejections.
pub fn swallow_rejection(promise: js_sys::Promise) {
    thread_local! {
        static NOOP_CATCH: Closure<dyn FnMut(JsValue)> = Closure::wrap(Box::new(|_: JsValue| {}));
    }
    NOOP_CATCH.with(|cb| {
        let _ = promise.catch(cb);
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum QualityPref {
    Auto,
    FourK,
    Hd,
    Sd,
}

impl QualityPref {
    pub fn id(self) -> &'static str {
        match self {
            QualityPref::Auto => "auto",
            QualityPref::FourK => "4k",
            QualityPref::Hd => "hd",
            QualityPref::Sd => "sd",
        }
    }

    pub fn from_id(s: &str) -> Self {
        match s {
            "4k" => QualityPref::FourK,
            "hd" => QualityPref::Hd,
            "sd" => QualityPref::Sd,
            _ => QualityPref::Auto,
        }
    }
}

#[derive(Clone)]
pub struct VideoEntry {
    pub slug: String,
    pub number: String,
    pub title: String,
    pub subtitle: String,
    pub duration: String,
    pub published_at: String,
    pub poster_landscape: String,
    pub poster_portrait: String,
    pub landscape_4k: String,
    pub landscape_hd: String,
    pub portrait_4k: String,
    pub portrait_hd: String,
}

pub struct VideoCatalogState {
    pub items: Vec<VideoEntry>,
    pub active_index: usize,
    pub quality: QualityPref,
    pub is_playing: bool,
    pub is_muted: bool,
    pub volume: f64,
    pub loaded_url: String,
    pub active_badge: String,
}

impl VideoCatalogState {
    pub fn new() -> Self {
        Self {
            items: default_fallback_items(),
            active_index: 0,
            quality: QualityPref::FourK,
            is_playing: true,
            is_muted: true,
            volume: 0.8,
            loaded_url: String::new(),
            active_badge: String::new(),
        }
    }

    pub fn parse_and_update(&mut self, json_text: &str) {
        let parsed = parse_videos_json(json_text);
        if !parsed.is_empty() {
            let prev_slug = self
                .items
                .get(self.active_index)
                .map(|v| v.slug.clone())
                .unwrap_or_default();
            self.items = parsed;
            if let Some(pos) = self.items.iter().position(|v| v.slug == prev_slug) {
                self.active_index = pos;
            } else {
                self.active_index = 0;
            }
        }
    }

    /// Chooses Landscape (16:9) on Laptop/Desktop vs Portrait (9:16) on Mobile Phone,
    /// and selects 4K UHD vs 1080p HD using viewport pixels, DPR, and network bandwidth.
    pub fn resolve_optimal_stream(
        &self,
        window: &Window,
        width: f32,
        height: f32,
        dpr: f32,
    ) -> (bool, &'static str, String, String) {
        let item = &self.items[self.active_index.min(self.items.len().saturating_sub(1))];
        // Portrait orientation if phone-sized (<768px) or portrait viewport aspect (<0.95)
        let is_portrait = width < 768.0 || width < height * 0.95;

        let effective_w = width * dpr;
        let effective_h = height * dpr;
        let network_congested = is_slow_connection(window);

        let use_4k = match self.quality {
            QualityPref::FourK => true,
            QualityPref::Hd | QualityPref::Sd => false,
            QualityPref::Auto => {
                if network_congested {
                    false
                } else if is_portrait {
                    effective_h >= 1900.0
                } else {
                    effective_w >= 1900.0
                }
            }
        };

        let is_sd = self.quality == QualityPref::Sd;
        let (url, poster, res_label) = if is_portrait {
            if use_4k {
                (&item.portrait_4k, &item.poster_portrait, "4K · 9:16 PORTRAIT")
            } else if is_sd {
                (&item.portrait_hd, &item.poster_portrait, "SD · 9:16 PORTRAIT")
            } else {
                (&item.portrait_hd, &item.poster_portrait, "1080P HD · 9:16 PORTRAIT")
            }
        } else if use_4k {
            (&item.landscape_4k, &item.poster_landscape, "4K UHD · 16:9 LANDSCAPE")
        } else if is_sd {
            (&item.landscape_hd, &item.poster_landscape, "SD · 16:9 LANDSCAPE")
        } else {
            (&item.landscape_hd, &item.poster_landscape, "1080P HD · 16:9 LANDSCAPE")
        };

        (is_portrait, res_label, url.clone(), poster.clone())
    }

    pub fn sync_dom(
        &mut self,
        window: &Window,
        document: &Document,
        width: f32,
        height: f32,
        dpr: f32,
        cinema_visible: bool,
    ) {
        if self.items.is_empty() {
            return;
        }
        let idx = self.active_index.min(self.items.len() - 1);
        let (is_portrait, res_label, url, poster) =
            self.resolve_optimal_stream(window, width, height, dpr);
        self.active_badge = res_label.to_string();

        let item = &self.items[idx];

        if let Some(stage_el) = document.get_element_by_id("cinema-stage") {
            let orient = if is_portrait { "portrait" } else { "landscape" };
            if stage_el.get_attribute("data-orientation").as_deref() != Some(orient) {
                let _ = stage_el.set_attribute("data-orientation", orient);
            }
            if stage_el.get_attribute("data-film-slug").as_deref() != Some(item.slug.as_str()) {
                let _ = stage_el.set_attribute("data-film-slug", &item.slug);
            }
            let accent = match item.slug.as_str() {
                s if s.contains("amber") || s.contains("prism") || s.contains("solis") => "#D99430",
                s if s.contains("emerald") || s.contains("dichroic") => "#40B68F",
                _ => "#5EA7E8",
            };
            if let Ok(html_stage) = stage_el.dyn_into::<HtmlElement>() {
                let _ = html_stage.style().set_property("--cinema-tint", accent);
            }
        }

        if let Some(badge) = document.get_element_by_id("cinema-spec-text") {
            badge.set_text_content(Some(res_label));
        }
        if let Some(fs_lbl) = document.get_element_by_id("fs-quality-label") {
            fs_lbl.set_text_content(Some(&self.quality.id().to_uppercase()));
        }
        if let Some(num) = document.get_element_by_id("cinema-num") {
            num.set_text_content(Some(&format!(
                "VIDEO {} / {:02} · {} · {}",
                item.number,
                self.items.len(),
                item.duration,
                item.published_at
            )));
        }
        if let Some(title) = document.get_element_by_id("cinema-title") {
            title.set_text_content(Some(&item.title));
        }
        if let Some(sub) = document.get_element_by_id("cinema-subtitle") {
            sub.set_text_content(Some(&item.subtitle));
        }

        // Rebuild playlist pills if item count/slugs changed or empty
        if let Some(list_el) = document.get_element_by_id("cinema-playlist") {
            let mut html = String::new();
            for (i, v) in self.items.iter().enumerate() {
                let active_cls = if i == idx { " is-active" } else { "" };
                html.push_str(&format!(
                    r#"<button type="button" class="liquid-pill film-pill{}"{} data-film-index="{}" aria-pressed="{}">
                        <span class="film-pill__num">{}</span>
                        <span class="film-pill__title">{}</span>
                    </button>"#,
                    active_cls,
                    if cinema_visible && i < 4 { " glass" } else { "" },
                    i,
                    if i == idx { "true" } else { "false" },
                    v.number,
                    html_escape(&v.title)
                ));
            }
            if list_el.get_attribute("data-count").as_deref()
                != Some(&format!("{}:{}", self.items.len(), idx))
            {
                list_el.set_inner_html(&html);
                let _ = list_el.set_attribute("data-count", &format!("{}:{}", self.items.len(), idx));
            }
        }

        // Update active Quality buttons
        if let Ok(qbtns) = document.query_selector_all("[data-quality]") {
            for i in 0..qbtns.length() {
                if let Some(el) = qbtns.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                    let q = el.get_attribute("data-quality").unwrap_or_default();
                    let act = q == self.quality.id();
                    let _ = el.class_list().toggle_with_force("is-active", act);
                    let _ = el.set_attribute("aria-pressed", if act { "true" } else { "false" });
                    if act && cinema_visible {
                        let _ = el.set_attribute("glass", "");
                    } else {
                        let _ = el.remove_attribute("glass");
                    }
                }
            }
        }

        // Control HTML5 `<video>` element cleanly with Safari inline flags
        if let Some(video_el) = document
            .get_element_by_id("cinema-video")
            .and_then(|e| e.dyn_into::<HtmlVideoElement>().ok())
        {
            let _ = video_el.set_attribute("playsinline", "");
            let _ = video_el.set_attribute("webkit-playsinline", "true");
            let _ = js_sys::Reflect::set(&video_el, &JsValue::from_str("playsInline"), &JsValue::TRUE);
            video_el.set_loop(true);
            video_el.set_volume(self.volume);
            video_el.set_muted(self.is_muted);
            video_el.set_poster(&poster);

            let prev_time = video_el.current_time();
            if self.loaded_url != url {
                self.loaded_url = url.clone();
                video_el.set_src(&url);
                video_el.load();
                if prev_time > 0.05 && prev_time.is_finite() {
                    video_el.set_current_time(prev_time);
                }
            }

            if cinema_visible && self.is_playing {
                if video_el.paused() {
                    if let Ok(promise) = video_el.play() {
                        swallow_rejection(promise);
                    }
                }
            } else if !cinema_visible && !video_el.paused() {
                let _ = video_el.pause();
            }
        }

        for id in ["btn-video-play", "fs-play-btn"] {
            if let Some(play_btn) = document.get_element_by_id(id) {
                let _ = play_btn.set_attribute(
                    "data-playing",
                    if self.is_playing { "true" } else { "false" },
                );
                let _ = play_btn.set_attribute(
                    "aria-label",
                    if self.is_playing { "Pause film" } else { "Play film" },
                );
            }
        }

        for id in ["btn-video-mute", "fs-mute-btn"] {
            if let Some(mute_btn) = document.get_element_by_id(id) {
                let _ = mute_btn.set_attribute(
                    "data-muted",
                    if self.is_muted { "true" } else { "false" },
                );
                let _ = mute_btn.set_attribute(
                    "aria-label",
                    if self.is_muted { "Unmute audio" } else { "Mute audio" },
                );
            }
        }
        let vol_str = if self.is_muted {
            "0".to_string()
        } else {
            format!("{:.2}", self.volume)
        };
        for id in ["cinema-volume", "fs-volume"] {
            if let Some(v_el) = document
                .get_element_by_id(id)
                .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
            {
                v_el.set_value(&vol_str);
            }
        }
    }
}

fn is_slow_connection(window: &Window) -> bool {
    let nav = window.navigator();
    let Ok(conn) = js_sys::Reflect::get(&nav, &JsValue::from_str("connection")) else {
        return false;
    };
    if conn.is_null() || conn.is_undefined() {
        return false;
    }
    let save_data = js_sys::Reflect::get(&conn, &JsValue::from_str("saveData"))
        .ok()
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if save_data {
        return true;
    }
    let eff = js_sys::Reflect::get(&conn, &JsValue::from_str("effectiveType"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    eff == "slow-2g" || eff == "2g" || eff == "3g"
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn default_fallback_items() -> Vec<VideoEntry> {
    vec![
        VideoEntry {
            slug: "solis-prism-study".into(),
            number: "01".into(),
            title: "Solis Prism & Amber Light".into(),
            subtitle: "Optical refraction study across cast cadmium crystal".into(),
            duration: "00:06".into(),
            published_at: "22 DEC 2026 · 18:00".into(),
            poster_landscape: "/videos/solis-prism-study-poster-landscape.jpg".into(),
            poster_portrait: "/videos/solis-prism-study-poster-portrait.jpg".into(),
            landscape_4k: "/videos/solis-prism-study-landscape-4k.mp4".into(),
            landscape_hd: "/videos/solis-prism-study-landscape-hd.mp4".into(),
            portrait_4k: "/videos/solis-prism-study-portrait-4k.mp4".into(),
            portrait_hd: "/videos/solis-prism-study-portrait-hd.mp4".into(),
        },
        VideoEntry {
            slug: "crystalline-flora-motion".into(),
            number: "02".into(),
            title: "Crystalline Flora — Slow Immersion".into(),
            subtitle: "Borosilicate glass geometry in suspended obsidian fluid".into(),
            duration: "00:06".into(),
            published_at: "22 DEC 2026 · 18:00".into(),
            poster_landscape: "/videos/crystalline-flora-motion-poster-landscape.jpg".into(),
            poster_portrait: "/videos/crystalline-flora-motion-poster-portrait.jpg".into(),
            landscape_4k: "/videos/crystalline-flora-motion-landscape-4k.mp4".into(),
            landscape_hd: "/videos/crystalline-flora-motion-landscape-hd.mp4".into(),
            portrait_4k: "/videos/crystalline-flora-motion-portrait-4k.mp4".into(),
            portrait_hd: "/videos/crystalline-flora-motion-portrait-hd.mp4".into(),
        },
        VideoEntry {
            slug: "dichroic-emerald-drift".into(),
            number: "03".into(),
            title: "Dichroic Emerald Caustics".into(),
            subtitle: "Intersecting optical glass planes & daylight spectrum sweep".into(),
            duration: "00:06".into(),
            published_at: "22 DEC 2026 · 18:00".into(),
            poster_landscape: "/videos/dichroic-emerald-drift-poster-landscape.jpg".into(),
            poster_portrait: "/videos/dichroic-emerald-drift-poster-portrait.jpg".into(),
            landscape_4k: "/videos/dichroic-emerald-drift-landscape-4k.mp4".into(),
            landscape_hd: "/videos/dichroic-emerald-drift-landscape-hd.mp4".into(),
            portrait_4k: "/videos/dichroic-emerald-drift-portrait-4k.mp4".into(),
            portrait_hd: "/videos/dichroic-emerald-drift-portrait-hd.mp4".into(),
        },
    ]
}

fn parse_videos_json(text: &str) -> Vec<VideoEntry> {
    let mut out = Vec::new();
    let Some(arr_pos) = text.find("\"videos\"") else {
        return out;
    };
    let mut idx = arr_pos;
    while let Some(pos) = text[idx..].find('{') {
        let obj_start = idx + pos;
        let Some(end_rel) = text[obj_start..].find('}') else {
            break;
        };
        let obj = &text[obj_start..=obj_start + end_rel];
        idx = obj_start + end_rel + 1;

        if let Some(slug) = extract_str(obj, "slug") {
            let l_hd = extract_str(obj, "landscapeHd").unwrap_or_default();
            let l_4k = extract_str(obj, "landscape4k").unwrap_or_else(|| l_hd.clone());
            let p_hd = extract_str(obj, "portraitHd").unwrap_or_else(|| l_hd.clone());
            let p_4k = extract_str(obj, "portrait4k").unwrap_or_else(|| p_hd.clone());
            if l_hd.is_empty() && p_hd.is_empty() {
                continue;
            }
            out.push(VideoEntry {
                slug,
                number: extract_str(obj, "number").unwrap_or_else(|| format!("{:02}", out.len() + 1)),
                title: extract_str(obj, "title").unwrap_or_else(|| "Gallery Motion Study".into()),
                subtitle: extract_str(obj, "subtitle").unwrap_or_default(),
                duration: extract_str(obj, "duration").unwrap_or_else(|| "00:08".into()),
                published_at: extract_str(obj, "publishedAt").unwrap_or_else(|| "22 DEC 2026".into()),
                poster_landscape: extract_str(obj, "posterLandscape").unwrap_or_else(|| "/artworks/plate-09.jpg".into()),
                poster_portrait: extract_str(obj, "posterPortrait").unwrap_or_else(|| "/artworks/plate-01.jpg".into()),
                landscape_4k: l_4k,
                landscape_hd: l_hd,
                portrait_4k: p_4k,
                portrait_hd: p_hd,
            });
        }
    }
    out
}

fn extract_str(obj: &str, key: &str) -> Option<String> {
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
