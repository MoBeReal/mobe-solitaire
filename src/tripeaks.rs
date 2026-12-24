//! TriPeaks.
//!
//! Piles: 0 stock, 1 waste, 2-29 the 28 places of the three peaks, row by row from the top
//! (3 peak tops, then 6, 9 and 10 cards).
//! Score: each card in a run scores one more than the last; +15 for each of the first two
//! peaks cleared and +30 for the third; turning up a stock card ends the run and costs 5.

use crate::games::*;
use crate::Card;

const WASTE: usize = 1;
const SLOTS: usize = 2;

/// The places covering place `s` (that must be cleared before it is free).
fn covering(s: usize) -> Vec<usize> {
    match s {
        0..=2 => vec![3 + 2 * s, 4 + 2 * s],
        3..=8 => {
            let (p, j) = ((s - 3) / 2, (s - 3) % 2);
            vec![9 + 3 * p + j, 10 + 3 * p + j]
        }
        9..=17 => vec![18 + (s - 9), 19 + (s - 9)],
        _ => vec![],
    }
}

#[derive(Clone, Debug)]
pub struct TriPeaks {
    pub slots: Vec<Vec<Card>>,
    pub stock: Vec<Card>,
    pub waste: Vec<Card>,
    pub moves: u32,
    pub score: i32,
    pub streak: u32,
}

impl TriPeaks {
    pub fn new(seed: u64) -> TriPeaks {
        let mut deck = shuffled(seed, full_deck(false));
        let mut slots = Vec::with_capacity(28);
        for s in 0..28 {
            let mut c = deck.pop().unwrap();
            c.face_up = s >= 18; // only the bottom row starts face up
            slots.push(vec![c]);
        }
        let mut first = deck.pop().unwrap();
        first.face_up = true;
        TriPeaks { slots, stock: deck, waste: vec![first], moves: 0, score: 0, streak: 0 }
    }

    fn exposed(&self, s: usize) -> bool {
        !self.slots[s].is_empty() && covering(s).iter().all(|&c| self.slots[c].is_empty())
    }

    /// One rank apart, with king and ace connecting.
    fn adjacent(a: u8, b: u8) -> bool {
        let d = (a as i32 - b as i32).abs();
        d == 1 || d == 12
    }

    fn playable(&self, s: usize) -> bool {
        self.exposed(s) && self.waste.last().is_some_and(|w| Self::adjacent(self.slots[s][0].rank, w.rank))
    }

    fn turn_up_free_cards(&mut self) {
        for s in 0..28 {
            if self.exposed(s) {
                self.slots[s][0].face_up = true;
            }
        }
    }

    pub fn load(s: &Saved) -> Option<TriPeaks> {
        if s.piles.len() != 30 || !one_deck_complete(&s.piles) || s.piles[2..].iter().any(|p| p.len() > 1) {
            return None;
        }
        Some(TriPeaks { slots: s.piles[2..].to_vec(), stock: s.piles[0].clone(), waste: s.piles[1].clone(), moves: s.num("moves")?, score: s.num("score")?, streak: s.num("streak")? })
    }
}

impl Patience for TriPeaks {
    fn variant(&self) -> Variant {
        Variant::TriPeaks
    }

    fn piles(&self) -> Vec<&[Card]> {
        let mut v: Vec<&[Card]> = vec![&self.stock, &self.waste];
        v.extend(self.slots.iter().map(|s| s.as_slice()));
        v
    }

    fn layout(&self) -> TableLayout {
        let m = 0.2;
        let step = 1.05;
        let mut spots = vec![Spot::new(m + 3.4, 3.75, PileKind::Stock, Fan::Stack), Spot::new(m + 4.75, 3.75, PileKind::Waste, Fan::Stack)];
        for s in 0..28 {
            let (x, row) = match s {
                0..=2 => (1.5 * step + 3.0 * step * s as f32, 0),
                3..=8 => {
                    let (p, j) = ((s - 3) / 2, (s - 3) % 2);
                    (step + 3.0 * step * p as f32 + j as f32 * step, 1)
                }
                9..=17 => (0.5 * step + (s - 9) as f32 * step, 2),
                _ => ((s - 18) as f32 * step, 3),
            };
            spots.push(Spot::new(m + x, row as f32 * 0.6, PileKind::Slot, Fan::Stack));
        }
        let width = 2.0 * m + 9.0 * step + 1.0;
        TableLayout { spots, width, height: 5.4, info: Some([m + 6.2, 3.75, 2.6, 1.4]) }
    }

    fn can_pick(&self, pile: usize, start: usize) -> bool {
        pile >= SLOTS && start == 0 && self.exposed(pile - SLOTS)
    }

