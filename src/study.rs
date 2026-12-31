//! Lessons, famous games, atomic and horde on their own board, and reading a
//! position from a screenshot.

use resvg::{tiny_skia, usvg};
use shakmaty::variant::{Atomic, Horde};
use shakmaty::{fen::Fen, uci::UciMove, EnPassantMode, Move, Position, Role, Square};
use slint::{ModelRc, VecModel};

use crate::app::{App, Mode};
use crate::game::Game;
use crate::{with_app, Cell};

/// (title key, position, solution)
const LESSONS: [(&str, &str, &str); 6] = [
    ("l-fork", "r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1", "d5c7"),
    ("l-pin", "4k3/8/2n5/8/8/8/8/4KB2 w - - 0 1", "f1b5"),
    ("l-skewer", "4q3/8/4k3/8/8/8/8/R5K1 w - - 0 1", "a1e1"),
    ("l-discover", "4k3/4q3/8/8/4B3/8/8/4R1K1 w - - 0 1", "e4c6"),
    ("l-backrank", "6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", "d1d8"),
    ("l-promote", "8/4P1k1/8/8/8/8/8/4K3 w - - 0 1", "e7e8q"),
];

const FAMOUS: [(&str, &str); 3] = [
    ("g-immortal", "1. e4 e5 2. f4 exf4 3. Bc4 Qh4+ 4. Kf1 b5 {هجوم مضاد مبكر على الفيل} 5. Bxb5 Nf6 6. Nf3 Qh6 7. d3 Nh5 8. Nh4 Qg5 9. Nf5 c6 10. g4 Nf6 11. Rg1 {الأبيض يترك الفيل ليكسب الوقت} cxb5 12. h4 Qg6 13. h5 Qg5 14. Qf3 Ng8 15. Bxf4 Qf6 16. Nc3 Bc5 17. Nd5 Qxb2 18. Bd6 {تضحية بالرخين} Bxg1 19. e5 Qxa1+ 20. Ke2 Na6 21. Nxg7+ Kd8 22. Qf6+ {تضحية بالوزير} Nxf6 23. Be7# {مات بثلاث قطع خفيفة} 1-0"),
    ("g-opera", "1. e4 e5 2. Nf3 d6 3. d4 Bg4 4. dxe5 Bxf3 5. Qxf3 dxe5 6. Bc4 Nf6 7. Qb3 {ضغط مزدوج على f7 و b7} Qe7 8. Nc3 c6 9. Bg5 b5 10. Nxb5 {فتح الخطوط نحو الملك} cxb5 11. Bxb5+ Nbd7 12. O-O-O Rd8 13. Rxd7 Rxd7 14. Rd1 Qe6 15. Bxd7+ Nxd7 16. Qb8+ {تضحية بالوزير} Nxb8 17. Rd8# 1-0"),
    ("g-evergreen", "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. b4 {غامبيت إيفانز} Bxb4 5. c3 Ba5 6. d4 exd4 7. O-O d3 8. Qb3 Qf6 9. e5 Qg6 10. Re1 Nge7 11. Ba3 b5 12. Qxb5 Rb8 13. Qa4 Bb6 14. Nbd2 Bb7 15. Ne4 Qf5 16. Bxd3 Qh5 17. Nf6+ gxf6 18. exf6 Rg8 19. Rad1 {تحضير الضربة النهائية} Qxf3 20. Rxe7+ Nxe7 21. Qxd7+ {تضحية بالوزير} Kxd7 22. Bf5+ {كش مزدوج} Ke8 23. Bd7+ Kf8 24. Bxe7# 1-0"),
];

const NAMES: [&str; 12] = ["wp", "wn", "wb", "wr", "wq", "wk", "bp", "bn", "bb", "br", "bq", "bk"];
const CELL: u32 = 48;

/// An atomic or horde game, apart from the main game.
pub enum Arcade {
    Atomic(Atomic, Option<Square>),
    Horde(Horde, Option<Square>),
}

