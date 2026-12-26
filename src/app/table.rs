// Главный экран: фон из обоев, простая верхняя панель, таблица файлов
// (Name / Type / Size / Modified) и контекстные меню.

use super::paint::*;
use super::TonApp;
use crate::icons::{paint_icon, Icon};
use crate::mime;
use crate::model::*;
use crate::theme::{with_alpha, Theme};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Context, CursorIcon, Rect, Sense, Stroke, Ui};
use std::path::PathBuf;

#[derive(Clone, Copy)]
struct Cols {
    icon_x: f32,
    name_x: f32,
    name_max: f32,
    type_x: f32,
    type_max: f32,
    size_right: f32,
    mod_right: f32,
}

fn cols_for(full_left: f32, width: f32) -> Cols {
    let right = full_left + width - 20.0;
    let mod_right = right;
    let mod_left = right - 118.0;
    let size_right = mod_left - 22.0;
    let size_left = size_right - 104.0;
    let type_right = size_left - 24.0;
    let type_x = type_right - 170.0;
    let icon_x = full_left + 20.0;
    let name_x = icon_x + 28.0;
    let name_max = (type_x - 16.0 - name_x).max(120.0);
    Cols { icon_x, name_x, name_max, type_x, type_max: 170.0, size_right, mod_right }
}

#[derive(Clone)]
pub(super) enum ItemAction {
    Open,
    Rename,
    Copy,
    Cut,
    PasteIntoDir(PathBuf),
    Trash,
    Properties,
}

#[derive(Clone, Copy)]
pub(super) enum BlankAction {
    NewFolder,
    NewFile,
    Paste,
    Refresh,
    ToggleHidden,
    OpenTone,
    OpenSettings,
}

impl TonApp {
    pub(super) fn draw_main(&mut self, ui: &mut Ui, ctx: &Context, t: &Theme) {
        let full = ui.max_rect();
        self.paint_background(ui, full, t);
        let mut rect = full;
        if self.prefs.places_enabled {
            let panel = Rect::from_min_max(full.min, pos2(full.left() + PLACES_W, full.bottom()));
            self.draw_places_panel(ui, t, panel);
            rect = Rect::from_min_max(pos2(panel.right(), full.top()), full.max);
        }
        self.draw_main_content(ui, ctx, t, rect);
    }

