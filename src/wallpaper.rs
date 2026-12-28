// Обои рабочего стола: поиск текущей картинки, извлечение тона,
// кэш, фоновая проверка изменений и выбор картинки для ручной палитры.

use crate::model::Tone;
use eframe::egui::ColorImage;
use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct ImageSnap {
    pub path: PathBuf,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub tone: Tone,
    pub thumb: Option<ColorImage>,
    /// Размытый и затемнённый фон приложения из этой же картинки.
    pub backdrop: Option<ColorImage>,
    pub key: String,
}

impl ImageSnap {
    /// Снимок из кэша: тон, превью и размытый фон готовы сразу, без декодирования обоев.
    fn from_cache(c: CacheEntry) -> Self {
        ImageSnap {
            path: PathBuf::from(&c.path),
            name: c.name,
            width: c.width,
            height: c.height,
            tone: c.tone,
            thumb: read_raw_cache("thumb"),
            backdrop: read_raw_cache("backdrop"),
            key: c.key,
        }
    }
}

#[derive(Debug)]
pub enum WallpaperMsg {
    Found(ImageSnap),
    NotFound,
    Error(PathBuf, String),
}

#[derive(Serialize, Deserialize)]
struct CacheEntry {
    key: String,
    path: String,
    name: String,
    width: u32,
    height: u32,
    tone: Tone,
}

/* ---------- Тон из пикселей ---------- */

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d.abs() < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let mut h = if (max - r).abs() < 1e-6 {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    h /= 6.0;
    (h * 360.0, s.clamp(0.0, 1.0), l)
}

fn srgb_to_linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn circular_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b).abs() % 360.0;
    if d > 180.0 {
        d = 360.0 - d;
    }
    d
}

const NEUTRAL_TONE: Tone = Tone {
    base_hue: 225.0,
    base_sat: 0.06,
    accent_hue: 225.0,
    accent_sat: 0.10,
    is_dark: false,
    mean_luma: 0.5,
};

/// Вытащить тон из пикселей: оттенок фона — по всем заметным цветам,
/// акцент — по самому выразительному цветовому кластеру.
pub fn tone_from_rgb(pixels: &[[u8; 3]]) -> Tone {
    if pixels.is_empty() {
        return NEUTRAL_TONE;
    }
    let n = pixels.len() as f32;
    let mut luma_sum = 0.0_f32;

    // 1. Оттенок и насыщенность для подкраски поверхностей.
    let (mut bx, mut by, mut bw, mut bsat) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for p in pixels {
        let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        luma_sum += 0.2126 * srgb_to_linear(r) + 0.7152 * srgb_to_linear(g) + 0.0722 * srgb_to_linear(b);
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if s > 0.06 && l > 0.03 && l < 0.97 {
            let w = s.powf(0.7) * (0.35 + (1.0 - (l - 0.5).abs() * 1.5).max(0.0));
            let rad = h.to_radians();
            bx += rad.cos() * w;
            by += rad.sin() * w;
            bw += w;
            bsat += s * w;
        }
    }
    let mean_luma = luma_sum / n;
    let is_dark = mean_luma < 0.30;

    if bw < n * 0.012 {
        // Почти чёрно-белые обои: спокойный графитовый тон.
        return Tone { is_dark, mean_luma, ..NEUTRAL_TONE };
    }
    let base_hue = (by.atan2(bx).to_degrees() + 360.0) % 360.0;
    let base_sat = ((bsat / bw) * 0.92 + 0.04).clamp(0.05, 0.62);

    // 2. Акцент: 36 корзин по 10°, взвешиваем насыщенность и «сочность» светлоты.
    const BUCKETS: usize = 36;
    let mut buckets = [0.0_f32; BUCKETS];
    let mut vivid_total = 0.0_f32;
    for p in pixels {
        let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if s < 0.16 || l < 0.06 || l > 0.94 {
            continue;
        }
        let chroma_weight = (s - 0.16) / 0.84;
        let w = chroma_weight.powf(1.35) * (0.35 + 0.65 * (1.0 - (l - 0.5).abs() * 1.7).max(0.0));
        buckets[((h / 10.0).floor() as usize) % BUCKETS] += w;
        vivid_total += w;
    }
    if vivid_total < n * 0.012 {
        return Tone {
            base_hue,
            base_sat,
            accent_hue: base_hue,
            accent_sat: (base_sat * 0.55).clamp(0.10, 0.28),
            is_dark,
            mean_luma,
        };
    }
    let mut best = 0usize;
    let mut best_score = -1.0_f32;
    for i in 0..BUCKETS {
        let score = buckets[i] + 0.55 * (buckets[(i + BUCKETS - 1) % BUCKETS] + buckets[(i + 1) % BUCKETS]);
        if score > best_score {
            best_score = score;
            best = i;
        }
    }
    let center = (best as f32 + 0.5) * 10.0;

    // 3. Уточняем оттенок и насыщенность вокруг победившего кластера.
    let (mut ax, mut ay, mut aw, mut asat) = (0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32);
    for p in pixels {
        let (r, g, b) = (p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0);
        let (h, s, l) = rgb_to_hsl(r, g, b);
        if s < 0.16 || l < 0.06 || l > 0.94 || circular_diff(h, center) > 26.0 {
            continue;
        }
        let chroma_weight = (s - 0.16) / 0.84;
        let w = chroma_weight.powf(1.35) * (0.4 + 0.6 * (1.0 - (l - 0.5).abs() * 1.5).max(0.0));
        let rad = h.to_radians();
        ax += rad.cos() * w;
        ay += rad.sin() * w;
        aw += w;
        asat += s * w;
    }
    let (accent_hue, avg_s) = if aw > 1e-6 {
        (((ay.atan2(ax).to_degrees() + 360.0) % 360.0), asat / aw)
    } else {
        (center, (base_sat * 1.2).clamp(0.3, 0.8))
    };
    let accent_sat = (avg_s * 1.18 + 0.08).clamp(0.34, 0.84);

    Tone { base_hue, base_sat, accent_hue, accent_sat, is_dark, mean_luma }
}

