// Общие помощники отрисовки: шрифты, текст, кнопки, иконки-заливки и фон.

use crate::icons::{paint_icon, Icon};
use crate::theme::{with_alpha, Theme};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, CursorIcon, FontData, FontDefinitions, FontFamily, FontId, Id, Margin, Painter, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke, TextureHandle, Ui,
};

pub const TOPBAR_H: f32 = 42.0;
pub const TABLE_HEAD_H: f32 = 30.0;
pub const PAD: f32 = 20.0;
pub const ROW_BG_H: f32 = 32.0;
pub const ROW_STEP: f32 = 35.0;
pub const PLACES_W: f32 = 198.0;

/* ---------- Шрифты ---------- */

pub fn font_regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("manrope".into()))
}
pub fn font_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("manrope-medium".into()))
}
pub fn font_semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("manrope-semibold".into()))
}
pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("manrope-bold".into()))
}
pub fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("mono".into()))
}

pub fn install_fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let entries: [(&str, &[u8]); 7] = [
        ("manrope", include_bytes!("../../assets/fonts/Manrope-Regular.ttf")),
        ("manrope-medium", include_bytes!("../../assets/fonts/Manrope-Medium.ttf")),
        ("manrope-semibold", include_bytes!("../../assets/fonts/Manrope-SemiBold.ttf")),
        ("manrope-bold", include_bytes!("../../assets/fonts/Manrope-Bold.ttf")),
        ("manrope-extrabold", include_bytes!("../../assets/fonts/Manrope-ExtraBold.ttf")),
        ("mono", include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf")),
        ("mono-medium", include_bytes!("../../assets/fonts/JetBrainsMono-Medium.ttf")),
    ];
    for (name, bytes) in entries {
        fonts.font_data.insert(name.to_string(), FontData::from_static(bytes));
    }
    let backup_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let backup_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    for name in ["manrope", "manrope-medium", "manrope-semibold", "manrope-bold", "manrope-extrabold"] {
        let mut list = vec![name.to_string()];
        list.extend(backup_prop.clone());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    for name in ["mono", "mono-medium"] {
        let mut list = vec![name.to_string()];
        list.extend(backup_mono.clone());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    }
    ctx.set_fonts(fonts);
}

/* ---------- Текст ---------- */

pub fn txt(painter: &Painter, pos: Pos2, anchor: Align2, text: &str, font: FontId, color: Color32) -> Rect {
    painter.text(pos, anchor, text, font, color)
}

pub fn text_w(painter: &Painter, text: &str, font: &FontId) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    painter.layout_no_wrap(text.to_string(), font.clone(), Color32::WHITE).size().x
}

/// Обрезать строку многоточием с конца.
pub fn ellipsize(painter: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    if max_w <= 0.0 {
        return String::new();
    }
    let flat: String = text.chars().map(|c| if c == '\n' || c == '\t' { ' ' } else { c }).collect();
    if text_w(painter, &flat, font) <= max_w {
        return flat;
    }
    let chars: Vec<char> = flat.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut cand: String = chars[..mid].iter().collect();
        cand.push('…');
        if text_w(painter, &cand, font) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('…');
    out
}

/// Обрезать середину строки (для длинных путей): «/run/media/…/project».
pub fn ellipsize_mid(painter: &Painter, text: &str, font: &FontId, max_w: f32) -> String {
    if text_w(painter, text, font) <= max_w || max_w <= 0.0 {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let (mut lo, mut hi) = (0usize, n.saturating_sub(1));
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let head = (mid * 2 + 2) / 3;
        let tail = mid - head;
        let mut cand: String = chars[..head].iter().collect();
        cand.push('…');
        cand.extend(chars[n - tail..].iter());
        if text_w(painter, &cand, font) <= max_w {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let head = (lo * 2 + 2) / 3;
    let tail = lo - head;
    let mut out: String = chars[..head].iter().collect();
    out.push('…');
    out.extend(chars[n - tail..].iter());
    out
}

pub fn wrap_lines(painter: &Painter, text: &str, font: &FontId, max_w: f32, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if current.is_empty() { word.to_string() } else { format!("{} {}", current, word) };
            if text_w(painter, &candidate, font) <= max_w {
                current = candidate;
            } else {
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                    if lines.len() >= max_lines {
                        return lines;
                    }
                }
                if text_w(painter, word, font) > max_w {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        let mut test = chunk.clone();
                        test.push(ch);
                        if text_w(painter, &test, font) > max_w && !chunk.is_empty() {
                            lines.push(std::mem::take(&mut chunk));
                            if lines.len() >= max_lines {
                                return lines;
                            }
                        }
                        chunk.push(ch);
                    }
                    current = chunk;
                } else {
                    current = word.to_string();
                }
            }
        }
        if !current.is_empty() {
            lines.push(current);
            if lines.len() >= max_lines {
                return lines;
            }
        }
    }
    lines
}

