//! Tiny immediate-mode UI toolkit: text helpers and buttons.

use macroquad::prelude::*;

use crate::render::*;

pub struct Ui {
    pub font: Option<Font>,
    /// Mouse position in virtual (VW x VH) coordinates.
    pub mouse: Vec2,
    pub clicked: bool,
    pub time: f32,
    /// When false, widgets are drawn but ignore the mouse (used behind overlays).
    pub enabled: bool,
}

impl Ui {
    pub fn new(font: Option<Font>) -> Self {
        Ui { font, mouse: Vec2::ZERO, clicked: false, time: 0.0, enabled: true }
    }

    pub fn text(&self, s: &str, x: f32, y: f32, size: u16, col: Color) {
        draw_text_ex(
            s,
            x,
            y,
            TextParams { font: self.font.as_ref(), font_size: size, color: col, ..Default::default() },
        );
    }

    pub fn width(&self, s: &str, size: u16) -> f32 {
        measure_text(s, self.font.as_ref(), size, 1.0).width
    }

    /// Text centred on (cx, cy).
    pub fn text_c(&self, s: &str, cx: f32, cy: f32, size: u16, col: Color) {
        let w = self.width(s, size);
        self.text(s, cx - w / 2.0, cy + size as f32 * 0.34, size, col);
    }

    /// Text with a soft drop shadow.
    pub fn text_cs(&self, s: &str, cx: f32, cy: f32, size: u16, col: Color) {
        self.text_c(s, cx + 2.0, cy + 3.0, size, Color::new(0.0, 0.0, 0.0, 0.45));
        self.text_c(s, cx, cy, size, col);
    }

    pub fn hover(&self, r: Rect) -> bool {
        self.enabled && r.contains(self.mouse)
    }

    /// A solid, chunky button. Returns true when clicked.
    pub fn button(&self, r: Rect, label: &str, fill: Color, text_col: Color, size: u16) -> bool {
        let h = self.hover(r);
        let lift = if h { 3.0 } else { 0.0 };
        let (x, y) = (r.x - lift * 0.5, r.y - lift);
        let (w, hh) = (r.w + lift, r.h + lift);
        rrect(x, y + 5.0, w, hh, 14.0, dark(fill, 0.55));
        rrect(x, y, w, hh, 14.0, if h { dark(fill, 1.08) } else { fill });
        rrect(x + 3.0, y + 3.0, w - 6.0, hh * 0.45, 11.0, Color::new(1.0, 1.0, 1.0, 0.14));
        self.text_c(label, x + w / 2.0, y + hh / 2.0, size, text_col);
        h && self.clicked
    }

    /// A selectable option button (segmented control style).
    pub fn choice(&self, r: Rect, label: &str, selected: bool, accent: Color, size: u16) -> bool {
        let h = self.hover(r);
        if selected {
            rrect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0, 16.0, with_a(accent, 0.45));
            rrect(r.x, r.y, r.w, r.h, 13.0, accent);
            self.text_c(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, rgb(20, 24, 40));
        } else {
            rrect(r.x, r.y, r.w, r.h, 13.0, if h { Color::new(1.0, 1.0, 1.0, 0.18) } else { Color::new(1.0, 1.0, 1.0, 0.09) });
            rrect_lines(r.x, r.y, r.w, r.h, 13.0, 1.5, Color::new(1.0, 1.0, 1.0, 0.22));
            self.text_c(label, r.x + r.w / 2.0, r.y + r.h / 2.0, size, Color::new(1.0, 1.0, 1.0, 0.85));
        }
        h && self.clicked
    }

    /// An on/off switch with a label on the left.
    pub fn switch(&self, r: Rect, label: &str, on: bool) -> bool {
        let h = self.hover(r);
        rrect(r.x, r.y, r.w, r.h, 13.0, if h { Color::new(1.0, 1.0, 1.0, 0.14) } else { Color::new(1.0, 1.0, 1.0, 0.08) });
        self.text(label, r.x + 18.0, r.y + r.h / 2.0 + 8.0, 24, Color::new(1.0, 1.0, 1.0, 0.9));
        let (sw, sh) = (64.0, 30.0);
        let (sx, sy) = (r.x + r.w - sw - 16.0, r.y + (r.h - sh) / 2.0);
        rrect(sx, sy, sw, sh, 15.0, if on { rgb(0, 190, 100) } else { rgb(90, 96, 120) });
        let kx = if on { sx + sw - 15.0 } else { sx + 15.0 };
        draw_circle(kx, sy + sh / 2.0, 11.0, WHITE);
        self.text_c(if on { "ON" } else { "OFF" }, sx - 28.0, sy + sh / 2.0, 20, Color::new(1.0, 1.0, 1.0, 0.7));
        h && self.clicked
    }
}
