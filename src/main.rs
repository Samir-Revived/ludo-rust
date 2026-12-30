#![windows_subsystem = "windows"]
//! LUDO — a complete, animated Ludo game for 2–4 players with bots.
//!
//! Module overview:
//!   game.rs   rules engine + bot AI (pure logic, unit-tested)
//!   render.rs board, tokens, dice, particle effects
//!   ui.rs     small immediate-mode widgets
//!   main.rs   screens (menu / rules / match / results) and the turn state machine

mod game;
mod render;
mod ui;

use macroquad::prelude::*;
use macroquad::rand::gen_range;
use std::collections::{HashMap, VecDeque};
use std::f32::consts::PI;

use game::*;
use render::*;
use ui::Ui;

const PANEL_X: f32 = 800.0;
const PANEL_W: f32 = 350.0;
const DICE_C: Vec2 = vec2(975.0, 508.0);
const DICE_S: f32 = 104.0;

fn app_icon() -> macroquad::miniquad::conf::Icon {
    let mut icon = macroquad::miniquad::conf::Icon { small: [0; 1024], medium: [0; 4096], big: [0; 16384] };
    icon.small.copy_from_slice(include_bytes!("../assets/icon_16.rgba"));
    icon.medium.copy_from_slice(include_bytes!("../assets/icon_32.rgba"));
    icon.big.copy_from_slice(include_bytes!("../assets/icon_64.rgba"));
    icon
}

fn window_conf() -> Conf {
    Conf {
        icon: Some(app_icon()),
        window_title: "Ludo".to_owned(),
        window_width: 1180,
        window_height: 800,
        high_dpi: true,
        // On Android this value goes straight into eglChooseConfig(EGL_SAMPLES) as "at least N samples".
        // Many phone GPUs (e.g. Mali) expose no such window config, which makes the app abort at launch.
        // 0 means "no requirement" and works everywhere.
        sample_count: if cfg!(target_os = "android") { 0 } else { 4 },
        window_resizable: true,
        ..Default::default()
    }
}

// ====================================================================== setup / menu data

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Friends,
    Solo,
}

#[derive(Clone)]
struct Setup {
    mode: Mode,
    players: usize,
    my_color: usize,
    diff: Difficulty,
    blockades: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Setup { mode: Mode::Friends, players: 4, my_color: 0, diff: Difficulty::Medium, blockades: false }
    }
}

/// Seats go clockwise so turn order always follows the board.
fn build_players(s: &Setup) -> Vec<Player> {
    let n = s.players.clamp(2, 4);
    let mut colors: Vec<usize> = match s.mode {
        Mode::Friends => match n {
            2 => vec![0, 2],
            3 => vec![0, 1, 2],
            _ => vec![0, 1, 2, 3],
        },
        Mode::Solo => {
            let c = s.my_color;
            match n {
                2 => vec![c, (c + 2) % 4],
                3 => vec![c, (c + 1) % 4, (c + 2) % 4],
                _ => vec![0, 1, 2, 3],
            }
        }
    };
    colors.sort();
    let (mut humans, mut bots) = (0, 0);
    colors
        .into_iter()
        .map(|c| match s.mode {
            Mode::Friends => {
                humans += 1;
                Player::new(c, Kind::Human, format!("Player {}", humans))
            }
            Mode::Solo => {
                if c == s.my_color {
                    Player::new(c, Kind::Human, "You".to_string())
                } else {
                    bots += 1;
                    Player::new(c, Kind::Bot(s.diff), format!("Bot {}", bots))
                }
            }
        })
        .collect()
}

fn diff_name(d: Difficulty) -> &'static str {
    match d {
        Difficulty::Easy => "Easy",
        Difficulty::Medium => "Medium",
        Difficulty::Hard => "Hard",
    }
}

fn ordinal(rank: usize) -> &'static str {
    ["1st", "2nd", "3rd", "4th"][rank.clamp(1, 4) - 1]
}