pub fn clip_text(painter: &Painter, rect: Rect, pos: Pos2, anchor: Align2, text: &str, font: FontId, color: Color32) {
    let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    clipped.text(pos, anchor, text, font, color);
}

pub fn text_edit_at(
    ui: &mut Ui,
    rect: Rect,
    id: &str,
    text: &mut String,
    font: FontId,
    color: Color32,
    hint: &str,
    hint_color: Color32,
    focus: bool,
) -> Response {
    let te = egui::TextEdit::singleline(text)
        .id(Id::new(id))
        .frame(false)
        .font(font)
        .text_color(color)
        .hint_text(egui::RichText::new(hint).color(hint_color))
        .desired_width(f32::INFINITY)
        .margin(Margin::ZERO);
    let resp = ui.put(rect, te);
    if focus {
        resp.request_focus();
        let edit_id = Id::new(id);
        if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), edit_id) {
            let len = text.chars().count();
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(len),
            )));
            state.store(ui.ctx(), edit_id);
        }
    }
    resp
}

/* ---------- Тени и картинки ---------- */

pub fn cover_uv(texture_size: egui::Vec2, target: Rect) -> Rect {
    let (tw, th) = (texture_size.x.max(1.0), texture_size.y.max(1.0));
    let (rw, rh) = (target.width().max(1.0), target.height().max(1.0));
    let target_aspect = rw / rh;
    let tex_aspect = tw / th;
    if tex_aspect > target_aspect {
        let w = target_aspect / tex_aspect;
        Rect::from_min_max(pos2((1.0 - w) * 0.5, 0.0), pos2((1.0 + w) * 0.5, 1.0))
    } else {
        let h = tex_aspect / target_aspect;
        Rect::from_min_max(pos2(0.0, (1.0 - h) * 0.5), pos2(1.0, (1.0 + h) * 0.5))
    }
}

pub fn paint_cover_image(ui: &Ui, tex: &TextureHandle, rect: Rect, rounding: f32) {
    let uv = cover_uv(tex.size_vec2(), rect);
    let img = egui::Image::new(egui::load::SizedTexture::new(tex.id(), tex.size_vec2()))
        .uv(uv)
        .rounding(Rounding::same(rounding))
        .fit_to_exact_size(rect.size());
    img.paint_at(ui, rect);
}

/* ---------- Иконки-заливки ---------- */

