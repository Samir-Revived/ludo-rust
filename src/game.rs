//! Core Ludo rules engine and bot AI. No rendering code lives here.
//!
//! Token position encoding (per player, relative to that player's own start):
//!   -1        token is in its yard
//!   0..=50    on the shared 52-square track (0 = own start square)
//!   51..=55   on the private home column
//!   56        finished (home)

use macroquad::rand::gen_range;

pub const TRACK_LEN: i32 = 52;
pub const HOME: i32 = 56;
/// Track index of each colour's start square. Colours go clockwise: Red, Green, Yellow, Blue.
pub const START: [i32; 4] = [0, 13, 26, 39];
/// Safe squares: the four start squares and the four star squares.
pub const SAFE: [i32; 8] = [0, 8, 13, 21, 26, 34, 39, 47];
pub const COLOR_NAMES: [&str; 4] = ["Red", "Green", "Yellow", "Blue"];

/// The 52 shared track squares as (column, row) on the 15x15 grid, clockwise from Red's start.
pub const TRACK: [(i32, i32); 52] = [
    (1, 6), (2, 6), (3, 6), (4, 6), (5, 6),
    (6, 5), (6, 4), (6, 3), (6, 2), (6, 1), (6, 0),
    (7, 0),
    (8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5),
    (9, 6), (10, 6), (11, 6), (12, 6), (13, 6), (14, 6),
    (14, 7),
    (14, 8), (13, 8), (12, 8), (11, 8), (10, 8), (9, 8),
    (8, 9), (8, 10), (8, 11), (8, 12), (8, 13), (8, 14),
    (7, 14),
    (6, 14), (6, 13), (6, 12), (6, 11), (6, 10), (6, 9),
    (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8),
    (0, 7),
    (0, 6),
];

pub const HOME_COL: [[(i32, i32); 5]; 4] = [
    [(1, 7), (2, 7), (3, 7), (4, 7), (5, 7)],
    [(7, 1), (7, 2), (7, 3), (7, 4), (7, 5)],
    [(13, 7), (12, 7), (11, 7), (10, 7), (9, 7)],
    [(7, 13), (7, 12), (7, 11), (7, 10), (7, 9)],
];

pub const FINISH: [(i32, i32); 4] = [(6, 7), (7, 6), (8, 7), (7, 8)];

/// Grid cell of a token with relative position `pos` (0..=56).
pub fn cell_of(color: usize, pos: i32) -> (i32, i32) {
    match pos {
        0..=50 => TRACK[((START[color] + pos) % TRACK_LEN) as usize],
        51..=55 => HOME_COL[color][(pos - 51) as usize],
        _ => FINISH[color],
    }
}

/// Absolute track index if the token is on the shared track.
pub fn abs_of(color: usize, pos: i32) -> Option<i32> {
    if (0..=50).contains(&pos) {
        Some((START[color] + pos) % TRACK_LEN)
    } else {
        None
    }
}

pub fn is_safe(abs: i32) -> bool {
    SAFE.contains(&abs)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Easy,
    Medium,
    Hard,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Human,
    Bot(Difficulty),
}

#[derive(Clone)]
pub struct Player {
    pub color: usize,
    pub kind: Kind,
    pub name: String,
    pub pos: [i32; 4],
    pub rank: Option<usize>,
}

impl Player {
    pub fn new(color: usize, kind: Kind, name: String) -> Self {
        Player { color, kind, name, pos: [-1; 4], rank: None }
    }
    pub fn home_count(&self) -> usize {
        self.pos.iter().filter(|&&p| p == HOME).count()
    }
}

pub struct MoveOutcome {
    pub from: i32,
    pub to: i32,
    /// (player index, token index, old relative position)
    pub captured: Vec<(usize, usize, i32)>,
    pub reached_home: bool,
}

pub struct Game {
    pub players: Vec<Player>,
    pub turn: usize,
    pub blockades: bool,
    pub sixes: u8,
    pub finished: usize,
}

impl Game {
    pub fn new(players: Vec<Player>, blockades: bool) -> Self {
        Game { players, turn: 0, blockades, sixes: 0, finished: 0 }
    }

