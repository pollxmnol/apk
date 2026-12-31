//! The card at the end of every game: who played what, and the engine's remarks.

use std::time::Duration;

use slint::{ModelRc, SharedString, VecModel};

use crate::app::{App, Mode};
use crate::i18n::Lang;
use crate::review::Grade;
use crate::{with_app, Stat};

type Lines = &'static [[&'static str; 2]];

const PERFECT: Lines = &[["أداء رائع! فزت دون أي مساعدة.", "Superb: not a single hint."], ["ثلاثة تيجان مستحقة، لم أترك لك شيئًا مجانيًا.", "Three crowns, fairly earned."], ["لعبت بثقة من أول نقلة إلى آخرها.", "Confident from start to finish."], ["سأحفظ هذه المباراة، لقد علّمتني شيئًا.", "I'll remember this one."], ["دقة وهدوء، هكذا يُلعب الشطرنج.", "Calm and precise."], ["مستعد لخصم أقوى؟ أظن أنك كذلك.", "Ready for a stronger rival?"]];
const WON: Lines = &[["أحسنت! لنراجع كيف حققت الفوز.", "Well played. Let's see how."], ["فوز جميل، جرّبه المرة القادمة دون تلميح.", "Nice win. Try it without hints."], ["وصلت إلى الهدف رغم بعض التعثر.", "You got there despite a few bumps."], ["الفوز فوز، والمراجعة تجعله أنظف.", "A win is a win; review makes it cleaner."], ["ضغطك في النهاية كان حاسمًا.", "Your late pressure decided it."]];
const LOST: Lines = &[["لا بأس، المراجعة تكشف أين انقلبت المباراة.", "The review shows where it turned."], ["كل خسارة درس مجاني.", "Every loss is a free lesson."], ["كنت قريبًا، انتبه للقطع غير المحمية.", "Close. Watch your loose pieces."], ["خذ وقتك في النقلة التالية، لا أحد يستعجلك.", "Take your time next move."], ["أعد المباراة، أنا في انتظارك.", "Rematch? I'm waiting."], ["حتى الأساتذة يخسرون، المهم ما بعدها.", "Masters lose too."]];
const DRAW: Lines = &[["تعادل عادل، لم يستسلم أحد.", "A fair draw."], ["معركة متكافئة حتى النهاية.", "Even to the very end."], ["نصف نقطة أفضل من لا شيء.", "Half a point counts."], ["من يكسر التعادل في الإعادة؟", "Who breaks the tie?"]];
const FRIENDS: Lines = &[["مباراة ممتعة بينكما! قارنا نقلاتكما.", "Good game! Compare your moves."], ["لكل منكما لحظاته، انظرا إلى الشريط.", "You both had your moments."], ["الفائز يستحق التهنئة، والخاسر يستحق الإعادة.", "Congratulations, and a rematch is owed."], ["راجعاها معًا، ستتعلمان أكثر.", "Review it together."]];
const SPARK: Lines = &[["رأيت نقلة مدهشة! من أين جئت بها؟", "A brilliant move! Where did that come from?"], ["تلك التضحية ستُروى طويلًا.", "That sacrifice will be talked about."], ["لحظة عبقرية غيّرت كل شيء.", "A flash of genius."]];
const SLIPS: Lines = &[["مباراة مليئة بالمفاجآت والأخطاء الفادحة!", "Full of surprises and blunders!"], ["كثرت الهدايا من الطرفين اليوم.", "Plenty of gifts today."], ["قبل كل نقلة اسأل: ماذا يهدد خصمي؟", "Before moving ask: what is threatened?"]];
const WAIT: [&str; 2] = ["كدنا ننتهي، ثانية واحدة…", "Almost done, one second…"];

fn colour(g: Option<Grade>) -> slint::Color {
    let rgb = match g {
        Some(Grade::Brilliant) => 0x26c2a3,
        Some(Grade::Great) => 0x749bbf,
        Some(Grade::Best) | Some(Grade::Excellent) => 0x81b64c,
        Some(Grade::Good) | Some(Grade::Forced) => 0x77915f,
        Some(Grade::Book) => 0xd5a47d,
        Some(Grade::Inaccuracy) => 0xf7c631,
        Some(Grade::Mistake) => 0xffa459,
        Some(Grade::Miss) => 0xff7769,
        Some(Grade::Blunder) => 0xfa412d,
        Some(_) => 0xdbac16,
        None => 0x55524d,
    };
    slint::Color::from_argb_encoded(0xff00_0000 | rgb)
}

const KINDS: [(&str, &str, Grade); 10] = [
    ("!!", "g-brilliant", Grade::Brilliant), ("!", "g-great", Grade::Great), ("★", "g-best", Grade::Best), ("×", "g-miss", Grade::Miss), ("??", "g-blunder", Grade::Blunder),
    ("✓", "g-excellent", Grade::Excellent), ("✓", "g-good", Grade::Good), ("▤", "g-book", Grade::Book), ("?", "g-mistake", Grade::Mistake), ("?!", "g-inaccuracy", Grade::Inaccuracy),
];

/// The three kinds (indices into `KINDS`) a side shows: the rare good moves,
/// then errors that outnumber them, then whatever else happened.
pub fn three(counts: [i32; 10]) -> [usize; 3] {
    let rare = counts[0] + counts[1];
    let mut out: Vec<usize> = [0, 1].into_iter().filter(|i| counts[*i] > 0).collect();
    out.extend([4, 3].into_iter().filter(|i| counts[*i] > rare));
    for i in [2, 5, 6, 7, 8, 9] {
        if counts[i] > 0 && !out.contains(&i) {
            out.push(i);
        }
    }
    // always three boxes: fill with empty good kinds
    for i in [2, 5, 6] {
        if out.len() < 3 && !out.contains(&i) {
            out.push(i);
        }
    }
    [out[0], out[1], out[2]]
}