/// Plays one user tap; true if the user moved.
fn tap<P: Position + Clone>(p: &mut P, selected: &mut Option<Square>, sq: Square) -> bool {
    let target = |m: &Move| match m {
        Move::Castle { king, rook } => Square::from_coords(if rook > king { shakmaty::File::G } else { shakmaty::File::C }, king.rank()),
        _ => m.to(),
    };
    if let Some(from) = *selected {
        let m = p.legal_moves().into_iter().find(|m| m.from() == Some(from) && target(m) == sq && matches!(m.promotion(), None | Some(Role::Queen)));
        if let Some(m) = m {
            p.play_unchecked(&m);
            *selected = None;
            return true;
        }
    }
    *selected = p.board().piece_at(sq).filter(|x| x.color == p.turn()).map(|_| sq);
    false
}

/// The reply: Fairy-Stockfish if installed, else a capture or any legal move.
fn reply<P: Position + Clone>(p: &mut P, variant: u8) {
    if p.is_game_over() {
        return;
    }
    let fen = Fen::from_position(p.clone(), EnPassantMode::Legal).to_string();
    let best = if crate::fairy::available() { crate::fairy::best_move(variant, 1500, &fen) } else { None };
    let legal = p.legal_moves();
    let chosen = best
        .and_then(|b| b.parse::<UciMove>().ok())
        .and_then(|u| u.to_move(p).ok())
        .or_else(|| legal.iter().find(|m| m.is_capture()).or_else(|| legal.get((crate::strength::roll() * legal.len() as f64) as usize)).cloned());
    if let Some(m) = chosen {
        p.play_unchecked(&m);
    }
}

fn cells<P: Position>(p: &P, selected: Option<Square>) -> Vec<Cell> {
    let targets: Vec<Square> = p.legal_moves().iter().filter(|m| selected.is_some() && m.from() == selected).map(|m| m.to()).collect();
    (0..64u32)
        .map(|i| {
            let s = Square::new((7 - i / 8) * 8 + i % 8);
            let piece = p.board().piece_at(s).map(|x| if x.color == shakmaty::Color::White { 0 } else { 6 } + x.role as i32 - 1).unwrap_or(-1);
            let tinted = selected == Some(s) || targets.contains(&s);
            Cell { piece, tinted, tint: slint::Color::from_argb_u8(if selected == Some(s) { 170 } else { 110 }, 240, 210, 80), ..Default::default() }
        })
        .collect()
}

/// The piece drawn over a flat square colour, as RGB.
fn sample(tree: Option<&usvg::Tree>, bg: [u8; 3]) -> Option<Vec<u8>> {
    let mut map = tiny_skia::Pixmap::new(CELL, CELL)?;
    map.fill(tiny_skia::Color::from_rgba8(bg[0], bg[1], bg[2], 255));
    if let Some(t) = tree {
        let k = CELL as f32 / t.size().width().max(t.size().height());
        resvg::render(t, tiny_skia::Transform::from_scale(k, k), &mut map.as_mut());
    }
    Some(map.data().chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect())
}