    /// Does any player other than `except` hold a block (2+ tokens) on this absolute square?
    fn block_at(&self, abs: i32, except: usize) -> bool {
        self.players.iter().enumerate().any(|(q, pl)| {
            q != except
                && pl.pos.iter().filter(|&&p| abs_of(pl.color, p) == Some(abs)).count() >= 2
        })
    }

    /// Is the walk from `from` (exclusive) to `to` (inclusive) obstructed by an opposing block?
    fn path_blocked(&self, p: usize, from: i32, to: i32) -> bool {
        let color = self.players[p].color;
        ((from + 1)..=to.min(50)).any(|s| {
            abs_of(color, s).map_or(false, |a| self.block_at(a, p))
        })
    }

    pub fn dest(pos: i32, roll: i32) -> i32 {
        if pos < 0 { 0 } else { pos + roll }
    }

    /// Token indices of player `p` that may legally move with `roll`.
    pub fn legal_moves(&self, p: usize, roll: i32) -> Vec<usize> {
        let pl = &self.players[p];
        let mut v = Vec::new();
        for i in 0..4 {
            let pos = pl.pos[i];
            if pos == HOME {
                continue;
            }
            if pos < 0 {
                if roll == 6 && !(self.blockades && self.path_blocked(p, -1, 0)) {
                    v.push(i);
                }
                continue;
            }
            let to = pos + roll;
            if to > HOME {
                continue; // exact roll needed to finish
            }
            if self.blockades && self.path_blocked(p, pos, to) {
                continue;
            }
            v.push(i);
        }
        v
    }

    /// Apply a move. Captured tokens are sent back to their yards immediately.
    pub fn apply(&mut self, p: usize, piece: usize, roll: i32) -> MoveOutcome {
        let color = self.players[p].color;
        let from = self.players[p].pos[piece];
        let to = Self::dest(from, roll);
        self.players[p].pos[piece] = to;

        let mut captured = Vec::new();
        if let Some(a) = abs_of(color, to) {
            if !is_safe(a) {
                for q in 0..self.players.len() {
                    if q == p {
                        continue;
                    }
                    let qc = self.players[q].color;
                    for k in 0..4 {
                        if abs_of(qc, self.players[q].pos[k]) == Some(a) {
                            captured.push((q, k, self.players[q].pos[k]));
                        }
                    }
                }
            }
        }
        for &(q, k, _) in &captured {
            self.players[q].pos[k] = -1;
        }

        let reached_home = to == HOME;
        if reached_home && self.players[p].pos.iter().all(|&x| x == HOME) {
            self.finished += 1;
            self.players[p].rank = Some(self.finished);
        }
        MoveOutcome { from, to, captured, reached_home }
    }

    pub fn next_turn(&mut self) {
        self.sixes = 0;
        let n = self.players.len();
        for _ in 0..n {
            self.turn = (self.turn + 1) % n;
            if self.players[self.turn].rank.is_none() {
                break;
            }
        }
    }

    pub fn is_over(&self) -> bool {
        self.players.iter().filter(|p| p.rank.is_none()).count() <= 1
    }

