use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::thread;

#[derive(Default, Clone)]
struct DiscoveredFilm {
    slug: String,
    number: String,
    title: String,
    subtitle: String,
    duration: String,
    room: String,
    tint: String,
    poster_landscape: Option<String>,
    poster_portrait: Option<String>,
    landscape_4k: Option<String>,
    landscape_hd: Option<String>,
    portrait_4k: Option<String>,
    portrait_hd: Option<String>,
    fallback_any: Option<String>,
}

fn json_escape(input: &str) -> String {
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

fn title_from_slug(slug: &str) -> String {
    slug.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_manifest_metadata(path: &Path) -> HashMap<String, DiscoveredFilm> {
    let mut map = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return map;
    };

    // Simple lightweight object extractor for manifest.json entries without pulling serde
    let mut idx = 0;
    while let Some(pos) = text[idx..].find('{') {
        let obj_start = idx + pos;
        let Some(end_rel) = text[obj_start..].find('}') else {
            break;
        };
        let obj_str = &text[obj_start..=obj_start + end_rel];
        idx = obj_start + end_rel + 1;

        if let Some(slug) = extract_json_str(obj_str, "slug") {
            let film = DiscoveredFilm {
                slug: slug.clone(),
                number: extract_json_str(obj_str, "number").unwrap_or_default(),
                title: extract_json_str(obj_str, "title").unwrap_or_else(|| title_from_slug(&slug)),
                subtitle: extract_json_str(obj_str, "subtitle").unwrap_or_default(),
                duration: extract_json_str(obj_str, "duration").unwrap_or_else(|| "00:08".into()),
                room: extract_json_str(obj_str, "room").unwrap_or_else(|| "Screening Pavilion".into()),
                tint: extract_json_str(obj_str, "tint").unwrap_or_else(|| "#9ED6FA".into()),
                poster_landscape: extract_json_str(obj_str, "posterLandscape"),
                poster_portrait: extract_json_str(obj_str, "posterPortrait"),
                landscape_4k: extract_json_str(obj_str, "landscape4k"),
                landscape_hd: extract_json_str(obj_str, "landscapeHd"),
                portrait_4k: extract_json_str(obj_str, "portrait4k"),
                portrait_hd: extract_json_str(obj_str, "portraitHd"),
                fallback_any: None,
            };
            map.insert(slug, film);
        }
    }
    map
}

fn extract_json_str(obj: &str, key: &str) -> Option<String> {
    let needle = format!("\"{}\"", key);
    let key_pos = obj.find(&needle)?;
    let after_key = &obj[key_pos + needle.len()..];
    let colon_pos = after_key.find(':')?;
    let after_colon = after_key[colon_pos + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let rest = &after_colon[1..];
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

/// Scans `public/videos/` and `dist/videos/` dynamically so any newly posted `.mp4` / `.mov` / `.webm`
/// files appear automatically in `/api/videos` with Landscape & Portrait + 4K & HD resolution routing.
fn build_videos_api_json() -> String {
    let mut meta_map = parse_manifest_metadata(Path::new("public/videos/manifest.json"));
    if meta_map.is_empty() {
        meta_map = parse_manifest_metadata(Path::new("dist/videos/manifest.json"));
    }

    let mut films: BTreeMap<String, DiscoveredFilm> = BTreeMap::new();
    for dir_str in ["public/videos", "dist/videos"] {
        let dir = Path::new(dir_str);
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let Some(fname) = p.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = fname.to_ascii_lowercase();
            let ext_opt = [".mp4", ".mov", ".m4v", ".webm", ".jpg", ".jpeg"]
                .into_iter()
                .find(|ext| lower.ends_with(ext));
            let Some(ext) = ext_opt else {
                continue;
            };
            let stem = &fname[..fname.len() - ext.len()];
            let url = format!("/videos/{}", fname);

            let is_poster = lower.ends_with(".jpg") || lower.ends_with(".jpeg");
            let slug = strip_variant_suffix(stem);

            let entry_film = films.entry(slug.clone()).or_insert_with(|| {
                meta_map.get(&slug).cloned().unwrap_or_else(|| DiscoveredFilm {
                    slug: slug.clone(),
                    number: String::new(),
                    title: title_from_slug(&slug),
                    subtitle: "Uploaded server film stream · Auto-optimized HD/4K".into(),
                    duration: "00:08".into(),
                    room: "Screening Pavilion".into(),
                    tint: "#A8C7FA".into(),
                    ..Default::default()
                })
            });

            if is_poster {
                if lower.contains("portrait") || lower.contains("mobile") {
                    entry_film.poster_portrait = Some(url);
                } else {
                    entry_film.poster_landscape = Some(url);
                }
                continue;
            }

            let is_portrait = lower.contains("portrait") || lower.contains("mobile") || lower.contains("vertical");
            let is_4k = lower.contains("4k") || lower.contains("2160") || lower.contains("uhd");

            if is_portrait {
                if is_4k {
                    entry_film.portrait_4k = Some(url);
                } else {
                    entry_film.portrait_hd = Some(url);
                }
            } else if is_4k {
                entry_film.landscape_4k = Some(url);
            } else {
                entry_film.landscape_hd = Some(url);
            }

            if entry_film.fallback_any.is_none() {
                entry_film.fallback_any = Some(format!("/videos/{}", fname));
            }
        }
    }

    // Sort: numbered manifest items first ("01", "02", "03"), then newly posted uploads alphabetically
    let mut ordered: Vec<DiscoveredFilm> = films.into_values().collect();
    ordered.sort_by(|a, b| {
        let a_key = if a.number.is_empty() { "zz" } else { &a.number };
        let b_key = if b.number.is_empty() { "zz" } else { &b.number };
        a_key.cmp(b_key).then_with(|| a.slug.cmp(&b.slug))
    });

    let mut json = String::from("{\"source\":\"rust-media-server\",\"videos\":[");
    for (idx, mut film) in ordered.into_iter().enumerate() {
        if idx > 0 {
            json.push(',');
        }
        if film.number.is_empty() {
            film.number = format!("{:02}", idx + 1);
        }

        let any = film
            .landscape_hd
            .clone()
            .or_else(|| film.landscape_4k.clone())
            .or_else(|| film.portrait_hd.clone())
            .or_else(|| film.portrait_4k.clone())
            .or_else(|| film.fallback_any.clone())
            .unwrap_or_default();

        let l_hd = film.landscape_hd.unwrap_or_else(|| any.clone());
        let l_4k = film.landscape_4k.unwrap_or_else(|| l_hd.clone());
        let p_hd = film.portrait_hd.unwrap_or_else(|| any.clone());
        let p_4k = film.portrait_4k.unwrap_or_else(|| p_hd.clone());
        let post_l = film.poster_landscape.unwrap_or_else(|| "/artworks/plate-09.jpg".into());
        let post_p = film.poster_portrait.unwrap_or_else(|| post_l.clone());

        json.push_str(&format!(
            "{{\"slug\":\"{}\",\"number\":\"{}\",\"title\":\"{}\",\"subtitle\":\"{}\",\"duration\":\"{}\",\"room\":\"{}\",\"tint\":\"{}\",\"posterLandscape\":\"{}\",\"posterPortrait\":\"{}\",\"landscape4k\":\"{}\",\"landscapeHd\":\"{}\",\"portrait4k\":\"{}\",\"portraitHd\":\"{}\"}}",
            json_escape(&film.slug),
            json_escape(&film.number),
            json_escape(&film.title),
            json_escape(&film.subtitle),
            json_escape(&film.duration),
            json_escape(&film.room),
            json_escape(&film.tint),
            json_escape(&post_l),
            json_escape(&post_p),
            json_escape(&l_4k),
            json_escape(&l_hd),
            json_escape(&p_4k),
            json_escape(&p_hd),
        ));
    }
    json.push_str("]}");
    json
}

fn strip_variant_suffix(stem: &str) -> String {
    let lower = stem.to_ascii_lowercase();
    for suf in [
        "-poster-landscape",
        "-poster-portrait",
        "-landscape-4k",
        "-landscape-hd",
        "-portrait-4k",
        "-portrait-hd",
        "_landscape_4k",
        "_landscape_hd",
        "_portrait_4k",
        "_portrait_hd",
        "-landscape",
        "-portrait",
        "-mobile",
        "-desktop",
        "-4k",
        "-hd",
    ] {
        if lower.ends_with(suf) {
            return stem[..stem.len() - suf.len()].to_string();
        }
    }
    stem.to_string()
}

fn mime_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("js") | Some("mjs") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("json") => "application/json; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        Some("mp4") | Some("m4v") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        _ => "application/octet-stream",
    }
}