/* ---------- Чтение файла ---------- */

fn ffmpeg_frame_png(path: &Path) -> Option<Vec<u8>> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "pipe:1"])
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if out.status.success() && !out.stdout.is_empty() {
        Some(out.stdout)
    } else {
        None
    }
}

fn decode_image(path: &Path) -> Result<image::DynamicImage, String> {
    let guessed = image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode();
    if let Ok(img) = guessed {
        return Ok(img);
    }
    // JXL, HEIC, видео-обои и прочие форматы — через ffmpeg.
    if let Some(png) = ffmpeg_frame_png(path) {
        if let Ok(img) = image::load_from_memory(&png) {
            return Ok(img);
        }
    }
    Err("формат не поддерживается".to_string())
}

/// Мягкое размытое свечение из картинки: тёмная основа + размытый цвет с виньеткой.
fn make_backdrop(img: &image::DynamicImage) -> ColorImage {
    let small = img.thumbnail(96, 96).to_rgb8();
    let blurred = image::imageops::blur(&small, 9.0);
    let (w, h) = blurred.dimensions();
    let out_w = 160u32.min(w.max(1));
    let out_h = ((out_w as f32 * h as f32 / w.max(1) as f32).round() as u32).max(1);
    let resized = image::imageops::resize(&blurred, out_w, out_h, FilterType::Triangle);
    let mut out: Vec<u8> = Vec::with_capacity((out_w * out_h * 4) as usize);
    let cx = (out_w as f32 - 1.0) / 2.0;
    let cy = (out_h as f32 - 1.0) / 2.0;
    let inv = 1.0 / cx.hypot(cy).max(1.0);
    for (x, y, p) in resized.enumerate_pixels() {
        let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() * inv;
        let v = (1.0 - 0.74 * d * d).clamp(0.0, 1.0);
        let base = [11.0_f32, 10.0, 9.0];
        let k = 0.27 * v;
        out.push((base[0] + p[0] as f32 * k).clamp(0.0, 255.0) as u8);
        out.push((base[1] + p[1] as f32 * k).clamp(0.0, 255.0) as u8);
        out.push((base[2] + p[2] as f32 * k).clamp(0.0, 255.0) as u8);
        out.push(255);
    }
    ColorImage::from_rgba_unmultiplied([out_w as usize, out_h as usize], &out)
}

