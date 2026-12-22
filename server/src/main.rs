use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default, Clone)]
struct CommentRecord {
    id: u64,
    slug: String,
    handle: String,
    identifier: String, // stored server-side for safety/moderation; never returned publicly
    text: String,
    created_at: u64,
}

#[derive(Default, Clone)]
struct SessionRecord {
    token: String,
    handle: String,
    identifier: String,
}

#[derive(Default)]
struct AppStore {
    next_comment_id: u64,
    next_seq: u64,
    sessions: HashMap<String, SessionRecord>,
    creator_tokens: HashSet<String>,
    comments: Vec<CommentRecord>,
}

const HANDLE_ADJ: &[&str] = &[
    "Quiet", "Soft", "Silver", "Amber", "Clear", "Calm", "Glass", "Bright", "Still", "Warm",
];
const HANDLE_NOUN: &[&str] = &[
    "Wave", "Lens", "Light", "Frame", "Echo", "Cloud", "Leaf", "Drift", "Spark", "Horizon",
];

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn generate_handle(seed: u64) -> String {
    let adj = HANDLE_ADJ[(seed as usize) % HANDLE_ADJ.len()];
    let noun = HANDLE_NOUN[((seed / 7) as usize) % HANDLE_NOUN.len()];
    let num = 100 + ((seed * 73 + 19) % 900);
    format!("{}-{}-{}", adj, noun, num)
}

fn server_signing_secret() -> String {
    let a = std::env::var("CREATOR_KEY").unwrap_or_else(|_| "bhraman-secret".into());
    let b = std::env::var("SUPABASE_SERVICE_ROLE_KEY").unwrap_or_default();
    format!("{}:{}", a, b)
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(s: &str) -> Option<String> {
    if s.len() % 2 != 0 {
        return None;
    }
    let mut bytes = Vec::with_capacity(s.len() / 2);
    for i in (0..s.len()).step_by(2) {
        let b = u8::from_str_radix(&s[i..i + 2], 16).ok()?;
        bytes.push(b);
    }
    String::from_utf8(bytes).ok()
}

fn sign_payload(payload: &str) -> String {
    let secret = server_signing_secret();
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for &b in secret.as_bytes().iter().chain(b"|").chain(payload.as_bytes()) {
        h1 ^= b as u64;
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_add(b as u64).rotate_left(13).wrapping_mul(0x9e3779b97f4a7c15);
    }
    format!("{:016x}{:016x}", h1, h2)
}

fn make_stateless_token(handle: &str, email: &str) -> String {
    let h_hex = hex_encode(handle.as_bytes());
    let e_hex = hex_encode(email.as_bytes());
    let body = format!("{}.{}", h_hex, e_hex);
    let sig = sign_payload(&body);
    format!("v1.{}.{}", body, sig)
}

fn verify_stateless_token(tok: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = tok.split('.').collect();
    if parts.len() != 4 || parts[0] != "v1" {
        return None;
    }
    let body = format!("{}.{}", parts[1], parts[2]);
    let expected = sign_payload(&body);
    if parts[3].len() != expected.len() {
        return None;
    }
    let mut diff = 0u8;
    for (a, b) in parts[3].bytes().zip(expected.bytes()) {
        diff |= a ^ b;
    }
    if diff != 0 {
        return None;
    }
    let handle = hex_decode(parts[1])?;
    let email = hex_decode(parts[2])?;
    Some((handle, email))
}

fn resolve_session(st: &mut AppStore, tok: &str) -> Option<SessionRecord> {
    if let Some(sess) = st.sessions.get(tok) {
        return Some(sess.clone());
    }
    let (handle, identifier) = verify_stateless_token(tok)?;
    let sess = SessionRecord {
        token: tok.to_string(),
        handle,
        identifier,
    };
    st.sessions.insert(tok.to_string(), sess.clone());
    Some(sess)
}

fn generate_token(seed: u64) -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("gn_{:x}_{:x}", t, seed.wrapping_mul(0x9e3779b97f4a7c15))
}

fn query_param(raw_target: &str, name: &str) -> Option<String> {
    let (_, query) = raw_target.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == name {
                return Some(url_decode(v));
            }
        }
    }
    None
}

fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Ok(s_hex), Ok(b)) = (
                std::str::from_utf8(&bytes[i + 1..i + 3]),
                u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or(""), 16),
            ) {
                let _ = s_hex;
                out.push(b);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn store_path() -> PathBuf {
    PathBuf::from("data/store.tsv")
}

fn escape_tsv(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape_tsv(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn load_store() -> AppStore {
    let mut store = AppStore {
        next_comment_id: 1,
        next_seq: 1,
        ..Default::default()
    };
    let Ok(text) = fs::read_to_string(store_path()) else {
        return store;
    };
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        match cols.first().copied() {
            Some("S") if cols.len() >= 4 => {
                let token = unescape_tsv(cols[1]);
                let handle = unescape_tsv(cols[2]);
                let identifier = unescape_tsv(cols[3]);
                store.sessions.insert(
                    token.clone(),
                    SessionRecord {
                        token,
                        handle,
                        identifier,
                    },
                );
                store.next_seq += 1;
            }
            Some("K") if cols.len() >= 2 => {
                store.creator_tokens.insert(unescape_tsv(cols[1]));
            }
            Some("C") if cols.len() >= 7 => {
                let id = cols[1].parse::<u64>().unwrap_or(store.next_comment_id);
                if id >= store.next_comment_id {
                    store.next_comment_id = id + 1;
                }
                store.comments.push(CommentRecord {
                    id,
                    slug: unescape_tsv(cols[2]),
                    handle: unescape_tsv(cols[3]),
                    identifier: unescape_tsv(cols[4]),
                    text: unescape_tsv(cols[5]),
                    created_at: cols[6].parse::<u64>().unwrap_or(0),
                });
            }
            _ => {}
        }
    }
    store
}

fn save_store(store: &AppStore) {
    let p = store_path();
    if let Some(parent) = p.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut buf = String::new();
    for s in store.sessions.values() {
        buf.push_str(&format!(
            "S\t{}\t{}\t{}\n",
            escape_tsv(&s.token),
            escape_tsv(&s.handle),
            escape_tsv(&s.identifier)
        ));
    }
    for tok in &store.creator_tokens {
        buf.push_str(&format!("K\t{}\n", escape_tsv(tok)));
    }
    for c in &store.comments {
        buf.push_str(&format!(
            "C\t{}\t{}\t{}\t{}\t{}\t{}\n",
            c.id,
            escape_tsv(&c.slug),
            escape_tsv(&c.handle),
            escape_tsv(&c.identifier),
            escape_tsv(&c.text),
            c.created_at
        ));
    }
    let _ = fs::write(p, buf);
}

fn creator_secret() -> String {
    std::env::var("CREATOR_KEY").unwrap_or_else(|_| "divya-creator".to_string())
}

fn safe_upload_filename(raw: &str) -> Option<String> {
    let base = Path::new(raw).file_name()?.to_str()?;
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() || cleaned.starts_with('.') {
        None
    } else {
        Some(cleaned)
    }
}

fn extract_json_num(obj: &str, key: &str) -> Option<u64> {
    let needle = format!("\"{}\"", key);
    let key_pos = obj.find(&needle)?;
    let after_key = &obj[key_pos + needle.len()..];
    let colon_pos = after_key.find(':')?;
    let rest = after_key[colon_pos + 1..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

fn write_manifest_file(items: &[DiscoveredFilm]) {
    let _ = fs::create_dir_all("public/videos");
    let mut out = String::from("{\n  \"videos\": [\n");
    for (idx, f) in items.iter().enumerate() {
        if idx > 0 {
            out.push_str(",\n");
        }
        let num = if f.number.is_empty() {
            format!("{:02}", idx + 1)
        } else {
            f.number.clone()
        };
        let l4k = f.landscape_4k.clone().or_else(|| f.landscape_hd.clone()).unwrap_or_default();
        let lhd = f.landscape_hd.clone().unwrap_or_else(|| l4k.clone());
        let p4k = f.portrait_4k.clone().unwrap_or_else(|| l4k.clone());
        let phd = f.portrait_hd.clone().unwrap_or_else(|| lhd.clone());
        let pl = f.poster_landscape.clone().unwrap_or_else(|| "/artworks/vlog-01.jpg".into());
        let pp = f.poster_portrait.clone().unwrap_or_else(|| pl.clone());
        let pub_at = if f.published_at.is_empty() {
            format_system_time(SystemTime::now())
        } else {
            f.published_at.clone()
        };
        out.push_str(&format!(
            "    {{\n      \"slug\": \"{}\",\n      \"number\": \"{}\",\n      \"title\": \"{}\",\n      \"subtitle\": \"{}\",\n      \"duration\": \"{}\",\n      \"publishedAt\": \"{}\",\n      \"room\": \"{}\",\n      \"tint\": \"{}\",\n      \"posterLandscape\": \"{}\",\n      \"posterPortrait\": \"{}\",\n      \"landscape4k\": \"{}\",\n      \"landscapeHd\": \"{}\",\n      \"portrait4k\": \"{}\",\n      \"portraitHd\": \"{}\"\n    }}",
            json_escape(&f.slug),
            json_escape(&num),
            json_escape(&f.title),
            json_escape(&f.subtitle),
            json_escape(&f.duration),
            json_escape(&pub_at),
            json_escape(&f.room),
            json_escape(&f.tint),
            json_escape(&pl),
            json_escape(&pp),
            json_escape(&l4k),
            json_escape(&lhd),
            json_escape(&p4k),
            json_escape(&phd),
        ));
    }
    out.push_str("\n  ]\n}\n");
    let _ = fs::write("public/videos/manifest.json", &out);
    if Path::new("dist/videos").is_dir() {
        let _ = fs::write("dist/videos/manifest.json", &out);
    }
}

fn write_json(stream: &mut TcpStream, status: &str, body: &str) {
    let headers = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Creator-Token\r\nAccess-Control-Allow-Methods: GET, POST, HEAD, OPTIONS\r\nConnection: close\r\n\r\n",
        status,
        body.len()
    );
    let _ = stream.write_all(headers.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}

#[derive(Default, Clone)]
struct DiscoveredFilm {
    slug: String,
    number: String,
    title: String,
    subtitle: String,
    duration: String,
    room: String,
    published_at: String,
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
                published_at: extract_json_str(obj_str, "publishedAt").unwrap_or_default(),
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
    for (slug, m) in &meta_map {
        if m.landscape_4k.is_some() || m.landscape_hd.is_some() || m.portrait_4k.is_some() || m.portrait_hd.is_some() {
            films.insert(slug.clone(), m.clone());
        }
    }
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

            if entry_film.published_at.is_empty() {
                if let Ok(meta) = p.metadata() {
                    if let Ok(mod_time) = meta.modified() {
                        entry_film.published_at = format_system_time(mod_time);
                    }
                }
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
        let pub_at = if film.published_at.is_empty() {
            "22 DEC 2026".to_string()
        } else {
            film.published_at
        };

        json.push_str(&format!(
            "{{\"slug\":\"{}\",\"number\":\"{}\",\"title\":\"{}\",\"subtitle\":\"{}\",\"duration\":\"{}\",\"room\":\"{}\",\"publishedAt\":\"{}\",\"tint\":\"{}\",\"posterLandscape\":\"{}\",\"posterPortrait\":\"{}\",\"landscape4k\":\"{}\",\"landscapeHd\":\"{}\",\"portrait4k\":\"{}\",\"portraitHd\":\"{}\"}}",
            json_escape(&film.slug),
            json_escape(&film.number),
            json_escape(&film.title),
            json_escape(&film.subtitle),
            json_escape(&film.duration),
            json_escape(&film.room),
            json_escape(&pub_at),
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

fn format_system_time(st: SystemTime) -> String {
    let secs = st
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let tod = secs.rem_euclid(86_400);
    let hour = tod / 3600;
    let min = (tod % 3600) / 60;

    // Howard Hinnant civil-from-days algorithm
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    const MONTHS: [&str; 12] = [
        "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
    ];
    let mon = MONTHS[((m - 1).clamp(0, 11)) as usize];
    format!("{:02} {} {} · {:02}:{:02}", d, mon, year, hour, min)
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

fn handle_client(mut stream: TcpStream, store: Arc<Mutex<AppStore>>) {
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
    let mut auth_header: Option<String> = None;
    let mut creator_header: Option<String> = None;
    let mut raw_content_len: u64 = 0;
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
                    } else if k.eq_ignore_ascii_case("authorization") {
                        auth_header = Some(v.trim().to_string());
                    } else if k.eq_ignore_ascii_case("x-creator-token") {
                        creator_header = Some(v.trim().to_string());
                    } else if k.eq_ignore_ascii_case("content-length") {
                        raw_content_len = v.trim().parse::<u64>().unwrap_or(0);
                    }
                }
            }
        }
    }

    if method == "OPTIONS" {
        let _ = write!(
            stream,
            "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Content-Type, Authorization, X-Creator-Token\r\nAccess-Control-Allow-Methods: GET, POST, HEAD, OPTIONS\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        return;
    }

    if method != "GET" && method != "HEAD" && method != "POST" {
        let _ = write!(
            stream,
            "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        return;
    }

    let path_only = raw_target.split('?').next().unwrap_or("/");
    let bearer_token = auth_header
        .as_deref()
        .and_then(|h| h.strip_prefix("Bearer ").or_else(|| h.strip_prefix("bearer ")))
        .map(|s| s.trim().to_string());
    let creator_token = creator_header.or_else(|| bearer_token.clone());

    // Stream large media files (up to multi-GB 4K vlogs) directly to disk in 64 KB chunks
    if path_only == "/api/creator/upload-file" && method == "POST" {
        let authorized = creator_token
            .as_deref()
            .and_then(|t| store.lock().ok().map(|st| st.creator_tokens.contains(t)))
            .unwrap_or(false);
        if !authorized {
            write_json(&mut stream, "401 Unauthorized", "{\"error\":\"Creator authentication required.\"}");
            return;
        }
        let raw_name = query_param(raw_target, "name").unwrap_or_else(|| "upload.mp4".into());
        let Some(safe_name) = safe_upload_filename(&raw_name) else {
            write_json(&mut stream, "400 Bad Request", "{\"error\":\"Invalid filename.\"}");
            return;
        };
        let _ = fs::create_dir_all("public/videos");
        let dest = Path::new("public/videos").join(&safe_name);
        let Ok(mut out_file) = File::create(&dest) else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Unable to create file.\"}");
            return;
        };
        let mut remaining = raw_content_len;
        let mut buf = [0u8; 65_536];
        while remaining > 0 {
            let want = (remaining as usize).min(buf.len());
            match reader.read(&mut buf[..want]) {
                Ok(0) => break,
                Ok(n) => {
                    if out_file.write_all(&buf[..n]).is_err() {
                        write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Disk write failed.\"}");
                        return;
                    }
                    remaining -= n as u64;
                }
                Err(_) => break,
            }
        }
        let url = format!("/videos/{}", safe_name);
        let resp = format!("{{\"ok\":true,\"url\":\"{}\",\"bytes\":{}}}", json_escape(&url), raw_content_len - remaining);
        write_json(&mut stream, "201 Created", &resp);
        return;
    }

    let content_len = raw_content_len.min(32_768) as usize;
    let mut body_buf = vec![0u8; content_len];
    if content_len > 0 {
        let _ = reader.read_exact(&mut body_buf);
    }
    let body_str = String::from_utf8_lossy(&body_buf).to_string();

    if path_only == "/api/config" && method == "GET" {
        let sb_url = std::env::var("SUPABASE_URL").unwrap_or_default();
        let sb_anon = std::env::var("SUPABASE_ANON_KEY").unwrap_or_default();
        let resp = format!(
            "{{\"supabaseUrl\":\"{}\",\"supabaseAnonKey\":\"{}\"}}",
            json_escape(&sb_url),
            json_escape(&sb_anon)
        );
        write_json(&mut stream, "200 OK", &resp);
        return;
    }

    if path_only == "/api/auth/supabase" && method == "POST" {
        let sb_tok = bearer_token
            .clone()
            .or_else(|| extract_json_str(&body_str, "accessToken"))
            .unwrap_or_default();
        let Some((_uid, email)) = verify_supabase_access_token(&sb_tok) else {
            write_json(
                &mut stream,
                "401 Unauthorized",
                "{\"error\":\"Could not verify Supabase session.\"}",
            );
            return;
        };
        let Ok(mut st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        // Reuse existing anonymous handle if this verified email signed in before
        let existing_handle = st
            .sessions
            .values()
            .find(|s| s.identifier.eq_ignore_ascii_case(&email))
            .map(|s| s.handle.clone());
        st.next_seq += 1;
        let seed = st.next_seq.wrapping_add(now_epoch_secs());
        let handle = existing_handle.unwrap_or_else(|| generate_handle(seed));
        let token = make_stateless_token(&handle, &email);
        let comment_count = st
            .comments
            .iter()
            .filter(|c| c.handle == handle || c.identifier.eq_ignore_ascii_case(&email))
            .count();
        st.sessions.insert(
            token.clone(),
            SessionRecord {
                token: token.clone(),
                handle: handle.clone(),
                identifier: email.clone(),
            },
        );
        save_store(&st);
        let resp = format!(
            "{{\"token\":\"{}\",\"handle\":\"{}\",\"email\":\"{}\",\"commentCount\":{}}}",
            json_escape(&token),
            json_escape(&handle),
            json_escape(&email),
            comment_count
        );
        write_json(&mut stream, "200 OK", &resp);
        return;
    }

    if path_only == "/api/auth/login" && method == "POST" {
        let identifier = extract_json_str(&body_str, "identifier")
            .unwrap_or_default()
            .trim()
            .to_string();
        if identifier.len() < 3 {
            write_json(
                &mut stream,
                "400 Bad Request",
                "{\"error\":\"Please enter a valid email address or phone number.\"}",
            );
            return;
        }
        let Ok(mut st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        st.next_seq += 1;
        let seed = st.next_seq.wrapping_add(now_epoch_secs());
        let handle = generate_handle(seed);
        let token = make_stateless_token(&handle, &identifier);
        st.sessions.insert(
            token.clone(),
            SessionRecord {
                token: token.clone(),
                handle: handle.clone(),
                identifier,
            },
        );
        save_store(&st);
        let resp = format!(
            "{{\"token\":\"{}\",\"handle\":\"{}\"}}",
            json_escape(&token),
            json_escape(&handle)
        );
        write_json(&mut stream, "200 OK", &resp);
        return;
    }

    if path_only == "/api/auth/logout" && method == "POST" {
        if let Some(tok) = bearer_token {
            if let Ok(mut st) = store.lock() {
                st.sessions.remove(&tok);
                save_store(&st);
            }
        }
        write_json(&mut stream, "200 OK", "{\"ok\":true}");
        return;
    }

    if path_only == "/api/auth/me" && method == "GET" {
        let Some(tok) = bearer_token else {
            write_json(&mut stream, "401 Unauthorized", "{\"authenticated\":false}");
            return;
        };
        let Ok(mut st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        if let Some(sess) = resolve_session(&mut st, &tok) {
            let comment_count = st
                .comments
                .iter()
                .filter(|c| c.handle == sess.handle || c.identifier.eq_ignore_ascii_case(&sess.identifier))
                .count();
            let resp = format!(
                "{{\"authenticated\":true,\"handle\":\"{}\",\"email\":\"{}\",\"commentCount\":{}}}",
                json_escape(&sess.handle),
                json_escape(&sess.identifier),
                comment_count
            );
            write_json(&mut stream, "200 OK", &resp);
        } else {
            write_json(&mut stream, "401 Unauthorized", "{\"authenticated\":false}");
        }
        return;
    }

    if path_only == "/api/comments" && method == "GET" {
        let slug_filter = query_param(raw_target, "slug").unwrap_or_default();
        let Ok(st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        let mut json = String::from("{\"comments\":[");
        let mut first = true;
        for c in st.comments.iter().rev() {
            if !slug_filter.is_empty() && c.slug != slug_filter {
                continue;
            }
            if !first {
                json.push(',');
            }
            first = false;
            json.push_str(&format!(
                "{{\"id\":{},\"slug\":\"{}\",\"handle\":\"{}\",\"text\":\"{}\",\"createdAt\":{}}}",
                c.id,
                json_escape(&c.slug),
                json_escape(&c.handle),
                json_escape(&c.text),
                c.created_at
            ));
        }
        json.push_str("]}");
        write_json(&mut stream, "200 OK", &json);
        return;
    }

    if path_only == "/api/comments" && method == "POST" {
        let Some(tok) = bearer_token else {
            write_json(
                &mut stream,
                "401 Unauthorized",
                "{\"error\":\"Please sign in to post a comment.\"}",
            );
            return;
        };
        let slug = extract_json_str(&body_str, "slug")
            .unwrap_or_default()
            .trim()
            .to_string();
        let text = extract_json_str(&body_str, "text")
            .unwrap_or_default()
            .trim()
            .to_string();
        if slug.is_empty() || text.is_empty() {
            write_json(
                &mut stream,
                "400 Bad Request",
                "{\"error\":\"Comment text cannot be empty.\"}",
            );
            return;
        }
        let clipped: String = text.chars().take(500).collect();
        let Ok(mut st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        let Some(sess) = resolve_session(&mut st, &tok) else {
            write_json(
                &mut stream,
                "401 Unauthorized",
                "{\"error\":\"Session expired. Please sign in again.\"}",
            );
            return;
        };
        let id = st.next_comment_id;
        st.next_comment_id += 1;
        let created_at = now_epoch_secs();
        st.comments.push(CommentRecord {
            id,
            slug: slug.clone(),
            handle: sess.handle.clone(),
            identifier: sess.identifier,
            text: clipped.clone(),
            created_at,
        });
        save_store(&st);
        let resp = format!(
            "{{\"comment\":{{\"id\":{},\"slug\":\"{}\",\"handle\":\"{}\",\"text\":\"{}\",\"createdAt\":{}}}}}",
            id,
            json_escape(&slug),
            json_escape(&sess.handle),
            json_escape(&clipped),
            created_at
        );
        write_json(&mut stream, "201 Created", &resp);
        return;
    }

    if path_only == "/api/creator/login" && method == "POST" {
        let pass = extract_json_str(&body_str, "password").unwrap_or_default();
        if pass != creator_secret() {
            write_json(&mut stream, "401 Unauthorized", "{\"error\":\"Invalid creator key.\"}");
            return;
        }
        let Ok(mut st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        st.next_seq += 1;
        let tok = format!("cr_{}", generate_token(st.next_seq));
        st.creator_tokens.insert(tok.clone());
        save_store(&st);
        write_json(&mut stream, "200 OK", &format!("{{\"token\":\"{}\"}}", json_escape(&tok)));
        return;
    }

    if path_only == "/api/creator/logout" && method == "POST" {
        if let Some(tok) = creator_token {
            if let Ok(mut st) = store.lock() {
                st.creator_tokens.remove(&tok);
                save_store(&st);
            }
        }
        write_json(&mut stream, "200 OK", "{\"ok\":true}");
        return;
    }

    if path_only == "/api/creator/overview" && method == "GET" {
        let authorized = creator_token
            .as_deref()
            .and_then(|t| store.lock().ok().map(|st| st.creator_tokens.contains(t)))
            .unwrap_or(false);
        if !authorized {
            write_json(&mut stream, "401 Unauthorized", "{\"error\":\"Creator authentication required.\"}");
            return;
        }
        let videos_json = build_videos_api_json();
        let Ok(st) = store.lock() else {
            write_json(&mut stream, "500 Internal Server Error", "{\"error\":\"Store lock error\"}");
            return;
        };
        let mut comments_json = String::from("[");
        for (idx, c) in st.comments.iter().rev().enumerate() {
            if idx > 0 {
                comments_json.push(',');
            }
            comments_json.push_str(&format!(
                "{{\"id\":{},\"slug\":\"{}\",\"handle\":\"{}\",\"identifier\":\"{}\",\"text\":\"{}\",\"createdAt\":{}}}",
                c.id,
                json_escape(&c.slug),
                json_escape(&c.handle),
                json_escape(&c.identifier),
                json_escape(&c.text),
                c.created_at
            ));
        }
        comments_json.push(']');

        let mut sessions_json = String::from("[");
        for (idx, s) in st.sessions.values().enumerate() {
            if idx > 0 {
                sessions_json.push(',');
            }
            sessions_json.push_str(&format!(
                "{{\"handle\":\"{}\",\"identifier\":\"{}\"}}",
                json_escape(&s.handle),
                json_escape(&s.identifier)
            ));
        }
        sessions_json.push(']');

        let body = format!(
            "{{\"videosData\":{},\"comments\":{},\"sessions\":{}}}",
            videos_json, comments_json, sessions_json
        );
        write_json(&mut stream, "200 OK", &body);
        return;
    }

    if path_only == "/api/creator/videos" && method == "POST" {
        let authorized = creator_token
            .as_deref()
            .and_then(|t| store.lock().ok().map(|st| st.creator_tokens.contains(t)))
            .unwrap_or(false);
        if !authorized {
            write_json(&mut stream, "401 Unauthorized", "{\"error\":\"Creator authentication required.\"}");
            return;
        }
        let title = extract_json_str(&body_str, "title").unwrap_or_default().trim().to_string();
        if title.is_empty() {
            write_json(&mut stream, "400 Bad Request", "{\"error\":\"Title is required.\"}");
            return;
        }
        let raw_slug = extract_json_str(&body_str, "slug").unwrap_or_default().trim().to_string();
        let slug = if raw_slug.is_empty() {
            title
                .to_ascii_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_string()
        } else {
            raw_slug
        };
        let subtitle = extract_json_str(&body_str, "subtitle").unwrap_or_default();
        let duration = extract_json_str(&body_str, "duration").unwrap_or_else(|| "05:00".into());
        let published_at = extract_json_str(&body_str, "publishedAt")
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| format_system_time(SystemTime::now()));
        let l4k = extract_json_str(&body_str, "landscape4k").filter(|s| !s.trim().is_empty());
        let lhd = extract_json_str(&body_str, "landscapeHd").filter(|s| !s.trim().is_empty()).or_else(|| l4k.clone());
        let p4k = extract_json_str(&body_str, "portrait4k").filter(|s| !s.trim().is_empty()).or_else(|| l4k.clone());
        let phd = extract_json_str(&body_str, "portraitHd").filter(|s| !s.trim().is_empty()).or_else(|| lhd.clone());
        let poster = extract_json_str(&body_str, "posterLandscape").filter(|s| !s.trim().is_empty());

        let mut map = parse_manifest_metadata(Path::new("public/videos/manifest.json"));
        let next_num = format!("{:02}", map.len() + 1);
        let entry = DiscoveredFilm {
            slug: slug.clone(),
            number: map.get(&slug).map(|e| e.number.clone()).filter(|n| !n.is_empty()).unwrap_or(next_num),
            title,
            subtitle,
            duration,
            room: "Personal Vlog".into(),
            published_at,
            tint: "#F59029".into(),
            poster_landscape: poster.clone(),
            poster_portrait: poster,
            landscape_4k: l4k,
            landscape_hd: lhd,
            portrait_4k: p4k,
            portrait_hd: phd,
            fallback_any: None,
        };
        map.insert(slug, entry);
        let mut items: Vec<DiscoveredFilm> = map.into_values().collect();
        items.sort_by(|a, b| a.number.cmp(&b.number).then_with(|| a.slug.cmp(&b.slug)));
        write_manifest_file(&items);
        write_json(&mut stream, "200 OK", "{\"ok\":true}");
        return;
    }

    if path_only == "/api/creator/videos/delete" && method == "POST" {
        let authorized = creator_token
            .as_deref()
            .and_then(|t| store.lock().ok().map(|st| st.creator_tokens.contains(t)))
            .unwrap_or(false);
        if !authorized {
            write_json(&mut stream, "401 Unauthorized", "{\"error\":\"Creator authentication required.\"}");
            return;
        }
        let slug = extract_json_str(&body_str, "slug").unwrap_or_default();
        let mut map = parse_manifest_metadata(Path::new("public/videos/manifest.json"));
        map.remove(&slug);
        let mut items: Vec<DiscoveredFilm> = map.into_values().collect();
        items.sort_by(|a, b| a.number.cmp(&b.number).then_with(|| a.slug.cmp(&b.slug)));
        write_manifest_file(&items);
        write_json(&mut stream, "200 OK", "{\"ok\":true}");
        return;
    }

    if path_only == "/api/creator/comments/delete" && method == "POST" {
        let authorized = creator_token
            .as_deref()
            .and_then(|t| store.lock().ok().map(|st| st.creator_tokens.contains(t)))
            .unwrap_or(false);
        if !authorized {
            write_json(&mut stream, "401 Unauthorized", "{\"error\":\"Creator authentication required.\"}");
            return;
        }
        let target_id = extract_json_num(&body_str, "id").unwrap_or(0);
        if let Ok(mut st) = store.lock() {
            st.comments.retain(|c| c.id != target_id);
            save_store(&st);
        }
        write_json(&mut stream, "200 OK", "{\"ok\":true}");
        return;
    }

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

    // Prefer live `public/dashboard.html` and `public/videos/*` without rebuild, otherwise `dist/*`
    let resolved = if path_only == "/dashboard" || path_only == "/dashboard/" {
        let live_dash = Path::new("public/dashboard.html");
        if live_dash.is_file() {
            live_dash.to_path_buf()
        } else {
            Path::new("dist/dashboard.html").to_path_buf()
        }
    } else if rel.starts_with("videos") {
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

    let rel_str = rel.to_string_lossy();
    let cache_ctrl = if mime.starts_with("video/") {
        "public, max-age=3600"
    } else if rel_str.ends_with(".html")
        || rel_str.ends_with(".js")
        || rel_str.ends_with(".css")
        || rel_str.ends_with(".wasm")
        || rel_str.ends_with(".json")
    {
        "no-store, no-cache, must-revalidate"
    } else {
        "no-cache, must-revalidate"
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

fn load_dotenv() {
    let Ok(text) = fs::read_to_string(".env") else {
        return;
    };
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = trimmed.split_once('=') {
            let key = k.trim();
            let val = v.trim().trim_matches('"').trim_matches('\'');
            if !key.is_empty() && std::env::var(key).is_err() {
                std::env::set_var(key, val);
            }
        }
    }
}

fn verify_supabase_access_token(access_token: &str) -> Option<(String, String)> {
    let sb_url = std::env::var("SUPABASE_URL").ok()?;
    let sb_key = std::env::var("SUPABASE_ANON_KEY").ok()?;
    let sb_url = sb_url.trim_end_matches('/');
    if sb_url.is_empty() || sb_key.is_empty() || access_token.is_empty() {
        return None;
    }
    let user_url = format!("{}/auth/v1/user", sb_url);
    let output = Command::new("curl")
        .args([
            "-sS",
            "-m",
            "8",
            "-H",
            &format!("apikey: {}", sb_key),
            "-H",
            &format!("Authorization: Bearer {}", access_token),
            &user_url,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let body = String::from_utf8_lossy(&output.stdout);
    let uid = extract_json_str(&body, "id")?;
    let email = extract_json_str(&body, "email").unwrap_or_else(|| uid.clone());
    Some((uid, email))
}

fn main() {
    load_dotenv();
    let addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| {
        std::env::var("PORT")
            .map(|p| format!("0.0.0.0:{}", p))
            .unwrap_or_else(|_| "0.0.0.0:4173".to_string())
    });
    let listener = TcpListener::bind(&addr).expect("Failed to bind galerie-server listener");
    let store = Arc::new(Mutex::new(load_store()));
    println!("galerie-server (Rust RFC 9110 Range + Auto-Discovery + Auth/Comments API) listening on http://{}", addr);

    for stream in listener.incoming().flatten() {
        let store_clone = Arc::clone(&store);
        thread::spawn(move || handle_client(stream, store_clone));
    }
}
