//! Pyramid.
//!
//! Piles: 0 stock, 1 waste, 2 removed cards, 3-30 the pyramid's 28 places
//! (row by row from the top: row r, position i is pile 3 + r(r+1)/2 + i).
//! Score: +10 per pair, +5 per king, +50 for clearing the pyramid.

use crate::games::*;
use crate::Card;

const STOCK: usize = 0;
const WASTE: usize = 1;
const REMOVED: usize = 2;
const SLOTS: usize = 3;
const PASSES: u32 = 3;

fn slot(row: usize, i: usize) -> usize {
    row * (row + 1) / 2 + i
}

fn row_of(s: usize) -> (usize, usize) {
    let mut row = 0;
    while slot(row + 1, 0) <= s {
        row += 1;
    }
    (row, s - slot(row, 0))
}

#[derive(Clone, Debug)]
pub struct Pyramid {
    pub slots: Vec<Vec<Card>>, // 28 places holding 0 or 1 card
    pub stock: Vec<Card>,
    pub waste: Vec<Card>,
    pub removed: Vec<Card>,
    pub recycles: u32,
    pub moves: u32,
    pub score: i32,
}

impl Pyramid {
    pub fn new(seed: u64) -> Pyramid {
        let mut deck = shuffled(seed, full_deck(true));
        let mut slots = Vec::with_capacity(28);
        for _ in 0..28 {
            slots.push(vec![deck.pop().unwrap()]);
        }
        for c in deck.iter_mut() {
            c.face_up = false;
        }
        Pyramid { slots, stock: deck, waste: Vec::new(), removed: Vec::new(), recycles: 0, moves: 0, score: 0 }
    }

    /// Is this place's card free (nothing covering it)?
    fn exposed(&self, s: usize) -> bool {
        let (row, i) = row_of(s);
        !self.slots[s].is_empty() && (row == 6 || (self.slots[slot(row + 1, i)].is_empty() && self.slots[slot(row + 1, i + 1)].is_empty()))
    }

    fn pile(&self, i: usize) -> &Vec<Card> {
        match i {
            STOCK => &self.stock,
            WASTE => &self.waste,
            REMOVED => &self.removed,
            _ => &self.slots[i - SLOTS],
        }
    }

    fn pile_mut(&mut self, i: usize) -> &mut Vec<Card> {
        match i {
            STOCK => &mut self.stock,
            WASTE => &mut self.waste,
            REMOVED => &mut self.removed,
            _ => &mut self.slots[i - SLOTS],
        }
    }

    /// Cards that can be used right now: free pyramid cards and the top of the waste.
    fn usable(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..28).filter(|&s| self.exposed(s)).map(|s| SLOTS + s).collect();
        if !self.waste.is_empty() {
            v.push(WASTE);
        }
        v
    }

    fn top(&self, pile: usize) -> Option<Card> {
        self.pile(pile).last().copied()
    }

    fn check(&self, from: usize, to: usize) -> Result<(), String> {
        if !self.usable().contains(&from) {
            return Err("That card is covered.".into());
        }
        let a = self.top(from).unwrap();
        if to == REMOVED {
            return if a.rank == 13 { Ok(()) } else { Err("Only a king is removed on its own; pair the others to make 13.".into()) };
        }
        if from == to || !self.usable().contains(&to) {
            return Err("Pair it with an uncovered card or the top of the waste.".into());
        }
        let b = self.top(to).unwrap();
        if a.rank + b.rank != 13 {
            return Err(format!("The {} and the {} don't add up to 13.", a.name(), b.name()));
        }
        Ok(())
    }

    /// Some pyramid card can never be removed: every partner left is under it or on top of
    /// it, so the two can never be free together.
    fn hopeless(&self) -> bool {
        // Whether the card at `a` lies, directly or not, on the one at `b`.
        let on = |a: usize, b: usize| {
            let ((ra, ia), (rb, ib)) = (row_of(a), row_of(b));
            ra > rb && (ib..=ib + ra - rb).contains(&ia)
        };
        (0..28).any(|s| {
            let Some(card) = self.slots[s].last().filter(|c| c.rank < 13) else { return false };
            let pairs = |c: &Card| c.rank + card.rank == 13;
            let elsewhere = self.stock.iter().chain(&self.waste).any(pairs);
            !elsewhere && !(0..28).any(|t| self.slots[t].last().is_some_and(pairs) && !on(s, t) && !on(t, s))
        })
    }

    fn pyramid_cleared(&self) -> bool {
        self.slots.iter().all(|s| s.is_empty())
    }

    pub fn load(s: &Saved) -> Option<Pyramid> {
        if s.piles.len() != 31 || !one_deck_complete(&s.piles) || s.piles[3..].iter().any(|p| p.len() > 1) {
            return None;
        }
        let mut g = Pyramid { slots: s.piles[3..].to_vec(), stock: s.piles[0].clone(), waste: s.piles[1].clone(), removed: s.piles[2].clone(), recycles: s.num("recycles")?, moves: s.num("moves")?, score: s.num("score")? };
        g.recycles = g.recycles.min(PASSES - 1);
        Some(g)
    }

    /// Would drawing through the stock turn up a card that can be used?
    fn drawing_helps(&self) -> bool {
        let mut g = self.clone();
        let n = g.stock.len() + g.waste.len();
        for _ in 0..(n + 1) * PASSES as usize {
            if g.apply(GMove::Stock).is_err() {
                return false;
            }
            if let Some(w) = g.waste.last() {
                if w.rank == 13 || g.usable().iter().any(|&p| p != WASTE && g.top(p).is_some_and(|c| c.rank + w.rank == 13)) {
                    return true;
                }
            }
        }
        false
    }
}