impl App {
    /// Raise the card when a game without a bot result ends, and analyse every ended game.
    pub fn card_update(&mut self) {
        let Some(end) = self.game.end() else {
            self.over_armed = true;
            return;
        };
        let friendly = self.mode == Mode::Free || self.modes.spectate.is_some();
        let training = self.trainer.is_some() || self.drill.is_some() || self.progress.puzzle.is_some() || self.tab == 9;
        if self.over_armed && friendly && !training && self.over.is_none() && self.game.moves.len() >= 2 {
            use crate::game::End;
            let title = match end {
                End::Checkmate(w) | End::Resign(w) | End::Timeout(w) | End::Variant(w) => if w == shakmaty::Color::White { "won-white" } else { "won-black" },
                _ => "over-draw",
            };
            self.crowns = 0;
            self.over = Some((self.x(title).to_string(), String::new()));
        }
        if self.over.is_none() {
            return;
        }
        self.over_armed = false;
        // grade the whole game once, so no move is left uncounted
        if !self.over_reviewed && self.engine_present && self.game.variant == 0 {
            self.over_reviewed = true;
            slint::Timer::single_shot(Duration::from_millis(500), || {
                with_app(|a| {
                    if a.over.is_some() && !a.review_busy {
                        a.start_review(0);
                    }
                });
            });
        }
    }

    pub fn card_labels(&self) {
        let Some(ui) = self.ui() else { return };
        if self.over.is_none() {
            self.over_sig.borrow_mut().clear();
            return;
        }
        let l = (self.lang != Lang::Ar) as usize;
        let mut counts = [[0i32; 10]; 2];
        for i in 0..self.game.moves.len() {
            let white = self.game.fen_at(i).split(' ').nth(1) == Some("w");
            if let Some(g) = self.grade_at(i) {
                if let Some(k) = KINDS.iter().position(|k| k.2 == g.grade) {
                    counts[(!white) as usize][k] += 1;
                }
            }
        }
        // only rebuild the boxes when a number changed, so they count up once
        let sig = format!("{:?}{:?}", counts, self.lang == Lang::Ar);
        let changed = *self.over_sig.borrow() != sig;
        *self.over_sig.borrow_mut() = sig;
        let icon = |g: Grade| self.icon_imgs.get(Grade::ORDER.iter().position(|x| *x == g).unwrap_or(0)).cloned().unwrap_or_default();
        let friendly = self.mode == Mode::Free || self.modes.spectate.is_some();
        let title = self.over.as_ref().map(|o| o.0.as_str()).unwrap_or("");
        // one row: your own moves against a bot, otherwise the winner's (White's in a draw)
        let (mine, other) = match self.mode {
            Mode::Bot(_, h) if !friendly => (if h == shakmaty::Color::White { counts[0] } else { counts[1] }, [0; 10]),
            _ if title == self.x("won-black") => (counts[1], counts[0]),
            _ => (counts[0], counts[1]),
        };
        if changed {
            let list: Vec<Stat> = three(mine).into_iter().map(|i| Stat { img: icon(KINDS[i].2), name: self.x(KINDS[i].1).into(), n: mine[i], tone: colour(Some(KINDS[i].2)) }).collect();
            ui.set_over_a(ModelRc::new(VecModel::from(list)));
            ui.set_over_icons(ModelRc::new(VecModel::from(KINDS.iter().map(|k| icon(k.2)).collect::<Vec<_>>())));
        }

        let brilliant = mine[0] + other[0];
        let blunders = mine[4] + other[4];
        let pool = if self.review_busy {
            None
        } else if brilliant > 0 {
            Some(SPARK)
        } else if blunders >= 3 {
            Some(SLIPS)
        } else if friendly {
            Some(FRIENDS)
        } else if self.crowns == 3 {
            Some(PERFECT)
        } else if self.crowns > 0 {
            Some(WON)
        } else if title == self.x("over-loss") {
            Some(LOST)
        } else {
            Some(DRAW)
        };
        let text = match pool {
            Some(p) => p[(self.game.moves.len() * 7 + self.game.moves.last().map(|m| m.to as usize).unwrap_or(0)) % p.len()][l],
            None => WAIT[l],
        };
        // the comment is written out word by word
        let words: Vec<&str> = text.split(' ').collect();
        let typed: Vec<SharedString> = (1..=words.len()).map(|n| words[..n].join(" ").into()).collect();
        ui.set_over_typed(ModelRc::new(VecModel::from(typed)));
        ui.set_over_wait(WAIT[l].into());
        ui.set_t_new_game(self.x("ng-new").into());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn three_boxes_prefer_rare_moves_and_standout_errors() {
        assert_eq!(super::three([0, 0, 1, 0, 0, 0, 0, 5, 0, 0]), [2, 7, 5]);
        assert_eq!(super::three([0, 0, 4, 0, 1, 3, 0, 0, 0, 0]), [4, 2, 5]);
        assert_eq!(super::three([2, 1, 9, 0, 2, 0, 0, 0, 0, 0]), [0, 1, 2]);
        assert_eq!(super::three([0; 10]), [2, 5, 6]);
    }
}