fn color_image_from(img: image::DynamicImage, max_w: u32) -> ColorImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return ColorImage::from_rgba_unmultiplied([1, 1], &[0, 0, 0, 0]);
    }
    let scale = (max_w as f32 / w as f32).min(1.0);
    if scale < 1.0 {
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        let small = image::imageops::resize(&rgba, nw, nh, FilterType::Triangle);
        ColorImage::from_rgba_unmultiplied([nw as usize, nh as usize], small.as_raw())
    } else {
        ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw())
    }
}

fn file_key(path: &Path) -> String {
    let meta = fs::metadata(path).ok();
    let len = meta.as_ref().map(|m| m.len()).unwrap_or(0);
    let mtime = meta
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}|{}|{}", path.display(), len, mtime)
}

/// Полный анализ картинки: размеры, тон и уменьшенное превью.
pub fn analyze_file(path: &Path, max_preview_w: u32) -> Result<ImageSnap, String> {
    if !path.is_file() {
        return Err("файл не найден".to_string());
    }
    let img = decode_image(path)?;
    let (width, height) = (img.width(), img.height());
    let small = img.thumbnail(96, 96).to_rgb8();
    let pixels: Vec<[u8; 3]> = small.pixels().map(|p| [p[0], p[1], p[2]]).collect();
    let tone = tone_from_rgb(&pixels);
    let backdrop = make_backdrop(&img);
    let thumb = color_image_from(img, max_preview_w);
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string());
    Ok(ImageSnap { path: path.to_path_buf(), name, width, height, tone, thumb: Some(thumb), backdrop: Some(backdrop), key: file_key(path) })
}

/* ---------- Кэш ---------- */

fn cache_dir() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(|| std::env::temp_dir()).join("ton")
}

fn cache_path() -> PathBuf {
    cache_dir().join("wallpaper.json")
}

fn raw_cache_path(kind: &str) -> PathBuf {
    cache_dir().join(format!("wallpaper-{}.rgba", kind))
}

/// Сохранить готовую текстуру (превью или размытый фон) в простом бинарном виде:
/// ширина, высота (u32 LE) и пиксели RGBA. Читается за доли миллисекунды.
fn write_raw_cache(kind: &str, img: &ColorImage) {
    let path = raw_cache_path(kind);
    let (w, h) = (img.width().max(1), img.height().max(1));
    let mut bytes: Vec<u8> = Vec::with_capacity(8 + img.pixels.len() * 4);
    bytes.extend_from_slice(&(w as u32).to_le_bytes());
    bytes.extend_from_slice(&(h as u32).to_le_bytes());
    for p in &img.pixels {
        bytes.extend_from_slice(&[p.r(), p.g(), p.b(), p.a()]);
    }
    let tmp = path.with_extension(format!("rgba.{}.tmp", std::process::id()));
    if fs::write(&tmp, &bytes).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

fn read_raw_cache(kind: &str) -> Option<ColorImage> {
    let bytes = fs::read(raw_cache_path(kind)).ok()?;
    if bytes.len() < 8 {
        return None;
    }
    let w = u32::from_le_bytes(bytes[0..4].try_into().ok()?) as usize;
    let h = u32::from_le_bytes(bytes[4..8].try_into().ok()?) as usize;
    if w == 0 || h == 0 || w > 8192 || h > 8192 {
        return None;
    }
    let raw = &bytes[8..];
    if raw.len() != w * h * 4 {
        return None;
    }
    // Пишем и читаем уже премноженные на альфу sRGBA-байты, поэтому здесь
    // используем from_rgba_premultiplied, чтобы не терять полупрозрачные пиксели.
    let pixels = raw
        .chunks_exact(4)
        .map(|p| eframe::egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3]))
        .collect();
    Some(ColorImage { size: [w, h], pixels })
}