impl Patience for Pyramid {
    fn variant(&self) -> Variant {
        Variant::Pyramid
    }

    fn piles(&self) -> Vec<&[Card]> {
        let mut v: Vec<&[Card]> = vec![&self.stock, &self.waste, &self.removed];
        v.extend(self.slots.iter().map(|s| s.as_slice()));
        v
    }

    fn layout(&self) -> TableLayout {
        let left = 1.6;
        let mut spots = vec![
            Spot::new(0.2, 0.0, PileKind::Stock, Fan::Stack),
            Spot::new(0.2, 1.7, PileKind::Waste, Fan::Waste(1)),
            Spot::new(left + 7.0 + 0.3, 0.0, PileKind::Foundation, Fan::Stack),
        ];
        // Cards sit edge to edge: with gaps between them, the covered halves of the cards
        // above would show through.
        for row in 0..7 {
            for i in 0..=row {
                let x = left + (6 - row) as f32 * 0.5 + i as f32;
                spots.push(Spot::new(x, row as f32 * 0.7, PileKind::Slot, Fan::Stack));
            }
        }
        let width = left + 7.0 + 0.3 + 1.0 + 0.2;
        TableLayout { spots, width, height: 6.0, info: Some([left + 7.0 + 0.1, 1.7, 1.4, 1.4]) }
    }

    fn can_pick(&self, pile: usize, start: usize) -> bool {
        self.usable().contains(&pile) && start + 1 == self.pile(pile).len()
    }

    fn apply(&mut self, mv: GMove) -> Result<(), String> {
        match mv {
            GMove::Stock => {
                if let Some(mut c) = self.stock.pop() {
                    c.face_up = true;
                    self.waste.push(c);
                } else if !self.waste.is_empty() && self.recycles + 1 < PASSES {
                    while let Some(mut c) = self.waste.pop() {
                        c.face_up = false;
                        self.stock.push(c);
                    }
                    self.recycles += 1;
                } else if self.waste.is_empty() {
                    return Err("The stock is empty.".into());
                } else {
                    return Err("No more passes through the stock.".into());
                }
            }
            GMove::Cards { from, to, .. } => {
                self.check(from, to)?;
                let a = self.pile_mut(from).pop().unwrap();
                self.removed.push(a);
                if to == REMOVED {
                    self.score += 5;
                } else {
                    let b = self.pile_mut(to).pop().unwrap();
                    self.removed.push(b);
                    self.score += 10;
                }
                if self.pyramid_cleared() {
                    self.score += 50;
                }
            }
        }
        self.moves += 1;
        Ok(())
    }

    fn legal_moves(&self) -> Vec<GMove> {
        let usable = self.usable();
        let mut out = Vec::new();
        for (k, &a) in usable.iter().enumerate() {
            let ca = self.top(a).unwrap();
            if ca.rank == 13 {
                out.push(GMove::Cards { from: a, start: self.pile(a).len() - 1, to: REMOVED });
            }
            for &b in &usable[k + 1..] {
                if ca.rank + self.top(b).unwrap().rank == 13 {
                    out.push(GMove::Cards { from: a, start: self.pile(a).len() - 1, to: b });
                }
            }
        }
        if !self.stock.is_empty() || (!self.waste.is_empty() && self.recycles + 1 < PASSES) {
            out.push(GMove::Stock);
        }
        out
    }

    fn hint(&self) -> Option<GMove> {
        // Prefer clearing pyramid cards (and lower rows first, which uncover more).
        let mut moves: Vec<GMove> = self.legal_moves().into_iter().filter(|m| *m != GMove::Stock).collect();
        moves.sort_by_key(|m| match *m {
            GMove::Cards { from, to, .. } => {
                let in_pyramid = |p: usize| p >= SLOTS;
                let both = in_pyramid(from) && (to == REMOVED || in_pyramid(to));
                (if both { 0 } else { 1 }, std::cmp::Reverse(from.max(if to == REMOVED { 0 } else { to })))
            }
            GMove::Stock => (2, std::cmp::Reverse(0)),
        });
        moves.into_iter().next().or_else(|| self.drawing_helps().then_some(GMove::Stock))
    }

