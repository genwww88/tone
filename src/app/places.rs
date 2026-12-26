// Левая панель Places в духе Dolphin: Home, Desktop, Documents, Downloads и т. д.

use super::paint::*;
use super::TonApp;
use crate::icons::{icon_for_place, paint_icon, Icon};
use crate::model::PlaceKind;
use crate::theme::Theme;
use eframe::egui::{pos2, vec2, Align2, Color32, CursorIcon, Rect, Sense, Ui};
use std::path::PathBuf;

impl TonApp {
    pub(super) fn draw_places_panel(&mut self, ui: &mut Ui, t: &Theme, rect: Rect) {
        let p = ui.painter_at(rect);

        // Шапка панели: заголовок и кнопка свернуть, без линий-разделителей.
        let cy = rect.top() + TOPBAR_H / 2.0;
        txt(&p, pos2(rect.left() + 18.0, cy), Align2::LEFT_CENTER, "Places", font_medium(11.2), t.muted);
        let hide_r = Rect::from_center_size(pos2(rect.right() - 20.0, cy), vec2(26.0, 26.0));
        let mut hide = false;
        if icon_button(ui, &p, t, hide_r, "ton_places_hide", Icon::ChevronLeft, false, "Hide Places panel (F9)", true) {
            hide = true;
        }

        // Пункты мест.
        let mut nav: Option<PathBuf> = None;
        let places = self.places.clone();
        let mut y = rect.top() + TOPBAR_H + 6.0;
        for (i, place) in places.iter().enumerate() {
            let row = Rect::from_min_size(pos2(rect.left() + 8.0, y), vec2(rect.width() - 16.0, 30.0));
            let active = self.current == place.path || (place.kind == PlaceKind::Home && self.current == self.home);
            let resp = ui
                .interact(row, ui.id().with(("ton_place_row", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if active {
                p.rect_filled(row, 4.0, t.row_hover);
            } else if resp.hovered() {
                p.rect_filled(row, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12));
            }
            paint_icon(
                &p,
                icon_for_place(place.kind),
                Rect::from_center_size(pos2(row.left() + 18.0, row.center().y), vec2(16.0, 16.0)),
                if active || resp.hovered() { t.text } else { t.muted },
                1.6,
            );
            let font = if active { font_semibold(12.8) } else { font_medium(12.8) };
            txt(&p, pos2(row.left() + 34.0, row.center().y), Align2::LEFT_CENTER, &place.label, font, t.text);
            if resp.clicked() {
                nav = Some(place.path.clone());
            }
            y += 32.0;
        }

        if hide {
            self.toggle_places_panel();
        }
        if let Some(path) = nav {
            self.navigate_to_public(path);
        }
    }
}
