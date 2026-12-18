//! Drawing code: board, tokens, dice and particle effects.
//! Everything is drawn in a fixed virtual resolution (VW x VH) that main.rs scales to the window.

use macroquad::prelude::*;
use macroquad::rand::gen_range;
use std::f32::consts::{FRAC_PI_2, PI};

use crate::game::*;

pub const VW: f32 = 1180.0;
pub const VH: f32 = 800.0;
pub const BX: f32 = 30.0;
pub const BY: f32 = 30.0;
pub const BS: f32 = 740.0;
pub const CELL: f32 = BS / 15.0;

// ---------------------------------------------------------------- colours

pub fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgba(r, g, b, 255)
}
pub fn pal(c: usize) -> Color {
    match c {
        0 => rgb(237, 28, 36),
        1 => rgb(0, 166, 81),
        2 => rgb(255, 232, 0),
        _ => rgb(0, 174, 239),
    }
}
pub fn dark(c: Color, f: f32) -> Color {
    Color::new(c.r * f, c.g * f, c.b * f, c.a)
}
pub fn with_a(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}
pub fn ease_in_out(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------- geometry helpers

/// Pixel position of a grid *point* (column, row may be fractional).
pub fn cp(col: f32, row: f32) -> Vec2 {
    vec2(BX + col * CELL, BY + row * CELL)
}
pub fn cell_center(c: i32, r: i32) -> Vec2 {
    cp(c as f32 + 0.5, r as f32 + 0.5)
}
pub fn yard_origin(color: usize) -> (f32, f32) {
    [(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)][color]
}
pub fn yard_slot(color: usize, k: usize) -> Vec2 {
    let (ox, oy) = yard_origin(color);
    let o = [(2.0, 2.0), (4.0, 2.0), (2.0, 4.0), (4.0, 4.0)][k];
    cp(ox + o.0, oy + o.1)
}
pub fn finish_slot(color: usize, k: usize) -> Vec2 {
    let dir = [vec2(-1.0, 0.0), vec2(0.0, -1.0), vec2(1.0, 0.0), vec2(0.0, 1.0)][color];
    let perp = vec2(-dir.y, dir.x);
    cp(7.5, 7.5) + dir * 0.82 * CELL + perp * (k as f32 - 1.5) * 0.32 * CELL
}
/// Resting pixel position of a token with relative position `pos`.
pub fn piece_base(color: usize, k: usize, pos: i32) -> Vec2 {
    if pos < 0 {
        yard_slot(color, k)
    } else if pos >= HOME {
        finish_slot(color, k)
    } else {
        let (c, r) = cell_of(color, pos);
        cell_center(c, r)
    }
}

pub fn rounded_pts(c: Vec2, hw: f32, hh: f32, r: f32, rot: f32) -> Vec<Vec2> {
    let r = r.min(hw).min(hh);
    let seg = 6;
    let corners = [
        (hw - r, hh - r, 0.0),
        (-(hw - r), hh - r, FRAC_PI_2),
        (-(hw - r), -(hh - r), PI),
        (hw - r, -(hh - r), PI + FRAC_PI_2),
    ];
    let (s, co) = rot.sin_cos();
    let mut v = Vec::with_capacity(28);
    for (ox, oy, a0) in corners {
        for i in 0..=seg {
            let a = a0 + FRAC_PI_2 * i as f32 / seg as f32;
            let p = vec2(ox + r * a.cos(), oy + r * a.sin());
            v.push(c + vec2(p.x * co - p.y * s, p.x * s + p.y * co));
        }
    }
    v
}
pub fn fill_poly(c: Vec2, pts: &[Vec2], col: Color) {
    for i in 0..pts.len() {
        draw_triangle(c, pts[i], pts[(i + 1) % pts.len()], col);
    }
}
pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32, col: Color) {
    let c = vec2(x + w / 2.0, y + h / 2.0);
    fill_poly(c, &rounded_pts(c, w / 2.0, h / 2.0, r, 0.0), col);
}
pub fn rrect_lines(x: f32, y: f32, w: f32, h: f32, r: f32, th: f32, col: Color) {
    let c = vec2(x + w / 2.0, y + h / 2.0);
    let p = rounded_pts(c, w / 2.0, h / 2.0, r, 0.0);
    for i in 0..p.len() {
        let q = p[(i + 1) % p.len()];
        draw_line(p[i].x, p[i].y, q.x, q.y, th, col);
    }
}
pub fn draw_star(c: Vec2, r: f32, col: Color) {
    let mut pts = [Vec2::ZERO; 10];
    for (i, p) in pts.iter_mut().enumerate() {
        let a = -FRAC_PI_2 + i as f32 * PI / 5.0;
        let rr = if i % 2 == 0 { r } else { r * 0.42 };
        *p = c + vec2(a.cos(), a.sin()) * rr;
    }
    for i in 0..10 {
        draw_triangle(c, pts[i], pts[(i + 1) % 10], col);
    }
}