// ====================================================================== match state

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitRoll,
    Rolling,
    Choose,
    Animating,
    Pause,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum After {
    NextTurn,
    RollAgain,
    GameOver,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AnimKind {
    Hop,
    Fly,
}

struct Anim {
    who: (usize, usize),
    pts: Vec<Vec2>,
    t: f32,
    seg: f32,
    kind: AnimKind,
    landed: usize,
}

/// A token as it should be drawn this frame.
struct PV {
    who: (usize, usize),
    pos: Vec2,
    scale: f32,
    lift: f32,
    anim: bool,
    color: usize,
}

enum PlayAction {
    Menu,
    Restart,
}

fn anim_pose(a: &Anim) -> (Vec2, f32, f32) {
    match a.kind {
        AnimKind::Hop => {
            let n = (a.pts.len() - 1) as f32;
            let t = a.t.min(n - 0.001).max(0.0);
            let i = t.floor() as usize;
            let f = t - i as f32;
            let pos = a.pts[i].lerp(a.pts[i + 1], ease_in_out(f));
            let s = (f * PI).sin();
            (pos, s * CELL * 0.6, 1.0 + 0.3 * s)
        }
        AnimKind::Fly => {
            let f = a.t.min(1.0).max(0.0);
            let pos = a.pts[0].lerp(a.pts[1], ease_in_out(f));
            let s = (f * PI).sin();
            (pos, s * CELL * 3.2, 1.0 + 0.35 * s)
        }
    }
}

fn stack_offset(k: usize, n: usize) -> Vec2 {
    let d = CELL * 0.22;
    match n {
        2 => vec2(if k == 0 { -d } else { d }, 0.0),
        3 => [vec2(-d, d * 0.6), vec2(d, d * 0.6), vec2(0.0, -d)][k],
        _ => {
            let a = k as f32 / n as f32 * 2.0 * PI;
            vec2(a.cos(), a.sin()) * d * 1.05
        }
    }
}

struct Match {
    game: Game,
    phase: Phase,
    after: After,
    pause_t: f32,
    dice: Dice,
    fx: Fx,
    roll: i32,
    movable: Vec<usize>,
    timer: f32,
    auto_pick: bool,
    anims: VecDeque<Anim>,
    cur: Option<Anim>,
    /// Tokens that were captured but are still shown on their old square until the hit lands.
    ghost: Vec<((usize, usize), i32)>,
    bonus: bool,
    shake: f32,
    toast: Option<(String, Color, f32)>,
    log: Vec<(String, Color)>,
    over: bool,
    autoplay: bool,
}

impl Match {
    fn new(setup: Setup) -> Self {
        let players = build_players(&setup);
        let mut game = Game::new(players, setup.blockades);
        if setup.mode == Mode::Solo {
            game.turn = game.players.iter().position(|p| p.kind == Kind::Human).unwrap_or(0);
        }
        let mut m = Match {
            game,
            phase: Phase::AwaitRoll,
            after: After::NextTurn,
            pause_t: 0.0,
            dice: Dice::new(),
            fx: Fx::new(),
            roll: 1,
            movable: vec![],
            timer: 0.0,
            auto_pick: false,
            anims: VecDeque::new(),
            cur: None,
            ghost: vec![],
            bonus: false,
            shake: 0.0,
            toast: None,
            log: vec![],
            over: false,
            autoplay: std::env::var("LUDO_AUTOPLAY").is_ok(),
        };
        m.say("Game on! Roll a 6 to leave your yard.".into(), WHITE);
        m.begin_turn();
        m
    }

    fn cur_color(&self) -> usize {
        self.game.players[self.game.turn].color
    }
    fn bot_diff(&self) -> Option<Difficulty> {
        match self.game.players[self.game.turn].kind {
            Kind::Bot(d) => Some(d),
            Kind::Human if self.autoplay => Some(Difficulty::Hard),
            _ => None,
        }
    }
    fn is_bot(&self) -> bool {
        self.bot_diff().is_some()
    }

    fn say(&mut self, s: String, c: Color) {
        self.toast = Some((s.clone(), c, 1.8));
        self.log_only(s, c);
    }
    fn log_only(&mut self, s: String, c: Color) {
        self.log.push((s, c));
        if self.log.len() > 4 {
            self.log.remove(0);
        }
    }

    fn begin_turn(&mut self) {
        self.phase = Phase::AwaitRoll;
        self.timer = 0.85;
        self.movable.clear();
    }

    fn pause(&mut self, t: f32, after: After) {
        self.phase = Phase::Pause;
        self.pause_t = t;
        self.after = after;
    }

    fn roll_dice(&mut self) {
        self.roll = gen_range(1, 7);
        self.dice.start(self.roll);
        self.phase = Phase::Rolling;
    }

    fn on_rolled(&mut self) {
        let p = self.game.turn;
        let roll = self.roll;
        let col = pal(self.cur_color());
        let name = self.game.players[p].name.clone();
        if roll == 6 {
            self.game.sixes += 1;
        } else {
            self.game.sixes = 0;
        }
        self.log_only(format!("{} rolled a {}", name, roll), col);

        if self.game.sixes >= 3 {
            self.say("Three 6s in a row — turn forfeited!".into(), col);
            self.pause(1.4, After::NextTurn);
            return;
        }
        let moves = self.game.legal_moves(p, roll);
        if moves.is_empty() {
            self.say("No valid move".into(), Color::new(1.0, 1.0, 1.0, 0.9));
            self.pause(1.0, After::NextTurn);
            return;
        }
        let mut uniq: Vec<i32> = moves.iter().map(|&i| self.game.players[p].pos[i]).collect();
        uniq.sort();
        uniq.dedup();
        self.auto_pick = uniq.len() == 1;
        self.movable = moves;
        self.timer = if self.is_bot() { 0.75 } else { 0.5 };
        self.phase = Phase::Choose;
    }

    fn execute_move(&mut self, piece: usize) {
        let p = self.game.turn;
        let color = self.game.players[p].color;
        let name = self.game.players[p].name.clone();
        let roll = self.roll;
        let out = self.game.apply(p, piece, roll);
        self.movable.clear();

        let mut pts = Vec::new();
        if out.from < 0 {
            pts.push(yard_slot(color, piece));
            pts.push(piece_base(color, piece, 0));
        } else {
            pts.push(piece_base(color, piece, out.from));
            for s in (out.from + 1)..=out.to {
                pts.push(piece_base(color, piece, s));
            }
        }
        let seg = if out.from < 0 { 0.4 } else { 0.16 };
        self.anims.push_back(Anim { who: (p, piece), pts, t: 0.0, seg, kind: AnimKind::Hop, landed: 0 });

        for &(q, k, old) in &out.captured {
            let qc = self.game.players[q].color;
            self.ghost.push(((q, k), old));
            self.anims.push_back(Anim {
                who: (q, k),
                pts: vec![piece_base(qc, k, old), yard_slot(qc, k)],
                t: 0.0,
                seg: 0.85,
                kind: AnimKind::Fly,
                landed: 0,
            });
            let victim = self.game.players[q].name.clone();
            self.say(format!("{} captured {}'s token!", name, victim), pal(color));
        }
        if out.reached_home {
            self.say(format!("{}: a token made it home!", name), pal(color));
        }
        self.bonus = roll == 6 || !out.captured.is_empty() || out.reached_home;
        self.phase = Phase::Animating;
        self.start_next_anim();
    }

    fn start_next_anim(&mut self) -> bool {
        if let Some(a) = self.anims.pop_front() {
            if a.kind == AnimKind::Fly {
                self.ghost.retain(|g| g.0 != a.who);
            }
            self.cur = Some(a);
            true
        } else {
            false
        }
    }

    fn update_anims(&mut self, dt: f32) {
        if self.cur.is_none() && !self.start_next_anim() {
            self.finish_move();
            return;
        }
        let mut dust: Option<(Vec2, usize)> = None;
        let mut done = false;
        if let Some(a) = self.cur.as_mut() {
            a.t += dt / a.seg;
            let n = a.pts.len() - 1;
            if a.kind == AnimKind::Hop {
                let reached = (a.t.floor() as usize).min(n);
                if reached > a.landed && reached < n {
                    a.landed = reached;
                    dust = Some((a.pts[reached], a.who.0));
                }
            }
            if a.t >= n as f32 {
                done = true;
            }
        }
        if let Some((p, who)) = dust {
            let c = self.game.players[who].color;
            self.fx.burst(p, with_a(pal(c), 0.8), 3);
        }
        if done {
            let a = self.cur.take().unwrap();
            let end = *a.pts.last().unwrap();
            let color = self.game.players[a.who.0].color;
            match a.kind {
                AnimKind::Hop => {
                    let hit = self.anims.iter().any(|x| x.kind == AnimKind::Fly);
                    if hit {
                        self.shake = 0.45;
                        self.fx.burst(end, WHITE, 18);
                        self.fx.burst(end, pal(color), 14);
                    } else {
                        self.fx.burst(end, pal(color), 8);
                    }
                    if self.game.players[a.who.0].pos[a.who.1] == HOME {
                        self.fx.confetti(end.x, end.y, 30.0, 30);
                    }
                }
                AnimKind::Fly => self.fx.burst(end, pal(color), 10),
            }
        }
    }

    fn finish_move(&mut self) {
        let p = self.game.turn;
        if let Some(rank) = self.game.players[p].rank {
            let name = self.game.players[p].name.clone();
            self.say(format!("{} finished in {} place!", name, ordinal(rank)), pal(self.cur_color()));
            self.fx.confetti(BX + BS / 2.0, BY + BS / 2.0, 200.0, 70);
            if self.game.is_over() {
                self.pause(1.8, After::GameOver);
            } else {
                self.pause(0.9, After::NextTurn);
            }
            return;
        }
        if self.bonus {
            self.log_only("Bonus roll!".into(), WHITE);
            self.pause(0.4, After::RollAgain);
        } else {
            self.pause(0.2, After::NextTurn);
        }
    }

    // ---- token views (shared by drawing and mouse picking)

    fn views(&self) -> Vec<PV> {
        let cur_who = self.cur.as_ref().map(|a| a.who);
        let mut v: Vec<PV> = Vec::new();
        let mut groups: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (p, pl) in self.game.players.iter().enumerate() {
            for i in 0..4 {
                if Some((p, i)) == cur_who {
                    continue;
                }
                let pos = self.ghost.iter().find(|g| g.0 == (p, i)).map(|g| g.1).unwrap_or(pl.pos[i]);
                let idx = v.len();
                v.push(PV { who: (p, i), pos: piece_base(pl.color, i, pos), scale: 1.0, lift: 0.0, anim: false, color: pl.color });
                if (0..HOME).contains(&pos) {
                    groups.entry(cell_of(pl.color, pos)).or_default().push(idx);
                }
            }
        }
        for (_, idxs) in groups {
            let n = idxs.len();
            if n < 2 {
                continue;
            }
            for (k, &ix) in idxs.iter().enumerate() {
                v[ix].pos += stack_offset(k, n);
                v[ix].scale = if n == 2 { 0.88 } else { 0.76 };
            }
        }
        v.sort_by(|a, b| a.pos.y.partial_cmp(&b.pos.y).unwrap());
        if let Some(a) = &self.cur {
            let (pos, lift, scale) = anim_pose(a);
            v.push(PV { who: a.who, pos, scale, lift, anim: true, color: self.game.players[a.who.0].color });
        }
        v
    }

    fn pick_piece(&self, mouse: Vec2, views: &[PV]) -> Option<usize> {
        let mut best: Option<(f32, usize)> = None;
        for pv in views {
            if pv.anim || pv.who.0 != self.game.turn || !self.movable.contains(&pv.who.1) {
                continue;
            }
            let d = mouse.distance(pv.pos);
            if d < CELL * 0.62 && best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, pv.who.1));
            }
        }
        best.map(|b| b.1)
    }

    // ---- per-frame update

    fn update(&mut self, dt: f32, ui: &Ui) {
        self.fx.update(dt);
        if self.shake > 0.0 {
            self.shake = (self.shake - dt).max(0.0);
        }
        if let Some(t) = self.toast.as_mut() {
            t.2 -= dt;
        }
        if matches!(self.toast, Some((_, _, t)) if t <= 0.0) {
            self.toast = None;
        }
        if self.dice.update(dt) && self.phase == Phase::Rolling {
            self.on_rolled();
        }

        match self.phase {
            Phase::AwaitRoll => {
                if self.is_bot() {
                    self.timer -= dt;
                    if self.timer <= 0.0 {
                        self.roll_dice();
                    }
                } else {
                    let on_dice = ui.clicked && ui.mouse.distance(DICE_C) < DICE_S * 0.8;
                    if on_dice || is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                        self.roll_dice();
                    }
                }
            }
            Phase::Choose => {
                if let Some(d) = self.bot_diff() {
                    self.timer -= dt;
                    if self.timer <= 0.0 {
                        let pick = self.game.bot_choose(self.game.turn, self.roll, &self.movable, d);
                        self.execute_move(pick);
                    }
                } else if self.auto_pick {
                    self.timer -= dt;
                    if self.timer <= 0.0 {
                        let pick = self.movable[0];
                        self.execute_move(pick);
                    }
                } else {
                    let mut chosen = None;
                    if ui.clicked {
                        chosen = self.pick_piece(ui.mouse, &self.views());
                    }
                    for (i, k) in [KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4].iter().enumerate() {
                        if is_key_pressed(*k) && self.movable.contains(&i) {
                            chosen = Some(i);
                        }
                    }
                    if let Some(c) = chosen {
                        self.execute_move(c);
                    }
                }
            }
            Phase::Animating => self.update_anims(dt),
            Phase::Pause => {
                self.pause_t -= dt;
                if self.pause_t <= 0.0 {
                    match self.after {
                        After::NextTurn => {
                            self.game.next_turn();
                            self.begin_turn();
                        }
                        After::RollAgain => self.begin_turn(),
                        After::GameOver => self.over = true,
                    }
                }
            }
            Phase::Rolling => {}
        }
    }

    // ---- drawing

    fn draw_world(&self, ui: &Ui) {
        let t = ui.time;
        draw_board(Some(self.cur_color()), t);

        let views = self.views();
        let human_choosing = self.phase == Phase::Choose && !self.is_bot();
        let hovered = if human_choosing && !self.auto_pick { self.pick_piece(ui.mouse, &views) } else { None };

        // destination markers
        if self.phase == Phase::Choose {
            let pl = &self.game.players[self.game.turn];
            let pulse = 0.5 + 0.5 * (t * 6.0).sin();
            for &i in &self.movable {
                let to = Game::dest(pl.pos[i], self.roll);
                let tp = piece_base(pl.color, i, to);
                let hot = hovered == Some(i) || self.auto_pick || self.is_bot();
                let a = if hot { 0.55 } else { 0.25 };
                draw_circle(tp.x, tp.y, CELL * 0.34, with_a(pal(pl.color), a * 0.6));
                draw_circle_lines(tp.x, tp.y, CELL * (0.38 + 0.05 * pulse), 3.0, Color::new(1.0, 1.0, 1.0, a + 0.25));
            }
        }

        for pv in &views {
            let selectable =
                self.phase == Phase::Choose && pv.who.0 == self.game.turn && self.movable.contains(&pv.who.1);
            let glow = if selectable { 1.0 } else { 0.0 };
            let (mut scale, mut lift) = (pv.scale, pv.lift);
            if selectable {
                lift += 3.0 + 3.0 * (t * 6.0 + pv.who.1 as f32).sin().abs();
                if hovered == Some(pv.who.1) {
                    scale *= 1.18;
                    lift += 4.0;
                }
            }
            draw_token(pv.pos, pv.color, scale, lift, glow, t);
        }
        self.fx.draw();

        // toast over the board
        if let Some((s, c, life)) = &self.toast {
            let a = (life / 0.35).min((1.8 - life) / 0.15).clamp(0.0, 1.0);
            let w = ui.width(s, 30) + 56.0;
            let (x, y) = (BX + BS / 2.0 - w / 2.0, BY + BS / 2.0 - 28.0);
            rrect(x, y, w, 56.0, 28.0, Color::new(0.06, 0.07, 0.14, 0.86 * a));
            rrect_lines(x, y, w, 56.0, 28.0, 3.0, with_a(*c, a));
            ui.text_c(s, x + w / 2.0, y + 28.0, 30, with_a(WHITE, a));
        }
    }

    fn draw(&self, ui: &Ui) -> Option<PlayAction> {
        self.draw_world(ui);
        self.draw_panel(ui)
    }

    fn draw_panel(&self, ui: &Ui) -> Option<PlayAction> {
        let t = ui.time;
        let px = PANEL_X;
        let mut action = None;

        // title
        let letters = ["L", "U", "D", "O"];
        let total: f32 = letters.iter().map(|l| ui.width(l, 60) + 4.0).sum::<f32>() - 4.0;
        let mut x = px + PANEL_W / 2.0 - total / 2.0;
        for (i, ch) in letters.iter().enumerate() {
            let y = 62.0 + (t * 3.0 + i as f32 * 0.8).sin() * 3.0;
            ui.text(ch, x + 2.0, y + 3.0, 60, Color::new(0.0, 0.0, 0.0, 0.4));
            ui.text(ch, x, y, 60, pal(i));
            x += ui.width(ch, 60) + 4.0;
        }

        // turn banner
        let cur = &self.game.players[self.game.turn];
        let cc = pal(cur.color);
        let label = if cur.name == "You" { "Your turn".to_string() } else { format!("{}'s turn", cur.name) };
        rrect(px, 96.0, PANEL_W, 52.0, 16.0, dark(cc, 0.5));
        rrect(px, 92.0, PANEL_W, 52.0, 16.0, cc);
        let tc = if cur.color == 2 { rgb(40, 36, 0) } else { WHITE };
        ui.text_c(&label, px + PANEL_W / 2.0, 118.0, 32, tc);

        // player cards
        for (i, pl) in self.game.players.iter().enumerate() {
            let y = 160.0 + i as f32 * 60.0;
            let active = i == self.game.turn && pl.rank.is_none();
            rrect(px, y, PANEL_W, 52.0, 14.0, Color::new(1.0, 1.0, 1.0, if active { 0.16 } else { 0.07 }));
            if active {
                rrect_lines(px, y, PANEL_W, 52.0, 14.0, 3.0, pal(pl.color));
            }
            draw_circle(px + 28.0, y + 26.0, 15.0, dark(pal(pl.color), 0.5));
            draw_circle(px + 28.0, y + 25.0, 13.0, pal(pl.color));
            ui.text(&pl.name, px + 54.0, y + 25.0, 26, WHITE);
            let sub = match (pl.rank, pl.kind) {
                (Some(r), _) => format!("Finished {}", ordinal(r)),
                (None, Kind::Human) => COLOR_NAMES[pl.color].to_string(),
                (None, Kind::Bot(d)) => format!("{} · Bot {}", COLOR_NAMES[pl.color], diff_name(d)),
            };
            ui.text(&sub, px + 54.0, y + 45.0, 17, Color::new(1.0, 1.0, 1.0, 0.55));
            for k in 0..4 {
                let cx = px + PANEL_W - 24.0 - (3 - k) as f32 * 22.0;
                if k < pl.home_count() {
                    draw_circle(cx, y + 26.0, 8.0, pal(pl.color));
                } else {
                    draw_circle_lines(cx, y + 26.0, 8.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.3));
                }
            }
        }

        // dice
        let can_roll = self.phase == Phase::AwaitRoll && !self.is_bot();
        rrect(px, 408.0, PANEL_W, 200.0, 24.0, Color::new(1.0, 1.0, 1.0, 0.06));
        self.dice.draw(DICE_C, DICE_S, t, self.cur_color(), can_roll);

        let status = match self.phase {
            Phase::AwaitRoll if self.is_bot() => "Rolling...".to_string(),
            Phase::AwaitRoll => if cfg!(target_os = "android") { "Tap the dice to roll".to_string() } else { "Click the dice or press SPACE".to_string() },
            Phase::Choose if self.is_bot() => "Thinking...".to_string(),
            Phase::Choose if self.auto_pick => "Only one move".to_string(),
            Phase::Choose => format!("Rolled {} — pick a glowing token", self.roll),
            _ => String::new(),
        };
        ui.text_c(&status, px + PANEL_W / 2.0, 640.0, 22, Color::new(1.0, 1.0, 1.0, 0.85));

        // event log (newest first)
        for (i, (s, c)) in self.log.iter().rev().enumerate() {
            let a = (0.95 - i as f32 * 0.22).max(0.25);
            ui.text(s, px + 6.0, 676.0 + i as f32 * 18.0, 18, with_a(if i == 0 { *c } else { WHITE }, a));
        }

        // buttons
        if ui.button(Rect::new(px, 752.0, 165.0, 40.0), "Menu", rgb(90, 98, 140), WHITE, 24) {
            action = Some(PlayAction::Menu);
        }
        if ui.button(Rect::new(px + 185.0, 752.0, 165.0, 40.0), "Restart", rgb(230, 120, 30), WHITE, 24) {
            action = Some(PlayAction::Restart);
        }
        action
    }

    fn draw_results(&self, ui: &Ui) -> Option<PlayAction> {
        let t = ui.time;
        draw_rectangle(-2000.0, -2000.0, 6000.0, 6000.0, Color::new(0.03, 0.04, 0.1, 0.78));
        let n = self.game.players.len() as f32;
        let (w, h) = (560.0, 118.0 + n * 76.0 + 96.0);
        let (x, y) = (VW / 2.0 - w / 2.0, VH / 2.0 - h / 2.0);
        rrect(x, y + 8.0, w, h, 30.0, Color::new(0.0, 0.0, 0.0, 0.4));
        rrect(x, y, w, h, 30.0, rgb(30, 36, 64));
        rrect_lines(x, y, w, h, 30.0, 3.0, Color::new(1.0, 1.0, 1.0, 0.25));
        ui.text_cs("GAME OVER", VW / 2.0, y + 62.0 + (t * 3.0).sin() * 3.0, 64, rgb(255, 214, 10));

        let order = self.game.standings();
        let medals = [rgb(255, 205, 40), rgb(200, 205, 215), rgb(205, 127, 50), rgb(120, 130, 160)];
        for (i, &pi) in order.iter().enumerate() {
            let pl = &self.game.players[pi];
            let ry = y + 110.0 + i as f32 * 76.0;
            rrect(x + 30.0, ry, w - 60.0, 64.0, 16.0, Color::new(1.0, 1.0, 1.0, if i == 0 { 0.16 } else { 0.07 }));
            draw_circle(x + 68.0, ry + 32.0, 20.0, medals[i.min(3)]);
            ui.text_c(&format!("{}", i + 1), x + 68.0, ry + 32.0, 26, rgb(30, 30, 40));
            draw_circle(x + 124.0, ry + 32.0, 16.0, dark(pal(pl.color), 0.5));
            draw_circle(x + 124.0, ry + 31.0, 14.0, pal(pl.color));
            ui.text(&pl.name, x + 156.0, ry + 30.0, 30, WHITE);
            let sub = match pl.kind {
                Kind::Human => COLOR_NAMES[pl.color].to_string(),
                Kind::Bot(d) => format!("{} · Bot {}", COLOR_NAMES[pl.color], diff_name(d)),
            };
            ui.text(&sub, x + 156.0, ry + 52.0, 18, Color::new(1.0, 1.0, 1.0, 0.55));
            ui.text(&format!("{}/4 home", pl.home_count()), x + w - 150.0, ry + 40.0, 24, Color::new(1.0, 1.0, 1.0, 0.8));
        }
        let by = y + h - 82.0;
        if ui.button(Rect::new(x + 30.0, by, 235.0, 56.0), "Play Again", rgb(0, 180, 95), WHITE, 30) {
            return Some(PlayAction::Restart);
        }
        if ui.button(Rect::new(x + w - 265.0, by, 235.0, 56.0), "Main Menu", rgb(90, 98, 140), WHITE, 30) {
            return Some(PlayAction::Menu);
        }
        None
    }
}