fn save_cache(snap: &ImageSnap) {
    let entry = CacheEntry {
        key: snap.key.clone(),
        path: snap.path.display().to_string(),
        name: snap.name.clone(),
        width: snap.width,
        height: snap.height,
        tone: snap.tone,
    };
    let path = cache_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    if let Some(img) = &snap.backdrop {
        write_raw_cache("backdrop", img);
    }
    if let Some(img) = &snap.thumb {
        write_raw_cache("thumb", img);
    }
    if let Ok(text) = serde_json::to_string(&entry) {
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(tmp, path);
        }
    }
}

/// Мгновенный снимок из кэша, если обои с тех пор не менялись.
/// Возвращает не только тон, но и сохранённые превью и размытый фон,
/// чтобы окно с первого кадра рисовалось уже с правильным фоном.
pub fn cached_snapshot() -> Option<ImageSnap> {
    let path = find_wallpaper_path()?;
    let key = file_key(&path);
    let text = fs::read_to_string(cache_path()).ok()?;
    let entry: CacheEntry = serde_json::from_str(&text).ok()?;
    if entry.key == key {
        Some(ImageSnap::from_cache(entry))
    } else {
        None
    }
}

/* ---------- Поиск обоев ---------- */

fn expand_value(value: &str) -> String {
    let mut v = value.trim().trim_matches('\'').trim_matches('"').trim().to_string();
    if let Some(rest) = v.strip_prefix("file://") {
        // file:///path или file://localhost/path
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let bytes = rest.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                if let (Some(a), Some(b)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                    out.push(a * 16 + b);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        v = String::from_utf8_lossy(&out).to_string();
    } else if let Some(rest) = v.strip_prefix("~/") {
        v = format!("{}/{}", dirs::home_dir().unwrap_or_default().display(), rest);
    } else if let Some(rest) = v.strip_prefix("$HOME/") {
        v = format!("{}/{}", dirs::home_dir().unwrap_or_default().display(), rest);
    }
    // Некоторые конфиги хранят путь в скобках или с запятой на конце.
    v.trim_matches(|c| c == '(' || c == ')' || c == ',' || c == ';' || c == '"' || c == '\'').to_string()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn pick_valid(candidates: impl IntoIterator<Item = String>) -> Option<PathBuf> {
    for raw in candidates {
        let expanded = expand_value(&raw);
        if expanded.is_empty() {
            continue;
        }
        let p = PathBuf::from(expanded);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

fn read_text(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn gsettings_value(schema: &str, key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", schema, key])
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() || s == "nothing" || s == "@as []" {
        None
    } else {
        Some(s)
    }
}

fn hyprpaper_candidates(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(text) = read_text(&home.join(".config/hypr/hyprpaper.conf")) {
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("preload") {
                if let Some((_, v)) = rest.split_once('=') {
                    out.push(v.trim().to_string());
                }
            } else if let Some(rest) = line.strip_prefix("wallpaper") {
                if let Some((_, v)) = rest.split_once('=') {
                    if let Some((_, path)) = v.split_once(',') {
                        out.push(path.trim().to_string());
                    }
                }
            }
        }
    }
    // Активные обои запущенного hyprpaper.
    if out.is_empty() {
        if let Ok(res) = Command::new("hyprctl").args(["hyprpaper", "listactive"]).stderr(Stdio::null()).stdin(Stdio::null()).output() {
            if res.status.success() {
                for line in String::from_utf8_lossy(&res.stdout).lines() {
                    if let Some((_, path)) = line.split_once('=') {
                        out.push(path.trim().to_string());
                    }
                }
            }
        }
    }
    out
}

fn kde_candidates(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(text) = read_text(&home.join(".config/plasma-org.kde.plasma.desktop-appletsrc")) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("Image=").or_else(|| line.strip_prefix("Wallpaper=")) {
                let v = v.trim();
                if !v.is_empty() {
                    out.push(v.to_string());
                }
            }
        }
    }
    out
}

fn collect_config_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth == 0 || out.len() > 120 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_config_files(&p, depth - 1, out);
        } else if let Some(ext) = p.extension().and_then(|x| x.to_str()) {
            if matches!(ext, "conf" | "lua" | "sh" | "toml" | "json") {
                out.push(p);
            }
        }
    }
}