// ---------------------------------------------------------------- board

fn cell_fill(c: i32, r: i32) -> Color {
    // home columns
    if r == 7 && (1..=5).contains(&c) { return pal(0); }
    if c == 7 && (1..=5).contains(&r) { return pal(1); }
    if r == 7 && (9..=13).contains(&c) { return pal(2); }
    if c == 7 && (9..=13).contains(&r) { return pal(3); }
    // start squares
    match (c, r) {
        (1, 6) => pal(0),
        (8, 1) => pal(1),
        (13, 8) => pal(2),
        (6, 13) => pal(3),
        _ => WHITE,
    }
}

pub fn draw_board(active: Option<usize>, t: f32) {
    let pad = 18.0;
    // drop shadow + frame
    rrect(BX - pad + 6.0, BY - pad + 10.0, BS + 2.0 * pad, BS + 2.0 * pad, 24.0, Color::new(0.0, 0.0, 0.0, 0.4));
    rrect(BX - pad, BY - pad, BS + 2.0 * pad, BS + 2.0 * pad, 24.0, rgb(112, 80, 58));
    rrect(BX - pad + 5.0, BY - pad + 5.0, BS + 2.0 * pad - 10.0, BS + 2.0 * pad - 10.0, 20.0, rgb(74, 52, 40));
    draw_rectangle(BX, BY, BS, BS, WHITE);

    // yards
    for c in 0..4 {
        let (ox, oy) = yard_origin(c);
        let p = cp(ox, oy);
        draw_rectangle(p.x, p.y, 6.0 * CELL, 6.0 * CELL, pal(c));
        draw_rectangle_lines(p.x, p.y, 6.0 * CELL, 6.0 * CELL, 3.0, BLACK);
        let q = cp(ox + 1.0, oy + 1.0);
        draw_rectangle(q.x, q.y, 4.0 * CELL, 4.0 * CELL, WHITE);
        draw_rectangle_lines(q.x, q.y, 4.0 * CELL, 4.0 * CELL, 2.0, BLACK);
        for k in 0..4 {
            let s = yard_slot(c, k);
            draw_circle(s.x, s.y, CELL * 0.62, pal(c));
            draw_circle_lines(s.x, s.y, CELL * 0.62, 2.0, BLACK);
        }
    }

    // track cells
    for r in 0..15 {
        for c in 0..15 {
            let in_arm = (6..9).contains(&c) || (6..9).contains(&r);
            let center = (6..9).contains(&c) && (6..9).contains(&r);
            if in_arm && !center {
                let p = cp(c as f32, r as f32);
                draw_rectangle(p.x, p.y, CELL, CELL, cell_fill(c, r));
                draw_rectangle_lines(p.x, p.y, CELL, CELL, 2.0, BLACK);
            }
        }
    }

    // stars on safe squares
    for &a in SAFE.iter() {
        let (c, r) = TRACK[a as usize];
        let on_color = START.contains(&a);
        draw_star(
            cell_center(c, r),
            CELL * 0.32,
            if on_color { Color::new(1.0, 1.0, 1.0, 0.92) } else { rgb(105, 105, 120) },
        );
    }

    // arrows at the end of each home column
    for c in 0..4 {
        let (cc, rr) = HOME_COL[c][4];
        let dir = [vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0)][c];
        let perp = vec2(-dir.y, dir.x);
        let m = cell_center(cc, rr);
        draw_triangle(
            m + dir * CELL * 0.3,
            m - dir * CELL * 0.22 + perp * CELL * 0.26,
            m - dir * CELL * 0.22 - perp * CELL * 0.26,
            Color::new(1.0, 1.0, 1.0, 0.9),
        );
    }

    // centre triangles
    let m = cp(7.5, 7.5);
    let (tl, tr, br, bl) = (cp(6.0, 6.0), cp(9.0, 6.0), cp(9.0, 9.0), cp(6.0, 9.0));
    draw_triangle(tl, bl, m, pal(0));
    draw_triangle(tl, tr, m, pal(1));
    draw_triangle(tr, br, m, pal(2));
    draw_triangle(bl, br, m, pal(3));
    for (a, b) in [(tl, m), (tr, m), (br, m), (bl, m), (tl, tr), (tr, br), (br, bl), (bl, tl)] {
        draw_line(a.x, a.y, b.x, b.y, 2.0, BLACK);
    }

    // glow on the active player's yard
    if let Some(c) = active {
        let (ox, oy) = yard_origin(c);
        let p = cp(ox, oy);
        let pulse = 0.5 + 0.5 * (t * 4.0).sin();
        draw_rectangle_lines(p.x + 4.0, p.y + 4.0, 6.0 * CELL - 8.0, 6.0 * CELL - 8.0, 6.0, Color::new(1.0, 1.0, 1.0, 0.35 + 0.5 * pulse));
    }
}