// ====================================================================== menu & rules screens

enum MenuAction {
    Start,
    Rules,
    Quit,
}

fn draw_background(view: Rect, t: f32) {
    draw_rectangle(view.x - 5.0, view.y - 5.0, view.w + 10.0, view.h + 10.0, rgb(19, 23, 42));
    for (i, (x, y)) in [(0.0, 0.0), (VW, 0.0), (VW, VH), (0.0, VH)].iter().enumerate() {
        draw_poly(*x, *y, 96, 420.0, 0.0, with_a(pal(i), 0.06));
        draw_poly(*x, *y, 96, 300.0, 0.0, with_a(pal(i), 0.06));
    }
    for i in 0..18 {
        let f = i as f32;
        let x = (f * 137.5 + 40.0) % VW;
        let speed = 16.0 + (i % 5) as f32 * 7.0;
        let y = VH + 50.0 - ((t * speed + f * 97.0) % (VH + 100.0));
        let r = 10.0 + (i % 4) as f32 * 6.0;
        let sway = (t * 0.8 + f).sin() * 14.0;
        draw_circle(x + sway, y, r, with_a(pal(i % 4), 0.12));
        draw_circle_lines(x + sway, y, r, 2.0, with_a(pal(i % 4), 0.25));
    }
}

fn label(ui: &Ui, s: &str, x: f32, y: f32) {
    ui.text(s, x, y, 20, Color::new(1.0, 1.0, 1.0, 0.55));
}

