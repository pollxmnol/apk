//! The training screen: sections of cards, each with what it does.

use slint::{ModelRc, SharedString, VecModel};

use crate::app::App;
use crate::i18n::Lang;
use crate::TrainCard;

/// (section, action, title [ar, en], description [ar, en])
const CARDS: [(i32, i32, [&str; 2], [&str; 2]); 21] = [
    (0, 0, ["لغز", "Puzzle"], ["وضعية فيها ضربة واحدة صحيحة، تناسب مستواك", "One right blow, matched to your level"]),
    (0, 1, ["سباق الألغاز", "Puzzle rush"], ["3 دقائق لحل أكبر عدد، وينتهي بعد 3 أخطاء", "3 minutes, ends after 3 mistakes"]),
    (0, 2, ["تحدي اليوم", "Daily challenge"], ["لغز واحد جديد كل يوم", "One new puzzle a day"]),
    (0, 3, ["تدريب الرؤية", "Vision"], ["انقر كل قطعة يمكنك أخذها بربح", "Click every piece you can win"]),
    (0, 4, ["الإحداثيات", "Coordinates"], ["انقر المربع المذكور بأسرع ما يمكن لمدة 30 ثانية", "Click the named square, 30 seconds"]),
    (1, 5, ["مراجعة الذخيرة", "Review repertoire"], ["الخطوط المستحقة اليوم، بالتكرار المتباعد", "Lines due today, spaced repetition"]),
    (1, 6, ["أضف الخط الحالي", "Add this line"], ["احفظ نقلات الرقعة في ذخيرتك", "Keep the moves on the board"]),
    (1, 7, ["تدرّب على الخط", "Train the line"], ["العب نقلات الخط المحمّل من ذاكرتك", "Replay the loaded line from memory"]),
    (2, 8, ["حملة البوتات", "Campaign"], ["سلّم من الأضعف للأقوى، وكل مرحلة خامسة زعيم", "Weakest to strongest, a boss every fifth"]),
    (2, 9, ["كأس خروج المغلوب", "Knockout cup"], ["ثمانية لاعبين، تفوز أو تخرج", "Eight players, win or go home"]),
    (2, 10, ["بطولة 3 جولات", "Three rounds"], ["ثلاثة خصوم قريبين من تقييمك", "Three rivals near your rating"]),
    (2, 11, ["ضد شبحك", "Your ghost"], ["خصم يلعب نقلاتك من الأرشيف", "A rival playing your own moves"]),
    (2, 12, ["دافع عن وضعيتك", "Hold the position"], ["اصمد 12 نقلة في وضعية سيئة", "Survive 12 moves while worse"]),
    (2, 13, ["النهايات", "Endgames"], ["أنهِ النهايات الأساسية ضد المحرك الكامل", "Basic endings against the full engine"]),
    (3, 14, ["الكش الثلاثي", "Three-check"], ["من يوجّه 3 كشات للملك يفوز، والكش مات يفوز فورًا", "Give three checks, or mate"]),
    (3, 15, ["ملك التلة", "King of the hill"], ["أوصل ملكك إلى d4 أو e4 أو d5 أو e5 لتفوز", "Bring your king to the centre"]),
    (3, 16, ["Chess960", "Chess960"], ["قطع الصف الخلفي بترتيب عشوائي، وللتبييت انقل الملك فوق رخّك", "Shuffled back rank; castle king onto rook"]),
    (3, 17, ["الشطرنج الذري", "Atomic"], ["كل أخذ يفجّر القطع المجاورة عدا البيادق، وتفجير الملك يفوز", "Captures explode neighbours; blow up the king"]),
    (3, 18, ["الحشد", "Horde"], ["جيش من البيادق ضد طقم كامل: الأبيض يربح بالكش مات", "A pawn army against a full set"]),
    (3, 19, ["دماغ ويد", "Brain and hand"], ["المحرك يختار نوع القطعة وأنت تختار النقلة", "The engine picks the piece, you the move"]),
    (3, 20, ["ضباب الحرب", "Fog of war"], ["لا ترى إلا المربعات التي تصل إليها قطعك", "You see only what your pieces reach"]),
];

const SECTIONS: [[&str; 2]; 4] = [["ألغاز", "Puzzles"], ["تعلّم", "Learn"], ["تحديات", "Challenges"], ["أنماط", "Variants"]];

impl App {
    pub fn train_card(&mut self, id: i32) {
        match id {
            0 => self.puzzle_next(),
            1 => self.rush_toggle(),
            2 => self.daily_challenge(),
            3 => self.vision_next(),
            4 => self.coord_start(),
            5 => self.rep_review(),
            6 => self.rep_add(),
            7 => self.toggle_train(),
            8 => self.campaign_play(),
            9 => self.cup_play(),
            10 => self.tournament_play(),
            11 => self.ghost_start(),
            12 => self.defend_start(),
            13 => self.endgame_next(),
            14 => self.variant_start(1),
            15 => self.variant_start(2),
            16 => self.variant_start(3),
            17 => self.arcade_start(4),
            18 => self.arcade_start(5),
            19 => self.special_start(1),
            20 => self.special_start(2),
            100..=199 => self.lesson((id - 100) as usize),
            200..=299 => self.famous((id - 200) as usize),
            _ => {}
        }
    }

    pub fn train_section_set(&mut self, section: i32) {
        self.train_section = section.clamp(0, 3);
        self.refresh();
    }

    pub fn training_labels(&self) {
        if self.tab != 11 {
            return;
        }
        let Some(ui) = self.ui() else { return };
        let l = (self.lang != Lang::Ar) as usize;
        let mut cards: Vec<TrainCard> = CARDS
            .iter()
            .filter(|c| c.0 == self.train_section)
            .map(|c| TrainCard { id: c.1, title: c.2[l].into(), desc: c.3[l].into() })
            .collect();
        if self.train_section == 1 {
            let (lessons, games) = self.study_titles();
            cards.extend(lessons.into_iter().enumerate().map(|(i, t)| TrainCard { id: 100 + i as i32, title: t, desc: ["درس قصير", "Short lesson"][l].into() }));
            cards.extend(games.into_iter().enumerate().map(|(i, t)| TrainCard { id: 200 + i as i32, title: t, desc: ["مباراة مشهورة مع تعليقات", "A famous game with notes"][l].into() }));
        }
        ui.set_train_cards(ModelRc::new(VecModel::from(cards)));
        ui.set_train_sections(ModelRc::new(VecModel::from(SECTIONS.iter().map(|s| SharedString::from(s[l])).collect::<Vec<_>>())));
        ui.set_train_section(self.train_section);
    }
}
