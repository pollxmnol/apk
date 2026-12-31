//! Comments, side lines, custom time control, time per move, favourites and
//! the player's picture.

use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::{json, Value};
use slint::{ModelRc, SharedString, VecModel};

use crate::app::{App, Mode};
use crate::game::Game;
use crate::{logf, user_dir};

const MINUTES: [u16; 13] = [0, 1, 2, 3, 5, 7, 10, 15, 20, 30, 45, 60, 90];
const INCREMENTS: [u8; 8] = [0, 1, 2, 3, 5, 10, 15, 30];
const TAGS: [&str; 4] = ["tag-general", "tag-opening", "tag-tactics", "tag-endgame"];

#[derive(Default)]
pub struct Times {
    since: Option<Instant>,
    /// seconds spent on the move that led to each ply
    spent: BTreeMap<usize, u64>,
}

/// `{comment}` texts of a PGN body, keyed by the number of moves before them.
pub fn pgn_comments(body: &str) -> BTreeMap<usize, String> {
    let mut out = BTreeMap::new();
    let (mut ply, mut depth) = (0usize, 0u32);
    let (mut token, mut note): (String, Option<String>) = (String::new(), None);
    for ch in body.chars().chain([' ']) {
        if let Some(n) = note.as_mut() {
            if ch == '}' {
                // clock and engine tags are not the user's words
                let text = n.split_whitespace().collect::<Vec<_>>().join(" ");
                if depth == 0 && ply > 0 && !text.is_empty() && !text.starts_with("[%") {
                    out.insert(ply, text);
                }
                note = None;
            } else {
                n.push(ch);
            }
            continue;
        }
        if ch == '{' || ch == '(' || ch == ')' || ch.is_whitespace() {
            let mv = token.rsplit('.').next().unwrap_or("");
            if depth == 0 && (mv.starts_with(|c: char| c.is_ascii_alphabetic()) || mv.starts_with("0-0")) {
                ply += 1;
            }
            token.clear();
            match ch {
                '{' => note = Some(String::new()),
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                _ => {}
            }
        } else {
            token.push(ch);
        }
    }
    out
}