fn draw_menu(ui: &Ui, s: &mut Setup) -> Option<MenuAction> {
    let t = ui.time;
    let mut action = None;

    // animated title
    let letters = ["L", "U", "D", "O"];
    let size = 120;
    let total: f32 = letters.iter().map(|l| ui.width(l, size) + 8.0).sum::<f32>() - 8.0;
    let mut x = VW / 2.0 - total / 2.0;
    for (i, l) in letters.iter().enumerate() {
        let y = 112.0 + (t * 3.0 + i as f32 * 0.9).sin() * 7.0;
        ui.text(l, x + 4.0, y + 6.0, size, Color::new(0.0, 0.0, 0.0, 0.45));
        ui.text(l, x, y, size, pal(i));
        x += ui.width(l, size) + 8.0;
    }
    ui.text_c("The classic family board game", VW / 2.0, 148.0, 26, Color::new(1.0, 1.0, 1.0, 0.6));

    // panel
    let (px, py, pw, ph) = (290.0, 172.0, 600.0, 545.0);
    rrect(px, py, pw, ph, 26.0, Color::new(1.0, 1.0, 1.0, 0.07));
    rrect_lines(px, py, pw, ph, 26.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.16));
    let ix = px + 25.0;
    let iw = pw - 50.0;
    let accent = rgb(255, 214, 10);

    label(ui, "GAME MODE", ix, 207.0);
    if ui.choice(Rect::new(ix, 216.0, 267.0, 50.0), "Play with Friends", s.mode == Mode::Friends, accent, 26) {
        s.mode = Mode::Friends;
    }
    if ui.choice(Rect::new(ix + 283.0, 216.0, 267.0, 50.0), "Solo vs Bots", s.mode == Mode::Solo, accent, 26) {
        s.mode = Mode::Solo;
    }

    label(ui, if s.mode == Mode::Solo { "TOTAL PLAYERS (YOU + BOTS)" } else { "NUMBER OF PLAYERS" }, ix, 297.0);
    for (i, n) in [2usize, 3, 4].iter().enumerate() {
        let r = Rect::new(ix + i as f32 * 188.0, 306.0, 174.0, 50.0);
        let txt = if s.mode == Mode::Solo { format!("{}  (1 + {})", n, n - 1) } else { format!("{} Players", n) };
        if ui.choice(r, &txt, s.players == *n, accent, 26) {
            s.players = *n;
        }
    }

    if s.mode == Mode::Solo {
        label(ui, &format!("YOUR COLOR  ·  {}", COLOR_NAMES[s.my_color].to_uppercase()), ix, 392.0);
        for c in 0..4 {
            let (cx, cy) = (ix + 28.0 + c as f32 * 76.0, 433.0);
            let r = Rect::new(cx - 28.0, cy - 28.0, 56.0, 56.0);
            let hov = ui.hover(r);
            if s.my_color == c {
                draw_circle(cx, cy, 31.0 + 2.0 * (t * 5.0).sin(), Color::new(1.0, 1.0, 1.0, 0.25));
                draw_circle_lines(cx, cy, 29.0, 3.0, WHITE);
            }
            draw_circle(cx, cy + 3.0, 24.0, dark(pal(c), 0.5));
            draw_circle(cx, cy, if hov { 26.0 } else { 24.0 }, pal(c));
            draw_circle(cx - 7.0, cy - 8.0, 5.0, Color::new(1.0, 1.0, 1.0, 0.6));
            if hov && ui.clicked {
                s.my_color = c;
            }
        }
        // who you will be playing against
        let seats = build_players(s);
        let sx = ix + 330.0;
        ui.text("Opponents:", sx, 440.0, 22, Color::new(1.0, 1.0, 1.0, 0.55));
        let mut bx = sx + 125.0;
        for p in seats.iter().filter(|p| p.kind != Kind::Human) {
            draw_circle(bx, 436.0, 13.0, dark(pal(p.color), 0.5));
            draw_circle(bx, 434.0, 11.0, pal(p.color));
            bx += 32.0;
        }
    } else {
        label(ui, "TURN ORDER (CLOCKWISE)", ix, 392.0);
        let seats = build_players(s);
        for (i, p) in seats.iter().enumerate() {
            let cx = ix + 28.0 + i as f32 * 76.0;
            draw_circle(cx, 436.0, 24.0, dark(pal(p.color), 0.5));
            draw_circle(cx, 433.0, 24.0, pal(p.color));
            ui.text_c(&format!("{}", i + 1), cx, 433.0, 28, if p.color == 2 { rgb(40, 36, 0) } else { WHITE });
        }
    }

    if s.mode == Mode::Solo {
        label(ui, "BOT DIFFICULTY", ix, 489.0);
        let ds = [
            (Difficulty::Easy, "Easy", rgb(60, 220, 130)),
            (Difficulty::Medium, "Medium", rgb(255, 214, 10)),
            (Difficulty::Hard, "Hard", rgb(255, 90, 90)),
        ];
        for (i, (d, name, col)) in ds.iter().enumerate() {
            if ui.choice(Rect::new(ix + i as f32 * 188.0, 498.0, 174.0, 48.0), name, s.diff == *d, *col, 26) {
                s.diff = *d;
            }
        }
        let desc = match s.diff {
            Difficulty::Easy => "Bots move at random. Great for learning the game.",
            Difficulty::Medium => "Bots capture, leave the yard and favour safe squares.",
            Difficulty::Hard => "Bots dodge danger, hunt your tokens and plan ahead.",
        };
        ui.text_c(desc, VW / 2.0, 572.0, 21, Color::new(1.0, 1.0, 1.0, 0.7));
    } else {
        ui.text_c("Pass-and-play: everyone shares this screen.", VW / 2.0, 510.0, 24, Color::new(1.0, 1.0, 1.0, 0.7));
        ui.text_c("Turns follow the board clockwise.", VW / 2.0, 542.0, 21, Color::new(1.0, 1.0, 1.0, 0.5));
    }

    if ui.switch(Rect::new(ix, 594.0, iw, 46.0), "Blockade rule", s.blockades) {
        s.blockades = !s.blockades;
    }

    if ui.button(Rect::new(ix, 650.0, iw, 56.0), "START GAME", rgb(0, 185, 100), WHITE, 36) {
        action = Some(MenuAction::Start);
    }

    if ui.button(Rect::new(px, 737.0, 190.0, 46.0), "How to Play", rgb(70, 110, 200), WHITE, 26) {
        action = Some(MenuAction::Rules);
    }
    if !cfg!(target_os = "android")
        && ui.button(Rect::new(px + pw - 190.0, 737.0, 190.0, 46.0), "Quit", rgb(200, 60, 70), WHITE, 26)
    {
        action = Some(MenuAction::Quit);
    }
    action
}