fn wm_config_candidates(home: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut files = Vec::new();
    collect_config_files(&home.join(".config/hypr"), 2, &mut files);
    for p in files {
        let Some(text) = read_text(&p) else { continue };
        if !(text.contains("swaybg") || text.contains("swww") || text.contains("mpvpaper")) {
            continue;
        }
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('#') || line.starts_with("--") {
                continue;
            }
            if !(line.contains("swaybg") || line.contains("swww") || line.contains("mpvpaper")) {
                continue;
            }
            if let Some(pos) = line.find(" -i ").or_else(|| line.find("\t-i ")) {
                if let Some(tok) = line[pos + 4..].split_whitespace().next() {
                    out.push(tok.trim_matches(|c| c == '\'' || c == '"' || c == ',' || c == ')').to_string());
                }
            }
            if let Some(pos) = line.find("swww") {
                let rest = &line[pos..];
                if let Some(ip) = rest.find(" img ") {
                    if let Some(tok) = rest[ip + 5..].split_whitespace().next() {
                        out.push(tok.trim_matches(|c| c == '\'' || c == '"' || c == ',' || c == ')').to_string());
                    }
                }
            }
            if let Some(pos) = line.find("mpvpaper") {
                // mpvpaper <output> <path> -o ...
                let toks: Vec<&str> = line[pos..].split_whitespace().collect();
                if toks.len() >= 3 {
                    out.push(toks[2].trim_matches(|c| c == '\'' || c == '"' || c == ',').to_string());
                }
            }
        }
    }
    // Sway
    if let Some(text) = read_text(&home.join(".config/sway/config")) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 5 && parts[0] == "output" && parts[2] == "bg" {
                out.push(parts[3].to_string());
            }
        }
    }
    // feh
    if let Some(text) = read_text(&home.join(".fehbg")) {
        for tok in text.split_whitespace() {
            if tok.contains('/') && !tok.starts_with('-') {
                out.push(tok.trim_matches(|c| c == '\'' || c == '"').to_string());
            }
        }
    }
    // Nitrogen
    if let Some(text) = read_text(&home.join(".config/nitrogen/bg-saved.cfg")) {
        for line in text.lines() {
            if let Some(v) = line.strip_prefix("file=") {
                out.push(v.trim().to_string());
            }
        }
    }
    out
}

fn quick_candidates(home: &Path) -> Vec<String> {
    let mut c: Vec<String> = Vec::new();
    for var in ["TON_WALLPAPER", "WALLPAPER"] {
        if let Ok(v) = std::env::var(var) {
            if !v.trim().is_empty() {
                c.push(v);
            }
        }
    }
    // Quickshell / illogical-impulse (dots-hyprland)
    if let Some(text) = read_text(&home.join(".local/state/quickshell/user/generated/wallpaper/path.txt")) {
        if let Some(line) = text.lines().map(str::trim).find(|l| !l.is_empty()) {
            c.push(line.to_string());
        }
    }
    if let Some(text) = read_text(&home.join(".config/illogical-impulse/config.json")) {
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) {
            for ptr in ["/background/wallpaperPath", "/background/thumbnailPath"] {
                if let Some(p) = json.pointer(ptr).and_then(|v| v.as_str()) {
                    if !p.trim().is_empty() {
                        c.push(p.to_string());
                    }
                }
            }
        }
    }
    // waypaper
    if let Some(text) = read_text(&home.join(".config/waypaper/config.ini")) {
        for line in text.lines() {
            if line.trim_start().starts_with("wallpaper") {
                if let Some((_, v)) = line.split_once('=') {
                    c.push(v.trim().to_string());
                }
            }
        }
    }
    c
}