    /// Player indices ordered by final standing.
    pub fn standings(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.players.len()).collect();
        v.sort_by_key(|&i| {
            let pl = &self.players[i];
            (pl.rank.unwrap_or(99), -pl.pos.iter().sum::<i32>())
        });
        v
    }

    // ------------------------------------------------------------------ AI

    /// Number of opposing tokens that could hit a token standing on `abs` next turn.
    fn threats(&self, me: usize, abs: i32) -> u32 {
        let mut n = 0;
        for (q, pl) in self.players.iter().enumerate() {
            if q == me {
                continue;
            }
            for &pos in pl.pos.iter() {
                if let Some(a) = abs_of(pl.color, pos) {
                    let d = (abs - a).rem_euclid(TRACK_LEN);
                    if (1..=6).contains(&d) && pos + d <= 50 {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Number of unsafe opposing tokens 1..=6 squares ahead of `abs`.
    fn targets_ahead(&self, me: usize, abs: i32) -> u32 {
        let mut n = 0;
        for (q, pl) in self.players.iter().enumerate() {
            if q == me {
                continue;
            }
            for &pos in pl.pos.iter() {
                if let Some(a) = abs_of(pl.color, pos) {
                    let d = (a - abs).rem_euclid(TRACK_LEN);
                    if (1..=6).contains(&d) && !is_safe(a) {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    fn score_move(&self, p: usize, piece: usize, roll: i32, diff: Difficulty) -> f32 {
        let pl = &self.players[p];
        let color = pl.color;
        let from = pl.pos[piece];
        let to = Self::dest(from, roll);
        let mut s = gen_range(0.0f32, 3.0);

        if to == HOME {
            s += 100.0;
        }
        if from < 0 {
            s += 55.0;
        }
        if from <= 50 && (51..HOME).contains(&to) {
            s += 35.0;
        }
        s += to as f32 * 0.35;

        let dest_abs = abs_of(color, to);
        let mut captures = 0u32;
        let mut captured_value = 0.0f32;
        if let Some(a) = dest_abs {
            if is_safe(a) {
                s += 20.0;
            } else {
                for (q, op) in self.players.iter().enumerate() {
                    if q == p {
                        continue;
                    }
                    for &x in op.pos.iter() {
                        if abs_of(op.color, x) == Some(a) {
                            captures += 1;
                            captured_value += x as f32;
                        }
                    }
                }
                s += captures as f32 * 80.0 + captured_value * 0.8;
            }
        }

        if diff == Difficulty::Hard {
            let value = to as f32 + 12.0;
            // Rescue a token that is currently exposed.
            if let Some(a) = abs_of(color, from) {
                if !is_safe(a) {
                    s += self.threats(p, a) as f32 * value * 0.55;
                }
            }
            // Avoid landing in danger (unless the move captures).
            if let Some(a) = dest_abs {
                if !is_safe(a) && captures == 0 {
                    s -= self.threats(p, a) as f32 * value * 0.9;
                }
                // Prefer squares from which we threaten opponents.
                s += self.targets_ahead(p, a) as f32 * 6.0;
            }
            // Tokens in the home column are untouchable; don't rush the ones that are already safe.
            if from >= 51 {
                s -= 8.0;
            }
        }
        s
    }

    pub fn bot_choose(&self, p: usize, roll: i32, moves: &[usize], diff: Difficulty) -> usize {
        if diff == Difficulty::Easy || moves.len() == 1 {
            return moves[gen_range(0, moves.len())];
        }
        let mut best = moves[0];
        let mut best_s = f32::MIN;
        for &m in moves {
            let s = self.score_move(p, m, roll, diff);
            if s > best_s {
                best_s = s;
                best = m;
            }
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make(n: usize, blockades: bool, diffs: &[Difficulty]) -> Game {
        let colors: Vec<usize> = match n {
            2 => vec![0, 2],
            3 => vec![0, 1, 2],
            _ => vec![0, 1, 2, 3],
        };
        let players = colors
            .iter()
            .enumerate()
            .map(|(i, &c)| Player::new(c, Kind::Bot(diffs[i % diffs.len()]), format!("P{}", i)))
            .collect();
        Game::new(players, blockades)
    }

    #[test]
    fn track_is_a_continuous_loop() {
        for i in 0..52 {
            let (a, b) = (TRACK[i], TRACK[(i + 1) % 52]);
            // neighbours, allowing the diagonal step at the board's corner turns
            let (dx, dy) = ((a.0 - b.0).abs(), (a.1 - b.1).abs());
            assert!(dx.max(dy) == 1, "gap at {}", i);
        }
        for c in 0..4 {
            // home column joins the track and ends at the finish square
            let last = HOME_COL[c][4];
            let fin = FINISH[c];
            assert_eq!((last.0 - fin.0).abs() + (last.1 - fin.1).abs(), 1);
            let entry = cell_of(c, 50);
            let first = HOME_COL[c][0];
            assert_eq!((entry.0 - first.0).abs() + (entry.1 - first.1).abs(), 1);
        }
    }

    #[test]
    fn rules_basics() {
        let mut g = make(2, false, &[Difficulty::Easy]);
        assert!(g.legal_moves(0, 5).is_empty(), "need a six to leave the yard");
        assert_eq!(g.legal_moves(0, 6).len(), 4);
        g.apply(0, 0, 6);
        assert_eq!(g.players[0].pos[0], 0);
        // exact roll needed to finish: 54 + 3 would overshoot 56
        g.players[0].pos[0] = 54;
        assert!(!g.legal_moves(0, 3).contains(&0));
        assert!(g.legal_moves(0, 2).contains(&0));
        let out = g.apply(0, 0, 2);
        assert!(out.reached_home);
        assert_eq!(g.players[0].pos[0], HOME);
    }

    #[test]
    fn finishing_all_tokens_sets_rank() {
        let mut g = make(2, false, &[Difficulty::Easy]);
        g.players[0].pos = [HOME, HOME, HOME, 55];
        g.apply(0, 3, 1);
        assert_eq!(g.players[0].rank, Some(1));
        assert!(g.is_over());
    }

    #[test]
    fn capture_and_safe_squares() {
        let mut g = make(2, false, &[Difficulty::Easy]);
        g.players[0].pos[0] = 0; // red on abs 0
        // yellow token on abs 4 (unsafe): rel = (4-26) mod 52 = 30
        g.players[1].pos[0] = 30;
        let out = g.apply(0, 0, 4);
        assert_eq!(out.captured.len(), 1);
        assert_eq!(g.players[1].pos[0], -1);
        // safe star square: no capture
        g.players[0].pos[1] = 3;
        g.players[1].pos[1] = (8 - 26i32).rem_euclid(52); // abs 8
        let out = g.apply(0, 1, 5);
        assert!(out.captured.is_empty());
        assert_eq!(g.players[1].pos[1], (8 - 26i32).rem_euclid(52));
    }

    #[test]
    fn blockade_stops_passing() {
        let mut g = make(2, true, &[Difficulty::Easy]);
        g.players[0].pos[0] = 1; // abs 1
        // yellow block on abs 4
        let rel = (4 - 26i32).rem_euclid(52);
        g.players[1].pos[0] = rel;
        g.players[1].pos[1] = rel;
        assert!(!g.legal_moves(0, 3).contains(&0), "cannot land on block");
        assert!(!g.legal_moves(0, 5).contains(&0), "cannot pass block");
        assert!(g.legal_moves(0, 2).contains(&0));
    }

    #[test]
    fn random_games_always_finish() {
        let diffs = [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard];
        for n in 2..=4 {
            for &blk in &[false, true] {
                for _ in 0..150 {
                    let mut g = make(n, blk, &diffs);
                    let mut steps = 0;
                    while !g.is_over() {
                        steps += 1;
                        assert!(steps < 200_000, "game did not terminate");
                        let p = g.turn;
                        let roll = gen_range(1, 7);
                        if roll == 6 { g.sixes += 1 } else { g.sixes = 0 }
                        if g.sixes >= 3 {
                            g.next_turn();
                            continue;
                        }
                        let mv = g.legal_moves(p, roll);
                        if mv.is_empty() {
                            g.next_turn();
                            continue;
                        }
                        let diff = match g.players[p].kind { Kind::Bot(d) => d, _ => unreachable!() };
                        let pick = g.bot_choose(p, roll, &mv, diff);
                        let out = g.apply(p, pick, roll);
                        for pl in &g.players {
                            assert!(pl.pos.iter().all(|&x| (-1..=HOME).contains(&x)));
                        }
                        // never two colours sharing an unsafe track square
                        for a in 0..52 {
                            if is_safe(a) { continue; }
                            let cols: std::collections::HashSet<usize> = g.players.iter()
                                .filter(|pl| pl.pos.iter().any(|&x| abs_of(pl.color, x) == Some(a)))
                                .map(|pl| pl.color).collect();
                            assert!(cols.len() <= 1, "two colours on one unsafe square");
                        }
                        let bonus = roll == 6 || !out.captured.is_empty() || out.reached_home;
                        if g.players[p].rank.is_some() || !bonus {
                            g.next_turn();
                        }
                    }
                }
            }
        }
    }
}