fn draw_rules(ui: &Ui) -> bool {
    let (px, py, pw, ph) = (150.0, 50.0, 880.0, 700.0);
    rrect(px, py, pw, ph, 28.0, Color::new(1.0, 1.0, 1.0, 0.08));
    rrect_lines(px, py, pw, ph, 28.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.18));
    ui.text_cs("HOW TO PLAY", VW / 2.0, py + 52.0, 52, rgb(255, 214, 10));
    let lines = [
        ("Goal", "Bring all 4 of your tokens around the board and into the centre."),
        ("Start", "Roll a 6 to move a token from your yard onto your start square."),
        ("Moving", "Tokens travel clockwise. Roll the exact number to reach home."),
        ("Sixes", "A 6 gives another roll. Three 6s in a row forfeit your turn."),
        ("Capture", "Land on a lone opponent to send it home to its yard, then roll again."),
        ("Safe", "Start squares and star squares are safe: nobody is captured there."),
        ("Home", "Reaching home also earns a bonus roll."),
        ("Blockade", "Optional: two of your tokens on one square can't be passed or landed on."),
        ("No move?", "If no token can move, the turn passes automatically."),
        ("Winning", "Play continues for ranks until only one player has tokens left."),
        ("Controls", "Click the dice or press SPACE to roll. Click a glowing token (or 1-4) to move."),
    ];
    for (i, (k, v)) in lines.iter().enumerate() {
        let y = py + 112.0 + i as f32 * 49.0;
        let c = pal(i % 4);
        draw_circle(px + 44.0, y - 6.0, 8.0, c);
        ui.text(k, px + 66.0, y, 26, c);
        ui.text(v, px + 190.0, y, 22, Color::new(1.0, 1.0, 1.0, 0.88));
    }
    ui.button(Rect::new(VW / 2.0 - 110.0, py + ph - 70.0, 220.0, 50.0), "Back", rgb(70, 110, 200), WHITE, 30)
}