/// Piece codes (a1 first, -1 empty) of a picture that shows just the board,
/// White at the bottom, drawn with the same piece set.
pub fn read_board(img: &image::RgbImage, pieces: &[usvg::Tree]) -> [i8; 64] {
    let img = image::imageops::resize(img, CELL * 8, CELL * 8, image::imageops::FilterType::Triangle);
    let mut grid = [-1i8; 64];
    for row in 0..8 {
        for col in 0..8 {
            // the square's colour, taken away from labels and badges
            let bg = img.get_pixel(col * CELL + 3, row * CELL + CELL / 2).0;
            let score = |s: Vec<u8>| -> u64 {
                let mut sum = 0;
                for y in CELL / 6..CELL * 5 / 6 {
                    for x in CELL / 6..CELL * 5 / 6 {
                        let a = img.get_pixel(col * CELL + x, row * CELL + y).0;
                        let i = ((y * CELL + x) * 3) as usize;
                        sum += (0..3).map(|c| a[c].abs_diff(s[i + c]) as u64).sum::<u64>();
                    }
                }
                sum
            };
            let mut best = (sample(None, bg).map(score).unwrap_or(u64::MAX), -1i8);
            for (code, tree) in pieces.iter().enumerate() {
                if let Some(v) = sample(Some(tree), bg).map(score) {
                    if v < best.0 {
                        best = (v, code as i8);
                    }
                }
            }
            grid[((7 - row) * 8 + col) as usize] = best.1;
        }
    }
    grid
}

impl App {
    fn piece_trees(&self) -> Vec<usvg::Tree> {
        let dir = crate::packs::piece_dir(&self.root, &self.st.piece_pack);
        NAMES.iter().filter_map(|n| usvg::Tree::from_data(&std::fs::read(dir.join(format!("{}.svg", n))).ok()?, &usvg::Options::default()).ok()).collect()
    }

    pub fn lesson(&mut self, i: usize) {
        let Some((key, fen, solution)) = LESSONS.get(i) else { return };
        let p = serde_json::json!({"fen": fen, "moves": [solution], "rating": 800});
        if self.load_puzzle(&p, false) {
            // a lesson teaches; it does not count for the puzzle rating
            self.progress.puzzle = None;
            self.li_say(key);
        }
    }

    pub fn famous(&mut self, i: usize) {
        let Some((_, pgn)) = FAMOUS.get(i) else { return };
        if self.net.is_some() || self.review_busy {
            return;
        }
        let Ok(mut g) = Game::from_pgn(pgn) else { return };
        g.goto(0);
        self.new_game_state(g);
        self.mode = Mode::Free;
        self.clock = None;
        self.tab = 0;
        self.restart_search();
        self.li_say("g-hint");
        self.refresh();
    }

    /// 4 atomic, 5 horde, 0 closes.
    pub fn arcade_start(&mut self, variant: u8) {
        self.arcade = match variant {
            4 => Some(Arcade::Atomic(Atomic::default(), None)),
            5 => Some(Arcade::Horde(Horde::default(), None)),
            _ => None,
        };
        // the user plays White; in horde that is the pawn army
        self.refresh();
    }

    pub fn arcade_tap(&mut self, i: usize) {
        if i >= 64 {
            return;
        }
        let sq = Square::new(((7 - i / 8) * 8 + i % 8) as u32);
        let moved = match self.arcade.as_mut() {
            Some(Arcade::Atomic(p, s)) if p.turn() == shakmaty::Color::White => tap(p, s, sq),
            Some(Arcade::Horde(p, s)) if p.turn() == shakmaty::Color::White => tap(p, s, sq),
            _ => false,
        };
        self.refresh();
        if moved {
            slint::Timer::single_shot(std::time::Duration::from_millis(300), || {
                with_app(|a| {
                    match a.arcade.as_mut() {
                        Some(Arcade::Atomic(p, _)) if p.turn() == shakmaty::Color::Black => reply(p, 4),
                        Some(Arcade::Horde(p, _)) if p.turn() == shakmaty::Color::Black => reply(p, 5),
                        _ => return,
                    }
                    a.refresh();
                });
            });
        }
    }

    /// Fill the editor from a picture of a board.
    pub fn board_from_image(&mut self) {
        #[cfg(windows)]
        {
            let Some(path) = rfd::FileDialog::new().add_filter("image", &["png", "jpg", "jpeg"]).pick_file() else { return };
            let trees = self.piece_trees();
            let Ok(img) = image::open(path) else { return self.li_say("export-fail") };
            if trees.len() != 12 || img.width().abs_diff(img.height()) > img.width() / 20 {
                return self.li_say("img-need");
            }
            self.ed.grid = read_board(&img.to_rgb8(), &trees);
            self.tab = 9;
            self.li_say("img-check");
            self.refresh();
        }
        #[cfg(not(windows))]
        {
            let _ = Self::piece_trees;
        }
    }