fn sanitize_rel_path(url_path: &str) -> Option<PathBuf> {
    let stripped = url_path.split('?').next().unwrap_or(url_path).trim_start_matches('/');
    let rel = if stripped.is_empty() { "index.html" } else { stripped };
    let candidate = Path::new(rel);
    let mut clean = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            _ => return None, // reject `..` traversal
        }
    }
    Some(clean)
}

fn parse_byte_range(header_val: &str, total: u64) -> Option<(u64, u64)> {
    let h = header_val.trim();
    if !h.starts_with("bytes=") || total == 0 {
        return None;
    }
    let spec = &h["bytes=".len()..];
    let first_range = spec.split(',').next()?.trim();
    let (start_s, end_s) = first_range.split_once('-')?;

    if start_s.is_empty() {
        let suffix_len: u64 = end_s.parse().ok()?;
        let clamped = suffix_len.min(total);
        Some((total - clamped, total - 1))
    } else {
        let start: u64 = start_s.parse().ok()?;
        if start >= total {
            return None;
        }
        let end = if end_s.is_empty() {
            total - 1
        } else {
            end_s.parse::<u64>().ok()?.min(total - 1)
        };
        if end < start {
            return None;
        }
        Some((start, end))
    }
}

fn handle_client(mut stream: TcpStream) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });

    let mut req_line = String::new();
    if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("/");

    let mut range_header: Option<String> = None;
    loop {
        let mut line = String::new();
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    break;
                }
                if let Some((k, v)) = trimmed.split_once(':') {
                    if k.eq_ignore_ascii_case("range") {
                        range_header = Some(v.trim().to_string());
                    }
                }
            }
        }
    }

    if method != "GET" && method != "HEAD" {
        let _ = write!(
            stream,
            "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        return;
    }

    let path_only = raw_target.split('?').next().unwrap_or("/");

    if path_only == "/api/videos" {
        let body = build_videos_api_json();
        let headers = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(headers.as_bytes());
        if method == "GET" {
            let _ = stream.write_all(body.as_bytes());
        }
        return;
    }

    let Some(rel) = sanitize_rel_path(path_only) else {
        let _ = write!(stream, "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };

    // Prefer live `public/videos/*` for hot video additions without rebuild, otherwise `dist/*`
    let resolved = if rel.starts_with("videos") {
        let live_path = Path::new("public").join(&rel);
        if live_path.is_file() {
            live_path
        } else {
            Path::new("dist").join(&rel)
        }
    } else {
        Path::new("dist").join(&rel)
    };

    if !resolved.is_file() {
        let _ = write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found"
        );
        return;
    }

    let Ok(mut file) = File::open(&resolved) else {
        let _ = write!(stream, "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        return;
    };
    let Ok(meta) = file.metadata() else {
        return;
    };
    let total_len = meta.len();
    let mime = mime_type_for(&resolved);

    let cache_ctrl = if mime.starts_with("video/") {
        "public, max-age=3600"
    } else if rel.to_string_lossy().ends_with("index.html") || rel.to_string_lossy().ends_with(".json") {
        "no-cache"
    } else {
        "public, max-age=31536000"
    };

    if let Some(rng_str) = range_header {
        let Some((start, end)) = parse_byte_range(&rng_str, total_len) else {
            let _ = write!(
                stream,
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\nConnection: close\r\n\r\n",
                total_len
            );
            return;
        };

        let chunk_len = end - start + 1;
        let headers = format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nAccept-Ranges: bytes\r\nCache-Control: {}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
            mime, chunk_len, start, end, total_len, cache_ctrl
        );
        if stream.write_all(headers.as_bytes()).is_err() || method == "HEAD" {
            return;
        }
        if file.seek(SeekFrom::Start(start)).is_ok() {
            let mut remaining = chunk_len;
            let mut buf = [0u8; 65536];
            while remaining > 0 {
                let to_read = (remaining as usize).min(buf.len());
                match file.read(&mut buf[..to_read]) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if stream.write_all(&buf[..n]).is_err() {
                            break;
                        }
                        remaining -= n as u64;
                    }
                }
            }
        }
    } else {
        let headers = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nCache-Control: {}\r\nAccess-Control-Allow-Origin: *\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
            mime, total_len, cache_ctrl
        );
        if stream.write_all(headers.as_bytes()).is_err() || method == "HEAD" {
            return;
        }
        let mut buf = [0u8; 65536];
        loop {
            match file.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if stream.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
            }
        }
    }
}

fn main() {
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:4173".to_string());
    let listener = TcpListener::bind(&addr).expect("Failed to bind galerie-server listener");
    println!("galerie-server (Rust RFC 9110 Range + Auto-Discovery API) listening on http://{}", addr);

    for stream in listener.incoming().flatten() {
        thread::spawn(move || handle_client(stream));
    }
}
