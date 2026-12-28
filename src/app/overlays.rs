// Модальные слои: Properties (General / Permissions), Tone, диалоги ввода и уведомление.

use super::paint::*;
use super::picker::PickerOutcome;
use super::{Dialog, DiskUsageDialog, Prompt, PromptKind, PropsDialog, PropsTab, TonApp};
use crate::icons::{paint_icon, Icon};
use crate::model::*;
use crate::theme::{hex, with_alpha, Theme, SWATCH_ROLES};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, CursorIcon, Id, Rect, Sense, Stroke, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    None,
    Close,
    Submit,
    ApplyPerm,
    OpenDiskUsage,
    ChangeIcon,
    ResetIcon,
}

pub(super) fn make_prompt(
    kind: PromptKind,
    title: &str,
    hint: &str,
    label: &str,
    value: &str,
    confirm: &str,
) -> Prompt {
    Prompt {
        kind,
        title: title.to_string(),
        hint: hint.to_string(),
        label: label.to_string(),
        value: value.to_string(),
        error: String::new(),
        confirm: confirm.to_string(),
    }
}

fn symbolic_mode(is_dir: bool, bits: u32) -> String {
    let mut s = String::new();
    s.push(if is_dir { 'd' } else { '-' });
    for shift in [6u32, 3, 0] {
        let b = (bits >> shift) & 0o7;
        s.push(if b & 4 != 0 { 'r' } else { '-' });
        s.push(if b & 2 != 0 { 'w' } else { '-' });
        s.push(if b & 1 != 0 { 'x' } else { '-' });
    }
    s
}

fn stat_word(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { many })
}

impl TonApp {
    /* ======================= СЛОЙ ДИАЛОГОВ ======================= */

    pub(super) fn draw_dialog_layer(&mut self, ctx: &Context, t: &Theme) {
        if self.dialog.is_none() {
            return;
        }
        let screen = ctx.screen_rect();
        let mut dialog = self.dialog.take().unwrap();
        let mut action = Action::None;
        let mut picked: Option<crate::chooser::PickerResult> = None;
        let focus = self.dialog_focus;
        self.dialog_focus = false;
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        egui::Area::new(Id::new("ton_dialog_layer"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                let painter = ui.painter().clone();
                let block = ui.interact(screen, Id::new("ton_dialog_block"), Sense::click());
                painter.rect_filled(screen, 0.0, t.scrim);
                let clicked_out = block.clicked();

                match &mut dialog {
                    Dialog::Prompt(p) => {
                        if let Some(a) = draw_prompt(ui, &painter, t, screen, p, focus, enter, esc, clicked_out) {
                            action = a;
                        }
                    }
                    Dialog::Properties(p) => {
                        let custom_icon = self.custom_icon_tex_public(&p.data.path);
                        let has_custom = self.has_custom_icon_public(&p.data.path);
                        let icon_busy = false;
                        if let Some(a) = draw_properties(ui, &painter, t, screen, p, esc, clicked_out, custom_icon.as_ref(), icon_busy, has_custom) {
                            action = a;
                        }
                    }
                    Dialog::Tone => {
                        if let Some(a) = self.draw_tone(ui, &painter, t, screen, esc, clicked_out) {
                            action = a;
                        }
                    }
                    Dialog::DiskUsage(d) => {
                        if let Some(a) = draw_disk_usage(ui, &painter, t, screen, d, esc, clicked_out) {
                            action = a;
                        }
                    }
                    Dialog::Settings => {
                        if let Some(a) = self.draw_settings(ui, &painter, t, screen, esc, clicked_out) {
                            action = a;
                        }
                    }
                    Dialog::Picker(p) => {
                        match super::picker::draw_picker(ui, &painter, t, screen, p, &self.places.clone(), enter, esc, clicked_out) {
                            Some(PickerOutcome::Cancel) => action = Action::Close,
                            Some(PickerOutcome::Picked(result)) => {
                                picked = Some(result);
                                action = Action::Submit;
                            }
                            None => {}
                        }
                    }
                }
            });

        let is_prompt = matches!(dialog, Dialog::Prompt(_));
        match action {
            Action::Close => {
                if matches!(dialog, Dialog::Picker(_)) {
                    self.dialog = Some(dialog);
                    self.cancel_picker();
                } else {
                    self.props_gen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    self.disk_gen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    self.dialog = None;
                    self.dialog_focus = false;
                }
            }
            Action::Submit => {
                match &dialog {
                    Dialog::Picker(_) => {
                        if let Some(result) = picked {
                            self.dialog = Some(dialog);
                            self.finish_picker_pick(ctx, &result);
                        } else {
                            self.dialog = Some(dialog);
                        }
                    }
                    _ => {
                        self.dialog = Some(dialog);
                        if is_prompt {
                            self.submit_prompt(ctx);
                        }
                    }
                }
            }
            Action::ApplyPerm => {
                self.dialog = Some(dialog);
                self.apply_permissions();
            }
            Action::OpenDiskUsage => {
                let info = match &dialog {
                    Dialog::Properties(p) => Some((p.data.path.clone(), p.data.name.clone())),
                    _ => None,
                };
                if let Some((path, name)) = info {
                    self.props_gen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    self.open_disk_usage_dialog(&path, &name);
                } else {
                    self.dialog = Some(dialog);
                }
            }
            Action::ChangeIcon => {
                let target = match &dialog {
                    Dialog::Properties(p) => Some(p.data.path.clone()),
                    _ => None,
                };
                self.dialog = None;
                if let Some(target) = target {
                    self.open_icon_picker(&target);
                } else {
                    self.dialog = Some(dialog);
                }
            }
            Action::ResetIcon => {
                let target = match &dialog {
                    Dialog::Properties(p) => Some(p.data.path.clone()),
                    _ => None,
                };
                self.dialog = Some(dialog);
                if let Some(target) = target {
                    self.reset_icon_public(&target);
                }
            }
            Action::None => {
                self.dialog = Some(dialog);
            }
        }
    }

