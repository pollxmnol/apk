//! Knockout cup, the ghost of your own play, local league, holding a bad
//! position, weekly report, bot against bot, training garden, campaign bosses.

use std::collections::HashMap;

use serde_json::{json, Value};
use shakmaty::Color;

use crate::app::{App, Mode};
use crate::game::Game;
use crate::user_dir;

/// Positions where the side to move is worse and has to hold on.
const DEFEND: [&str; 3] = [
    "r1bqk2r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNB2RK1 b kq - 0 6",
    "6k1/5ppp/8/8/8/2q5/5PPP/1R3RK1 w - - 0 1",
    "4r1k1/5ppp/8/8/8/1B6/5PPP/6K1 w - - 0 1",
];

#[derive(Default)]
pub struct Modes {
    pub spectate: Option<(usize, usize)>,
    /// engine against engine: White's and Black's rating
    pub duel: Option<(i32, i32)>,
    /// moves still to survive
    pub defend: Option<u32>,
    pub ghost: Option<HashMap<String, Vec<String>>>,
    pub league: Option<(String, String)>,
}

fn key(fen: &str) -> String {
    fen.split(' ').take(4).collect::<Vec<_>>().join(" ")
}

fn day() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86400).unwrap_or(0)
}

fn read(name: &str) -> Value {
    std::fs::read_to_string(format!("{}/{}", user_dir(), name)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_else(|| json!({}))
}

fn write(name: &str, v: &Value) {
    if let Err(e) = std::fs::write(format!("{}/{}", user_dir(), name), v.to_string()) {
        crate::logf(&format!("{}: {}", name, e));
    }
}

/// Remember a finished game or solved puzzle for the report and the garden.
pub fn record(result: Option<f64>, elo: Option<i32>) {
    let mut p = read("profile.json");
    let mut log: Vec<Value> = p["log"].as_array().cloned().unwrap_or_default();
    log.push(json!({"day": day(), "result": result, "elo": elo}));
    log.drain(..log.len().saturating_sub(500));
    p["log"] = log.into();
    write("profile.json", &p);
}

/// Garden stage for a number of active days.
pub fn stage(days: usize) -> usize {
    match days {
        0 => 0,
        1..=2 => 1,
        3..=6 => 2,
        7..=14 => 3,
        15..=29 => 4,
        _ => 5,
    }
}

impl App {
    fn modes_blocked(&self) -> bool {
        !self.engine_present || self.net.is_some() || self.review_busy
    }

    /// Two bots near the player's rating play each other.
    pub fn spectate_start(&mut self) {
        if self.modes_blocked() || self.bots.len() < 3 {
            return;
        }
        let white = self.profile_summary().1;
        let black = if white + 1 < self.bots.len() { white + 1 } else { white - 1 };
        self.start_match(white, Color::Black, 0);
        self.flipped = false;
        self.progress.assisted = true;
        self.modes.spectate = Some((white, black));
        self.restart_search();
        self.refresh();
    }

    /// Called after a bot's move.
    pub fn after_bot_move(&mut self) {
        if let Some((w, b)) = self.modes.spectate {
            if self.game.end().is_none() {
                let white_to_move = self.game.turn() == Color::White;
                if let (Some((we, be)), Some(engine)) = (self.modes.duel, self.bots.first_mut()) {
                    engine.elo = if white_to_move { we } else { be };
                }
                self.mode = Mode::Bot(if white_to_move { w } else { b }, if white_to_move { Color::Black } else { Color::White });
                self.restart_search();
                self.refresh();
            }
        }
        if let Some(left) = self.modes.defend {
            if left <= 1 {
                self.modes.defend = None;
                self.li_say("defend-won");
            } else {
                self.modes.defend = Some(left - 1);
            }
        }
    }

    pub fn defend_start(&mut self) {
        if self.modes_blocked() {
            return;
        }
        let Ok(g) = Game::from_fen(DEFEND[(crate::strength::roll() * 3.0) as usize % 3]) else { return };
        let human = g.turn();
        self.new_game_state(g);
        self.mode = Mode::Bot(0, human);
        self.flipped = human == Color::Black;
        self.clock = None;
        self.tab = 0;
        self.progress.assisted = true;
        self.modes.defend = Some(12);
        self.restart_search();
        self.li_say("defend-rule");
        self.refresh();
    }

    /// Positions and the moves the player chose in them, from the archive.
    fn learn_ghost(&mut self) -> HashMap<String, Vec<String>> {
        let mut book: HashMap<String, Vec<String>> = HashMap::new();
        self.load_archive();
        for item in &self.arch_items {
            let Some(g) = item["id"].as_str().and_then(crate::archive::get) else { continue };
            let Ok(game) = Game::from_pgn(g["pgn"].as_str().unwrap_or("")) else { continue };
            let mine = if g["myColor"] == "black" { Color::Black } else { Color::White };
            for (i, m) in game.moves.iter().enumerate() {
                let fen = game.fen_at(i);
                if (fen.split(' ').nth(1) == Some("w")) == (mine == Color::White) {
                    book.entry(key(&fen)).or_default().push(m.uci.clone());
                }
            }
        }
        book
    }

    pub fn ghost_start(&mut self) {
        if self.modes_blocked() {
            return;
        }
        let book = self.learn_ghost();
        if book.is_empty() {
            return self.li_say("ghost-none");
        }
        let bot = self.profile_summary().1;
        self.start_match(bot, Color::White, 0);
        self.progress.assisted = true;
        self.modes.ghost = Some(book);
        self.li_say("ghost-go");
        self.refresh();
    }

    /// The ghost's move here, if the player has been in this position.
    pub fn ghost_move(&self) -> Option<String> {
        let list = self.modes.ghost.as_ref()?.get(&key(&self.game.fen()))?;
        list.get((crate::strength::roll() * list.len() as f64) as usize % list.len()).cloned()
    }

    /// Eight-player knockout: you and seven bots; their games are drawn by rating.
    pub fn cup_play(&mut self) {
        if self.modes_blocked() || self.bots.len() < 9 {
            return;
        }
        let mut p = read("profile.json");
        if p["cup"].as_array().map(|a| a.is_empty()).unwrap_or(true) {
            let mid = self.profile_summary().1;
            let from = mid.saturating_sub(3).max(1).min(self.bots.len() - 7);
            p["cup"] = (from..from + 7).map(|i| Value::from(self.bots[i].name.clone())).collect::<Vec<_>>().into();
            write("profile.json", &p);
        }
        let Some(bot) = self.bots.iter().position(|b| p["cup"][0] == b.name.as_str()) else { return };
        let human = if p["cup"].as_array().map(|a| a.len()) == Some(3) { Color::Black } else { Color::White };
        self.start_match(bot, human, 0);
        self.progress.cup = true;
        self.refresh();
    }

    pub fn cup_result(&mut self, result: f64) {
        let mut p = read("profile.json");
        let alive: Vec<String> = serde_json::from_value(p["cup"].clone()).unwrap_or_default();
        if alive.is_empty() || result == 0.5 {
            // a draw is replayed
            return;
        }
        let mut next: Vec<String> = vec![];
        if result == 1.0 {
            // the other bots pair up; the stronger one wins more often
            for pair in alive[1..].chunks(2) {
                let elo = |n: &String| self.bots.iter().find(|b| &b.name == n).map(|b| b.elo).unwrap_or(1000);
                let winner = match pair {
                    [a, b] => {
                        let expected = 1.0 / (1.0 + 10f64.powf((elo(b) - elo(a)) as f64 / 400.0));
                        if crate::strength::roll() < expected { a } else { b }
                    }
                    [a] => a,
                    _ => continue,
                };
                next.push(winner.clone());
            }
            if next.is_empty() {
                p["cups"] = (p["cups"].as_u64().unwrap_or(0) + 1).into();
                self.li_say("cup-won");
            }
        } else {
            self.li_say("cup-out");
        }
        p["cup"] = json!(next);
        write("profile.json", &p);
    }

    pub fn league_start(&mut self, a: String, b: String) {
        let (a, b) = (a.trim().to_string(), b.trim().to_string());
        if a.is_empty() || b.is_empty() || a == b || self.net.is_some() || self.review_busy {
            return self.li_say("league-names");
        }
        self.new_game_state(Game::new());
        self.mode = Mode::Free;
        self.clock = None;
        self.tab = 0;
        self.modes.league = Some((a, b));
        self.restart_search();
        self.refresh();
    }

    fn league_record(&mut self) {
        use crate::game::End;
        let Some(end) = self.game.end() else { return };
        let Some((a, b)) = self.modes.league.take() else { return };
        let white = match end {
            End::Checkmate(w) | End::Resign(w) | End::Timeout(w) | End::Variant(w) => if w == Color::White { 1.0 } else { 0.0 },
            _ => 0.5,
        };
        let mut t = read("league.json");
        for (name, score) in [(&a, white), (&b, 1.0 - white)] {
            let points = t[name.as_str()]["points"].as_f64().unwrap_or(0.0) + score;
            let games = t[name.as_str()]["games"].as_u64().unwrap_or(0) + 1;
            t[name.as_str()] = json!({"points": points, "games": games});
        }
        write("league.json", &t);
    }

    fn overview(&self) -> String {
        let p = read("profile.json");
        let log = p["log"].as_array().cloned().unwrap_or_default();
        let week: Vec<&Value> = log.iter().filter(|e| e["day"].as_u64().unwrap_or(0) + 7 > day()).collect();
        let games = week.iter().filter(|e| e["result"].is_number()).count();
        let wins = week.iter().filter(|e| e["result"] == 1.0).count();
        let elos: Vec<i64> = week.iter().filter_map(|e| e["elo"].as_i64()).collect();
        let change = elos.last().copied().unwrap_or(0) - elos.first().copied().unwrap_or(0);
        let mut days: Vec<u64> = log.iter().filter_map(|e| e["day"].as_u64()).collect();
        days.dedup();
        let level = stage(days.len());
        let mut out = format!(
            "{}: {} {} · {} {} · {} {:+}\n{} {} ({} {})\n🏆 {}",
            self.x("report"), games, self.x("games"), wins, self.x("st-win"), self.x("my-elo"), change,
            self.x("garden"), "▲".repeat(level.max(1)), days.len(), self.x("days"), p["cups"].as_u64().unwrap_or(0)
        );
        if let Some(t) = read("league.json").as_object() {
            let mut rows: Vec<(f64, u64, &String)> = t.iter().map(|(n, v)| (v["points"].as_f64().unwrap_or(0.0), v["games"].as_u64().unwrap_or(0), n)).collect();
            rows.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (i, (points, n, name)) in rows.iter().take(8).enumerate() {
                out += &format!("\n{}. {}  {}/{}", i + 1, name, points, n);
            }
        }
        out
    }

    /// Every fifth campaign stage is a boss with its own rule.
    pub fn boss_rule(&mut self, stage: u64) {
        if stage % 5 != 4 {
            return;
        }
        let fairy = crate::fairy::available();
        match (stage / 5) % 4 {
            2 if fairy => self.game.variant = 1,
            3 if fairy => self.game.variant = 2,
            1 => self.fun.special = 1,
            _ => self.fun.special = 2,
        }
        self.progress.assisted = true;
        self.li_say("boss");
        self.restart_search();
        self.refresh();
    }

    pub fn mode_labels(&mut self) {
        self.league_record();
        let Some(ui) = self.ui() else { return };
        for (i, k) in ["cup", "ghost", "league", "defend", "spectate"].iter().enumerate() {
            let text = self.x(k).into();
            match i {
                0 => ui.set_cup_label(text),
                1 => ui.set_ghost_label(text),
                2 => ui.set_league_label(text),
                3 => ui.set_defend_label(text),
                _ => ui.set_spectate_label(text),
            }
        }
        ui.set_overview_text(if self.tab == 11 { self.overview().into() } else { "".into() });
        let flag = self.my_flag();
        let bottom = if self.flipped { Color::Black } else { Color::White };
        let at_bottom = matches!(self.mode, Mode::Bot(_, h) if h == bottom) && self.modes.spectate.is_none();
        let at_top = matches!(self.mode, Mode::Bot(_, h) if h != bottom) && self.modes.spectate.is_none();
        ui.set_bottom_has_flag(at_bottom && flag.is_some());
        ui.set_top_has_flag(at_top && flag.is_some());
        if let Some(img) = flag {
            ui.set_my_flag(img);
        }
        if let Some((white, black)) = self.modes.spectate {
            let (top, low) = if self.flipped { (white, black) } else { (black, white) };
            let (mut t, mut l) = (self.bots[top].name.clone(), self.bots[low].name.clone());
            if let Some((we, be)) = self.modes.duel {
                let (a, b) = if self.flipped { (we, be) } else { (be, we) };
                (t, l) = (format!("{} {}", t, a), format!("{} {}", l, b));
            }
            ui.set_top_title(t.into());
            ui.set_bottom_title(l.into());
        }
        if let Some((a, b)) = &self.modes.league {
            let (top, low) = if self.flipped { (a, b) } else { (b, a) };
            ui.set_top_title(top.as_str().into());
            ui.set_bottom_title(low.as_str().into());
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn defence_positions_are_legal_and_the_garden_grows() {
        for fen in super::DEFEND {
            assert!(crate::game::Game::from_fen(fen).unwrap().end().is_none(), "{}", fen);
        }
        assert_eq!([0, 1, 5, 40].map(super::stage), [0, 1, 2, 5]);
    }
}
