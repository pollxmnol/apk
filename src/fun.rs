//! Time machine, mood bot, daily challenge, tension and story of a game,
//! brain-and-hand and fog of war.

use std::sync::atomic::Ordering;

use shakmaty::{attacks, Color, Position, Role, Square};

use crate::app::{get_ev, App, Mode};
use crate::engine::{engine, SearchOpts};
use crate::{user_dir, with_app};

#[derive(Default)]
pub struct Fun {
    /// 0 none, 1 brain and hand, 2 fog of war
    pub special: u8,
    /// position and the piece the engine chose there
    hand: (String, Option<Role>),
    /// result of the game the time machine was started from
    pub original: Option<String>,
    pub daily: bool,
}

fn day() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0)
}

/// Squares `me` can see: own pieces and wherever they reach.
pub fn visible(p: &shakmaty::Chess, me: Color) -> shakmaty::Bitboard {
    let board = p.board();
    let occupied = board.occupied();
    let mut seen = board.by_color(me);
    for sq in board.by_color(me) {
        let Some(piece) = board.piece_at(sq) else { continue };
        seen |= attacks::attacks(sq, piece, occupied);
        if piece.role == Role::Pawn {
            let step: i32 = if me == Color::White { 8 } else { -8 };
            let start = if me == Color::White { 1 } else { 6 };
            let one = u32::from(sq) as i32 + step;
            if (0..64).contains(&one) {
                seen |= shakmaty::Bitboard::from_square(Square::new(one as u32));
                if u32::from(sq) / 8 == start && !occupied.contains(Square::new(one as u32)) {
                    seen |= shakmaty::Bitboard::from_square(Square::new((one + step) as u32));
                }
            }
        }
    }
    seen
}

/// The bot's mood from its material lead: (rating change, style).
pub fn mood(lead: i32) -> (i32, Option<&'static str>) {
    if lead <= -3 {
        (-150, Some("agg"))
    } else if lead >= 3 {
        (0, Some("def"))
    } else {
        (0, None)
    }
}

/// Plies where the winning side changed clearly, and the share of close positions.
pub fn tension(white_win: &[f64]) -> (u32, Vec<usize>) {
    if white_win.is_empty() {
        return (0, vec![]);
    }
    let close = white_win.iter().filter(|w| (35.0..=65.0).contains(*w)).count();
    let turns = (1..white_win.len()).filter(|i| (white_win[*i] - 50.0) * (white_win[i - 1] - 50.0) < 0.0 && (white_win[*i] - white_win[i - 1]).abs() > 20.0).collect();
    ((close * 100 / white_win.len()) as u32, turns)
}

impl App {
    pub fn fog_on(&self) -> bool {
        self.fun.special == 2 && self.game.end().is_none() && matches!(self.mode, Mode::Bot(..))
    }

    pub fn hand_on(&self) -> bool {
        self.fun.special == 1 && self.game.end().is_none() && matches!(self.mode, Mode::Bot(..))
    }

    pub fn special_start(&mut self, special: u8) {
        if !self.engine_present || self.net.is_some() || self.review_busy {
            return self.li_say("fairy-missing-engine");
        }
        let bot = self.profile_summary().1;
        self.start_match(bot, Color::White, 0);
        self.fun.special = special;
        // the helper decides or hides things: such games are not rated
        self.progress.assisted = true;
        self.li_say(if special == 1 { "hand-rule" } else { "fog-rule" });
        self.refresh();
    }

