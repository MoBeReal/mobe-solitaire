//! Spider, with 1, 2 or 4 suits (104 cards: two decks' worth).
//!
//! Piles: 0 stock, 1-8 finished runs, 9-18 columns.
//! Scoring as in Windows: start at 500, -1 per move, +100 per finished run.

use crate::games::*;
use crate::{Card, Suit, SUITS};

const STOCK: usize = 0;
const DONE: usize = 1;
const COLS: usize = 9;

/// The levels statistics are kept for.
pub const LEVELS: &[(&str, &str)] = &[("suits1", "1 suit"), ("suits2", "2 suits"), ("suits4", "4 suits")];

#[derive(Clone, Debug)]
pub struct Spider {
    pub stock: Vec<Card>,
    pub done: [Vec<Card>; 8],
    pub columns: [Vec<Card>; 10],
    pub suits: u8,
    pub moves: u32,
    pub score: i32,
}

/// The suit of the cards in "deck" number d (0-7), for 1, 2 or 4 suits.
fn suit_of(suits: u8, d: u8) -> Suit {
    match suits {
        1 => Suit::Spades,
        2 => [Suit::Spades, Suit::Hearts][d as usize % 2],
        _ => SUITS[d as usize % 4],
    }
}

impl Spider {
    pub fn new(seed: u64, suits: u8) -> Spider {
        let suits = if matches!(suits, 1 | 2 | 4) { suits } else { 1 };
        let mut cards = Vec::with_capacity(104);
        for d in 0..8u8 {
            for rank in 1..=13 {
                cards.push(Card { rank, suit: suit_of(suits, d), face_up: false, deck: d });
            }
        }
        let mut cards = shuffled(seed, cards);
        let mut g = Spider { stock: Vec::new(), done: Default::default(), columns: Default::default(), suits, moves: 0, score: 500 };
        for col in 0..10 {
            let n = if col < 4 { 6 } else { 5 };
            for _ in 0..n {
                g.columns[col].push(cards.pop().unwrap());
            }
            g.columns[col].last_mut().unwrap().face_up = true;
        }
        g.stock = cards; // 50 cards: five deals of ten
        g
    }

    fn pile(&self, i: usize) -> &Vec<Card> {
        match i {
            STOCK => &self.stock,
            1..=8 => &self.done[i - DONE],
            _ => &self.columns[i - COLS],
        }
    }

    /// Same suit, each one rank lower than the one below it.
    fn is_run(cards: &[Card]) -> bool {
        cards.iter().all(|c| c.face_up) && cards.windows(2).all(|w| w[1].suit == w[0].suit && w[1].rank + 1 == w[0].rank)
    }

    fn fits(card: &Card, column: &[Card]) -> bool {
        column.last().is_none_or(|top| top.face_up && top.rank == card.rank + 1)
    }

    /// Turn over a column's top card, and move a finished king-to-ace run away.
    fn tidy(&mut self, col: usize) {
        let c = &mut self.columns[col];
        if c.len() >= 13 {
            let tail = &c[c.len() - 13..];
            if tail[0].rank == 13 && Self::is_run(tail) {
                let run = c.split_off(c.len() - 13);
                if let Some(slot) = self.done.iter_mut().find(|d| d.is_empty()) {
                    *slot = run;
                }
                self.score += 100;
            }
        }
        if let Some(top) = self.columns[col].last_mut() {
            top.face_up = true;
        }
    }

    fn allowed(&self, from: usize, start: usize, to: usize) -> bool {
        (COLS..COLS + 10).contains(&from)
            && (COLS..COLS + 10).contains(&to)
            && from != to
            && self.can_pick(from, start)
            && Self::fits(&self.columns[from - COLS][start], &self.columns[to - COLS])
    }

    fn check(&self, from: usize, start: usize, to: usize) -> Result<(), String> {
        if self.allowed(from, start, to) {
            return Ok(());
        }
        if !(COLS..COLS + 10).contains(&from) || !(COLS..COLS + 10).contains(&to) {
            return Err("Cards move between columns only.".into());
        }
        if from == to {
            return Err("That's the same column.".into());
        }
        if !self.can_pick(from, start) {
            return Err("Only cards of the same suit in order move together.".into());
        }
        let card = self.columns[from - COLS][start];
        let dest = &self.columns[to - COLS];
        if !Self::fits(&card, dest) {
            let top = dest.last().unwrap();
            return Err(format!("The {} can't go on the {}.", card.name(), top.name()));
        }
        Ok(())
    }

