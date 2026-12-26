// Тонкие линейные иконки «Тона». Всё рисуется примитивами egui:
// никаких растровых иконочных шрифтов и эмодзи.

use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Rounding, Shape, Stroke};

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    // Места
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Drive,
    // Типы файлов
    Folder,
    File,
    Image,
    Video,
    Audio,
    Pdf,
    Doc,
    Sheet,
    Slides,
    Code,
    Archive,
    Design,
    Font,
    Exe,
    // Интерфейс
    Search,
    Plus,
    Grid,
    List,
    Back,
    Forward,
    Up,
    Close,
    ChevronRight,
    Copy,
    Cut,
    Paste,
    Rename,
    Trash,
    Refresh,
    Sliders,
    Sun,
    Moon,
    Auto,
    Check,
    Keyboard,
    ImagePlus,
    Eye,
    EyeOff,
    ArrowUp,
    ArrowDown,
    External,
    FolderPlus,
    FilePlus,
    Undo,
    ChevronDown,
    ChevronLeft,
    Sidebar,
    Info,
    PieChart,
}

pub fn icon_for_place(kind: crate::model::PlaceKind) -> Icon {
    use crate::model::PlaceKind;
    match kind {
        PlaceKind::Home => Icon::Home,
        PlaceKind::Desktop => Icon::Desktop,
        PlaceKind::Documents => Icon::Documents,
        PlaceKind::Downloads => Icon::Downloads,
        PlaceKind::Pictures => Icon::Pictures,
        PlaceKind::Music => Icon::Music,
        PlaceKind::Videos => Icon::Videos,
        PlaceKind::Root => Icon::Drive,
    }
}