    fn draw_main_content(&mut self, ui: &mut Ui, ctx: &Context, t: &Theme, rect: Rect) {
        let p = ui.painter_at(rect);

        self.draw_topbar(ui, &p, t, rect);

        let mut table_top = rect.top() + TOPBAR_H + 4.0;
        if self.search_open {
            let srect = Rect::from_min_size(pos2(rect.left() + PAD, rect.top() + TOPBAR_H + 2.0), vec2(rect.width() - 2.0 * PAD, 34.0));
            self.draw_search_bar(ui, t, srect);
            table_top += 40.0;
        }

        let header = Rect::from_min_size(pos2(rect.left(), table_top), vec2(rect.width(), TABLE_HEAD_H));
        self.draw_table_header(ui, t, header);

        let body_bottom = rect.bottom() - if self.truncated { 22.0 } else { 6.0 };
        let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), pos2(rect.right(), body_bottom));
        if self.truncated && self.list_error.is_none() {
            txt(
                &p,
                pos2(rect.left() + PAD, rect.bottom() - 11.0),
                Align2::LEFT_CENTER,
                &format!("Showing first {} items", crate::fs_ops::MAX_ITEMS),
                font_regular(10.5),
                t.faint,
            );
        }
        if let Some(err) = self.list_error.clone() {
            self.draw_empty(ui, t, body, EmptyKind::Error(err));
        } else if self.order.is_empty() {
            let kind = if self.search_open && !self.search.trim().is_empty() { EmptyKind::Search } else { EmptyKind::Empty };
            self.draw_empty(ui, t, body, kind);
        } else {
            self.draw_rows(ui, ctx, t, body);
        }
    }

    fn paint_background(&self, ui: &Ui, rect: Rect, t: &Theme) {
        let p = ui.painter_at(rect);
        if let Some(tex) = self.active_backdrop() {
            let tex = tex.clone();
            p.rect_filled(rect, 0.0, t.bg);
            paint_cover_image(ui, &tex, rect, 0.0);
        } else {
            p.rect_filled(rect, 0.0, t.bg);
        }
    }

    /* ======================= ВЕРХНЯЯ ПАНЕЛЬ ======================= */

    fn draw_topbar(&mut self, ui: &mut Ui, p: &eframe::egui::Painter, t: &Theme, rect: Rect) {
        let cy = rect.top() + TOPBAR_H / 2.0;
        let mut nav_to: Option<PathBuf> = None;
        // Кнопка панели Places (как в Dolphin), затем назад / вперёд / наверх.
        let toggle_r = Rect::from_center_size(pos2(rect.left() + 26.0, cy), vec2(28.0, 28.0));
        if icon_button(
            ui,
            p,
            t,
            toggle_r,
            "ton_places_toggle",
            Icon::Sidebar,
            self.prefs.places_enabled,
            if self.prefs.places_enabled { "Hide Places panel (F9)" } else { "Show Places panel (F9)" },
            true,
        ) {
            self.toggle_places_panel();
        }
        let base = rect.left() + 46.0;
        let crumbs_start = base + 88.0;
        let back_r = Rect::from_center_size(pos2(base + 13.0, cy), vec2(26.0, 26.0));
        let fwd_r = Rect::from_center_size(pos2(base + 40.0, cy), vec2(26.0, 26.0));
        let up_r = Rect::from_center_size(pos2(base + 67.0, cy), vec2(26.0, 26.0));
        if icon_button(ui, p, t, back_r, "ton_nav_back", Icon::Back, false, "Back (Alt+←)", self.hist_pos > 0) {
            self.go_history(-1);
        }
        if icon_button(ui, p, t, fwd_r, "ton_nav_fwd", Icon::Forward, false, "Forward (Alt+→)", self.hist_pos + 1 < self.history.len()) {
            self.go_history(1);
        }
        if icon_button(ui, p, t, up_r, "ton_nav_up", Icon::Up, false, "Up (Alt+↑)", self.current.parent().is_some()) {
            self.go_up();
        }

        // Правая группа: скрытые, поиск, новая папка, «Tone», «Settings».
        let settings_w = 60.0;
        let settings_r = Rect::from_min_size(pos2(rect.right() - PAD - settings_w, cy - 13.0), vec2(settings_w, 26.0));
        let tone_w = 46.0;
        let tone_r = Rect::from_min_size(pos2(settings_r.left() - 2.0 - tone_w, cy - 13.0), vec2(tone_w, 26.0));
        let mut rx = tone_r.left() - 4.0;
        let newf_r = Rect::from_center_size(pos2(rx - 14.0, cy), vec2(28.0, 28.0));
        rx = newf_r.left() - 2.0;
        let search_r = Rect::from_center_size(pos2(rx - 14.0, cy), vec2(28.0, 28.0));
        rx = search_r.left() - 2.0;
        let hidden_r = Rect::from_center_size(pos2(rx - 14.0, cy), vec2(28.0, 28.0));
        let more_left = hidden_r.left();

        // Хлебные крошки.
        let segs = self.breadcrumbs();
        let crumb_area = Rect::from_min_max(pos2(crumbs_start, cy - 13.0), pos2(more_left - 12.0, cy + 13.0));
        if !segs.is_empty() && crumb_area.width() > 60.0 {
            let font = font_medium(12.2);
            let widths: Vec<f32> = segs.iter().map(|(l, _)| text_w(p, l, &font) + 12.0).collect();
            let sep = 12.0;
            let total: f32 = widths.iter().sum::<f32>() + sep * segs.len().saturating_sub(1) as f32;
            let mut items: Vec<(Option<usize>, bool)> = Vec::new();
            if total <= crumb_area.width() {
                for i in 0..segs.len() {
                    items.push((Some(i), i + 1 < segs.len()));
                }
            } else {
                items.push((Some(0), true));
                let mut tail: Vec<usize> = Vec::new();
                let mut used = widths[0] + sep + 20.0 + sep;
                for i in (1..segs.len()).rev() {
                    let w = text_w(p, &segs[i].0, &font) + 12.0 + sep;
                    if used + w > crumb_area.width() && !tail.is_empty() {
                        break;
                    }
                    used += w;
                    tail.push(i);
                }
                tail.reverse();
                items.push((None, true));
                for (k, i) in tail.iter().enumerate() {
                    items.push((Some(*i), k + 1 < tail.len()));
                }
            }
            let cp = p.with_clip_rect(crumb_area);
            let mut x = crumb_area.left();
            for (k, (idx_opt, has_sep)) in items.iter().enumerate() {
                match idx_opt {
                    Some(idx) => {
                        let (label, path) = &segs[*idx];
                        let last = *idx + 1 == segs.len();
                        let w = text_w(&cp, label, &font) + 12.0;
                        let r = Rect::from_min_size(pos2(x, cy - 12.0), vec2(w, 24.0));
                        let resp = ui
                            .interact(r, ui.id().with(("ton_crumb", k, idx)), Sense::click())
                            .on_hover_cursor(if last { CursorIcon::Default } else { CursorIcon::PointingHand });
                        if !last && resp.hovered() {
                            cp.rect_filled(r, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14));
                        }
                        let col = if last || resp.hovered() { t.text } else { t.muted };
                        txt(&cp, pos2(x + w / 2.0, cy), Align2::CENTER_CENTER, label, font.clone(), col);
                        if resp.clicked() && !last {
                            nav_to = Some(path.clone());
                        }
                        x += w;
                    }
                    None => {
                        txt(&cp, pos2(x + 10.0, cy), Align2::CENTER_CENTER, "…", font_medium(12.2), t.faint);
                        x += 20.0;
                    }
                }
                if *has_sep {
                    paint_icon(&cp, Icon::ChevronRight, Rect::from_center_size(pos2(x + 6.0, cy), vec2(9.0, 9.0)), t.faint, 1.5);
                    x += sep;
                }
            }
        }

        if icon_button(ui, p, t, hidden_r, "ton_top_hidden", if self.prefs.show_hidden { Icon::Eye } else { Icon::EyeOff }, self.prefs.show_hidden, if self.prefs.show_hidden { "Hide hidden files (Ctrl+H)" } else { "Show hidden files (Ctrl+H)" }, true) {
            self.toggle_hidden();
        }
        if icon_button(ui, p, t, search_r, "ton_top_search", Icon::Search, self.search_open, if self.search_open { "Close search (Esc)" } else { "Search in folder (Ctrl+F)" }, true) {
            self.toggle_search();
        }
        if icon_button(ui, p, t, newf_r, "ton_top_new_folder", Icon::FolderPlus, false, "New Folder (Ctrl+Shift+N)", true) {
            self.open_new_folder_dialog();
        }

        // Обычная текстовая кнопка «Tone» без плашек и точек.
        let tr = ui
            .interact(tone_r, ui.id().with("ton_tone_btn"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Wallpaper color and presets");
        if tr.hovered() {
            p.rect_filled(tone_r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
        }
        txt(p, tone_r.center(), Align2::CENTER_CENTER, "Tone", font_medium(12.2), if tr.hovered() { t.text } else { t.muted });
        if tr.clicked() {
            self.open_tone_dialog();
        }

        // Обычная текстовая кнопка «Settings».
        let sr = ui
            .interact(settings_r, ui.id().with("ton_settings_btn"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Settings");
        if sr.hovered() {
            p.rect_filled(settings_r, 5.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
        }
        txt(p, settings_r.center(), Align2::CENTER_CENTER, "Settings", font_medium(12.2), if sr.hovered() { t.text } else { t.muted });
        if sr.clicked() {
            self.open_settings_dialog();
        }

        if let Some(path) = nav_to {
            self.navigate_to(path, true);
        }
    }

    fn draw_search_bar(&mut self, ui: &mut Ui, t: &Theme, rect: Rect) {
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 5.0, with_alpha(t.input_bg, 0.94));
        paint_icon(&p, Icon::Search, Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(14.0, 14.0)), t.muted, 1.6);
        let text_rect = Rect::from_min_max(pos2(rect.left() + 34.0, rect.top() + 8.0), pos2(rect.right() - 36.0, rect.bottom() - 8.0));
        let focus_flag = self.search_focus;
        self.search_focus = false;
        let before = self.search.clone();
        let resp = text_edit_at(ui, text_rect, "ton_search_input", &mut self.search, font_medium(13.0), t.text, "Search in folder…", t.faint, focus_flag);
        if self.search != before {
            self.rebuild_order_public();
            self.scroll_reset = true;
        }
        let border = if resp.has_focus() { with_alpha(t.accent, 0.8) } else { t.input_stroke };
        p.rect_stroke(rect, 5.0, Stroke::new(1.0_f32, border));
        if !self.search.is_empty() {
            let cr = Rect::from_center_size(pos2(rect.right() - 17.0, rect.center().y), vec2(24.0, 24.0));
            if icon_button(ui, &p, t, cr, "ton_search_clear", Icon::Close, false, "Clear", true) {
                self.search.clear();
                self.rebuild_order_public();
                self.search_focus = true;
                self.scroll_reset = true;
            }
        }
    }

    /* ======================= ЗАГОЛОВОК ТАБЛИЦЫ ======================= */

    fn draw_table_header(&mut self, ui: &mut Ui, t: &Theme, rect: Rect) {
        let p = ui.painter_at(rect);
        let c = cols_for(rect.left(), rect.width());
        let cy = rect.center().y;
        let f = font_medium(11.2);
        let mut toggle: Option<SortKey> = None;

        // Name
        let active = self.prefs.sort_key == SortKey::Name;
        let x = c.icon_x;
        let w = 280.0_f32.min(c.type_x - c.icon_x - 12.0).max(80.0);
        let r = Rect::from_min_size(pos2(x - 6.0, rect.top() + 3.0), vec2(w, rect.height() - 6.0));
        let resp = ui.interact(r, ui.id().with("ton_sort_name"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let col = if active || resp.hovered() { t.text } else { t.muted };
        let mut tx = x;
        if active {
            paint_icon(&p, if self.prefs.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(tx + 5.0, cy), vec2(10.0, 10.0)), t.text, 1.7);
            tx += 13.0;
        }
        txt(&p, pos2(tx, cy), Align2::LEFT_CENTER, "Name", f.clone(), col);
        if resp.clicked() {
            toggle = Some(SortKey::Name);
        }

        // Type
        let active = self.prefs.sort_key == SortKey::Type;
        let r = Rect::from_min_size(pos2(c.type_x - 6.0, rect.top() + 3.0), vec2(c.type_max + 12.0, rect.height() - 6.0));
        let resp = ui.interact(r, ui.id().with("ton_sort_type"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let col = if active || resp.hovered() { t.text } else { t.muted };
        let mut tx = c.type_x;
        if active {
            paint_icon(&p, if self.prefs.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(tx + 5.0, cy), vec2(10.0, 10.0)), t.text, 1.7);
            tx += 13.0;
        }
        txt(&p, pos2(tx, cy), Align2::LEFT_CENTER, "Type", f.clone(), col);
        if resp.clicked() {
            toggle = Some(SortKey::Type);
        }

        // Size
        let active = self.prefs.sort_key == SortKey::Size;
        let tw = text_w(&p, "Size", &f);
        let r = Rect::from_min_size(pos2(c.size_right - tw - 28.0, rect.top() + 3.0), vec2(tw + 34.0, rect.height() - 6.0));
        let resp = ui.interact(r, ui.id().with("ton_sort_size"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let col = if active || resp.hovered() { t.text } else { t.muted };
        if active {
            paint_icon(&p, if self.prefs.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(c.size_right - tw - 9.0, cy), vec2(10.0, 10.0)), t.text, 1.7);
        }
        txt(&p, pos2(c.size_right, cy), Align2::RIGHT_CENTER, "Size", f.clone(), col);
        if resp.clicked() {
            toggle = Some(SortKey::Size);
        }

        // Modified
        let active = self.prefs.sort_key == SortKey::Modified;
        let tw = text_w(&p, "Modified", &f);
        let r = Rect::from_min_size(pos2(c.mod_right - tw - 28.0, rect.top() + 3.0), vec2(tw + 34.0, rect.height() - 6.0));
        let resp = ui.interact(r, ui.id().with("ton_sort_modified"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let col = if active || resp.hovered() { t.text } else { t.muted };
        if active {
            paint_icon(&p, if self.prefs.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(c.mod_right - tw - 9.0, cy), vec2(10.0, 10.0)), t.text, 1.7);
        }
        txt(&p, pos2(c.mod_right, cy), Align2::RIGHT_CENTER, "Modified", f, col);
        if resp.clicked() {
            toggle = Some(SortKey::Modified);
        }

        p.line_segment(
            [pos2(rect.left() + PAD, rect.bottom() - 0.5), pos2(rect.right() - PAD, rect.bottom() - 0.5)],
            Stroke::new(1.0_f32, t.line),
        );

        if let Some(key) = toggle {
            if self.prefs.sort_key == key {
                self.prefs.sort_asc = !self.prefs.sort_asc;
            } else {
                self.prefs.sort_key = key;
                self.prefs.sort_asc = matches!(key, SortKey::Name | SortKey::Type);
            }
            self.resort_public();
            self.save_prefs_public();
            self.scroll_reset_public();
        }
    }

    /* ======================= СТРОКИ ======================= */

    fn draw_rows(&mut self, ui: &mut Ui, ctx: &Context, t: &Theme, rect: Rect) {
        let order = self.order.clone();
        let reset = self.scroll_reset;
        self.scroll_reset = false;
        let mut pending: Option<(ItemAction, FileItem)> = None;

        ui.allocate_ui_at_rect(rect, |ui| {
            let mut area = egui::ScrollArea::vertical().id_source("ton_table_scroll").auto_shrink([false; 2]);
            if reset {
                area = area.vertical_scroll_offset(0.0);
            }
            area.show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                let full_w = ui.available_width().max(240.0);
                let c = cols_for(rect.left(), full_w);
                for &idx in &order {
                    let item = self.items[idx].clone();
                    let (row_full, _) = ui.allocate_exact_size(vec2(full_w, ROW_STEP), Sense::hover());
                    let bg = Rect::from_min_size(pos2(row_full.left() + 12.0, row_full.top() + 1.0), vec2(full_w - 24.0, ROW_BG_H));
                    let resp = ui
                        .interact(bg, ui.id().with(("ton_row", &item.path)), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let mods = ui.input(|i| i.modifiers);
                    let open_requested = self.apply_pointer_selection(&resp, &item, mods);
                    let selected = self.selected.contains(&item.path);
                    let cut = self.is_cut_public(&item.path);
                    let hovered = resp.hovered();
                    let p = ui.painter_at(bg);
                    let cy = bg.center().y;

                    if selected {
                        p.rect_filled(bg, 4.0, if hovered { t.selected_hover } else { t.selected });
                    } else if hovered {
                        p.rect_filled(bg, 4.0, t.row_hover);
                    }

                    let mut tcut = *t;
                    if cut {
                        tcut.folder = with_alpha(t.folder, 0.4);
                        tcut.folder_back = with_alpha(t.folder_back, 0.4);
                        tcut.file_icon = with_alpha(t.file_icon, 0.4);
                        tcut.file_fold = with_alpha(t.file_fold, 0.4);
                    }
                    if let Some(tex) = self.custom_icon_tex_public(&item.path) {
                        paint_fit_texture(&p, &tex, Rect::from_center_size(pos2(c.icon_x + 10.0, cy), vec2(20.0, 20.0)));
                    } else if item.is_dir {
                        paint_folder_filled(&p, Rect::from_center_size(pos2(c.icon_x + 10.0, cy + 0.5), vec2(20.0, 17.0)), &tcut);
                    } else {
                        paint_file_filled(&p, Rect::from_center_size(pos2(c.icon_x + 10.0, cy), vec2(16.0, 19.0)), &tcut);
                    }

                    let name_font = font_medium(13.2);
                    let name_col = if cut { with_alpha(t.text, 0.45) } else { t.text };
                    let name = ellipsize(&p, &item.name, &name_font, c.name_max);
                    clip_text(&p, Rect::from_min_size(pos2(c.name_x, bg.top()), vec2(c.name_max + 2.0, bg.height())), pos2(c.name_x, cy), Align2::LEFT_CENTER, &name, name_font, name_col);

                    let type_label = self.type_label(&item);
                    let type_label = ellipsize(&p, &type_label, &font_mono(11.2), c.type_max);
                    txt(&p, pos2(c.type_x, cy), Align2::LEFT_CENTER, &type_label, font_mono(11.2), if cut { with_alpha(t.muted, 0.45) } else { t.muted });

                    let (size_text, size_col) = if item.is_dir {
                        if let Some(st) = self.size_ready.get(&item.path) {
                            (st.size_text(), t.text)
                        } else if self.size_pending.contains(&item.path) {
                            ("…".to_string(), t.faint)
                        } else {
                            ("—".to_string(), t.faint)
                        }
                    } else {
                        (format_iec_size(item.size), t.text)
                    };
                    txt(&p, pos2(c.size_right, cy), Align2::RIGHT_CENTER, &size_text, font_mono(11.2), if cut { with_alpha(size_col, 0.45) } else { size_col });

                    txt(&p, pos2(c.mod_right, cy), Align2::RIGHT_CENTER, &format_modified(item.mtime), font_mono(11.2), if cut { with_alpha(t.muted, 0.45) } else { t.muted });

                    if self.scroll_to_selected && selected {
                        ui.scroll_to_rect(bg, Some(Align::Center));
                    }

                    let mut act: Option<ItemAction> = None;
                    resp.context_menu(|ui| self.item_context_menu(ui, t, &item, &mut act));
                    if open_requested {
                        pending = Some((ItemAction::Open, item.clone()));
                        break;
                    }
                    if let Some(a) = act {
                        pending = Some((a, item.clone()));
                        break;
                    }
                }
                if pending.is_none() {
                    let blank_h = ui.available_height().max(30.0);
                    let (_, blank) = ui.allocate_exact_size(vec2(full_w, blank_h), Sense::click());
                    if blank.clicked() {
                        self.clear_selection();
                    }
                    let mut bacts: Vec<BlankAction> = Vec::new();
                    blank.context_menu(|ui| self.blank_context_menu(ui, t, &mut bacts));
                    for a in bacts {
                        self.handle_blank_action(a, ctx);
                    }
                }
            });
        });
        self.scroll_to_selected = false;
        if let Some((act, item)) = pending {
            self.handle_item_action(act, &item, ctx);
        }
    }

    fn apply_pointer_selection(&mut self, resp: &egui::Response, item: &FileItem, mods: egui::Modifiers) -> bool {
        let was = self.selected.contains(&item.path);
        if resp.secondary_clicked() {
            if !was {
                self.select_only_public(&item.path);
            }
        } else if resp.double_clicked() {
            if !was {
                self.select_only_public(&item.path);
            }
            return true;
        } else if resp.clicked() {
            let ctrl = mods.ctrl || mods.command;
            if ctrl {
                self.toggle_select_public(&item.path);
            } else if mods.shift {
                self.select_range_public(&item.path);
            } else {
                self.select_only_public(&item.path);
            }
        }
        false
    }

    pub(super) fn type_label(&self, item: &FileItem) -> String {
        if item.is_dir {
            return "Folder".to_string();
        }
        if let Some(m) = self.mime_over.get(&item.path) {
            return mime::db().describe(m);
        }
        mime::db().type_label_by_name(&item.name, false)
    }

    /* ======================= ПУСТЫЕ СОСТОЯНИЯ ======================= */

    fn draw_empty(&mut self, ui: &mut Ui, t: &Theme, rect: Rect, kind: EmptyKind) {
        let p = ui.painter_at(rect);
        let cx = rect.center().x;
        let cy = (rect.center().y - 28.0).max(rect.top() + 110.0);
        let (title, body): (String, String) = match &kind {
            EmptyKind::Empty => (
                "This folder is empty".to_string(),
                "Create a folder or file, or drop files here to copy them.".to_string(),
            ),
            EmptyKind::Search => (
                "No matches".to_string(),
                format!("Nothing in “{}” matches your search.", self.folder_title()),
            ),
            EmptyKind::Error(e) => ("Cannot open folder".to_string(), e.clone()),
        };
        txt(&p, pos2(cx, cy), Align2::CENTER_CENTER, &title, font_semibold(14.0), t.text);
        let lines = wrap_lines(&p, &body, &font_regular(12.2), 430.0_f32.min(rect.width() - 80.0), 2);
        for (i, line) in lines.iter().enumerate() {
            txt(&p, pos2(cx, cy + 22.0 + i as f32 * 17.0), Align2::CENTER_CENTER, line, font_regular(12.2), t.muted);
        }
        let by = cy + 22.0 + lines.len() as f32 * 17.0 + 12.0;
        let bh = 32.0;
        match &kind {
            EmptyKind::Empty => {
                let w1 = 112.0;
                let w2 = 96.0;
                let total = w1 + 8.0 + w2;
                let r1 = Rect::from_min_size(pos2(cx - total / 2.0, by), vec2(w1, bh));
                let r2 = Rect::from_min_size(pos2(r1.right() + 8.0, by), vec2(w2, bh));
                if button(ui, &p, t, r1, "ton_empty_new_folder", "New Folder", None, BtnKind::Secondary, true) {
                    self.open_new_folder_dialog();
                }
                if button(ui, &p, t, r2, "ton_empty_new_file", "New File", None, BtnKind::Secondary, true) {
                    self.open_new_file_dialog();
                }
            }
            EmptyKind::Search => {
                let w1 = 110.0;
                let r1 = Rect::from_min_size(pos2(cx - w1 / 2.0, by), vec2(w1, bh));
                if button(ui, &p, t, r1, "ton_empty_clear_search", "Clear Search", None, BtnKind::Secondary, true) {
                    self.close_search_public();
                }
            }
            EmptyKind::Error(_) => {
                let w1 = 92.0;
                let r1 = Rect::from_min_size(pos2(cx - w1 / 2.0, by), vec2(w1, bh));
                if button(ui, &p, t, r1, "ton_empty_home", "Go Home", None, BtnKind::Secondary, true) {
                    let home = self.home.clone();
                    self.navigate_public(home);
                }
            }
        }
    }

    /* ======================= МЕНЮ ======================= */

    fn item_context_menu(&self, ui: &mut Ui, t: &Theme, item: &FileItem, act: &mut Option<ItemAction>) {
        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
        ui.set_min_width(MENU_W);
        ui.set_max_width(MENU_W);
        let open_icon = if item.is_dir { Icon::Folder } else { Icon::External };
        if menu_row(ui, t, open_icon, "Open", Some("Enter"), false, true) {
            *act = Some(ItemAction::Open);
            ui.close_menu();
        }
        if menu_row(ui, t, Icon::Info, "Properties", Some("Alt+Enter"), false, true) {
            *act = Some(ItemAction::Properties);
            ui.close_menu();
        }
        menu_sep(ui, t);
        if menu_row(ui, t, Icon::Rename, "Rename", Some("F2"), false, true) {
            *act = Some(ItemAction::Rename);
            ui.close_menu();
        }
        if menu_row(ui, t, Icon::Copy, "Copy", Some("Ctrl+C"), false, true) {
            *act = Some(ItemAction::Copy);
            ui.close_menu();
        }
        if menu_row(ui, t, Icon::Cut, "Cut", Some("Ctrl+X"), false, true) {
            *act = Some(ItemAction::Cut);
            ui.close_menu();
        }
        if item.is_dir {
            let can_paste = self.clipboard.is_some() && self.busy.is_none();
            if menu_row(ui, t, Icon::Paste, "Paste into Folder", Some("Ctrl+V"), false, can_paste) {
                *act = Some(ItemAction::PasteIntoDir(item.path.clone()));
                ui.close_menu();
            }
        }
        menu_sep(ui, t);
        if menu_row(ui, t, Icon::Trash, "Move to Trash", Some("Delete"), true, true) {
            *act = Some(ItemAction::Trash);
            ui.close_menu();
        }
    }

    fn blank_context_menu(&self, ui: &mut Ui, t: &Theme, acts: &mut Vec<BlankAction>) {
        ui.spacing_mut().item_spacing = vec2(0.0, 1.0);
        ui.set_min_width(MENU_W);
        ui.set_max_width(MENU_W);
        if menu_row(ui, t, Icon::FolderPlus, "New Folder", Some("Ctrl+Shift+N"), false, true) {
            acts.push(BlankAction::NewFolder);
            ui.close_menu();
        }
        if menu_row(ui, t, Icon::FilePlus, "New File", Some("Ctrl+Alt+N"), false, true) {
            acts.push(BlankAction::NewFile);
            ui.close_menu();
        }
        let can_paste = self.clipboard.is_some() && self.busy.is_none();
        if menu_row(ui, t, Icon::Paste, "Paste", Some("Ctrl+V"), false, can_paste) {
            acts.push(BlankAction::Paste);
            ui.close_menu();
        }
        menu_sep(ui, t);
        if menu_row(ui, t, Icon::Refresh, "Refresh", Some("F5"), false, true) {
            acts.push(BlankAction::Refresh);
            ui.close_menu();
        }
        let hidden_label = if self.prefs.show_hidden { "Hide Hidden Files" } else { "Show Hidden Files" };
        let hidden_icon = if self.prefs.show_hidden { Icon::EyeOff } else { Icon::Eye };
        if menu_row(ui, t, hidden_icon, hidden_label, Some("Ctrl+H"), false, true) {
            acts.push(BlankAction::ToggleHidden);
            ui.close_menu();
        }
        menu_sep(ui, t);
        if menu_row(ui, t, Icon::Sun, "Tone...", None, false, true) {
            acts.push(BlankAction::OpenTone);
            ui.close_menu();
        }
        if menu_row(ui, t, Icon::Sliders, "Settings...", None, false, true) {
            acts.push(BlankAction::OpenSettings);
            ui.close_menu();
        }
    }

    fn handle_item_action(&mut self, act: ItemAction, item: &FileItem, ctx: &Context) {
        match act {
            ItemAction::Open => self.open_item_public(item, ctx),
            ItemAction::Rename => self.rename_public(&item.path),
            ItemAction::Copy => self.copy_selection_public(false),
            ItemAction::Cut => self.copy_selection_public(true),
            ItemAction::PasteIntoDir(dir) => self.paste_into_public(ctx, Some(dir)),
            ItemAction::Trash => self.trash_selection_public(),
            ItemAction::Properties => self.open_properties_public(item),
        }
    }

    fn handle_blank_action(&mut self, act: BlankAction, ctx: &Context) {
        match act {
            BlankAction::NewFolder => self.open_new_folder_dialog(),
            BlankAction::NewFile => self.open_new_file_dialog(),
            BlankAction::Paste => self.paste_into_public(ctx, None),
            BlankAction::Refresh => self.refresh_with_rescan(),
            BlankAction::ToggleHidden => self.toggle_hidden_public(),
            BlankAction::OpenTone => self.open_tone_dialog(),
            BlankAction::OpenSettings => self.open_settings_dialog(),
        }
    }
}

pub(super) enum EmptyKind {
    Empty,
    Search,
    Error(String),
}

/* ======================= ПУНКТЫ МЕНЮ ======================= */

const MENU_W: f32 = 220.0;

pub(super) fn menu_row(ui: &mut Ui, t: &Theme, icon: Icon, label: &str, shortcut: Option<&str>, danger: bool, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(MENU_W - 10.0, 30.0), if enabled { Sense::click() } else { Sense::hover() });
    let resp = if enabled { resp.on_hover_cursor(CursorIcon::PointingHand) } else { resp };
    let p = ui.painter_at(rect);
    if enabled && resp.hovered() {
        p.rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16));
    }
    let fg = if !enabled {
        with_alpha(t.faint, 0.6)
    } else if danger {
        if resp.hovered() { t.danger_strong } else { t.danger }
    } else {
        t.text
    };
    paint_icon(&p, icon, Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(15.0, 15.0)), fg, 1.6);
    txt(&p, pos2(rect.left() + 34.0, rect.center().y), Align2::LEFT_CENTER, label, font_medium(12.8), fg);
    if let Some(sc) = shortcut {
        txt(&p, pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, sc, font_mono(9.6), with_alpha(t.faint, if enabled { 0.9 } else { 0.5 }));
    }
    enabled && resp.clicked()
}

pub(super) fn menu_sep(ui: &mut Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(MENU_W - 10.0, 9.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.line_segment([pos2(rect.left() + 8.0, rect.center().y), pos2(rect.right() - 8.0, rect.center().y)], Stroke::new(1.0_f32, t.line));
}