    fn is_won(&self) -> bool {
        self.pyramid_cleared()
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn score(&self) -> Option<i32> {
        Some(self.score)
    }

    fn quick_targets(&self, pile: usize, _start: usize) -> Vec<usize> {
        let Some(a) = self.top(pile) else { return Vec::new() };
        if a.rank == 13 {
            return vec![REMOVED];
        }
        // Partners: pyramid cards first (bottom rows first), then the waste.
        let mut partners: Vec<usize> = self.usable().into_iter().filter(|&p| p != pile && self.top(p).is_some_and(|b| a.rank + b.rank == 13)).collect();
        partners.sort_by_key(|&p| (p == WASTE, std::cmp::Reverse(p)));
        partners
    }

    fn foundation_target(&self, pile: usize, _start: usize) -> Option<usize> {
        (self.top(pile)?.rank == 13).then_some(REMOVED)
    }

    fn can_recycle(&self) -> bool {
        self.recycles + 1 < PASSES
    }

    fn status(&self) -> Option<String> {
        Some(format!("Passes left {}", PASSES - self.recycles - 1))
    }

    fn solver_moves(&self) -> Vec<GMove> {
        if self.hopeless() {
            return Vec::new();
        }
        let mut moves = self.legal_moves();
        moves.sort_by_key(|m| match *m {
            GMove::Cards { from, to, .. } => (0, std::cmp::Reverse(from.max(if to == REMOVED { 0 } else { to }))),
            GMove::Stock => (1, std::cmp::Reverse(0)),
        });
        moves
    }

    fn save(&self) -> String {
        save_lines(&[("moves", self.moves.to_string()), ("score", self.score.to_string()), ("recycles", self.recycles.to_string())], &self.piles())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Suit;

    #[test]
    fn rows_map_to_places() {
        assert_eq!(row_of(0), (0, 0));
        assert_eq!(row_of(2), (1, 1));
        assert_eq!(row_of(21), (6, 0));
        assert_eq!(row_of(27), (6, 6));
    }

    #[test]
    fn a_card_on_its_only_partner_is_hopeless() {
        let mut g = Pyramid::new(1);
        for s in g.slots.iter_mut() {
            s.clear();
        }
        g.stock.clear();
        g.slots[slot(0, 0)] = vec![Card::new(6, Suit::Hearts, true)];
        g.slots[slot(2, 1)] = vec![Card::new(7, Suit::Spades, true)];
        assert!(g.hopeless());
        // Side by side, or with another partner in the waste, they can still go.
        g.waste = vec![Card::new(7, Suit::Clubs, true)];
        g.slots[slot(2, 0)] = vec![Card::new(6, Suit::Spades, true)];
        assert!(!g.hopeless());
        g.waste.clear();
        g.slots[slot(0, 0)].clear();
        g.slots[slot(2, 1)].clear();
        g.slots[slot(2, 2)] = vec![Card::new(7, Suit::Spades, true)];
        assert!(!g.hopeless());
    }

    #[test]
    fn pairs_and_kings() {
        let mut g = Pyramid::new(1);
        for s in g.slots.iter_mut() {
            s.clear();
        }
        g.slots[21] = vec![Card::new(6, Suit::Hearts, true)];
        g.slots[22] = vec![Card::new(7, Suit::Clubs, true)];
        g.slots[23] = vec![Card::new(13, Suit::Spades, true)];
        g.slots[15] = vec![Card::new(2, Suit::Clubs, true)]; // row 5, covered by 21 and 22
        assert!(!g.exposed(15));
        assert!(g.apply(GMove::Cards { from: SLOTS + 21, start: 0, to: SLOTS + 23 }).is_err(), "6 + K isn't 13");
        g.apply(GMove::Cards { from: SLOTS + 21, start: 0, to: SLOTS + 22 }).unwrap();
        assert!(g.exposed(15));
        g.apply(GMove::Cards { from: SLOTS + 23, start: 0, to: REMOVED }).unwrap();
        assert_eq!(g.score, 15);
        assert_eq!(g.removed.len(), 3);
    }

    #[test]
    fn three_passes() {
        let mut g = Pyramid::new(2);
        for _ in 0..3 {
            while !g.stock.is_empty() {
                g.apply(GMove::Stock).unwrap();
            }
            if g.recycles < 2 {
                g.apply(GMove::Stock).unwrap();
            }
        }
        assert!(g.apply(GMove::Stock).is_err());
    }
}