    /* ======================= УВЕДОМЛЕНИЕ ======================= */

    pub(super) fn draw_toast(&mut self, ctx: &Context, t: &Theme) {
        let Some(toast) = self.toast.clone() else {
            return;
        };
        if toast.born.elapsed().as_secs_f32() > 3.0 {
            self.toast = None;
            return;
        }
        egui::Area::new(Id::new("ton_toast_layer"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_BOTTOM, vec2(0.0, -24.0))
            .interactable(false)
            .show(ctx, |ui| {
                let font = font_medium(12.5);
                let text = ellipsize(ui.painter(), &toast.text, &font, 560.0);
                let tw = text_w(ui.painter(), &text, &font);
                let (rect, _) = ui.allocate_exact_size(vec2(tw + 28.0, 34.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(rect, 6.0, t.popover_bg);
                p.rect_stroke(rect.shrink(0.5), 6.0, Stroke::new(1.0_f32, if toast.error { with_alpha(t.danger, 0.7) } else { t.popover_stroke }));
                txt(
                    p,
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &text,
                    font,
                    if toast.error { t.danger_strong } else { t.text },
                );
            });
    }

    /* ======================= TONE ======================= */

    fn draw_tone(&mut self, ui: &mut Ui, painter: &eframe::egui::Painter, t: &Theme, screen: Rect, esc: bool, clicked_out: bool) -> Option<Action> {
        let cw = 508.0_f32.min(screen.width() - 16.0);
        let ch = 470.0_f32;
        let card = Rect::from_center_size(screen.center(), vec2(cw, ch));
        let x0 = card.left();
        let y0 = card.top();
        let w = card.width();
        let inner_x = x0 + 24.0;
        let inner_w = w - 48.0;
        let mut action = Action::None;

        painter.rect_filled(card, 14.0, t.dialog_bg);
        painter.rect_stroke(card.shrink(0.5), 14.0, Stroke::new(1.0_f32, t.dialog_line));
        let _card_block = ui.interact(card, Id::new("ton_dialog_card_block"), Sense::click());

        // Заголовок.
        let head_cy = y0 + 27.0;
        paint_icon(painter, Icon::Sliders, Rect::from_center_size(pos2(x0 + 26.0, head_cy), vec2(15.0, 15.0)), t.muted, 1.6);
        txt(painter, pos2(x0 + 42.0, head_cy), Align2::LEFT_CENTER, "Tone", font_bold(17.0), t.text);
        let xr = Rect::from_center_size(pos2(x0 + w - 26.0, head_cy), vec2(28.0, 28.0));
        let xresp = ui.interact(xr, Id::new("ton_tone_close_x"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if xresp.hovered() {
            painter.rect_filled(xr, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
        }
        paint_icon(painter, Icon::Close, Rect::from_center_size(xr.center(), vec2(14.0, 14.0)), if xresp.hovered() { t.text } else { t.muted }, 1.7);
        if xresp.clicked() {
            action = Action::Close;
        }
        painter.line_segment([pos2(x0 + 1.0, y0 + 54.0), pos2(x0 + w - 1.0, y0 + 54.0)], Stroke::new(1.0_f32, t.dialog_line));

        let top = y0 + 72.0;

        // Превью обоев.
        let prect = Rect::from_min_size(pos2(inner_x, top), vec2(144.0, 90.0));
        let preview_snap = self.wallpaper.as_ref();
        if let (Some(tex), Some(_)) = (self.wallpaper_tex.as_ref(), preview_snap) {
            paint_cover_image(ui, tex, prect, 4.0);
            painter.rect_stroke(prect.shrink(0.5), 4.0, Stroke::new(1.0_f32, t.dialog_line));
        } else {
            painter.rect_filled(prect, 4.0, t.input_bg);
            painter.rect_stroke(prect.shrink(0.5), 4.0, Stroke::new(1.0_f32, t.dialog_line));
            let msg = if !self.wallpaper_checked { "Looking…" } else { "No wallpaper" };
            txt(painter, prect.center(), Align2::CENTER_CENTER, msg, font_mono(10.0), t.faint);
        }

        let info_x = inner_x + 160.0;
        let info_w = inner_w - 160.0;
        let (name, dims): (String, String) = if let Some(s) = preview_snap {
            (s.name.clone(), format!("{} × {}", s.width, s.height))
        } else if !self.wallpaper_checked {
            ("Looking for wallpaper…".to_string(), String::new())
        } else if self.wallpaper_error.is_some() {
            ("Cannot read wallpaper".to_string(), String::new())
        } else {
            ("No wallpaper found".to_string(), String::new())
        };
        txt(painter, pos2(info_x, top + 10.0), Align2::LEFT_CENTER, &ellipsize(painter, &name, &font_semibold(13.0), info_w), font_semibold(13.0), t.text);
        if !dims.is_empty() {
            txt(painter, pos2(info_x, top + 29.0), Align2::LEFT_CENTER, &dims, font_mono(10.3), t.muted);
        }
        let status = if let Some(err) = &self.wallpaper_error {
            format!("Error: {}", err)
        } else if self.prefs.sync {
            if preview_snap.is_some() {
                "Following the wallpaper color".to_string()
            } else {
                "No wallpaper found — using a preset tone".to_string()
            }
        } else {
            format!("Sync is off — using “{}”", manual_by_id(&self.prefs.manual).name)
        };
        txt(painter, pos2(info_x, top + 48.0), Align2::LEFT_CENTER, &ellipsize(painter, &status, &font_medium(11.3), info_w), font_medium(11.3), t.muted);
        txt(painter, pos2(info_x, top + 68.0), Align2::LEFT_CENTER, &ellipsize(painter, "Updates automatically when the wallpaper changes.", &font_regular(10.8), info_w), font_regular(10.8), t.faint);

        // Чекбокс синхронизации.
        let cb_y = top + 108.0;
        let cbr = Rect::from_center_size(pos2(inner_x + 11.0, cb_y), vec2(26.0, 26.0));
        if checkbox(ui, painter, t, cbr, "ton_sync_checkbox", self.prefs.sync) {
            self.prefs.sync = !self.prefs.sync;
            if self.prefs.sync && self.wallpaper.is_none() && self.wallpaper_checked {
                self.toast_public("No wallpaper found — using a preset tone", false);
            }
            self.save_prefs_public();
        }
        let cb_label = Rect::from_min_size(pos2(inner_x + 28.0, cb_y - 12.0), vec2(240.0, 24.0));
        let lresp = ui.interact(cb_label, Id::new("ton_sync_label"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        txt(painter, pos2(inner_x + 30.0, cb_y), Align2::LEFT_CENTER, "Follow wallpaper color", font_medium(12.8), if lresp.hovered() { t.text } else { t.text });
        if lresp.clicked() {
            self.prefs.sync = !self.prefs.sync;
            if self.prefs.sync && self.wallpaper.is_none() && self.wallpaper_checked {
                self.toast_public("No wallpaper found — using a preset tone", false);
            }
            self.save_prefs_public();
        }

        // Линия и палитра.
        let div_y = top + 134.0;
        painter.line_segment([pos2(inner_x, div_y), pos2(inner_x + inner_w, div_y)], Stroke::new(1.0_f32, t.dialog_line));
        txt(painter, pos2(inner_x, div_y + 20.0), Align2::LEFT_CENTER, "Palette", font_semibold(11.0), t.dialog_muted);
        let sw_y = div_y + 34.0;
        let sw_w = 40.0;
        for (i, col) in t.swatches.iter().enumerate() {
            let sr = Rect::from_min_size(pos2(inner_x + i as f32 * (sw_w + 10.0), sw_y), vec2(sw_w, 30.0));
            let resp = ui.interact(sr, ui.id().with(("ton_swatch", i)), Sense::hover()).on_hover_text(format!("{} · {}", SWATCH_ROLES[i], hex(*col)));
            painter.rect_filled(sr, 4.0, *col);
            painter.rect_stroke(sr.shrink(0.5), 4.0, Stroke::new(if resp.hovered() { 1.4_f32 } else { 1.0_f32 }, if resp.hovered() { t.accent } else { with_alpha(t.text, 0.14) }));
            txt(painter, pos2(sr.center().x, sr.bottom() + 11.0), Align2::CENTER_CENTER, &hex(*col), font_mono(8.8), t.muted);
        }
        // Справа от палитры — текущий источник.
        let source = if self.prefs.sync {
            if self.wallpaper.is_some() { "Source: wallpaper" } else { "Source: preset" }
        } else {
            "Source: preset"
        };
        txt(painter, pos2(inner_x + inner_w, sw_y + 15.0), Align2::RIGHT_CENTER, source, font_regular(11.0), t.faint);

        // Пресеты.
        let pr_label_y = sw_y + 72.0;
        txt(painter, pos2(inner_x, pr_label_y), Align2::LEFT_CENTER, "Presets", font_semibold(11.0), t.dialog_muted);
        let pr_y = pr_label_y + 14.0;
        let gap = 6.0;
        let n = MANUAL_PALETTES.len() as f32;
        let bw = ((inner_w - gap * (n - 1.0)) / n).floor();
        let mut pick: Option<&'static str> = None;
        for (i, p) in MANUAL_PALETTES.iter().enumerate() {
            let r = Rect::from_min_size(pos2(inner_x + i as f32 * (bw + gap), pr_y), vec2(bw, 30.0));
            let selected = !self.prefs.sync && self.prefs.manual == p.id;
            let kind = if selected { BtnKind::Accent } else { BtnKind::Secondary };
            if button(ui, painter, t, r, ("ton_preset_btn", i), p.name, None, kind, true) {
                pick = Some(p.id);
            }
        }
        if let Some(id) = pick {
            self.prefs.sync = false;
            self.prefs.manual = id.to_string();
            self.save_prefs_public();
        }

        txt(painter, pos2(inner_x, pr_y + 46.0), Align2::LEFT_CENTER, "Presets are only used when following the wallpaper is off.", font_regular(10.8), t.faint);

        // Кнопки.
        let fy = y0 + ch - 52.0;
        let refresh_r = Rect::from_min_size(pos2(inner_x, fy), vec2(94.0, 34.0));
        if button(ui, painter, t, refresh_r, "ton_tone_refresh", "Refresh", None, BtnKind::Secondary, true) {
            let _ = self.wallpaper_force_tx.send(());
            self.wallpaper_refresh_pending = true;
        }
        let close_r = Rect::from_min_size(pos2(inner_x + inner_w - 78.0, fy), vec2(78.0, 34.0));
        if button(ui, painter, t, close_r, "ton_tone_close", "Close", None, BtnKind::Secondary, true) || esc || clicked_out {
            action = Action::Close;
        }
        if action != Action::None {
            Some(action)
        } else {
            None
        }
    }

    fn draw_settings(
        &mut self,
        ui: &mut Ui,
        painter: &eframe::egui::Painter,
        t: &Theme,
        screen: Rect,
        esc: bool,
        clicked_out: bool,
    ) -> Option<Action> {
        let cw = 420.0_f32.min(screen.width() - 16.0);
        let ch = 224.0_f32;
        let card = Rect::from_center_size(screen.center(), vec2(cw, ch));
        let x0 = card.left();
        let y0 = card.top();
        let w = card.width();
        let inner_x = x0 + 24.0;
        let inner_w = w - 48.0;
        let mut action = Action::None;

        painter.rect_filled(card, 14.0, t.dialog_bg);
        painter.rect_stroke(card.shrink(0.5), 14.0, Stroke::new(1.0_f32, t.dialog_line));
        let _card_block = ui.interact(card, Id::new("ton_dialog_card_block"), Sense::click());

        // Заголовок.
        let head_cy = y0 + 27.0;
        paint_icon(painter, Icon::Sliders, Rect::from_center_size(pos2(x0 + 26.0, head_cy), vec2(15.0, 15.0)), t.muted, 1.6);
        txt(painter, pos2(x0 + 42.0, head_cy), Align2::LEFT_CENTER, "Settings", font_bold(17.0), t.text);
        let xr = Rect::from_center_size(pos2(x0 + w - 26.0, head_cy), vec2(28.0, 28.0));
        let xresp = ui.interact(xr, Id::new("ton_set_close_x"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if xresp.hovered() {
            painter.rect_filled(xr, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
        }
        paint_icon(painter, Icon::Close, Rect::from_center_size(xr.center(), vec2(14.0, 14.0)), if xresp.hovered() { t.text } else { t.muted }, 1.7);
        if xresp.clicked() {
            action = Action::Close;
        }
        painter.line_segment([pos2(x0 + 1.0, y0 + 54.0), pos2(x0 + w - 1.0, y0 + 54.0)], Stroke::new(1.0_f32, t.dialog_line));

        // Два переключателя без пояснений.
        let row_font = font_medium(12.8);
        for (i, (label, value, id)) in [
            ("Enable keyboard shortcuts", self.prefs.shortcuts_enabled, "shortcuts"),
            ("Show Places panel", self.prefs.places_enabled, "places"),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y0 + 72.0 + i as f32 * 36.0;
            let cb_r = Rect::from_center_size(pos2(inner_x + 11.0, top + 13.0), vec2(26.0, 26.0));
            let mut clicked = checkbox(ui, painter, t, cb_r, ("ton_set_cb", id), value);
            let tw = text_w(painter, label, &row_font);
            let lr = Rect::from_min_size(pos2(inner_x + 28.0, top), vec2(tw + 12.0, 26.0));
            let lresp = ui.interact(lr, Id::new(("ton_set_label", id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            txt(painter, pos2(inner_x + 30.0, top + 13.0), Align2::LEFT_CENTER, label, row_font.clone(), t.text);
            if lresp.clicked() {
                clicked = true;
            }
            if clicked {
                if id == "shortcuts" {
                    self.prefs.shortcuts_enabled = !self.prefs.shortcuts_enabled;
                } else {
                    self.prefs.places_enabled = !self.prefs.places_enabled;
                }
                self.save_prefs_public();
            }
        }

        // Закрытие.
        let close_r = Rect::from_min_size(pos2(inner_x + inner_w - 78.0, y0 + ch - 52.0), vec2(78.0, 34.0));
        if button(ui, painter, t, close_r, "ton_set_close", "Close", None, BtnKind::Secondary, true) || esc || clicked_out || xresp.clicked() {
            action = Action::Close;
        }
        if action != Action::None {
            Some(action)
        } else {
            None
        }
    }
}

/* ======================= DISK USAGE ======================= */

fn draw_disk_usage(
    ui: &mut Ui,
    painter: &eframe::egui::Painter,
    t: &Theme,
    screen: Rect,
    d: &DiskUsageDialog,
    esc: bool,
    clicked_out: bool,
) -> Option<Action> {
    let cw = 560.0_f32.min(screen.width() - 16.0);
    let ch = 520.0_f32.min(screen.height() - 16.0);
    let card = Rect::from_center_size(screen.center(), vec2(cw, ch));
    let x0 = card.left();
    let y0 = card.top();
    let w = card.width();
    let h = card.height();
    let mut action = Action::None;

    painter.rect_filled(card, 14.0, t.dialog_bg);
    painter.rect_stroke(card.shrink(0.5), 14.0, Stroke::new(1.0_f32, t.dialog_line));
    let _card_block = ui.interact(card, Id::new("ton_dialog_card_block"), Sense::click());

    // Заголовок.
    let head_cy = y0 + 27.0;
    paint_icon(painter, Icon::PieChart, Rect::from_center_size(pos2(x0 + 26.0, head_cy), vec2(16.0, 16.0)), t.muted, 1.6);
    txt(painter, pos2(x0 + 42.0, head_cy), Align2::LEFT_CENTER, "Disk Usage", font_bold(17.0), t.text);
    let xr = Rect::from_center_size(pos2(x0 + w - 26.0, head_cy), vec2(28.0, 28.0));
    let xresp = ui.interact(xr, Id::new("ton_du_close_x"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if xresp.hovered() {
        painter.rect_filled(xr, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    }
    paint_icon(painter, Icon::Close, Rect::from_center_size(xr.center(), vec2(14.0, 14.0)), if xresp.hovered() { t.text } else { t.muted }, 1.7);
    if xresp.clicked() {
        action = Action::Close;
    }
    painter.line_segment([pos2(x0 + 1.0, y0 + 54.0), pos2(x0 + w - 1.0, y0 + 54.0)], Stroke::new(1.0_f32, t.dialog_line));

    let total: u64 = d.entries.iter().fold(0u64, |acc, e| acc.saturating_add(e.size));
    let inner_x = x0 + 24.0;
    let inner_w = w - 48.0;
    let title = ellipsize(painter, &d.title, &font_semibold(13.0), inner_w - 200.0);
    txt(painter, pos2(inner_x, y0 + 76.0), Align2::LEFT_CENTER, &title, font_semibold(13.0), t.text);
    let status = if d.pending > 0 {
        format!("Scanning… {} left", d.pending)
    } else {
        format!("Total · {} ({} bytes)", format_iec_size(total), total)
    };
    txt(painter, pos2(inner_x + inner_w, y0 + 76.0), Align2::RIGHT_CENTER, &status, font_medium(11.3), t.dialog_muted);
    let path_text = ellipsize_mid(painter, &d.path.display().to_string(), &font_mono(10.0), inner_w);
    txt(painter, pos2(inner_x, y0 + 94.0), Align2::LEFT_CENTER, &path_text, font_mono(10.0), t.faint);

    let table_top = y0 + 132.0;
    let table_bottom = y0 + h - 60.0;
    let size_right = x0 + w - 24.0 - 70.0;
    let share_right = x0 + w - 24.0 - 14.0;
    let header_cy = y0 + 118.0;
    txt(painter, pos2(inner_x + 12.0, header_cy), Align2::LEFT_CENTER, "Name", font_medium(11.0), t.dialog_muted);
    txt(painter, pos2(size_right, header_cy), Align2::RIGHT_CENTER, "Size", font_medium(11.0), t.dialog_muted);
    txt(painter, pos2(share_right, header_cy), Align2::RIGHT_CENTER, "Share", font_medium(11.0), t.dialog_muted);

    let container = Rect::from_min_max(pos2(inner_x, table_top), pos2(inner_x + inner_w, table_bottom));
    painter.rect_filled(container, 6.0, t.dialog_card);
    painter.rect_stroke(container.shrink(0.5), 6.0, Stroke::new(1.0_f32, t.dialog_line));

    ui.allocate_ui_at_rect(container.shrink(1.0), |ui| {
        ui.set_clip_rect(container.shrink(1.0));
        egui::ScrollArea::vertical()
            .id_source("ton_disk_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let avail_w = ui.available_width().max(120.0);
                if d.entries.is_empty() {
                    let (row, _) = ui.allocate_exact_size(vec2(avail_w, 80.0), Sense::hover());
                    txt(ui.painter(), row.center(), Align2::CENTER_CENTER, "Empty folder", font_regular(12.0), t.muted);
                    return;
                }
                for e in &d.entries {
                    let (row, _) = ui.allocate_exact_size(vec2(avail_w, 28.0), Sense::hover());
                    let p = ui.painter_at(row);
                    let cy = row.center().y;
                    let name_font = font_medium(12.2);
                    let nm = ellipsize(&p, &e.name, &name_font, (size_right - 120.0 - (row.left() + 12.0)).max(60.0));
                    let name_col = if e.done { t.text } else { t.muted };
                    clip_text(&p, Rect::from_min_size(pos2(row.left() + 12.0, row.top()), vec2((size_right - 126.0 - row.left()).max(60.0), row.height())), pos2(row.left() + 12.0, cy), Align2::LEFT_CENTER, &nm, name_font, name_col);
                    let (size_text, share_text, s_col) = if e.done {
                        let size = format!("{}{}", if e.incomplete { "≥ " } else { "" }, format_iec_size(e.size));
                        let share = if total > 0 { e.size as f64 / total as f64 * 100.0 } else { 0.0 };
                        (size, format!("{:.1}%", share), t.text)
                    } else {
                        ("…".to_string(), "—".to_string(), t.faint)
                    };
                    txt(&p, pos2(size_right, cy), Align2::RIGHT_CENTER, &size_text, font_mono(10.8), s_col);
                    txt(&p, pos2(share_right, cy), Align2::RIGHT_CENTER, &share_text, font_mono(10.8), t.muted);
                }
            });
    });

    if d.truncated {
        txt(painter, pos2(inner_x, table_bottom + 12.0), Align2::LEFT_CENTER, "Showing first items only", font_regular(10.5), t.faint);
    }
    let close_r = Rect::from_min_size(pos2(inner_x + inner_w - 78.0, y0 + h - 48.0), vec2(78.0, 34.0));
    if button(ui, painter, t, close_r, "ton_du_close", "Close", None, BtnKind::Secondary, true) || esc || clicked_out || xresp.clicked() {
        action = Action::Close;
    }
    if action != Action::None {
        Some(action)
    } else {
        None
    }
}

/* ======================= PROMPT ======================= */

#[allow(clippy::too_many_arguments)]
fn draw_prompt(
    ui: &mut Ui,
    painter: &eframe::egui::Painter,
    t: &Theme,
    screen: Rect,
    p: &mut Prompt,
    focus: bool,
    enter: bool,
    esc: bool,
    clicked_out: bool,
) -> Option<Action> {
    let cw = 446.0_f32.min(screen.width() - 24.0);
    let ch = 268.0_f32;
    let card = Rect::from_center_size(screen.center(), vec2(cw, ch));
    painter.rect_filled(card, 10.0, t.dialog_bg);
    painter.rect_stroke(card.shrink(0.5), 10.0, Stroke::new(1.0_f32, t.dialog_line));
    let _card_block = ui.interact(card, Id::new("ton_dialog_card_block"), Sense::click());

    let x = card.left() + 24.0;
    let inner = cw - 48.0;
    let top = card.top();
    txt(painter, pos2(x + 1.0, top + 26.0), Align2::LEFT_CENTER, &p.title, font_bold(17.0), t.text);
    let hint = ellipsize(painter, &p.hint, &font_regular(11.8), inner - 2.0);
    txt(painter, pos2(x + 1.0, top + 46.0), Align2::LEFT_TOP, &hint, font_regular(11.8), t.dialog_muted);
    painter.line_segment([pos2(card.left() + 1.0, top + 72.0), pos2(card.right() - 1.0, top + 72.0)], Stroke::new(1.0_f32, t.dialog_line));

    txt(painter, pos2(x + 1.0, top + 94.0), Align2::LEFT_CENTER, &p.label, font_medium(11.0), t.dialog_muted);
    let input = Rect::from_min_size(pos2(x, top + 106.0), vec2(inner, 40.0));
    painter.rect_filled(input, 5.0, t.input_bg);
    let resp = text_edit_at(ui, input.shrink2(vec2(12.0, 10.0)), "ton_dialog_input", &mut p.value, font_semibold(13.5), t.text, "", t.faint, focus);
    let border_col = if !p.error.is_empty() {
        t.danger
    } else if resp.has_focus() {
        with_alpha(t.accent, 0.9)
    } else {
        t.input_stroke
    };
    painter.rect_stroke(input, 5.0, Stroke::new(if resp.has_focus() { 1.5_f32 } else { 1.0_f32 }, border_col));
    if !p.error.is_empty() {
        let err = ellipsize(painter, &p.error, &font_semibold(11.2), inner - 2.0);
        txt(painter, pos2(x + 1.0, top + 160.0), Align2::LEFT_CENTER, &err, font_semibold(11.2), t.danger_strong);
    }

    let by = card.bottom() - 52.0;
    let cancel_w = 84.0;
    let confirm_w = 108.0;
    let cancel_r = Rect::from_min_size(pos2(card.right() - 24.0 - confirm_w - 8.0 - cancel_w, by), vec2(cancel_w, 34.0));
    let confirm_r = Rect::from_min_size(pos2(card.right() - 24.0 - confirm_w, by), vec2(confirm_w, 34.0));

    let mut action = Action::None;
    if button(ui, painter, t, cancel_r, "ton_dlg_cancel", "Cancel", None, BtnKind::Secondary, true) || esc || clicked_out {
        action = Action::Close;
    }
    if button(ui, painter, t, confirm_r, "ton_dlg_ok", &p.confirm, None, BtnKind::Accent, true) || enter {
        action = Action::Submit;
    }
    if action != Action::None {
        Some(action)
    } else {
        None
    }
}

/* ======================= PROPERTIES ======================= */

#[allow(clippy::too_many_arguments)]
fn draw_properties(
    ui: &mut Ui,
    painter: &eframe::egui::Painter,
    t: &Theme,
    screen: Rect,
    p: &mut PropsDialog,
    esc: bool,
    clicked_out: bool,
    custom_icon: Option<&eframe::egui::TextureHandle>,
    icon_busy: bool,
    has_custom_icon: bool,
) -> Option<Action> {
    let cw = 636.0_f32.min(screen.width() - 16.0);
    let ch = 664.0_f32;
    let card = Rect::from_center_size(screen.center(), vec2(cw, ch));
    let x0 = card.left();
    let y0 = card.top();
    let w = card.width();
    let mut action = Action::None;

    painter.rect_filled(card, 14.0, t.dialog_bg);
    painter.rect_stroke(card.shrink(0.5), 14.0, Stroke::new(1.0_f32, t.dialog_line));
    let _card_block = ui.interact(card, Id::new("ton_dialog_card_block"), Sense::click());

    /* Заголовок */
    let head_cy = y0 + 28.0;
    paint_icon(painter, Icon::File, Rect::from_center_size(pos2(x0 + 27.0, head_cy), vec2(15.0, 15.0)), t.muted, 1.6);
    txt(painter, pos2(x0 + 44.0, head_cy), Align2::LEFT_CENTER, "Properties", font_bold(17.0), t.text);
    let xr = Rect::from_center_size(pos2(x0 + w - 27.0, head_cy), vec2(30.0, 30.0));
    let xresp = ui.interact(xr, Id::new("ton_props_close_x"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if xresp.hovered() {
        painter.rect_filled(xr, 6.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    }
    paint_icon(painter, Icon::Close, Rect::from_center_size(xr.center(), vec2(15.0, 15.0)), if xresp.hovered() { t.text } else { t.muted }, 1.7);
    if xresp.clicked() {
        action = Action::Close;
    }
    painter.line_segment([pos2(x0 + 1.0, y0 + 56.0), pos2(x0 + w - 1.0, y0 + 56.0)], Stroke::new(1.0_f32, t.dialog_line));

    /* Иконка, имя, тип */
    let icon_c = pos2(x0 + 52.0, y0 + 93.0);
    if let Some(tex) = custom_icon {
        paint_fit_texture(painter, tex, Rect::from_center_size(icon_c, vec2(38.0, 38.0)));
    } else if p.data.is_dir {
        paint_folder_filled(painter, Rect::from_center_size(pos2(icon_c.x, icon_c.y + 1.0), vec2(34.0, 28.0)), t);
    } else {
        paint_file_filled(painter, Rect::from_center_size(icon_c, vec2(24.0, 30.0)), t);
    }
    let name_font = font_bold(16.5);
    let name_max = w - 88.0 - 190.0 - 52.0;
    let nm = ellipsize(painter, &p.data.name, &name_font, name_max);
    txt(painter, pos2(x0 + 86.0, y0 + 84.0), Align2::LEFT_CENTER, &nm, name_font, t.text);
    let sub = ellipsize(painter, &p.data.type_label, &font_regular(11.8), name_max);
    txt(painter, pos2(x0 + 86.0, y0 + 104.0), Align2::LEFT_CENTER, &sub, font_regular(11.8), t.dialog_muted);
    if !p.icon_error.is_empty() {
        let err = ellipsize(painter, &p.icon_error, &font_semibold(10.6), name_max);
        txt(painter, pos2(x0 + 86.0, y0 + 123.0), Align2::LEFT_CENTER, &err, font_semibold(10.6), t.danger_strong);
    }
    let chg_r = Rect::from_min_size(pos2(x0 + w - 28.0 - 108.0, y0 + 77.0), vec2(108.0, 32.0));
    let chg_label = if icon_busy { "Choosing…" } else { "Change Icon..." };
    if button(ui, painter, t, chg_r, "ton_props_change_icon", chg_label, None, BtnKind::Secondary, !icon_busy) {
        action = Action::ChangeIcon;
    }
    if has_custom_icon {
        let reset_r = Rect::from_min_size(pos2(chg_r.left() - 6.0 - 72.0, y0 + 77.0), vec2(72.0, 32.0));
        if button(ui, painter, t, reset_r, "ton_props_reset_icon", "Reset", None, BtnKind::Secondary, true) {
            action = Action::ResetIcon;
        }
    }

    /* Вкладки */
    let tabs_w = 264.0;
    let tabs_r = Rect::from_min_size(pos2(x0 + (w - tabs_w) / 2.0, y0 + 142.0), vec2(tabs_w, 40.0));
    painter.rect_filled(tabs_r, 6.0, t.tab_inactive);
    for (i, (tab, label)) in [(PropsTab::General, "General"), (PropsTab::Permissions, "Permissions")].iter().enumerate() {
        let seg = Rect::from_min_size(pos2(tabs_r.left() + i as f32 * (tabs_w / 2.0), tabs_r.top()), vec2(tabs_w / 2.0, 40.0));
        let active = p.tab == *tab;
        let resp = ui.interact(seg, Id::new(("ton_props_tab", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if active {
            let r = if i == 0 {
                egui::Rounding { nw: 6.0, sw: 6.0, ne: 0.0, se: 0.0 }
            } else {
                egui::Rounding { nw: 0.0, sw: 0.0, ne: 6.0, se: 6.0 }
            };
            painter.rect_filled(seg, r, t.tab_active);
        } else if resp.hovered() {
            painter.rect_filled(seg, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10));
        }
        let (fg, f) = if active { (t.tab_active_text, font_semibold(13.2)) } else { (t.tab_inactive_text, font_medium(13.2)) };
        txt(painter, seg.center(), Align2::CENTER_CENTER, label, f, fg);
        if resp.clicked() && !active {
            p.tab = *tab;
        }
    }

    let content_x = x0 + 28.0;
    let content_w = w - 56.0;
    let top = y0 + 194.0;

    match p.tab {
        PropsTab::General => {
            /* Details */
            let c1 = Rect::from_min_size(pos2(content_x, top), vec2(content_w, 242.0));
            painter.rect_filled(c1, 8.0, t.dialog_card);
            painter.rect_stroke(c1.shrink(0.5), 8.0, Stroke::new(1.0_f32, t.dialog_line));
            txt(painter, pos2(c1.left() + 20.0, c1.top() + 24.0), Align2::LEFT_CENTER, "Details", font_semibold(15.2), t.text);
            let rows: [(&str, String); 8] = [
                ("Location", p.data.location.clone()),
                ("MIME", p.data.mime.clone()),
                ("Modified", format_datetime(p.data.modified)),
                ("Owner", p.data.owner.clone()),
                ("Group", p.data.group.clone()),
                ("Permissions", format!("{:04o}", p.data.mode)),
                ("Created", format_datetime(p.data.created)),
                ("Accessed", format_datetime(p.data.accessed)),
            ];
            let label_x = c1.left() + 20.0;
            let value_x = c1.left() + 122.0;
            let value_max = c1.right() - 20.0 - value_x;
            let row_font = font_mono(10.8);
            for (i, (label, value)) in rows.iter().enumerate() {
                let cy = c1.top() + 52.0 + i as f32 * 23.0;
                txt(painter, pos2(label_x, cy), Align2::LEFT_CENTER, label, row_font.clone(), t.dialog_muted);
                let shown = if i == 0 { ellipsize_mid(painter, value, &row_font, value_max) } else { ellipsize(painter, value, &row_font, value_max) };
                clip_text(painter, Rect::from_min_max(pos2(value_x, cy - 12.0), pos2(c1.right() - 16.0, cy + 12.0)), pos2(value_x, cy), Align2::LEFT_CENTER, &shown, row_font.clone(), t.text);
            }

            /* Contents */
            let c2 = Rect::from_min_size(pos2(content_x, top + 256.0), vec2(content_w, 142.0));
            painter.rect_filled(c2, 8.0, t.dialog_card);
            painter.rect_stroke(c2.shrink(0.5), 8.0, Stroke::new(1.0_f32, t.dialog_line));
            txt(painter, pos2(c2.left() + 20.0, c2.top() + 24.0), Align2::LEFT_CENTER, "Contents", font_semibold(15.2), t.text);
            let line_font = font_mono(10.8);
            let stats = p.contents.unwrap_or_default();
            let calc = if p.contents_done {
                format!("Calculated · {} ({} bytes)", format_iec_size(stats.bytes), stats.bytes)
            } else {
                format!("Calculating… {} so far ({} bytes)", format_iec_size(stats.bytes), stats.bytes)
            };
            txt(painter, pos2(c2.left() + 20.0, c2.top() + 52.0), Align2::LEFT_CENTER, &calc, line_font.clone(), t.text);
            let counts = format!(
                "{} · {} · {} · {}",
                stat_word(stats.files, "file", "files"),
                stat_word(stats.folders, "folder", "folders"),
                stat_word(stats.links, "link", "links"),
                stat_word(stats.other, "other", "other")
            );
            txt(painter, pos2(c2.left() + 20.0, c2.top() + 70.0), Align2::LEFT_CENTER, &counts, line_font.clone(), t.text);
            txt(painter, pos2(c2.left() + 20.0, c2.top() + 88.0), Align2::LEFT_CENTER, "Includes hidden items and subfolders. Links are not followed.", font_mono(10.2), t.dialog_muted);
            let du_r = Rect::from_min_size(pos2(c2.left() + 20.0, c2.top() + 100.0), vec2(126.0, 32.0));
            if button(ui, painter, t, du_r, "ton_props_disk_usage", "Disk Usage", Some(Icon::PieChart), BtnKind::Secondary, p.data.is_dir) {
                action = Action::OpenDiskUsage;
            }
        }
        PropsTab::Permissions => {
            let c1 = Rect::from_min_size(pos2(content_x, top), vec2(content_w, 336.0));
            painter.rect_filled(c1, 8.0, t.dialog_card);
            painter.rect_stroke(c1.shrink(0.5), 8.0, Stroke::new(1.0_f32, t.dialog_line));
            txt(painter, pos2(c1.left() + 20.0, c1.top() + 24.0), Align2::LEFT_CENTER, "Permissions", font_semibold(15.2), t.text);
            let mono = font_mono(10.8);
            let new_mode = (p.data.mode & !0o777) | (p.perm_bits & 0o777);
            txt(painter, pos2(c1.left() + 20.0, c1.top() + 58.0), Align2::LEFT_CENTER, "Mode", mono.clone(), t.dialog_muted);
            txt(painter, pos2(c1.left() + 122.0, c1.top() + 58.0), Align2::LEFT_CENTER, &format!("{:04o}", new_mode), mono.clone(), t.text);
            txt(painter, pos2(c1.left() + 20.0, c1.top() + 80.0), Align2::LEFT_CENTER, "Symbolic", mono.clone(), t.dialog_muted);
            txt(painter, pos2(c1.left() + 122.0, c1.top() + 80.0), Align2::LEFT_CENTER, &symbolic_mode(p.data.is_dir, new_mode & 0o777), mono.clone(), t.text);

            let col_x = [c1.left() + 204.0, c1.left() + 304.0, c1.left() + 404.0];
            let heads = ["Read", "Write", "Execute"];
            for (i, h) in heads.iter().enumerate() {
                txt(painter, pos2(col_x[i] + 2.0, c1.top() + 118.0), Align2::CENTER_CENTER, h, font_medium(11.2), t.dialog_muted);
            }
            let rows: [(&str, u32); 3] = [("Owner", 6), ("Group", 3), ("Others", 0)];
            for (ri, (label, shift)) in rows.iter().enumerate() {
                let cy = c1.top() + 154.0 + ri as f32 * 36.0;
                txt(painter, pos2(c1.left() + 24.0, cy), Align2::LEFT_CENTER, label, font_medium(12.8), t.text);
                for col in 0..3 {
                    let bit = 4u32 >> col;
                    let checked = (p.perm_bits >> shift) & bit != 0;
                    let cr = Rect::from_center_size(pos2(col_x[col] + 2.0, cy), vec2(30.0, 30.0));
                    if checkbox(ui, painter, t, cr, ("ton_perm_cb", ri, col), checked) {
                        p.perm_bits ^= bit << shift;
                        p.perm_error.clear();
                    }
                }
            }
            txt(painter, pos2(c1.left() + 20.0, c1.top() + 264.0), Align2::LEFT_CENTER, "Changes affect this item only. Links are not followed.", font_mono(10.2), t.dialog_muted);
            if !p.perm_error.is_empty() {
                let e = ellipsize(painter, &p.perm_error, &font_semibold(11.2), c1.width() - 40.0);
                txt(painter, pos2(c1.left() + 20.0, c1.top() + 286.0), Align2::LEFT_CENTER, &e, font_semibold(11.2), t.danger_strong);
            }
            let changed = (p.perm_bits & 0o777) != (p.data.mode & 0o777);
            let apply_r = Rect::from_min_size(pos2(c1.right() - 20.0 - 92.0, c1.top() + 292.0), vec2(92.0, 32.0));
            let reset_r = Rect::from_min_size(pos2(apply_r.left() - 8.0 - 84.0, c1.top() + 292.0), vec2(84.0, 32.0));
            if button(ui, painter, t, reset_r, "ton_perm_reset", "Reset", None, BtnKind::Secondary, changed) {
                p.perm_bits = p.data.mode & 0o777;
                p.perm_error.clear();
            }
            if button(ui, painter, t, apply_r, "ton_perm_apply", "Apply", None, BtnKind::Accent, changed) {
                action = Action::ApplyPerm;
            }
        }
    }

    /* Close */
    let close_r = Rect::from_min_size(pos2(x0 + w - 28.0 - 78.0, y0 + 606.0), vec2(78.0, 36.0));
    if button(ui, painter, t, close_r, "ton_props_close", "Close", None, BtnKind::Secondary, true) || esc || clicked_out {
        action = Action::Close;
    }
    if action != Action::None {
        Some(action)
    } else {
        None
    }
}
