//! Opening lines a bot can be asked to follow.

/// In the order of the buttons; index 0 means "no preference".
const LINES: [&str; 9] = [
    "",
    "e2e4 e7e5 g1f3 b8c6 f1c4 f8c5 c2c3 g8f6",           // Italian
    "e2e4 e7e5 g1f3 b8c6 f1b5 a7a6 b5a4 g8f6",           // Ruy Lopez
    "e2e4 c7c5 g1f3 d7d6 d2d4 c5d4 f3d4 g8f6 b1c3 a7a6", // Sicilian Najdorf
    "e2e4 e7e6 d2d4 d7d5 b1c3 g8f6",                     // French
    "e2e4 c7c6 d2d4 d7d5 b1c3 d5e4 c3e4 c8f5",           // Caro-Kann
    "d2d4 d7d5 c2c4 e7e6 b1c3 g8f6 c1g5 f8e7",           // Queen's Gambit
    "d2d4 g8f6 c2c4 g7g6 b1c3 f8g7 e2e4 d7d6",           // King's Indian
    "d2d4 d7d5 c1f4 g8f6 e2e3 c7c5 c2c3 b8c6",           // London
];

/// The next book move, while the game still follows the chosen line.
/// `position` is the FEN, optionally followed by " moves ...".
pub fn next(line: u8, position: &str) -> Option<String> {
    let (fen, played) = position.split_once(" moves ").unwrap_or((position, ""));
    if !fen.starts_with("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w ") {
        return None;
    }
    let mut book = LINES.get(line as usize)?.split_whitespace();
    for m in played.split_whitespace() {
        if book.next() != Some(m) {
            return None;
        }
    }
    book.next().map(str::to_string)
}