    fn deals_left(&self) -> usize {
        self.stock.len() / 10
    }

    pub fn load(s: &Saved) -> Option<Spider> {
        let suits: u8 = s.num("suits").filter(|n| matches!(n, 1 | 2 | 4))?;
        if s.piles.len() != 19 || !cards_are_complete(&s.piles, 8, |d| suit_of(suits, d)) {
            return None;
        }
        let mut g = Spider { stock: s.piles[0].clone(), done: Default::default(), columns: Default::default(), suits, moves: s.num("moves")?, score: s.num("score")? };
        for i in 0..8 {
            g.done[i] = s.piles[1 + i].clone();
        }
        for i in 0..10 {
            g.columns[i] = s.piles[9 + i].clone();
        }
        Some(g)
    }
}

impl Patience for Spider {
    fn variant(&self) -> Variant {
        Variant::Spider
    }

    fn level(&self) -> &'static str {
        match self.suits {
            1 => "suits1",
            2 => "suits2",
            _ => "suits4",
        }
    }

    fn piles(&self) -> Vec<&[Card]> {
        let mut v: Vec<&[Card]> = vec![&self.stock];
        v.extend(self.done.iter().map(|d| d.as_slice()));
        v.extend(self.columns.iter().map(|c| c.as_slice()));
        v
    }

    fn layout(&self) -> TableLayout {
        let col = |i: usize| 0.15 + 1.1 * i as f32;
        let bottom = 6.7;
        let width = col(9) + 1.15;
        let mut spots = vec![Spot::new(width - 0.15 - 1.0 - 0.6, bottom, PileKind::Stock, Fan::Deals)];
        for i in 0..8 {
            spots.push(Spot::new(0.15 + 0.3 * i as f32, bottom, PileKind::Foundation, Fan::Stack));
        }
        for i in 0..10 {
            spots.push(Spot::new(col(i), 0.0, PileKind::Tableau, Fan::Down).limit(bottom - 0.25));
        }
        TableLayout { spots, width, height: bottom + 1.4, info: Some([3.7, bottom, 3.6, 1.4]) }
    }

    fn can_pick(&self, pile: usize, start: usize) -> bool {
        (COLS..COLS + 10).contains(&pile) && {
            let c = &self.columns[pile - COLS];
            start < c.len() && Self::is_run(&c[start..])
        }
    }

    fn apply(&mut self, mv: GMove) -> Result<(), String> {
        match mv {
            GMove::Stock => {
                if self.stock.is_empty() {
                    return Err("There are no more cards to deal.".into());
                }
                if self.columns.iter().any(|c| c.is_empty()) {
                    return Err("Fill every empty column before dealing.".into());
                }
                for col in 0..10 {
                    let mut c = self.stock.pop().unwrap();
                    c.face_up = true;
                    self.columns[col].push(c);
                }
                for col in 0..10 {
                    self.tidy(col);
                }
            }
            GMove::Cards { from, start, to } => {
                self.check(from, start, to)?;
                let run = self.columns[from - COLS].split_off(start);
                self.columns[to - COLS].extend(run);
                self.tidy(from - COLS);
                self.tidy(to - COLS);
            }
        }
        self.moves += 1;
        self.score -= 1;
        Ok(())
    }

    fn legal_moves(&self) -> Vec<GMove> {
        let mut out = Vec::new();
        for from in COLS..COLS + 10 {
            let c = &self.columns[from - COLS];
            for start in 0..c.len() {
                if !self.can_pick(from, start) {
                    continue;
                }
                for to in COLS..COLS + 10 {
                    if self.allowed(from, start, to) {
                        out.push(GMove::Cards { from, start, to });
                    }
                }
            }
        }
        if !self.stock.is_empty() && self.columns.iter().all(|c| !c.is_empty()) {
            out.push(GMove::Stock);
        }
        out
    }

    fn hint(&self) -> Option<GMove> {
        self.solver_moves().into_iter().next()
    }

    fn is_won(&self) -> bool {
        self.done.iter().all(|d| d.len() == 13)
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn score(&self) -> Option<i32> {
        Some(self.score)
    }

    fn quick_targets(&self, pile: usize, start: usize) -> Vec<usize> {
        let Some(card) = self.pile(pile).get(start) else { return Vec::new() };
        let mut same = Vec::new();
        let mut other = Vec::new();
        let mut empty = Vec::new();
        for c in 0..10 {
            let to = COLS + c;
            if to == pile {
                continue;
            }
            match self.columns[c].last() {
                None if start > 0 => empty.push(to),
                None => {}
                Some(top) if top.suit == card.suit => same.push(to),
                Some(_) => other.push(to),
            }
        }
        same.into_iter().chain(other).chain(empty).collect()
    }

    fn status(&self) -> Option<String> {
        Some(format!("Deals left {}", self.deals_left()))
    }

    fn solver_moves(&self) -> Vec<GMove> {
        let mut ranked: Vec<(u8, GMove)> = Vec::new();
        for m in self.legal_moves() {
            let GMove::Cards { from, start, to } = m else {
                ranked.push((9, m));
                continue;
            };
            let src = &self.columns[from - COLS];
            let dest = &self.columns[to - COLS];
            let card = src[start];
            let reveals = start > 0 && !src[start - 1].face_up;
            let empties = start == 0;
            let same_suit = dest.last().is_some_and(|t| t.suit == card.suit);
            // Already sitting on the next card of its own suit: leave it.
            let in_place = start > 0 && src[start - 1].face_up && src[start - 1].rank == card.rank + 1 && src[start - 1].suit == card.suit;
            let on_next = start > 0 && src[start - 1].face_up && src[start - 1].rank == card.rank + 1;
            let rank = if in_place {
                continue;
            } else if dest.is_empty() {
                // Into an empty column only to turn over a hidden card.
                if !reveals {
                    continue;
                }
                5
            } else if same_suit {
                if reveals || empties { 0 } else { 1 }
            } else if on_next {
                continue; // from one card of the next rank to another of a different suit: no gain
            } else if reveals || empties {
                2
            } else {
                continue;
            };
            ranked.push((rank, m));
        }
        ranked.sort_by_key(|(r, _)| *r);
        ranked.into_iter().map(|(_, m)| m).collect()
    }

    fn save(&self) -> String {
        save_lines(&[("suits", self.suits.to_string()), ("moves", self.moves.to_string()), ("score", self.score.to_string())], &self.piles())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deal_shape() {
        for suits in [1, 2, 4] {
            let g = Spider::new(9, suits);
            let piles: Vec<Vec<Card>> = g.piles().iter().map(|p| p.to_vec()).collect();
            assert!(cards_are_complete(&piles, 8, |d| suit_of(suits, d)));
            assert_eq!(g.stock.len(), 50);
            assert_eq!(g.columns.iter().map(|c| c.len()).sum::<usize>(), 54);
            assert!(g.columns.iter().all(|c| c.last().unwrap().face_up && c[..c.len() - 1].iter().all(|x| !x.face_up)));
        }
    }

    #[test]
    fn finished_run_is_removed() {
        let mut g = Spider::new(1, 1);
        for c in g.columns.iter_mut() {
            c.clear();
            c.push(Card::new(5, Suit::Hearts, true));
        }
        g.columns[0] = (2..=13).rev().map(|r| Card::new(r, Suit::Spades, true)).collect();
        g.columns[1] = vec![Card::new(9, Suit::Clubs, false), Card::new(1, Suit::Spades, true)];
        g.apply(GMove::Cards { from: COLS + 1, start: 1, to: COLS }).unwrap();
        assert!(g.columns[0].is_empty());
        assert_eq!(g.done[0].len(), 13);
        assert!(g.columns[1][0].face_up, "the card underneath turns over");
        assert_eq!(g.score, 500 - 1 + 100);
    }

    #[test]
    fn only_same_suit_runs_move() {
        let mut g = Spider::new(1, 4);
        g.columns[0] = vec![Card::new(8, Suit::Hearts, true), Card::new(7, Suit::Spades, true)];
        assert!(!g.can_pick(COLS, 0));
        assert!(g.can_pick(COLS, 1));
    }

    #[test]
    fn no_deal_with_an_empty_column() {
        let mut g = Spider::new(4, 1);
        g.columns[3].clear();
        assert!(g.apply(GMove::Stock).is_err());
    }
}