/// Найти файл текущих обоев. Поддерживаются Quickshell, hyprpaper, swaybg/swww,
/// waypaper, KDE Plasma, GNOME/Cinnamon/MATE, Sway, feh, Nitrogen и mpvpaper.
pub fn find_wallpaper_path() -> Option<PathBuf> {
    let home = home();
    if let Some(p) = pick_valid(quick_candidates(&home)) {
        return Some(p);
    }
    if let Some(p) = pick_valid(hyprpaper_candidates(&home)) {
        return Some(p);
    }
    if let Some(p) = pick_valid(kde_candidates(&home)) {
        return Some(p);
    }
    if let Some(p) = pick_valid(wm_config_candidates(&home)) {
        return Some(p);
    }
    // GNOME / Cinnamon / MATE — в конце: gsettings часто хранит обои по умолчанию
    // даже под другим рабочим столом.
    let mut gs = Vec::new();
    for (schema, key) in [
        ("org.gnome.desktop.background", "picture-uri-dark"),
        ("org.gnome.desktop.background", "picture-uri"),
        ("org.cinnamon.desktop.background", "picture-uri"),
        ("org.mate.background", "picture-filename"),
    ] {
        if let Some(v) = gsettings_value(schema, key) {
            gs.push(v);
        }
    }
    // На тёмной теме GNOME приоритет у picture-uri-dark; первым уже идёт он.
    pick_valid(gs)
}

/* ---------- Фоновые потоки ---------- */

/// Поток следит за обоями: при смене файла или пути шлёт свежий снимок в UI.
pub fn spawn_wallpaper_worker(ctx: eframe::egui::Context, force_rx: Receiver<()>) -> Receiver<WallpaperMsg> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut last_key: Option<String> = None;
        let mut last_missing = false;
        let mut forced = true;
        loop {
            // Первую проверку делаем сразу при запуске, не дожидаясь таймаута:
            // иначе фон и палитра подстраиваются под обои только через ~1,5 с.
            match find_wallpaper_path() {
                Some(path) => {
                    let key = file_key(&path);
                    if forced || last_key.as_deref() != Some(key.as_str()) || last_missing {
                        last_key = Some(key);
                        last_missing = false;
                        match analyze_file(&path, 640) {
                            Ok(snap) => {
                                save_cache(&snap);
                                let _ = tx.send(WallpaperMsg::Found(snap));
                            }
                            Err(e) => {
                                let _ = tx.send(WallpaperMsg::Error(path, e));
                            }
                        }
                        ctx.request_repaint();
                    }
                }
                None => {
                    if forced || !last_missing {
                        last_missing = true;
                        last_key = None;
                        let _ = tx.send(WallpaperMsg::NotFound);
                        ctx.request_repaint();
                    }
                }
            }
            forced = match force_rx.recv_timeout(Duration::from_millis(1400)) {
                Ok(()) => true,
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => break,
            };
        }
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(rgb: [u8; 3], n: usize) -> Vec<[u8; 3]> {
        vec![rgb; n]
    }

    #[test]
    fn pure_red_reads_as_red_and_dark() {
        let t = tone_from_rgb(&solid([220, 30, 30], 400));
        assert!(t.is_dark);
        assert!(t.accent_hue < 15.0 || t.accent_hue > 345.0, "hue {}", t.accent_hue);
        assert!(t.accent_sat > 0.6);
    }

    #[test]
    fn neutral_grey_is_calm() {
        let t = tone_from_rgb(&solid([200, 200, 200], 400));
        assert!(!t.is_dark);
        assert!(t.accent_sat <= 0.2);
        assert!(t.base_sat <= 0.1);
    }

    #[test]
    fn warm_dark_image_gets_amber_accent() {
        // Тёмно-коричневый фон с тёплым бликом — как обои на тестовой машине.
        let mut px = solid([34, 22, 14], 260);
        px.extend(solid([92, 62, 38], 100));
        px.extend(solid([170, 128, 84], 40));
        let t = tone_from_rgb(&px);
        assert!(t.is_dark, "luma {}", t.mean_luma);
        assert!((15.0..60.0).contains(&t.base_hue), "base hue {}", t.base_hue);
        assert!((15.0..60.0).contains(&t.accent_hue), "accent hue {}", t.accent_hue);
        assert!(t.accent_sat > 0.5, "accent sat {}", t.accent_sat);
    }

    #[test]
    fn file_uri_and_home_expansion() {
        let home = home();
        assert_eq!(expand_value("file:///tmp/a%20b.jpg"), "/tmp/a b.jpg");
        assert_eq!(expand_value(&format!("file://{}/x.png", home.display())), format!("{}/x.png", home.display()));
        assert_eq!(expand_value("'~/Pictures/a.jpg'"), format!("{}/Pictures/a.jpg", home.display()));
    }
}
