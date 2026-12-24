//! FreeCell.
//!
//! Piles: 0-3 free cells, 4-7 foundations (spades, hearts, diamonds, clubs), 8-15 columns.
//! Deals use Microsoft's numbering, so game #1 here is the same as game #1 in Windows.

use crate::games::*;
use crate::{Card, Suit, SUITS};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

const CELLS: usize = 0;
const FOUND: usize = 4;
const COLS: usize = 8;

#[derive(Clone, Debug)]
pub struct FreeCell {
    pub cells: [Vec<Card>; 4],
    pub foundations: [Vec<Card>; 4],
    pub columns: [Vec<Card>; 8],
    pub moves: u32,
}

impl FreeCell {
    pub fn empty() -> FreeCell {
        FreeCell { cells: Default::default(), foundations: Default::default(), columns: Default::default(), moves: 0 }
    }

    /// Microsoft's FreeCell deal for this game number.
    pub fn new(seed: u64) -> FreeCell {
        let mut state = (seed % (1 << 31)) as u32;
        let mut rand = move || {
            state = state.wrapping_mul(214_013).wrapping_add(2_531_011) & 0x7fff_ffff;
            state >> 16
        };
        // Card i: rank i/4 + 1, suit in the order clubs, diamonds, hearts, spades.
        let order = [Suit::Clubs, Suit::Diamonds, Suit::Hearts, Suit::Spades];
        let mut cards: Vec<Card> = (0..52).map(|i| Card::new(i / 4 + 1, order[(i % 4) as usize], true)).collect();
        let mut g = FreeCell::empty();
        for i in 0..52 {
            let j = rand() as usize % (52 - i);
            g.columns[i % 8].push(cards[j]);
            cards[j] = cards[51 - i];
        }
        g
    }

    fn free_cells(&self) -> usize {
        self.cells.iter().filter(|c| c.is_empty()).count()
    }

    fn empty_columns(&self, except: usize) -> usize {
        self.columns.iter().enumerate().filter(|(i, c)| c.is_empty() && COLS + *i != except).count()
    }

    /// How many cards can move at once, given free cells and empty columns.
    pub fn max_movable(&self, to: usize) -> usize {
        (self.free_cells() + 1) << self.empty_columns(to)
    }

    fn pile(&self, i: usize) -> &Vec<Card> {
        match i {
            0..=3 => &self.cells[i],
            4..=7 => &self.foundations[i - FOUND],
            _ => &self.columns[i - COLS],
        }
    }

    fn pile_mut(&mut self, i: usize) -> &mut Vec<Card> {
        match i {
            0..=3 => &mut self.cells[i],
            4..=7 => &mut self.foundations[i - FOUND],
            _ => &mut self.columns[i - COLS],
        }
    }

    fn fits_foundation(&self, c: &Card) -> bool {
        self.foundations[c.suit.index()].len() as u8 + 1 == c.rank
    }

    fn is_run(cards: &[Card]) -> bool {
        cards.windows(2).all(|w| alternating_fits(&w[1], &w[0]))
    }

    /// A quick yes/no version of `check`, for searching many moves.
    pub fn allowed(&self, from: usize, start: usize, to: usize) -> bool {
        if from == to || from > 15 || to > 15 {
            return false;
        }
        let p = self.pile(from);
        if start >= p.len() {
            return false;
        }
        let n = p.len() - start;
        if from < COLS && n != 1 {
            return false;
        }
        if from >= COLS && !Self::is_run(&p[start..]) {
            return false;
        }
        let first = &p[start];
        match to {
            0..=3 => n == 1 && self.cells[to].is_empty(),
            4..=7 => n == 1 && self.fits_foundation(first),
            _ => self.columns[to - COLS].last().is_none_or(|top| alternating_fits(first, top)) && n <= self.max_movable(to),
        }
    }

