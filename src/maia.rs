//! Maia: human-like opponents run by lc0 with one search node.
//! Files go in engines/maia/: lc0(.exe) and maia-1100.pb.gz ... maia-1900.pb.gz.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn dir() -> PathBuf {
    PathBuf::from(crate::engine::engines_dir()).join("maia")
}

fn lc0() -> PathBuf {
    dir().join(if cfg!(windows) { "lc0.exe" } else { "lc0" })
}

fn weights(elo: i32) -> PathBuf {
    dir().join(format!("maia-{}.pb.gz", elo))
}

/// Ratings for which both lc0 and the network are installed.
pub fn available() -> Vec<i32> {
    if !lc0().is_file() {
        return vec![];
    }
    (11..=19).map(|n| n * 100).filter(|e| weights(*e).is_file()).collect()
}

/// `position` is the FEN, optionally followed by moves.
/// The error says why lc0 gave no move.
pub fn best_move(elo: i32, position: &str) -> Result<String, String> {
    let mut cmd = Command::new(lc0());
    // a bare file name: lc0 may not open a full path with non-Latin letters in it
    cmd.current_dir(dir()).arg(format!("--weights=maia-{}.pb.gz", elo));
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let mut child = cmd.spawn().map_err(|e| format!("cannot start lc0: {}", e))?;
    let (Some(mut input), Some(out), Some(mut err)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        return Err("no pipes to lc0".into());
    };
    let wrote = writeln!(input, "uci\nisready\nposition fen {}\ngo nodes 1", position);
    // drain stderr so lc0 never blocks on it
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = err.read_to_end(&mut text);
        String::from_utf8_lossy(&text).into_owned()
    });
    // a silent engine must not hang the game
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(rest) = line.strip_prefix("bestmove ") {
                let _ = tx.send(rest.split_whitespace().next().unwrap_or("").to_string());
                break;
            }
        }
    });
    let best = rx.recv_timeout(std::time::Duration::from_secs(30)).ok();
    let _ = writeln!(input, "quit");
    let _ = child.kill();
    let status = child.wait();
    match best {
        Some(b) => Ok(b),
        None => {
            let text = errors.join().unwrap_or_default();
            let tail: Vec<&str> = text.lines().rev().filter(|l| !l.trim().is_empty()).take(4).collect();
            Err(format!("no move (write ok: {}, exit: {:?}): {}", wrote.is_ok(), status.ok(), tail.into_iter().rev().collect::<Vec<_>>().join(" | ")))
        }
    }
}