    pub fn study_titles(&self) -> (Vec<slint::SharedString>, Vec<slint::SharedString>) {
        (LESSONS.iter().map(|l| self.x(l.0).into()).collect(), FAMOUS.iter().map(|g| self.x(g.0).into()).collect())
    }

    pub fn study_labels(&self) {
        let Some(ui) = self.ui() else { return };
        let names = |keys: &[&str]| ModelRc::new(VecModel::from(keys.iter().map(|k| slint::SharedString::from(self.x(k))).collect::<Vec<_>>()));
        ui.set_lesson_names(names(&LESSONS.map(|l| l.0)));
        ui.set_famous_names(names(&FAMOUS.map(|g| g.0)));
        ui.set_atomic_label(self.x("v-atomic").into());
        ui.set_horde_label(self.x("v-horde").into());
        ui.set_image_label(self.x("img-load").into());
        ui.set_arcade_open(self.arcade.is_some());
        let (list, over, black_to_move) = match &self.arcade {
            Some(Arcade::Atomic(p, s)) => (cells(p, *s), p.outcome(), p.turn() == shakmaty::Color::Black),
            Some(Arcade::Horde(p, s)) => (cells(p, *s), p.outcome(), p.turn() == shakmaty::Color::Black),
            None => return,
        };
        ui.set_arcade_cells(ModelRc::new(VecModel::from(list)));
        let status = match over {
            Some(shakmaty::Outcome::Decisive { winner: shakmaty::Color::White }) => "over-win",
            Some(shakmaty::Outcome::Decisive { .. }) => "over-loss",
            Some(shakmaty::Outcome::Draw) => "over-draw",
            None if black_to_move => "arc-wait",
            None => "arc-turn",
        };
        ui.set_arcade_status(self.x(status).into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lessons_and_famous_games_are_legal() {
        for (key, fen, solution) in LESSONS {
            let mut g = Game::from_fen(fen).unwrap_or_else(|_| panic!("{}", key));
            g.play_uci(solution).unwrap_or_else(|_| panic!("{}", key));
        }
        for (key, pgn) in FAMOUS {
            let g = Game::from_pgn(pgn).unwrap_or_else(|e| panic!("{}: {}", key, e));
            assert!(g.pgn("a", "b").contains('#'), "{}", key);
        }
    }

    #[test]
    fn a_drawn_board_is_read_back() {
        let svg = |fill: &str, r: u32| format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><circle cx="24" cy="24" r="{}" fill="{}"/></svg>"#, r, fill);
        let trees: Vec<usvg::Tree> = (0..12).map(|i| usvg::Tree::from_data(svg(if i < 6 { "#ffffff" } else { "#101010" }, 6 + (i % 6) * 2).as_bytes(), &usvg::Options::default()).unwrap()).collect();
        let mut img = image::RgbImage::from_pixel(CELL * 8, CELL * 8, image::Rgb([115, 149, 82]));
        // white "king" on a1, black "pawn" on h8
        for (col, row, code) in [(0u32, 7u32, 5usize), (7, 0, 6)] {
            let s = sample(Some(&trees[code]), [115, 149, 82]).unwrap();
            for y in 0..CELL {
                for x in 0..CELL {
                    let i = ((y * CELL + x) * 3) as usize;
                    img.put_pixel(col * CELL + x, row * CELL + y, image::Rgb([s[i], s[i + 1], s[i + 2]]));
                }
            }
        }
        let g = read_board(&img, &trees);
        assert_eq!((g[0], g[63], g.iter().filter(|c| **c >= 0).count()), (5, 6, 2));
    }
}