    /// Is moving the cards from `start` up in pile `from` onto pile `to` allowed?
    pub fn check(&self, from: usize, start: usize, to: usize) -> Result<(), String> {
        if self.allowed(from, start, to) {
            return Ok(());
        }
        if from == to || from > 15 || to > 15 {
            return Err("Pick a different place.".into());
        }
        if !self.can_pick(from, start) {
            return Err("Those cards can't be moved together.".into());
        }
        let moving = &self.pile(from)[start..];
        let first = moving[0];
        match to {
            0..=3 => {
                if moving.len() != 1 || !self.cells[to].is_empty() {
                    return Err("A free cell holds one card.".into());
                }
            }
            4..=7 => {
                if moving.len() != 1 || !self.fits_foundation(&first) {
                    return Err(format!("The {} can't go on its foundation yet.", first.name()));
                }
            }
            _ => {
                let col = &self.columns[to - COLS];
                if let Some(top) = col.last() {
                    if !alternating_fits(&first, top) {
                        return Err(format!("The {} can't go on the {}.", first.name(), top.name()));
                    }
                }
                let limit = self.max_movable(to);
                if moving.len() > limit {
                    return Err(format!(
                        "You can move {} card{} at once here (free cells and empty columns allow it).",
                        limit,
                        if limit == 1 { "" } else { "s" }
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn load(s: &Saved) -> Option<FreeCell> {
        if s.piles.len() != 16 || !one_deck_complete(&s.piles) || s.piles[..4].iter().any(|c| c.len() > 1) {
            return None;
        }
        let mut g = FreeCell::empty();
        g.moves = s.num("moves")?;
        for i in 0..16 {
            *g.pile_mut(i) = s.piles[i].clone();
        }
        Some(g)
    }
}

impl Patience for FreeCell {
    fn variant(&self) -> Variant {
        Variant::FreeCell
    }

    fn piles(&self) -> Vec<&[Card]> {
        let mut v: Vec<&[Card]> = self.cells.iter().map(|c| c.as_slice()).collect();
        v.extend(self.foundations.iter().map(|f| f.as_slice()));
        v.extend(self.columns.iter().map(|c| c.as_slice()));
        v
    }

    fn layout(&self) -> TableLayout {
        let col = |i: usize| 0.25 + 1.15 * i as f32;
        let mut spots = Vec::new();
        for i in 0..4 {
            spots.push(Spot::new(col(i), 0.0, PileKind::Cell, Fan::Stack));
        }
        for (i, suit) in SUITS.iter().enumerate() {
            spots.push(Spot::new(col(4 + i), 0.0, PileKind::Foundation, Fan::Stack).marker(Marker::Suit(*suit)));
        }
        for i in 0..8 {
            spots.push(Spot::new(col(i), 1.65, PileKind::Tableau, Fan::Down));
        }
        TableLayout { spots, width: col(7) + 1.25, height: 7.28, info: None }
    }

    fn can_pick(&self, pile: usize, start: usize) -> bool {
        let p = self.pile(pile);
        match pile {
            0..=7 => start + 1 == p.len(),
            _ => start < p.len() && Self::is_run(&p[start..]),
        }
    }

    fn apply(&mut self, mv: GMove) -> Result<(), String> {
        let GMove::Cards { from, start, to } = mv else {
            return Err("FreeCell has no stock.".into());
        };
        self.check(from, start, to)?;
        let moving = self.pile(from)[start..].to_vec();
        self.pile_mut(from).truncate(start);
        let to = if (4..=7).contains(&to) { FOUND + moving[0].suit.index() } else { to };
        self.pile_mut(to).extend(moving);
        self.moves += 1;
        Ok(())
    }

    fn legal_moves(&self) -> Vec<GMove> {
        let mut out = Vec::new();
        for from in [CELLS, CELLS + 1, CELLS + 2, CELLS + 3].into_iter().chain(COLS..COLS + 8) {
            let p = self.pile(from);
            // Only the ordered run at the top of a column can move.
            let mut first = p.len().saturating_sub(1);
            if from >= COLS {
                while first > 0 && alternating_fits(&p[first], &p[first - 1]) {
                    first -= 1;
                }
            }
            for start in first..p.len() {
                for to in 0..16 {
                    if to == from {
                        continue;
                    }
                    if self.allowed(from, start, to) {
                        out.push(GMove::Cards { from, start, to });
                    }
                }
            }
        }
        out
    }

    fn hint(&self) -> Option<GMove> {
        // Into a free cell only when that lets a card go up straight away
        // (otherwise hints could shuttle a card in and out of a cell forever).
        self.solver_moves().into_iter().find(|m| match *m {
            GMove::Cards { from, to: 0..=3, .. } => {
                let p = self.pile(from);
                p.len() >= 2 && self.fits_foundation(&p[p.len() - 2])
            }
            _ => true,
        })
    }

    fn is_won(&self) -> bool {
        self.foundations.iter().all(|f| f.len() == 13)
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn score(&self) -> Option<i32> {
        None
    }

    fn quick_targets(&self, pile: usize, start: usize) -> Vec<usize> {
        let Some(card) = self.pile(pile).get(start) else { return Vec::new() };
        let mut out = vec![FOUND + card.suit.index()];
        let whole = pile >= COLS && start == 0;
        for want_empty in [false, true] {
            for c in 0..8 {
                let empty = self.columns[c].is_empty();
                if COLS + c != pile && empty == want_empty && !(empty && whole) {
                    out.push(COLS + c);
                }
            }
        }
        if pile >= COLS {
            out.extend((0..4).filter(|&i| self.cells[i].is_empty()));
        }
        out
    }

    fn foundation_target(&self, pile: usize, start: usize) -> Option<usize> {
        let card = self.pile(pile).get(start)?;
        (!(FOUND..COLS).contains(&pile)).then_some(FOUND + card.suit.index())
    }

    fn auto_move(&self, safe_only: bool) -> Option<GMove> {
        let counts = [0, 1, 2, 3].map(|i| self.foundations[i].len());
        for from in (0..4).chain(COLS..COLS + 8) {
            let p = self.pile(from);
            if let Some(c) = p.last() {
                if self.fits_foundation(c) && (!safe_only || safe_for_foundation(c, counts)) {
                    return Some(GMove::Cards { from, start: p.len() - 1, to: FOUND + c.suit.index() });
                }
            }
        }
        None
    }

    fn can_auto_finish(&self) -> bool {
        // Every column is in descending order, so cards can go up one by one.
        !self.is_won() && self.columns.iter().all(|c| c.windows(2).all(|w| w[0].rank > w[1].rank))
    }

    fn essentially_solved(&self) -> bool {
        self.can_auto_finish()
    }

    fn status(&self) -> Option<String> {
        Some(format!("Free cells {}", self.free_cells()))
    }

    fn solver_moves(&self) -> Vec<GMove> {
        let mut ranked: Vec<(u8, GMove)> = Vec::new();
        for m in self.legal_moves() {
            let GMove::Cards { from, start, to } = m else { continue };
            let p = self.pile(from);
            let rank = match (from, to) {
                (_, 4..=7) => 0,
                (0..=3, t) if t >= COLS && !self.columns[t - COLS].is_empty() => 1,
                (f, t) if f >= COLS && t >= COLS => {
                    let dest_empty = self.columns[t - COLS].is_empty();
                    if start == 0 && dest_empty {
                        continue; // moving a whole column to an empty one changes nothing
                    }
                    if start > 0 && alternating_fits(&p[start], &p[start - 1]) {
                        continue; // would break up a run that's already in order
                    }
                    if dest_empty {
                        // Only worth it to free a card below.
                        if start == 0 {
                            continue;
                        }
                        4
                    } else if start == 0 {
                        2 // empties a column
                    } else {
                        3
                    }
                }
                (0..=3, _) => 5, // cell to an empty column
                (f, 0..=3) if f >= COLS => {
                    // Into a free cell: worthwhile if it uncovers something.
                    if p.len() < 2 {
                        continue;
                    }
                    let below = &p[p.len() - 2];
                    if self.fits_foundation(below) {
                        2
                    } else {
                        6
                    }
                }
                _ => continue,
            };
            ranked.push((rank, m));
        }
        ranked.sort_by_key(|(r, _)| *r);
        // Of several moves into free cells, one is enough to try.
        let mut seen_cell_from = std::collections::HashSet::new();
        ranked
            .into_iter()
            .filter(|(_, m)| match m {
                GMove::Cards { from, to: 0..=3, .. } => seen_cell_from.insert(*from),
                _ => true,
            })
            .map(|(_, m)| m)
            .collect()
    }

    fn position_key(&self) -> u64 {
        // The order of the free cells and of the columns doesn't matter for solving.
        let pile_hash = |p: &[Card]| {
            let mut h = DefaultHasher::new();
            for c in p {
                (c.rank, c.suit.index()).hash(&mut h);
            }
            h.finish()
        };
        let mut cells: Vec<u64> = self.cells.iter().map(|c| pile_hash(c)).collect();
        let mut cols: Vec<u64> = self.columns.iter().map(|c| pile_hash(c)).collect();
        cells.sort_unstable();
        cols.sort_unstable();
        let mut h = DefaultHasher::new();
        cells.hash(&mut h);
        cols.hash(&mut h);
        [0, 1, 2, 3].map(|i| self.foundations[i].len()).hash(&mut h);
        h.finish()
    }

    fn save(&self) -> String {
        save_lines(&[("moves", self.moves.to_string())], &self.piles())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(g: &FreeCell, r: usize) -> String {
        g.columns.iter().filter_map(|c| c.get(r)).map(encode_card).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn microsoft_deal_one() {
        // Game #1 from Windows FreeCell, row by row.
        let g = FreeCell::new(1);
        assert_eq!(row(&g, 0), "JD 2D 9H JC 5D 7H 7C 5H");
        assert_eq!(row(&g, 1), "KD KC 9S 5S AD QC KH 3H");
        assert_eq!(row(&g, 6), "6S 9C 2H 6H");
    }

    #[test]
    fn deal_is_complete() {
        let g = FreeCell::new(617);
        let piles: Vec<Vec<Card>> = g.piles().iter().map(|p| p.to_vec()).collect();
        assert!(one_deck_complete(&piles));
        assert_eq!(g.columns.iter().map(|c| c.len()).collect::<Vec<_>>(), vec![7, 7, 7, 7, 6, 6, 6, 6]);
    }

    #[test]
    fn supermove_limit() {
        let mut g = FreeCell::empty();
        g.columns[0] = vec![Card::new(9, Suit::Hearts, true), Card::new(8, Suit::Spades, true), Card::new(7, Suit::Hearts, true)];
        g.columns[1] = vec![Card::new(10, Suit::Clubs, true)];
        // Fill three cells and every other column, leaving one free cell: at most 2 cards move.
        for i in 0..3 {
            g.cells[i] = vec![Card::new(2 + i as u8, Suit::Diamonds, true)];
        }
        for c in 2..8 {
            g.columns[c] = vec![Card::new(13, Suit::Clubs, true)];
        }
        assert_eq!(g.max_movable(COLS + 1), 2);
        assert!(g.apply(GMove::Cards { from: COLS, start: 0, to: COLS + 1 }).is_err());
        g.cells[2].clear(); // two free cells: 3 cards
        assert!(g.apply(GMove::Cards { from: COLS, start: 0, to: COLS + 1 }).is_ok());
        assert_eq!(g.columns[1].len(), 4);
    }

    #[test]
    fn cells_hold_one_card() {
        let mut g = FreeCell::new(3);
        let last = g.columns[0].len() - 1;
        g.apply(GMove::Cards { from: COLS, start: last, to: 0 }).unwrap();
        let last = g.columns[1].len() - 1;
        assert!(g.apply(GMove::Cards { from: COLS + 1, start: last, to: 0 }).is_err());
    }
}
