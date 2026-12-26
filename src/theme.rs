// Тёмная тема «Тона»: ночная основа, подкрашенная тоном обоев,
// пыльный акцент и спокойные поверхности в духе референса.

use crate::model::Tone;
use eframe::egui::{self, Color32, Stroke};

#[derive(Clone, Copy, Debug)]
pub struct Theme {
    // Основа
    pub bg: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub line: Color32,
    pub line_strong: Color32,

    // Строки таблицы
    pub row_hover: Color32,
    pub selected: Color32,
    pub selected_hover: Color32,

    // Акцент (пыльный, из тона обоев)
    pub accent: Color32,
    pub on_accent: Color32,
    pub accent_strong: Color32,
    pub accent_soft: Color32,

    // Иконки файлов
    pub folder: Color32,
    pub folder_back: Color32,
    pub file_icon: Color32,
    pub file_fold: Color32,

    // Диалоги и поповеры
    pub dialog_bg: Color32,
    pub dialog_card: Color32,
    pub dialog_line: Color32,
    pub dialog_muted: Color32,
    pub popover_bg: Color32,
    pub popover_stroke: Color32,

    // Вкладки и кнопки
    pub tab_active: Color32,
    pub tab_active_text: Color32,
    pub tab_inactive: Color32,
    pub tab_inactive_text: Color32,
    pub button_bg: Color32,
    pub button_hover: Color32,
    pub button_text: Color32,
    pub button_stroke: Color32,

    // Поля ввода
    pub input_bg: Color32,
    pub input_stroke: Color32,

    // Служебное
    pub danger: Color32,
    pub danger_strong: Color32,
    pub scrim: Color32,

    /// Пять цветов для панели тона: ночь, поверхность, акцент, мягкий, текст.
    pub swatches: [Color32; 5],
}

pub const SWATCH_ROLES: [&str; 5] = ["Night", "Surface", "Accent", "Soft", "Ink"];

/* ---------- Цветовые преобразования ---------- */

pub fn rgb_f(h: f32, s: f32, l: f32) -> [f32; 3] {
    let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
    let s = (s / 100.0).clamp(0.0, 1.0);
    let l = (l / 100.0).clamp(0.0, 1.0);
    if s <= 1e-6 {
        return [l, l, l];
    }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue2rgb = |t: f32| -> f32 {
        let mut x = t;
        if x < 0.0 {
            x += 1.0;
        }
        if x > 1.0 {
            x -= 1.0;
        }
        if x < 1.0 / 6.0 {
            p + (q - p) * 6.0 * x
        } else if x < 0.5 {
            q
        } else if x < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - x) * 6.0
        } else {
            p
        }
    };
    [hue2rgb(h + 1.0 / 3.0), hue2rgb(h), hue2rgb(h - 1.0 / 3.0)]
}