    /// Brain and hand: ask the engine which piece must move in this position.
    fn choose_hand(&mut self) {
        if !self.hand_on() || !matches!(self.mode, Mode::Bot(_, h) if h == self.game.turn()) {
            return;
        }
        let fen = self.game.fen();
        if self.fun.hand.0 == fen {
            return;
        }
        self.fun.hand = (fen.clone(), None);
        let position = self.game.uci_position();
        let opts = SearchOpts { depth: 8, movetime: 500, multipv: 1, threads: 1, hash: 0, syzygy: self.st.syzygy.clone(), elo: 0 };
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            let Ok(best) = engine().search(&position, &opts, cancel.clone(), |_| {}) else { return };
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let _ = slint::invoke_from_event_loop(move || {
                with_app(|a| {
                    let from = best.get(..2).and_then(|s| s.parse::<Square>().ok());
                    if a.fun.hand.0 == fen {
                        a.fun.hand.1 = from.and_then(|s| a.game.current().board().piece_at(s)).map(|p| p.role);
                        a.refresh();
                    }
                });
            });
        });
    }

    /// False if brain-and-hand forbids moving the piece on `sq`.
    pub fn hand_allows(&self, sq: u8) -> bool {
        if !self.hand_on() {
            return true;
        }
        let board = self.game.current().board();
        match board.piece_at(Square::new(sq as u32)) {
            Some(p) if p.color == self.game.turn() => self.fun.hand.0 == self.game.fen() && self.fun.hand.1 == Some(p.role),
            _ => true,
        }
    }

    /// Replay from before the move on the board, against the same opponent.
    pub fn time_machine(&mut self) {
        use crate::game::End;
        let decided = self.game.end().map(|e| match e {
            End::Checkmate(w) | End::Resign(w) | End::Timeout(w) | End::Variant(w) => if w == Color::White { "1-0" } else { "0-1" },
            _ => "½-½",
        });
        let Some(end) = self.game.recorded.or(decided).map(str::to_string) else { return self.li_say("tm-need") };
        if self.game.view == 0 || self.game.variant != 0 {
            return self.li_say("tm-need");
        }
        let bot = match self.mode {
            Mode::Bot(b, _) => b,
            Mode::Free => self.profile_summary().1,
        };
        self.game.goto(self.game.view - 1);
        self.play_here(bot as i32);
        self.fun.original = Some(end);
        self.progress.assisted = true;
    }

    /// The same puzzle for the whole day.
    pub fn daily_challenge(&mut self) {
        let all: Vec<&str> = crate::play::PUZZLES.lines().collect();
        if all.is_empty() {
            return;
        }
        let Ok(p) = serde_json::from_str::<serde_json::Value>(all[(day() as usize).wrapping_mul(7919) % all.len()]) else { return };
        if self.load_puzzle(&p, false) {
            self.fun.daily = true;
            self.li_say("daily-go");
        }
    }

    pub fn daily_done(&mut self) {
        if std::mem::take(&mut self.fun.daily) {
            let _ = std::fs::write(format!("{}/daily.txt", user_dir()), day().to_string());
            self.li_say("daily-done");
        }
    }

    fn win_curve(&self) -> Vec<f64> {
        (0..=self.game.moves.len())
            .filter_map(|i| {
                let fen = self.game.fen_at(i);
                let ev = get_ev(&fen)?;
                let l = ev.lines.first()?;
                let cp = match l.mate {
                    Some(m) if m > 0 => 2000,
                    Some(_) => -2000,
                    None => l.cp.unwrap_or(0),
                } as f64;
                let side = 100.0 / (1.0 + (-0.00368 * cp).exp());
                Some(if fen.split(' ').nth(1) == Some("w") { side } else { 100.0 - side })
            })
            .collect()
    }

    /// Tension meter and a few sentences about the game (after a review).
    pub fn story(&self) -> String {
        let curve = self.win_curve();
        let n = self.game.moves.len();
        if n < 6 || curve.len() < n {
            return String::new();
        }
        let (close, turns) = tension(&curve);
        let name = |ply: usize| format!("{}{} {}", (ply + 1) / 2, if ply % 2 == 1 { "." } else { "..." }, self.game.moves[ply - 1].san);
        let mut out = format!("{} {}%\n", self.x("tension"), close);
        out += &format!("{} {}. ", self.x("story-len"), (n + 1) / 2);
        if let Some(first) = self.game.moves.iter().position(|m| m.capture) {
            out += &format!("{} {}. ", self.x("story-blood"), name(first + 1));
        }
        match turns.len() {
            0 => out += self.x("story-steady"),
            _ => {
                let list: Vec<String> = turns.iter().filter(|t| **t > 0 && **t <= n).take(3).map(|t| name(*t)).collect();
                out += &format!("{} {}.", self.x("story-turns"), list.join(" ، "));
            }
        }
        let last = *curve.last().unwrap_or(&50.0);
        let end = if last > 70.0 { "story-white" } else if last < 30.0 { "story-black" } else { "story-even" };
        format!("{}\n{}", out, self.x(end))
    }

    pub fn fun_labels(&mut self) {
        self.choose_hand();
        let Some(ui) = self.ui() else { return };
        ui.set_hide_engine(self.fog_on());
        ui.set_hand_text(match (self.hand_on(), self.fun.hand.1) {
            (true, Some(r)) => format!("✋ {}", self.x(["r-pawn", "r-knight", "r-bishop", "r-rook", "r-queen", "r-king"][r as usize - 1])).into(),
            (true, None) => "✋ …".into(),
            _ => "".into(),
        });
        ui.set_hand_label(self.x("hand").into());
        ui.set_fog_label(self.x("fog").into());
        ui.set_daily_label(self.x("daily-puzzle").into());
        ui.set_tm_label(self.x("time-machine").into());
        ui.set_story_text(if self.tab == 2 && !self.review_busy { self.story().into() } else { "".into() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_mood_and_tension() {
        let seen = visible(&shakmaty::Chess::default(), Color::White);
        assert!(seen.contains(Square::E4) && seen.contains(Square::F3));
        assert!(!seen.contains(Square::E7) && !seen.contains(Square::E5));
        assert_eq!((mood(-5).1, mood(0).1, mood(4).1), (Some("agg"), None, Some("def")));
        assert_eq!(tension(&[50.0, 80.0, 20.0, 50.0]), (50, vec![2]));
    }
}