// ---------------------------------------------------------------- tokens ("gutis")

pub const TOKEN_R: f32 = CELL * 0.36;

/// Draw a token. `lift` raises it off the board (pixels), `glow` > 0 draws a selection halo.
pub fn draw_token(pos: Vec2, color: usize, scale: f32, lift: f32, glow: f32, t: f32) {
    let r = TOKEN_R * scale;
    let base = pal(color);
    // ground shadow (shrinks while lifted)
    let sh = 1.0 - (lift / (CELL * 3.5)).min(0.5);
    draw_ellipse(pos.x + 2.0, pos.y + r * 0.55, r * 0.95 * sh, r * 0.42 * sh, 0.0, Color::new(0.0, 0.0, 0.0, 0.38));
    let c = vec2(pos.x, pos.y - lift - r * 0.12);
    if glow > 0.0 {
        let pulse = 0.5 + 0.5 * (t * 6.0).sin();
        draw_circle(c.x, c.y, r * (1.5 + 0.12 * pulse), Color::new(1.0, 1.0, 1.0, 0.18 + 0.12 * pulse));
        draw_circle_lines(c.x, c.y, r * (1.3 + 0.12 * pulse), 3.0, Color::new(1.0, 1.0, 1.0, 0.9));
    }
    draw_circle(c.x, c.y, r, dark(base, 0.45));
    draw_circle(c.x, c.y - r * 0.05, r * 0.9, base);
    draw_circle(c.x, c.y - r * 0.05, r * 0.58, dark(base, 0.8));
    draw_circle(c.x, c.y - r * 0.1, r * 0.48, base);
    draw_circle(c.x - r * 0.28, c.y - r * 0.38, r * 0.2, Color::new(1.0, 1.0, 1.0, 0.65));
}

// ---------------------------------------------------------------- dice

pub struct Dice {
    pub value: i32,
    pub face: i32,
    pub rolling: bool,
    t: f32,
    dur: f32,
    next_face: f32,
    spin: f32,
    wob: f32,
    settle: f32,
}

impl Dice {
    pub fn new() -> Self {
        Dice { value: 1, face: 1, rolling: false, t: 0.0, dur: 1.0, next_face: 0.0, spin: 0.0, wob: 0.0, settle: 0.0 }
    }
    pub fn start(&mut self, value: i32) {
        self.value = value;
        self.rolling = true;
        self.t = 0.0;
        self.dur = 1.05;
        self.spin = 2.0 * PI * gen_range(3, 6) as f32 * if gen_range(0, 2) == 0 { 1.0 } else { -1.0 };
        self.wob = gen_range(0.0, 6.0);
        self.next_face = 0.0;
        self.settle = 0.0;
    }
    /// Returns true on the frame the roll finishes.
    pub fn update(&mut self, dt: f32) -> bool {
        if self.settle > 0.0 {
            self.settle = (self.settle - dt * 2.6).max(0.0);
        }
        if !self.rolling {
            return false;
        }
        self.t += dt;
        let p = (self.t / self.dur).min(1.0);
        self.next_face -= dt;
        if self.next_face <= 0.0 {
            let mut f = gen_range(1, 7);
            if f == self.face {
                f = f % 6 + 1;
            }
            self.face = f;
            self.next_face = 0.045 + 0.16 * p * p;
        }
        if self.t >= self.dur {
            self.rolling = false;
            self.face = self.value;
            self.settle = 1.0;
            return true;
        }
        false
    }
    /// (angle, offset, squash scale) for drawing.
    fn pose(&self, time: f32) -> (f32, Vec2, f32) {
        if self.rolling {
            let p = (self.t / self.dur).min(1.0);
            let e = 1.0 - (1.0 - p).powi(3);
            let decay = 1.0 - p;
            let bounce = -(p * PI * 3.0).sin().abs() * decay * 70.0;
            let sway = (p * PI * 4.0 + self.wob).sin() * decay * 26.0;
            (self.spin * e, vec2(sway, bounce), 1.0)
        } else {
            let sq = 1.0 + 0.22 * self.settle * (self.settle * 14.0).sin().abs();
            let idle = (time * 2.0).sin() * 1.5;
            (0.0, vec2(0.0, idle * (1.0 - self.settle)), sq)
        }
    }
    pub fn draw(&self, center: Vec2, size: f32, time: f32, color: usize, highlight: bool) {
        let (angle, off, sq) = self.pose(time);
        let c = center + off;
        let h = size * 0.5 * sq;
        // shadow
        let lift = (-off.y / 70.0).clamp(0.0, 1.0);
        draw_ellipse(center.x, center.y + size * 0.62, size * 0.5 * (1.0 - 0.3 * lift), size * 0.14 * (1.0 - 0.3 * lift), 0.0, Color::new(0.0, 0.0, 0.0, 0.35 - 0.15 * lift));
        if highlight {
            let pulse = 0.5 + 0.5 * (time * 5.0).sin();
            let g = rounded_pts(c, h + 10.0 + 4.0 * pulse, h + 10.0 + 4.0 * pulse, size * 0.3, angle);
            fill_poly(c, &g, with_a(pal(color), 0.35 + 0.25 * pulse));
        }
        // body: dark under-layer for thickness, coloured rim, white face
        let under = rounded_pts(c + vec2(0.0, size * 0.07), h, h, size * 0.2, angle);
        fill_poly(c + vec2(0.0, size * 0.07), &under, rgb(150, 150, 165));
        let rim = rounded_pts(c, h, h, size * 0.2, angle);
        fill_poly(c, &rim, dark(pal(color), 0.85));
        let face = rounded_pts(c, h - 4.0, h - 4.0, size * 0.17, angle);
        fill_poly(c, &face, rgb(252, 252, 255));

        let (s, co) = angle.sin_cos();
        let pip_r = size * 0.075;
        let step = size * 0.25;
        for &(px, py) in pips(self.face) {
            let v = vec2(px * step, py * step);
            let p = c + vec2(v.x * co - v.y * s, v.x * s + v.y * co);
            let col = if self.face == 1 { pal(0) } else { rgb(32, 36, 54) };
            let r = if self.face == 1 { pip_r * 1.5 } else { pip_r };
            draw_circle(p.x, p.y, r, col);
        }
    }
}

