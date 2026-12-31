//! The new-game screen and the card shown when a game ends.

use std::sync::atomic::Ordering;

use slint::{ModelRc, SharedString, VecModel};

use crate::app::{App, Mode};
use crate::game::Game;

/// Texts of the new-game screen, in the order the interface uses them.
const TEXTS: [&str; 17] = [
    "ng-bot", "ng-friend", "ng-duel", "ng-bots", "ng-engine", "ng-style", "style-neu", "style-agg", "style-def", "ng-color", "ng-time", "ng-variant", "ng-standard", "v-three", "v-hill", "ng-fen", "ng-start",
];

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new_match(&mut self, mode: i32, bot: i32, elo: i32, style: i32, side: i32, time: i32, variant: i32, fen: String, elo2: i32) {
        if self.review_busy || crate::lichess::LIVE.load(Ordering::SeqCst) {
            return;
        }
        let fen = fen.trim();
        let variant = variant.clamp(0, 3) as u8;
        let custom = if variant == 3 {
            if mode != 1 && !crate::fairy::available() {
                return self.li_say("fairy-missing");
            }
            Game::new_960((crate::strength::roll() * 960.0) as u32).ok()
        } else if !fen.is_empty() && variant == 0 {
            match Game::from_fen(fen) {
                Ok(g) if g.end().is_none() => Some(g),
                _ => return self.li_say("ng-bad-fen"),
            }
        } else if variant != 0 {
            let mut g = Game::new();
            g.variant = variant;
            Some(g)
        } else {
            None
        };
        if mode != 1 && !self.engine_present {
            return self.li_say("fairy-missing-engine");
        }
        let flip = self.ui().map(|u| u.get_sel_flip()).unwrap_or(false);
        // a negative bot means the adjustable engine
        let engine_play = mode == 2 || mode == 0 && bot < 0;
        let usual = self.elo_before.unwrap_or(self.bots.first().map(|b| b.elo).unwrap_or(1500));
        match mode {
            1 => self.start_game(-1, side, time, flip),
            2 => self.start_game(0, 1, 0, false),
            _ => self.start_game(bot.max(0), side, time, flip),
        }
        if let Some(g) = custom {
            self.game = g;
        }
        if engine_play {
            if let Some(b) = self.bots.first_mut() {
                b.elo = elo.clamp(100, crate::strength::FULL);
                b.style = ["neutral", "agg", "def"][style.clamp(0, 2) as usize].to_string();
                self.elo_before = Some(usual);
            }
        }
        if mode == 2 {
            self.modes.spectate = Some((0, 0));
            self.modes.duel = Some((elo, elo2));
            self.progress.assisted = true;
            self.flipped = false;
            self.mode = Mode::Bot(0, if self.game.turn() == shakmaty::Color::White { shakmaty::Color::Black } else { shakmaty::Color::White });
        }
        self.tab = 0;
        self.restart_search();
        self.refresh();
    }

    pub fn setup_labels(&self) {
        let Some(ui) = self.ui() else { return };
        let mut texts: Vec<SharedString> = TEXTS.iter().map(|k| self.x(k).into()).collect();
        texts.push("Chess960".into());
        // indices 18.. : the opponent options card
        texts.extend(["opt-title", "opt-time", "opt-depth", "opt-cores", "opt-open", "opt-auto", "opt-instant", "op-none", "op-italian", "op-ruy", "op-sicilian", "op-french", "op-caro", "op-gambit", "op-kings", "op-london"].iter().map(|k| SharedString::from(self.x(k))));
        ui.set_ng(ModelRc::new(VecModel::from(texts)));
        let maia: Vec<i32> = self.bots.iter().enumerate().filter(|(_, b)| b.style == "maia").map(|(i, _)| i as i32).collect();
        ui.set_maia_ids(ModelRc::new(VecModel::from(maia)));
    }
}