    fn apply(&mut self, mv: GMove) -> Result<(), String> {
        match mv {
            GMove::Stock => {
                let mut c = self.stock.pop().ok_or("The stock is empty.")?;
                c.face_up = true;
                self.waste.push(c);
                self.streak = 0;
                self.score -= 5;
            }
            GMove::Cards { from, to, .. } => {
                if to != WASTE || !(SLOTS..SLOTS + 28).contains(&from) {
                    return Err("Cards go onto the waste pile.".into());
                }
                let s = from - SLOTS;
                if !self.exposed(s) {
                    return Err("That card is covered.".into());
                }
                if !self.playable(s) {
                    let (a, w) = (self.slots[s][0], *self.waste.last().unwrap());
                    return Err(format!("The {} isn't one above or below the {}.", a.name(), w.name()));
                }
                let c = self.slots[s].pop().unwrap();
                self.waste.push(c);
                self.streak += 1;
                self.score += self.streak as i32;
                if s <= 2 {
                    let peaks_left = (0..3).filter(|&p| !self.slots[p].is_empty()).count();
                    self.score += if peaks_left == 0 { 30 } else { 15 };
                }
                self.turn_up_free_cards();
            }
        }
        self.moves += 1;
        Ok(())
    }

    fn legal_moves(&self) -> Vec<GMove> {
        let mut out: Vec<GMove> = (0..28).filter(|&s| self.playable(s)).map(|s| GMove::Cards { from: SLOTS + s, start: 0, to: WASTE }).collect();
        if !self.stock.is_empty() {
            out.push(GMove::Stock);
        }
        out
    }

    fn hint(&self) -> Option<GMove> {
        // Prefer cards that free a face-down card, then those with a follow-up play.
        let mut best: Option<(i32, GMove)> = None;
        for m in self.legal_moves() {
            let GMove::Cards { from, .. } = m else { continue };
            let s = from - SLOTS;
            let mut after = self.clone();
            after.apply(m).unwrap();
            let freed = (0..28).filter(|&t| after.exposed(t) && !self.exposed(t)).count() as i32;
            let follow = (0..28).filter(|&t| after.playable(t)).count() as i32;
            let value = freed * 10 + follow * 3 + (s < 18) as i32;
            if best.is_none_or(|(b, _)| value > b) {
                best = Some((value, m));
            }
        }
        best.map(|(_, m)| m).or_else(|| (!self.stock.is_empty()).then_some(GMove::Stock))
    }

    fn is_won(&self) -> bool {
        self.slots.iter().all(|s| s.is_empty())
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn score(&self) -> Option<i32> {
        Some(self.score)
    }

    fn quick_targets(&self, pile: usize, _start: usize) -> Vec<usize> {
        if pile >= SLOTS {
            vec![WASTE]
        } else {
            Vec::new()
        }
    }

    fn foundation_target(&self, pile: usize, _start: usize) -> Option<usize> {
        (pile >= SLOTS).then_some(WASTE)
    }

    fn status(&self) -> Option<String> {
        Some(format!("Run {}", self.streak))
    }

    fn solver_moves(&self) -> Vec<GMove> {
        self.legal_moves()
    }

    fn position_key(&self) -> u64 {
        // The score and run length don't matter for whether the game can be won.
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for s in &self.slots {
            s.len().hash(&mut h);
        }
        self.stock.len().hash(&mut h);
        self.waste.last().map(|c| c.rank).hash(&mut h);
        h.finish()
    }

    fn save(&self) -> String {
        save_lines(&[("moves", self.moves.to_string()), ("score", self.score.to_string()), ("streak", self.streak.to_string())], &self.piles())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Suit;

    #[test]
    fn cover_structure() {
        assert_eq!(covering(0), vec![3, 4]);
        assert_eq!(covering(4), vec![10, 11]);
        assert_eq!(covering(8), vec![16, 17]);
        assert_eq!(covering(17), vec![26, 27]);
        assert!(covering(20).is_empty());
        // Every place in rows 1-3 covers something, and the bottom row is all free.
        let g = TriPeaks::new(3);
        assert_eq!((0..28).filter(|&s| g.exposed(s)).count(), 10);
    }

    #[test]
    fn runs_score_more() {
        let mut g = TriPeaks::new(5);
        for s in 18..28 {
            g.slots[s] = vec![Card::new(2 + (s - 18) as u8, Suit::Clubs, true)];
        }
        g.waste = vec![Card::new(1, Suit::Hearts, true)];
        g.apply(GMove::Cards { from: SLOTS + 18, start: 0, to: WASTE }).unwrap(); // 2 on A
        g.apply(GMove::Cards { from: SLOTS + 19, start: 0, to: WASTE }).unwrap(); // 3 on 2
        assert_eq!(g.score, 1 + 2);
        assert!(g.apply(GMove::Cards { from: SLOTS + 22, start: 0, to: WASTE }).is_err(), "6 isn't next to 3");
        g.apply(GMove::Stock).unwrap();
        assert_eq!(g.streak, 0);
        assert_eq!(g.score, 3 - 5);
    }

    #[test]
    fn king_and_ace_connect() {
        assert!(TriPeaks::adjacent(13, 1));
        assert!(TriPeaks::adjacent(1, 13));
        assert!(!TriPeaks::adjacent(12, 1));
    }
}