// ====================================================================== main loop

#[derive(PartialEq, Eq)]
enum Screen {
    Menu,
    Rules,
    Play,
    Results,
}

static LAST_PANIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Simple error screen (drawn in plain screen coordinates). Returns true when "Back to menu" is tapped.
fn draw_crash(ui: &Ui, msg: &str) -> bool {
    clear_background(rgb(38, 12, 20));
    let (sw, sh) = (screen_width(), screen_height());
    let fs = (sh / 20.0).clamp(14.0, 32.0);
    ui.text("The game hit an error", 24.0, fs * 1.8, (fs * 1.4) as u16, rgb(255, 120, 120));
    ui.text("Please send a screenshot of this screen to the developer.", 24.0, fs * 3.2, fs as u16, Color::new(1.0, 1.0, 1.0, 0.8));
    let per_line = (((sw - 48.0) / (fs * 0.5)) as usize).max(20);
    let chars: Vec<char> = msg.chars().collect();
    for (i, chunk) in chars.chunks(per_line).take(12).enumerate() {
        let line: String = chunk.iter().collect();
        ui.text(&line, 24.0, fs * (5.0 + i as f32 * 1.25), fs as u16, WHITE);
    }
    ui.button(Rect::new(sw / 2.0 - 130.0, sh - 84.0, 260.0, 56.0), "Back to menu", rgb(70, 110, 200), WHITE, 30)
}