fn favourites() -> Vec<Value> {
    std::fs::read_to_string(format!("{}/favourites.json", user_dir())).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn store(v: &[Value]) {
    if let Err(e) = std::fs::write(format!("{}/favourites.json", user_dir()), Value::from(v.to_vec()).to_string()) {
        logf(&format!("favourites: {}", e));
    }
}

impl App {
    /// Comment on the move shown on the board; an empty text removes it.
    pub fn set_note(&mut self, text: String) {
        let ply = self.game.view;
        if ply == 0 {
            return;
        }
        // braces would end the comment early in PGN
        let text: String = text.chars().filter(|c| !matches!(c, '{' | '}') && !c.is_control()).take(300).collect();
        if text.trim().is_empty() {
            self.game.comments.remove(&ply);
        } else {
            self.game.comments.insert(ply, text.trim().to_string());
        }
        self.li_say("note-saved");
        self.refresh();
    }

    /// Put a side line back on the board; the line it replaces becomes a side line.
    pub fn open_branch(&mut self, i: usize) {
        if self.net.is_some() || self.review_busy || self.trainer.is_some() || self.clock.is_some() || !matches!(self.mode, Mode::Free) || i >= self.game.branches.len() {
            return;
        }
        let (ply, moves) = self.game.branches.remove(i);
        self.game.goto(ply);
        for (uci, _) in &moves {
            if self.game.play_uci(uci).is_err() {
                break;
            }
        }
        self.game.goto(ply + 1);
        self.selected = None;
        self.restart_search();
        self.refresh();
    }

    pub fn delete_branch(&mut self, i: usize) {
        if i < self.game.branches.len() {
            self.game.branches.remove(i);
            self.refresh();
        }
    }

    pub fn custom_time(&mut self, which: i32) {
        let p = &mut self.st.ui;
        if which == 0 {
            let i = MINUTES.iter().position(|m| *m == p.custom_min).unwrap_or(0);
            p.custom_min = MINUTES[(i + 1) % MINUTES.len()];
        } else {
            let i = INCREMENTS.iter().position(|m| *m == p.custom_inc).unwrap_or(0);
            p.custom_inc = INCREMENTS[(i + 1) % INCREMENTS.len()];
        }
        self.save_settings();
        self.refresh();
    }

    pub fn note_time(&mut self) {
        let now = Instant::now();
        if let Some(since) = self.times.since.replace(now) {
            self.times.spent.insert(self.game.view, now.duration_since(since).as_secs());
        }
    }

    pub fn save_favourite(&mut self) {
        if self.game.moves.is_empty() {
            return;
        }
        let mut all = favourites();
        let pgn = self.game.pgn("White", "Black");
        if !all.iter().any(|f| f["pgn"] == pgn.as_str()) {
            let opening: Vec<&str> = self.game.moves.iter().take(4).map(|m| m.san.as_str()).collect();
            all.insert(0, json!({"pgn": pgn, "tag": 0, "title": format!("{} · {}", opening.join(" "), self.game.moves.len())}));
            store(&all);
        }
        self.li_say("fav-saved");
        self.refresh();
    }

    /// 0 opens, 1 changes the category, 2 removes.
    pub fn favourite_action(&mut self, i: usize, action: i32) {
        let mut all = favourites();
        if i >= all.len() {
            return;
        }
        match action {
            1 => {
                all[i]["tag"] = ((all[i]["tag"].as_u64().unwrap_or(0) + 1) % TAGS.len() as u64).into();
                store(&all);
            }
            2 => {
                all.remove(i);
                store(&all);
            }
            _ => {
                if self.net.is_some() || self.review_busy {
                    return;
                }
                let Ok(g) = Game::from_pgn(all[i]["pgn"].as_str().unwrap_or("")) else { return };
                self.new_game_state(g);
                self.mode = Mode::Free;
                self.clock = None;
                self.tab = 0;
                self.restart_search();
            }
        }
        self.refresh();
    }

    pub fn cycle_avatar(&mut self) {
        self.st.ui.avatar = (self.st.ui.avatar + 1) % 13;
        self.save_settings();
        self.refresh();
    }

    pub fn note_labels(&self) {
        let Some(ui) = self.ui() else { return };
        let ply = self.game.view;
        let note = self.game.comments.get(&ply).cloned().unwrap_or_default();
        ui.set_note_shown(note.into());
        let spent = self.times.spent.get(&ply).map(|s| format!("⏱ {}:{:02}", s / 60, s % 60)).unwrap_or_default();
        ui.set_move_time(spent.into());
        let lines: Vec<SharedString> = self
            .game
            .branches
            .iter()
            .map(|(p, m)| format!("⑂ {}{} {}", p / 2 + 1, if p % 2 == 0 { "." } else { "..." }, m.iter().take(4).map(|x| x.1.as_str()).collect::<Vec<_>>().join(" ")).into())
            .collect();
        ui.set_branches(ModelRc::new(VecModel::from(lines)));
        ui.set_t_branches(self.x("branches").into());
        ui.set_t_favs(self.x("favs").into());
        let p = &self.st.ui;
        let time = if p.custom_min == 0 { self.x("time-preset").to_string() } else { format!("{} + {}", p.custom_min, p.custom_inc) };
        ui.set_t_custom_min(format!("{}: {}", self.x("custom-time"), time).into());
        ui.set_t_custom_inc(format!("{}: {}", self.x("custom-inc"), p.custom_inc).into());
        ui.set_t_note_hint(self.x("note-hint").into());
        ui.set_t_fav_add(self.x("fav-add").into());
        ui.set_flag_text(format!("{}: {}", self.x("flag"), if p.flag.is_empty() { "—" } else { &p.flag }).into());
        ui.set_avatar_text(self.x("avatar").into());
        if self.tab == 3 {
            let rows: Vec<SharedString> = favourites()
                .iter()
                .map(|f| format!("[{}] {}", self.x(TAGS[f["tag"].as_u64().unwrap_or(0).min(3) as usize]), f["title"].as_str().unwrap_or("?")).into())
                .collect();
            ui.set_favs(ModelRc::new(VecModel::from(rows)));
        }
        // the flag and picture belong to the player's bar in bot games
        if let Mode::Bot(_, human) = self.mode {
            let bottom = if self.flipped { shakmaty::Color::Black } else { shakmaty::Color::White };
            let name = if p.name.is_empty() { self.x("you").to_string() } else { p.name.clone() };
            let title: SharedString = name.into();
            let image = (p.avatar as usize).checked_sub(1).and_then(|i| self.piece_imgs.get(i)).cloned();
            if human == bottom {
                ui.set_bottom_title(title);
                if let Some(img) = image {
                    ui.set_bottom_image(img);
                }
            } else {
                ui.set_top_title(title);
                if let Some(img) = image {
                    ui.set_top_image(img);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::game::Game;

    #[test]
    fn comments_and_side_lines_survive() {
        let mut g = Game::from_pgn("1. e4 {good} e5 {[%clk 0:01]} 2. Nf3 (2. f4 {no}) Nc6 {my note} *").unwrap();
        assert_eq!(g.comments.get(&1).map(String::as_str), Some("good"));
        assert_eq!(g.comments.get(&4).map(String::as_str), Some("my note"));
        assert_eq!(g.comments.len(), 2);
        let again = Game::from_pgn(&g.pgn("a", "b")).unwrap();
        assert_eq!(again.comments, g.comments);
        g.goto(2);
        g.play_uci("f1c4").unwrap();
        assert_eq!(g.branches.len(), 1);
        assert_eq!(g.branches[0].0, 2);
        assert_eq!(g.branches[0].1[0].1, "Nf3");
        let text = g.pgn("a", "b");
        assert!(text.contains("(2. Nf3 Nc6)"), "{}", text);
        assert_eq!(Game::from_pgn(&text).unwrap().moves.len(), 3);
    }
}