/// Нарисовать текстуру с сохранением пропорций внутри rect (для своей иконки).
pub fn paint_fit_texture(painter: &Painter, tex: &TextureHandle, rect: Rect) {
    let ts = tex.size_vec2();
    let scale = (rect.width() / ts.x.max(1.0)).min(rect.height() / ts.y.max(1.0));
    let dst = Rect::from_center_size(rect.center(), vec2(ts.x.max(1.0) * scale, ts.y.max(1.0) * scale));
    painter.image(tex.id(), dst, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

/// Залитая папка в духе референса: задняя стенка с язычком и передняя часть.
pub fn paint_folder_filled(painter: &Painter, rect: Rect, t: &Theme) {
    let x = rect.left();
    let y = rect.top();
    let w = rect.width();
    let h = rect.height();
    let back = Rect::from_min_size(pos2(x, y + h * 0.12), vec2(w, h * 0.88));
    painter.rect_filled(back, 2.2, t.folder_back);
    let tab = Rect::from_min_size(pos2(x, y + h * 0.04), vec2(w * 0.48, h * 0.3));
    painter.rect_filled(tab, 2.2, t.folder_back);
    let front = Rect::from_min_size(pos2(x, y + h * 0.36), vec2(w, h * 0.64));
    painter.rect_filled(front, 2.6, t.folder);
}

/// Залитый документ с загнутым уголком для файлов.
pub fn paint_file_filled(painter: &Painter, rect: Rect, t: &Theme) {
    let x = rect.left();
    let y = rect.top();
    let w = rect.width();
    let h = rect.height();
    let cut = w * 0.28;
    let body = vec![
        pos2(x + w * 0.12, y + h * 0.04),
        pos2(x + w - cut, y + h * 0.04),
        pos2(x + w - w * 0.10, y + cut + h * 0.02),
        pos2(x + w - w * 0.10, y + h * 0.96),
        pos2(x + w * 0.12, y + h * 0.96),
    ];
    painter.add(Shape::convex_polygon(body, t.file_icon, Stroke::NONE));
    let fold = vec![
        pos2(x + w - cut, y + h * 0.04),
        pos2(x + w - cut, y + cut + h * 0.02),
        pos2(x + w - w * 0.10, y + cut + h * 0.02),
    ];
    painter.add(Shape::convex_polygon(fold, t.file_fold, Stroke::NONE));
}

/* ---------- Кнопки ---------- */

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BtnKind {
    Accent,
    Secondary,
}

pub fn button(
    ui: &mut Ui,
    painter: &Painter,
    t: &Theme,
    rect: Rect,
    id_salt: impl std::hash::Hash,
    label: &str,
    icon: Option<Icon>,
    kind: BtnKind,
    enabled: bool,
) -> bool {
    let resp = ui
        .interact(rect, ui.id().with(id_salt), if enabled { Sense::click() } else { Sense::hover() })
        .on_hover_cursor(if enabled { CursorIcon::PointingHand } else { CursorIcon::Default });
    let hovered = enabled && resp.hovered();
    let (bg, fg, border) = match kind {
        BtnKind::Accent => (
            if hovered { crate::theme::mix(t.accent, Color32::WHITE, 0.08) } else { t.accent },
            t.on_accent,
            None,
        ),
        BtnKind::Secondary => (
            if hovered { t.button_hover } else { t.button_bg },
            t.button_text,
            Some(t.button_stroke),
        ),
    };
    let radius = 6.0_f32;
    if bg.a() > 0 {
        painter.rect_filled(rect, radius, bg);
    }
    if let Some(bc) = border {
        painter.rect_stroke(rect.shrink(0.5), radius, Stroke::new(1.0_f32, bc));
    }
    let fg = if enabled { fg } else { with_alpha(fg, 0.35) };
    let font = font_semibold(13.0);
    let tw = text_w(painter, label, &font);
    let iw = if icon.is_some() { 16.0 + 7.0 } else { 0.0 };
    let start = rect.center().x - (tw + iw) / 2.0;
    if let Some(ic) = icon {
        paint_icon(painter, ic, Rect::from_center_size(pos2(start + 8.0, rect.center().y), vec2(16.0, 16.0)), fg, 1.65);
    }
    txt(painter, pos2(start + iw, rect.center().y), Align2::LEFT_CENTER, label, font, fg);
    enabled && resp.clicked()
}


pub fn icon_button(
    ui: &mut Ui,
    painter: &Painter,
    t: &Theme,
    rect: Rect,
    id_salt: impl std::hash::Hash,
    icon: Icon,
    active: bool,
    tooltip: &str,
    enabled: bool,
) -> bool {
    let resp = ui
        .interact(rect, ui.id().with(id_salt), if enabled { Sense::click() } else { Sense::hover() })
        .on_hover_cursor(if enabled { CursorIcon::PointingHand } else { CursorIcon::Default });
    let hovered = enabled && resp.hovered();
    let bg = if active {
        if hovered { t.selected_hover } else { t.accent_soft }
    } else if hovered {
        Color32::from_rgba_unmultiplied(255, 255, 255, 18)
    } else {
        Color32::TRANSPARENT
    };
    if bg.a() > 0 {
        painter.rect_filled(rect, 6.0, bg);
    }
    let fg = if !enabled {
        with_alpha(t.faint, 0.55)
    } else if active {
        t.accent_strong
    } else if hovered {
        t.text
    } else {
        t.muted
    };
    let s = (rect.height() * 0.48).clamp(14.0, 18.0);
    paint_icon(painter, icon, Rect::from_center_size(rect.center(), vec2(s, s)), fg, 1.65);
    if enabled && !tooltip.is_empty() {
        resp.on_hover_text(tooltip).clicked()
    } else {
        enabled && resp.clicked()
    }
}


pub fn checkbox(ui: &mut Ui, painter: &Painter, t: &Theme, rect: Rect, id_salt: impl std::hash::Hash, checked: bool) -> bool {
    let resp = ui
        .interact(rect, ui.id().with(id_salt), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let box_r = Rect::from_center_size(rect.center(), vec2(22.0, 22.0));
    if checked {
        painter.rect_filled(box_r, 3.0, t.tab_active);
        paint_icon(painter, Icon::Check, Rect::from_center_size(box_r.center(), vec2(14.0, 14.0)), t.tab_active_text, 2.0);
    } else {
        painter.rect_filled(box_r, 3.0, t.input_bg);
        painter.rect_stroke(box_r.shrink(0.5), 3.0, Stroke::new(1.0_f32, if resp.hovered() { t.line_strong } else { t.input_stroke }));
    }
    resp.clicked()
}