#[macroquad::main(window_conf)]
async fn main() {
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        *LAST_PANIC.lock().unwrap_or_else(|p| p.into_inner()) = format!("{}", info);
        prev_hook(info);
    }));
    rand::srand((macroquad::miniquad::date::now() * 1000.0) as u64);
    let font = load_ttf_font_from_bytes(include_bytes!("../assets/LilitaOne-Regular.ttf")).ok();
    let mut ui = Ui::new(font);

    let mut screen = Screen::Menu;
    let mut setup = Setup::default();
    let mut game: Option<Match> = None;

    // developer hooks used for automated screenshots / smoke tests
    let shot = std::env::var("LUDO_SHOT").ok();
    let shot_frame: u32 = std::env::var("LUDO_FRAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(120);
    if std::env::var("LUDO_RULES").is_ok() {
        screen = Screen::Rules;
    }
    if std::env::var("LUDO_SOLO").is_ok() {
        setup.mode = Mode::Solo;
        setup.players = 3;
    }
    if std::env::var("LUDO_START").is_ok() {
        game = Some(Match::new(setup.clone()));
        screen = Screen::Play;
    }
    let speed: f32 = std::env::var("LUDO_SPEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    if let Some(n) = std::env::var("LUDO_PLAYERS").ok().and_then(|s| s.parse::<usize>().ok()) {
        setup.players = n;
        if game.is_some() {
            game = Some(Match::new(setup.clone()));
        }
    }
    let substeps: u32 = std::env::var("LUDO_FF").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut frame = 0u32;
    let mut crash: Option<String> = None;

    loop {
        if let Some(msg) = &crash {
            // Something panicked: show the error instead of silently closing.
            set_default_camera();
            let (mx, my) = mouse_position();
            ui.mouse = vec2(mx, my);
            ui.clicked = is_mouse_button_pressed(MouseButton::Left);
            ui.enabled = true;
            if draw_crash(&ui, msg) {
                crash = None;
                screen = Screen::Menu;
                game = None;
            }
        } else {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if frame == 5 && std::env::var("LUDO_CRASH").is_ok() {
            panic!("test panic: this is how an error would look");
        }
        let (sw, sh) = (screen_width(), screen_height());
        let scale = (sw / VW).min(sh / VH);
        let base_view = Rect::new(VW / 2.0 - sw / scale / 2.0, VH / 2.0 - sh / scale / 2.0, sw / scale, sh / scale);
        let mut view = base_view;
        let (mx, my) = mouse_position();
        ui.mouse = vec2(base_view.x + mx / scale, base_view.y + my / scale);
        ui.clicked = is_mouse_button_pressed(MouseButton::Left);
        ui.time = get_time() as f32;
        ui.enabled = true;
        let dt = get_frame_time().min(0.05) * speed;

        // update
        if let Some(m) = game.as_mut() {
            if screen == Screen::Play {
                for _ in 0..substeps {
                    m.update(dt, &ui);
                }
                if m.over {
                    screen = Screen::Results;
                }
            } else if screen == Screen::Results {
                m.fx.update(dt);
                if gen_range(0, 100) < 6 {
                    m.fx.confetti(gen_range(0.0, VW), -10.0, 20.0, 3);
                }
            }
            if m.shake > 0.0 {
                let s = m.shake * 14.0;
                view.x += gen_range(-s, s);
                view.y += gen_range(-s, s);
            }
        }

        // Y-down virtual coordinates (matches the mouse mapping above).
        set_camera(&Camera2D {
            target: vec2(view.x + view.w / 2.0, view.y + view.h / 2.0),
            zoom: vec2(2.0 / view.w, 2.0 / view.h),
            ..Default::default()
        });
        draw_background(base_view, ui.time);

        match screen {
            Screen::Menu => match draw_menu(&ui, &mut setup) {
                Some(MenuAction::Start) => {
                    game = Some(Match::new(setup.clone()));
                    screen = Screen::Play;
                }
                Some(MenuAction::Rules) => screen = Screen::Rules,
                Some(MenuAction::Quit) => std::process::exit(0),
                None => {}
            },
            Screen::Rules => {
                if draw_rules(&ui) {
                    screen = Screen::Menu;
                }
            }
            Screen::Play => {
                let act = game.as_ref().and_then(|m| m.draw(&ui));
                match act {
                    Some(PlayAction::Menu) => {
                        screen = Screen::Menu;
                        game = None;
                    }
                    Some(PlayAction::Restart) => game = Some(Match::new(setup.clone())),
                    None => {}
                }
            }
            Screen::Results => {
                let mut act = None;
                if let Some(m) = game.as_ref() {
                    ui.enabled = false; // board is just a backdrop here
                    m.draw(&ui);
                    ui.enabled = true;
                    act = m.draw_results(&ui);
                    m.fx.draw();
                }
                match act {
                    Some(PlayAction::Menu) => {
                        screen = Screen::Menu;
                        game = None;
                    }
                    Some(PlayAction::Restart) => {
                        game = Some(Match::new(setup.clone()));
                        screen = Screen::Play;
                    }
                    None => {}
                }
            }
        }

        set_default_camera();
            }));
            if result.is_err() {
                set_default_camera();
                let text = LAST_PANIC.lock().unwrap_or_else(|p| p.into_inner()).clone();
                crash = Some(if text.is_empty() { "unknown error".to_string() } else { text });
            }
        }

        frame += 1;
        if let Some(path) = &shot {
            if frame == shot_frame {
                get_screen_data().export_png(path);
                std::process::exit(0);
            }
        }
        next_frame().await
    }
}