pub fn paint_icon(painter: &Painter, icon: Icon, rect: Rect, color: Color32, width: f32) {
    let size = rect.width().min(rect.height());
    let s = size / 24.0;
    let ox = rect.center().x - 12.0 * s;
    let oy = rect.center().y - 12.0 * s;
    let p = |x: f32, y: f32| pos2(ox + x * s, oy + y * s);
    let stroke = Stroke::new(width.max(1.0), color);
    let thin = Stroke::new((width * 0.82).max(1.0), color);
    let rr = |x: f32, y: f32, w: f32, h: f32, _r: f32| -> Rect { Rect::from_min_size(p(x, y), vec2(w * s, h * s)) };
    let rad = |r: f32| -> Rounding { Rounding::same(r * s) };
    let line = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::line(v, stroke));
    };
    let closed = |pts: &[(f32, f32)]| {
        let v: Vec<Pos2> = pts.iter().map(|&(x, y)| p(x, y)).collect();
        painter.add(Shape::closed_line(v, stroke));
    };
    let dot = |x: f32, y: f32, r: f32| painter.circle_filled(p(x, y), r * s, color);
    let ring = |x: f32, y: f32, r: f32| painter.circle_stroke(p(x, y), r * s, stroke);
    let arc = |cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize| -> Vec<Pos2> {
        (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                p(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    };

    match icon {
        Icon::Home => {
            line(&[(3.0, 11.2), (12.0, 3.6), (21.0, 11.2)]);
            line(&[(5.6, 9.4), (5.6, 20.0), (18.4, 20.0), (18.4, 9.4)]);
            line(&[(9.8, 20.0), (9.8, 14.3), (14.2, 14.3), (14.2, 20.0)]);
        }
        Icon::Desktop => {
            painter.rect_stroke(rr(3.0, 4.3, 18.0, 12.2, 2.4), rad(2.4), stroke);
            line(&[(12.0, 16.5), (12.0, 20.0)]);
            line(&[(8.0, 20.0), (16.0, 20.0)]);
        }
        Icon::Documents => {
            painter.rect_stroke(rr(5.0, 3.5, 14.0, 17.0, 2.6), rad(2.6), stroke);
            line(&[(8.6, 9.2), (15.4, 9.2)]);
            line(&[(8.6, 12.8), (15.4, 12.8)]);
            line(&[(8.6, 16.4), (13.2, 16.4)]);
        }
        Icon::Downloads => {
            line(&[(12.0, 3.5), (12.0, 14.6)]);
            line(&[(7.4, 10.4), (12.0, 15.0), (16.6, 10.4)]);
            line(&[(4.0, 16.4), (4.0, 20.0), (20.0, 20.0), (20.0, 16.4)]);
        }
        Icon::Pictures | Icon::Image => {
            painter.rect_stroke(rr(3.2, 4.4, 17.6, 15.2, 2.8), rad(2.8), stroke);
            ring(8.4, 9.2, 1.45);
            line(&[(4.4, 17.6), (9.4, 12.6), (12.8, 15.6), (15.8, 12.6), (19.0, 15.8)]);
        }
        Icon::Music | Icon::Audio => {
            dot(7.2, 17.2, 2.3);
            dot(16.6, 15.0, 2.3);
            line(&[(9.4, 17.0), (9.4, 7.0), (18.8, 4.8), (18.8, 14.8)]);
            line(&[(9.4, 10.4), (18.8, 8.2)]);
        }
        Icon::Videos | Icon::Video => {
            painter.rect_stroke(rr(3.0, 5.2, 18.0, 13.6, 3.0), rad(3.0), stroke);
            let tri = vec![p(10.0, 9.0), p(15.6, 12.0), p(10.0, 15.0)];
            painter.add(Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        Icon::Drive => {
            painter.rect_stroke(rr(3.0, 6.8, 18.0, 10.6, 2.8), rad(2.8), stroke);
            line(&[(3.4, 13.4), (20.6, 13.4)]);
            dot(7.4, 15.2, 1.05);
            dot(10.6, 15.2, 1.05);
        }
        Icon::Folder => {
            line(&[(3.0, 18.6), (3.0, 6.6), (8.8, 6.6), (10.9, 8.9), (21.0, 8.9), (21.0, 18.6), (3.0, 18.6)]);
        }
        Icon::FolderPlus => {
            line(&[(3.0, 18.6), (3.0, 6.6), (8.8, 6.6), (10.9, 8.9), (21.0, 8.9), (21.0, 18.6), (3.0, 18.6)]);
            line(&[(12.0, 11.6), (12.0, 16.6)]);
            line(&[(9.5, 14.1), (14.5, 14.1)]);
        }
        Icon::File => {
            line(&[(6.0, 3.6), (14.0, 3.6), (19.0, 8.6), (19.0, 20.4), (6.0, 20.4), (6.0, 3.6)]);
            line(&[(14.0, 3.6), (14.0, 8.6), (19.0, 8.6)]);
        }
        Icon::FilePlus => {
            line(&[(6.0, 3.6), (14.0, 3.6), (19.0, 8.6), (19.0, 20.4), (6.0, 20.4), (6.0, 3.6)]);
            line(&[(14.0, 3.6), (14.0, 8.6), (19.0, 8.6)]);
            line(&[(12.5, 12.2), (12.5, 17.4)]);
            line(&[(9.9, 14.8), (15.1, 14.8)]);
        }
        Icon::Doc => {
            painter.rect_stroke(rr(5.0, 3.4, 14.0, 17.2, 2.6), rad(2.6), stroke);
            line(&[(8.6, 9.2), (15.4, 9.2)]);
            line(&[(8.6, 12.8), (15.4, 12.8)]);
            line(&[(8.6, 16.4), (13.4, 16.4)]);
        }
        Icon::Pdf => {
            painter.rect_stroke(rr(5.0, 3.4, 14.0, 17.2, 2.6), rad(2.6), stroke);
            line(&[(8.6, 9.0), (15.4, 9.0)]);
            line(&[(12.0, 12.0), (12.0, 17.0)]);
            line(&[(9.8, 14.8), (12.0, 17.0), (14.2, 14.8)]);
        }
        Icon::Sheet => {
            painter.rect_stroke(rr(3.4, 4.4, 17.2, 15.2, 2.6), rad(2.6), stroke);
            line(&[(3.8, 9.4), (20.2, 9.4)]);
            line(&[(3.8, 14.5), (20.2, 14.5)]);
            line(&[(9.4, 4.8), (9.4, 19.2)]);
            line(&[(14.6, 4.8), (14.6, 19.2)]);
        }
        Icon::Slides => {
            painter.rect_stroke(rr(3.2, 4.4, 17.6, 12.4, 2.4), rad(2.4), stroke);
            line(&[(12.0, 16.8), (12.0, 20.0)]);
            line(&[(8.2, 20.0), (15.8, 20.0)]);
            let bars = vec![p(7.4, 13.4), p(7.4, 10.2), p(10.4, 10.2), p(10.4, 8.0), p(13.4, 8.0), p(13.4, 13.4)];
            painter.add(Shape::line(bars, thin));
        }
        Icon::Code => {
            line(&[(8.4, 7.8), (4.2, 12.0), (8.4, 16.2)]);
            line(&[(15.6, 7.8), (19.8, 12.0), (15.6, 16.2)]);
            line(&[(13.6, 5.8), (10.4, 18.2)]);
        }
        Icon::Archive => {
            painter.rect_stroke(rr(3.4, 5.0, 17.2, 15.0, 2.6), rad(2.6), stroke);
            line(&[(3.8, 9.6), (20.2, 9.6)]);
            line(&[(10.2, 5.2), (10.2, 7.2)]);
            line(&[(13.8, 5.2), (13.8, 7.2)]);
            line(&[(10.2, 9.4), (10.2, 11.4)]);
            line(&[(13.8, 9.4), (13.8, 11.4)]);
            painter.rect_stroke(rr(10.2, 12.6, 3.6, 4.4, 1.0), rad(1.0), thin);
        }
        Icon::Design => {
            closed(&[(12.0, 3.4), (20.0, 8.0), (20.0, 16.0), (12.0, 20.6), (4.0, 16.0), (4.0, 8.0)]);
            line(&[(4.0, 8.0), (12.0, 12.4), (20.0, 8.0)]);
            line(&[(12.0, 12.4), (12.0, 20.6)]);
        }
        Icon::Font => {
            line(&[(5.6, 19.6), (12.0, 4.6), (18.4, 19.6)]);
            line(&[(8.4, 14.4), (15.6, 14.4)]);
        }
        Icon::Exe => {
            painter.rect_stroke(rr(3.0, 4.4, 18.0, 15.2, 2.8), rad(2.8), stroke);
            line(&[(6.8, 9.8), (9.8, 12.4), (6.8, 15.0)]);
            line(&[(12.4, 15.0), (17.2, 15.0)]);
        }
        Icon::Search => {
            ring(10.6, 10.6, 6.2);
            line(&[(15.3, 15.3), (20.0, 20.0)]);
        }
        Icon::Plus => {
            line(&[(12.0, 5.2), (12.0, 18.8)]);
            line(&[(5.2, 12.0), (18.8, 12.0)]);
        }
        Icon::Grid => {
            for (x, y) in [(4.0, 4.0), (13.6, 4.0), (4.0, 13.6), (13.6, 13.6)] {
                painter.rect_stroke(rr(x, y, 6.4, 6.4, 1.8), rad(1.8), stroke);
            }
        }
        Icon::List => {
            for y in [7.0, 12.0, 17.0] {
                dot(4.6, y, 1.25);
                line(&[(8.4, y), (20.0, y)]);
            }
        }
        Icon::Back => line(&[(14.6, 5.4), (8.0, 12.0), (14.6, 18.6)]),
        Icon::Forward => line(&[(9.4, 5.4), (16.0, 12.0), (9.4, 18.6)]),
        Icon::Up => {
            line(&[(5.4, 12.4), (12.0, 5.8), (18.6, 12.4)]);
            line(&[(12.0, 5.8), (12.0, 19.0)]);
        }
        Icon::Close => {
            line(&[(6.2, 6.2), (17.8, 17.8)]);
            line(&[(17.8, 6.2), (6.2, 17.8)]);
        }
        Icon::ChevronRight => line(&[(9.4, 6.0), (15.4, 12.0), (9.4, 18.0)]),
        Icon::Copy => {
            painter.rect_stroke(rr(8.2, 3.6, 12.2, 12.8, 2.6), rad(2.6), stroke);
            painter.rect_stroke(rr(3.6, 8.2, 12.2, 12.8, 2.6), rad(2.6), stroke);
        }
        Icon::Cut => {
            ring(6.4, 7.2, 2.6);
            ring(6.4, 16.8, 2.6);
            line(&[(8.6, 8.6), (20.0, 18.4)]);
            line(&[(8.6, 15.4), (20.0, 5.6)]);
        }
        Icon::Paste => {
            painter.rect_stroke(rr(5.0, 4.8, 14.0, 16.0, 2.6), rad(2.6), stroke);
            let clip = Rect::from_min_size(p(8.4, 2.8), vec2(7.2 * s, 4.2 * s));
            painter.rect_filled(clip, rad(1.6), color);
            line(&[(8.6, 11.4), (15.4, 11.4)]);
            line(&[(8.6, 15.0), (13.8, 15.0)]);
        }
        Icon::Rename => {
            closed(&[(4.0, 20.0), (5.6, 14.6), (16.6, 3.6), (20.4, 7.4), (9.4, 18.4)]);
            line(&[(14.4, 5.8), (18.2, 9.6)]);
            line(&[(5.6, 14.6), (9.4, 18.4)]);
        }
        Icon::Trash => {
            line(&[(4.0, 6.8), (20.0, 6.8)]);
            line(&[(9.0, 6.8), (9.0, 4.0), (15.0, 4.0), (15.0, 6.8)]);
            line(&[(6.2, 6.8), (7.2, 20.0), (16.8, 20.0), (17.8, 6.8)]);
            line(&[(10.0, 10.8), (10.0, 16.4)]);
            line(&[(14.0, 10.8), (14.0, 16.4)]);
        }
        Icon::Refresh => {
            let pts = arc(12.0, 12.0, 7.4, 40.0, 320.0, 28);
            let end = *pts.last().unwrap_or(&p(12.0, 12.0));
            let before = pts[pts.len().saturating_sub(4)];
            let dir = (end - before).normalized();
            let n = vec2(-dir.y, dir.x);
            let a = end - dir * (4.4 * s) + n * (3.2 * s);
            let b = end - dir * (4.4 * s) - n * (3.2 * s);
            painter.add(Shape::line(pts, stroke));
            painter.add(Shape::line(vec![a, end, b], stroke));
        }
        Icon::Sliders => {
            for (y, kx) in [(6.4, 9.0), (12.0, 15.2), (17.6, 7.8)] {
                line(&[(3.8, y), (20.2, y)]);
                let c = p(kx, y);
                painter.circle_filled(c, 2.5 * s, color);
            }
        }
        Icon::Sun => {
            ring(12.0, 12.0, 3.9);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                let (sn, cs) = a.sin_cos();
                line(&[(12.0 + 6.5 * cs, 12.0 + 6.5 * sn), (12.0 + 9.0 * cs, 12.0 + 9.0 * sn)]);
            }
        }
        Icon::Moon => {
            let mut pts: Vec<Pos2> = Vec::new();
            for i in 0..=12 {
                let a = (-55.0 - 250.0 * i as f32 / 12.0).to_radians();
                pts.push(p(11.6 + 8.2 * a.cos(), 12.0 + 8.2 * a.sin()));
            }
            for i in 0..=8 {
                let a = (55.0 - 110.0 * i as f32 / 8.0).to_radians();
                pts.push(p(15.6 + 6.6 * a.cos(), 11.6 + 6.6 * a.sin()));
            }
            painter.add(Shape::closed_line(pts, stroke));
        }
        Icon::Auto => {
            ring(12.0, 12.0, 7.6);
            let mut half: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = (90.0 + 180.0 * i as f32 / 12.0).to_radians();
                    p(12.0 + 7.0 * a.cos(), 12.0 + 7.0 * a.sin())
                })
                .collect();
            if half.len() > 2 {
                half[0] = p(12.0, 4.4);
                if let Some(last) = half.last_mut() {
                    *last = p(12.0, 19.6);
                }
            }
            painter.add(Shape::convex_polygon(half, color, Stroke::NONE));
        }
        Icon::Check => line(&[(5.0, 12.6), (9.8, 17.4), (19.0, 7.0)]),
        Icon::Keyboard => {
            painter.rect_stroke(rr(2.6, 6.0, 18.8, 12.0, 2.6), rad(2.6), stroke);
            for (x, y) in [(6.6, 9.6), (10.0, 9.6), (13.4, 9.6), (16.8, 9.6), (8.3, 12.6), (11.7, 12.6), (15.1, 12.6)] {
                dot(x, y, 0.85);
            }
            line(&[(8.0, 15.5), (16.0, 15.5)]);
        }
        Icon::ImagePlus => {
            painter.rect_stroke(rr(3.0, 6.0, 15.8, 14.2, 2.6), rad(2.6), stroke);
            ring(7.4, 10.4, 1.3);
            line(&[(4.0, 18.4), (8.4, 14.0), (11.2, 16.8), (13.4, 14.6), (16.8, 17.6)]);
            line(&[(19.6, 2.6), (19.6, 8.4)]);
            line(&[(16.7, 5.5), (22.5, 5.5)]);
        }
        Icon::ChevronDown => line(&[(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)]),
        Icon::ChevronLeft => line(&[(14.6, 6.0), (8.6, 12.0), (14.6, 18.0)]),
        Icon::Sidebar => {
            painter.rect_stroke(rr(3.0, 4.5, 18.0, 15.0, 2.4), rad(2.4), stroke);
            line(&[(9.2, 5.0), (9.2, 19.0)]);
            line(&[(5.6, 8.4), (7.0, 8.4)]);
            line(&[(5.6, 11.4), (7.0, 11.4)]);
        }
        Icon::Info => {
            ring(12.0, 12.0, 8.2);
            line(&[(12.0, 11.0), (12.0, 16.6)]);
            dot(12.0, 7.8, 1.15);
        }
        Icon::PieChart => {
            ring(12.0, 12.0, 8.0);
            line(&[(12.0, 4.0), (12.0, 12.0), (20.0, 12.0)]);
        }
        Icon::Eye | Icon::EyeOff => {
            let mut top: Vec<Pos2> = Vec::new();
            let mut bottom: Vec<Pos2> = Vec::new();
            for i in 0..=16 {
                let t = -1.0 + 2.0 * i as f32 / 16.0;
                let bulge = (1.0 - t * t).max(0.0).powf(0.72) * 5.2;
                top.push(p(12.0 + 9.4 * t, 12.0 - bulge));
                bottom.push(p(12.0 + 9.4 * t, 12.0 + bulge));
            }
            painter.add(Shape::line(top, stroke));
            painter.add(Shape::line(bottom, stroke));
            ring(12.0, 12.0, 2.7);
            dot(12.0, 12.0, 1.15);
            if icon == Icon::EyeOff {
                line(&[(4.0, 20.0), (20.0, 4.0)]);
            }
        }
        Icon::ArrowUp => {
            line(&[(12.0, 19.2), (12.0, 5.2)]);
            line(&[(6.4, 10.8), (12.0, 5.2), (17.6, 10.8)]);
        }
        Icon::ArrowDown => {
            line(&[(12.0, 4.8), (12.0, 18.8)]);
            line(&[(6.4, 13.2), (12.0, 18.8), (17.6, 13.2)]);
        }
        Icon::External => {
            line(&[(13.4, 4.8), (19.8, 4.8), (19.8, 11.2)]);
            line(&[(19.8, 4.8), (10.8, 13.8)]);
            line(&[(10.2, 6.6), (5.0, 6.6), (5.0, 19.0), (17.4, 19.0), (17.4, 13.8)]);
        }
        Icon::Undo => {
            let pts = arc(12.0, 12.0, 7.2, 140.0, -140.0, 26);
            if let (Some(&end), Some(&before)) = (pts.first(), pts.get(3)) {
                let dir = (end - before).normalized();
                let n = vec2(-dir.y, dir.x);
                let a = end - dir * (4.2 * s) + n * (3.0 * s);
                let b = end - dir * (4.2 * s) - n * (3.0 * s);
                painter.add(Shape::line(vec![a, end, b], stroke));
            }
            painter.add(Shape::line(pts, stroke));
        }
    }
}