fn pips(face: i32) -> &'static [(f32, f32)] {
    match face {
        1 => &[(0.0, 0.0)],
        2 => &[(-1.0, -1.0), (1.0, 1.0)],
        3 => &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)],
        4 => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)],
        5 => &[(-1.0, -1.0), (1.0, -1.0), (0.0, 0.0), (-1.0, 1.0), (1.0, 1.0)],
        _ => &[(-1.0, -1.0), (-1.0, 0.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 0.0), (1.0, 1.0)],
    }
}

// ---------------------------------------------------------------- particles

struct Particle {
    p: Vec2,
    v: Vec2,
    life: f32,
    max: f32,
    col: Color,
    size: f32,
    grav: f32,
    rot: f32,
    spin: f32,
    square: bool,
}

pub struct Fx {
    parts: Vec<Particle>,
}

impl Fx {
    pub fn new() -> Self {
        Fx { parts: Vec::new() }
    }
    pub fn burst(&mut self, at: Vec2, col: Color, n: usize) {
        for _ in 0..n {
            let a = gen_range(0.0, 2.0 * PI);
            let sp = gen_range(40.0, 210.0);
            let life = gen_range(0.35, 0.8);
            self.parts.push(Particle {
                p: at,
                v: vec2(a.cos(), a.sin()) * sp,
                life,
                max: life,
                col,
                size: gen_range(2.0, 5.5),
                grav: 260.0,
                rot: 0.0,
                spin: 0.0,
                square: false,
            });
        }
    }
    pub fn confetti(&mut self, x: f32, y: f32, spread: f32, n: usize) {
        for _ in 0..n {
            let life = gen_range(1.6, 3.2);
            self.parts.push(Particle {
                p: vec2(x + gen_range(-spread, spread), y),
                v: vec2(gen_range(-90.0, 90.0), gen_range(-260.0, 40.0)),
                life,
                max: life,
                col: pal(gen_range(0, 4)),
                size: gen_range(6.0, 11.0),
                grav: 220.0,
                rot: gen_range(0.0, 6.28),
                spin: gen_range(-8.0, 8.0),
                square: true,
            });
        }
    }
    pub fn update(&mut self, dt: f32) {
        for p in self.parts.iter_mut() {
            p.life -= dt;
            p.v.y += p.grav * dt;
            p.v.x *= 1.0 - 0.8 * dt;
            p.p += p.v * dt;
            p.rot += p.spin * dt;
        }
        self.parts.retain(|p| p.life > 0.0);
    }
    pub fn draw(&self) {
        for p in &self.parts {
            let a = (p.life / p.max).clamp(0.0, 1.0);
            let c = with_a(p.col, a);
            if p.square {
                draw_rectangle_ex(
                    p.p.x,
                    p.p.y,
                    p.size,
                    p.size * 0.6,
                    DrawRectangleParams { offset: vec2(0.5, 0.5), rotation: p.rot, color: c },
                );
            } else {
                draw_circle(p.p.x, p.p.y, p.size * (0.4 + 0.6 * a), c);
            }
        }
    }
}