pub fn hsl(h: f32, s: f32, l: f32) -> Color32 {
    let [r, g, b] = rgb_f(h, s, l);
    Color32::from_rgb((r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}

#[allow(dead_code)]
pub fn hsla(h: f32, s: f32, l: f32, a: f32) -> Color32 {
    let [r, g, b] = rgb_f(h, s, l);
    Color32::from_rgba_unmultiplied(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
        (a.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn with_alpha(c: Color32, a: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()), f(a.a(), b.a()))
}

#[allow(dead_code)]
pub fn luminance(rgb: [f32; 3]) -> f32 {
    let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * f(rgb[0]) + 0.7152 * f(rgb[1]) + 0.0722 * f(rgb[2])
}

#[allow(dead_code)]
pub fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let la = luminance(a);
    let lb = luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn hex(c: Color32) -> String {
    format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
}

/// Собрать тёмную тему из тона обоев.
pub fn build_theme(tone: &Tone) -> Theme {
    let bh = tone.base_hue;
    let tint = tone.base_sat.clamp(0.04, 0.65);

    // Акцент приглушаем: в интерфейсе он пыльный, как на референсе.
    let ah = tone.accent_hue;
    let a_sat = (tone.accent_sat * 100.0 * 0.55).clamp(16.0, 34.0);
    let accent = hsl(ah, a_sat, 67.0);
    let on_accent = hsl(ah, 22.0, 11.5);
    let accent_strong = hsl(ah, a_sat * 0.95, 77.0);
    let accent_soft = hsl(ah, a_sat * 0.82, 20.5);

    let folder_sat = (a_sat * 0.95).clamp(14.0, 32.0);
    let folder = hsl(ah, folder_sat, 65.0);
    let folder_back = hsl(ah, folder_sat, 71.0);
    let file_icon = hsl(226.0, 17.0, 60.0);
    let file_fold = hsl(226.0, 17.0, 43.0);

    let bg = hsl(bh, 8.0 + tint * 10.0, 7.2);
    let text = hsl(bh, 7.0 + tint * 5.0, 88.0);
    let muted = hsl(bh, 6.0 + tint * 4.0, 61.0);
    let faint = hsl(bh, 6.0 + tint * 3.0, 44.0);
    let line = Color32::from_rgba_unmultiplied(255, 255, 255, 17);
    let line_strong = Color32::from_rgba_unmultiplied(255, 255, 255, 40);
    let row_hover = Color32::from_rgba_unmultiplied(255, 255, 255, 13);
    let selected = Color32::from_rgba_unmultiplied(255, 255, 255, 30);
    let selected_hover = Color32::from_rgba_unmultiplied(255, 255, 255, 42);

    let dialog_bg = hsl(bh, 7.0, 9.8);
    let dialog_card = hsl(bh, 7.0, 12.6);
    let dialog_line = Color32::from_rgba_unmultiplied(255, 255, 255, 26);
    let dialog_muted = hsl(bh, 6.0, 62.0);
    let popover_bg = hsl(bh, 8.0, 10.5);
    let popover_stroke = Color32::from_rgba_unmultiplied(255, 255, 255, 30);

    let tab_active = accent;
    let tab_active_text = on_accent;
    let tab_inactive = hsl(bh, 6.0, 15.0);
    let tab_inactive_text = hsl(bh, 6.0, 80.0);
    let button_bg = hsl(bh, 6.0, 16.5);
    let button_hover = hsl(bh, 6.0, 22.0);
    let button_text = text;
    let button_stroke = Color32::from_rgba_unmultiplied(255, 255, 255, 38);

    let input_bg = hsl(bh, 7.0, 11.2);
    let input_stroke = Color32::from_rgba_unmultiplied(255, 255, 255, 42);
    let danger = hsl(3.0, 62.0, 67.0);
    let danger_strong = hsl(3.0, 72.0, 76.0);

    Theme {
        bg,
        text,
        muted,
        faint,
        line,
        line_strong,
        row_hover,
        selected,
        selected_hover,
        accent,
        on_accent,
        accent_strong,
        accent_soft,
        folder,
        folder_back,
        file_icon,
        file_fold,
        dialog_bg,
        dialog_card,
        dialog_line,
        dialog_muted,
        popover_bg,
        popover_stroke,
        tab_active,
        tab_active_text,
        tab_inactive,
        tab_inactive_text,
        button_bg,
        button_hover,
        button_text,
        button_stroke,
        input_bg,
        input_stroke,
        danger,
        danger_strong,
        scrim: Color32::from_black_alpha(142),
        swatches: [bg, dialog_card, accent, accent_soft, text],
    }
}

/// Стиль egui (нужен для TextEdit, тултипов и скроллбаров).
pub fn style_for(t: &Theme) -> egui::Style {
    let mut style = egui::Style::default();
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(t.text);
    v.panel_fill = t.bg;
    v.window_fill = t.popover_bg;
    v.window_stroke = Stroke::new(1.0_f32, t.popover_stroke);
    v.window_rounding = egui::Rounding::same(6.0);
    v.menu_rounding = egui::Rounding::same(6.0);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    v.faint_bg_color = t.dialog_card;
    v.extreme_bg_color = t.input_bg;
    v.code_bg_color = t.input_bg;
    v.hyperlink_color = t.accent_strong;
    v.selection.bg_fill = with_alpha(t.accent, 0.45);
    v.selection.stroke = Stroke::new(1.0_f32, t.text);
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.floating = true;
    style.spacing.scroll.handle_min_length = 36.0;
    style.spacing.scroll.bar_inner_margin = 2.0;
    style.spacing.scroll.bar_outer_margin = 2.0;
    style.spacing.scroll.dormant_handle_opacity = 0.35;
    style.spacing.scroll.dormant_background_opacity = 0.0;
    style.spacing.scroll.active_handle_opacity = 0.7;
    style.spacing.scroll.interact_background_opacity = 0.25;
    style.text_styles.insert(egui::TextStyle::Body, egui::FontId::new(13.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Button, egui::FontId::new(13.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Small, egui::FontId::new(11.0, egui::FontFamily::Proportional));
    style.text_styles.insert(egui::TextStyle::Monospace, egui::FontId::new(11.0, egui::FontFamily::Monospace));
    style
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MANUAL_PALETTES;

    fn rel_lum(c: Color32) -> f32 {
        luminance([c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0])
    }

    fn ratio(a: Color32, b: Color32) -> f32 {
        let (la, lb) = (rel_lum(a), rel_lum(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn text_and_accent_are_readable() {
        for p in MANUAL_PALETTES {
            let t = build_theme(&Tone::from_manual(p));
            assert!(ratio(t.text, t.bg) >= 10.0, "{}: text/bg {:.2}", p.id, ratio(t.text, t.bg));
            assert!(ratio(t.muted, t.bg) >= 4.0, "{}: muted/bg {:.2}", p.id, ratio(t.muted, t.bg));
            assert!(ratio(t.on_accent, t.accent) >= 5.0, "{}: tab {:.2}", p.id, ratio(t.on_accent, t.accent));
            assert!(ratio(t.tab_inactive_text, t.tab_inactive) >= 5.0, "{}: tab inactive {:.2}", p.id, ratio(t.tab_inactive_text, t.tab_inactive));
            assert!(ratio(t.dialog_muted, t.dialog_card) >= 4.0, "{}: dialog muted {:.2}", p.id, ratio(t.dialog_muted, t.dialog_card));
            assert!(ratio(t.button_text, t.button_bg) >= 8.0, "{}: button {:.2}", p.id, ratio(t.button_text, t.button_bg));
        }
    }

    #[test]
    fn wallpaper_tone_tints_the_night_base() {
        let warm = Tone { base_hue: 30.0, base_sat: 0.45, accent_hue: 30.0, accent_sat: 0.7, is_dark: true, mean_luma: 0.2 };
        let cool = Tone { base_hue: 205.0, base_sat: 0.45, accent_hue: 205.0, accent_sat: 0.7, is_dark: true, mean_luma: 0.2 };
        let w = build_theme(&warm);
        let c = build_theme(&cool);
        assert!(w.bg.r() > w.bg.b());
        assert!(c.bg.b() > c.bg.r());
        assert!(w.folder.r() > w.folder.b());
        assert!(c.folder.b() > c.folder.r());
    }
}
