//! Klondike solitaire rules, shared by the window version (src/main.rs)
//! and the text version (src/bin/solitaire-text.rs).
//!
//! Nothing in here draws anything: it only knows the cards and the rules.

use std::time::{SystemTime, UNIX_EPOCH};

pub mod freecell;
pub mod games;
pub mod pyramid;
pub mod solver;
pub mod spider;
pub mod tripeaks;

// ---------------------------------------------------------------------------
// Cards
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suit {
    Spades,
    Hearts,
    Diamonds,
    Clubs,
}

pub const SUITS: [Suit; 4] = [Suit::Spades, Suit::Hearts, Suit::Diamonds, Suit::Clubs];

impl Suit {
    /// Position of this suit's foundation pile.
    pub fn index(self) -> usize {
        match self {
            Suit::Spades => 0,
            Suit::Hearts => 1,
            Suit::Diamonds => 2,
            Suit::Clubs => 3,
        }
    }

    pub fn is_red(self) -> bool {
        matches!(self, Suit::Hearts | Suit::Diamonds)
    }

    pub fn symbol(self, ascii: bool) -> &'static str {
        match (self, ascii) {
            (Suit::Spades, false) => "♠",
            (Suit::Hearts, false) => "♥",
            (Suit::Diamonds, false) => "♦",
            (Suit::Clubs, false) => "♣",
            (Suit::Spades, true) => "S",
            (Suit::Hearts, true) => "H",
            (Suit::Diamonds, true) => "D",
            (Suit::Clubs, true) => "C",
        }
    }

    /// Letter used in commands: s, h, d, c.
    pub fn letter(self) -> char {
        match self {
            Suit::Spades => 's',
            Suit::Hearts => 'h',
            Suit::Diamonds => 'd',
            Suit::Clubs => 'c',
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Suit::Spades => "spades",
            Suit::Hearts => "hearts",
            Suit::Diamonds => "diamonds",
            Suit::Clubs => "clubs",
        }
    }

    pub fn from_letter(c: char) -> Option<Suit> {
        SUITS.iter().copied().find(|s| s.letter() == c)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub rank: u8, // 1 = Ace ... 13 = King
    pub suit: Suit,
    pub face_up: bool,
    pub deck: u8, // which deck it came from (Spider uses two); 0 otherwise
}

impl Card {
    pub fn new(rank: u8, suit: Suit, face_up: bool) -> Card {
        Card { rank, suit, face_up, deck: 0 }
    }

    /// Identifies one physical card, even when two decks are in play.
    pub fn key(self) -> (usize, u8, u8) {
        (self.suit.index(), self.rank, self.deck)
    }

    pub fn rank_str(self) -> &'static str {
        const RANKS: [&str; 13] = [
            "A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K",
        ];
        RANKS[(self.rank - 1) as usize]
    }

    /// Plain-English name, e.g. "7 of hearts", used in messages.
    pub fn name(self) -> String {
        let rank = match self.rank {
            1 => "ace".to_string(),
            11 => "jack".to_string(),
            12 => "queen".to_string(),
            13 => "king".to_string(),
            n => n.to_string(),
        };
        format!("{} of {}", rank, self.suit.name())
    }
}

// ---------------------------------------------------------------------------
// Random numbers (small xorshift generator, so no crates are needed)
// ---------------------------------------------------------------------------

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        // Mix the seed so small seeds still give well-spread numbers. Every seed needs its
        // own state, and zero (which would only ever give zeros) isn't allowed.
        Rng(match seed ^ 0x9E37_79B9_7F4A_7C15 {
            0 => 1,
            state => state,
        })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A number from 0 to n - 1.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }
}

// ---------------------------------------------------------------------------
// Game state and rules
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Waste,
    Tableau(usize),    // column 0..=6
    Foundation(usize), // suit index 0..=3
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    Tableau(usize),
    Foundation,
}

/// One move a player can make. Unlike `Source`, it names the exact card in a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Draw,
    FromWaste(Dest),
    FromFoundation { suit: usize, to: usize },
    FromColumn { col: usize, start: usize, to: Dest },
}

/// How the game is scored.
///
/// - Standard (as in Windows Solitaire): +5 waste to column, +10 to a foundation,
///   +5 for turning a column card over, -15 foundation back to a column,
///   -100 for turning the waste over in draw-1 (-20 in draw-3). Never below 0.
/// - Vegas: you "pay" $52 to start and win $5 for each card on a foundation.
///   Only one pass through the deck in draw-1, three in draw-3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scoring {
    Standard,
    Vegas,
}

impl Scoring {
    /// How many times you may go through the stock (None = no limit).
    pub fn pass_limit(self, draw_count: usize) -> Option<u32> {
        match self {
            Scoring::Standard => None,
            Scoring::Vegas => Some(if draw_count == 3 { 3 } else { 1 }),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scoring::Standard => "Standard",
            Scoring::Vegas => "Vegas",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Game {
    pub stock: Vec<Card>,            // last element is the top
    pub waste: Vec<Card>,            // last element is the top (playable) card
    pub foundations: [Vec<Card>; 4], // one per suit, in SUITS order
    pub tableau: [Vec<Card>; 7],
    pub draw_count: usize, // 1 or 3
    pub moves: u32,
    pub scoring: Scoring,
    pub score: i32,    // points (Standard) or dollars (Vegas)
    pub recycles: u32, // times the waste has been turned back over
}

impl Game {
    pub fn empty(draw_count: usize) -> Game {
        Game {
            stock: Vec::new(),
            waste: Vec::new(),
            foundations: Default::default(),
            tableau: Default::default(),
            draw_count,
            moves: 0,
            scoring: Scoring::Standard,
            score: 0,
            recycles: 0,
        }
    }

    /// Shuffle a deck with the given seed and deal a new game (Standard scoring).
    pub fn new(seed: u64, draw_count: usize) -> Game {
        let mut deck = Vec::with_capacity(52);
        for suit in SUITS {
            for rank in 1..=13 {
                deck.push(Card::new(rank, suit, false));
            }
        }

        // Fisher-Yates shuffle.
        let mut rng = Rng::new(seed);
        for i in (1..deck.len()).rev() {
            let j = rng.below(i + 1);
            deck.swap(i, j);
        }

        let mut game = Game::empty(draw_count);
        for col in 0..7 {
            for _ in 0..=col {
                game.tableau[col].push(deck.pop().expect("deck has 52 cards"));
            }
            game.tableau[col].last_mut().unwrap().face_up = true;
        }
        game.stock = deck; // the remaining 24 cards, face down
        game
    }

    /// Switch scoring, e.g. `Game::new(seed, 1).with_scoring(Scoring::Vegas)`.
    pub fn with_scoring(mut self, scoring: Scoring) -> Game {
        self.scoring = scoring;
        self.score = if scoring == Scoring::Vegas { -52 } else { 0 };
        self
    }

    pub fn is_won(&self) -> bool {
        self.foundations.iter().all(|f| f.len() == 13)
    }

    /// Can `card` be placed on top of this tableau column?
    pub fn fits_tableau(card: &Card, column: &[Card]) -> bool {
        match column.last() {
            None => card.rank == 13, // only a king goes on an empty column
            Some(top) => {
                top.face_up && top.suit.is_red() != card.suit.is_red() && top.rank == card.rank + 1
            }
        }
    }

    /// Can `card` go on its suit's foundation?
    pub fn fits_foundation(&self, card: &Card) -> bool {
        self.foundations[card.suit.index()].len() as u8 + 1 == card.rank
    }

    /// Add points: the first number for Standard scoring, the second for Vegas.
    fn add_points(&mut self, standard: i32, vegas: i32) {
        match self.scoring {
            Scoring::Standard => self.score = (self.score + standard).max(0),
            Scoring::Vegas => self.score += vegas,
        }
    }

    /// Turn the new top card of a column face up after cards leave it.
    fn flip_top(&mut self, col: usize) {
        if let Some(top) = self.tableau[col].last_mut() {
            if !top.face_up {
                top.face_up = true;
                self.add_points(5, 0);
            }
        }
    }

    /// Whether the waste may be turned back over (Vegas limits the passes).
    pub fn can_recycle(&self) -> bool {
        match self.scoring.pass_limit(self.draw_count) {
            Some(limit) => self.recycles + 1 < limit,
            None => true,
        }
    }

    /// Draw from the stock, or turn the waste back over when the stock is empty.
    pub fn draw(&mut self) -> Result<(), String> {
        if self.stock.is_empty() {
            if self.waste.is_empty() {
                return Err("The stock and the waste are both empty.".into());
            }
            if !self.can_recycle() {
                return Err("No more passes through the deck (Vegas rules).".into());
            }
            // Turning the waste over puts its bottom card back on top of the stock.
            while let Some(mut card) = self.waste.pop() {
                card.face_up = false;
                self.stock.push(card);
            }
            self.recycles += 1;
            let penalty = if self.draw_count == 1 { -100 } else { -20 };
            self.add_points(penalty, 0);
        } else {
            for _ in 0..self.draw_count {
                match self.stock.pop() {
                    Some(mut card) => {
                        card.face_up = true;
                        self.waste.push(card);
                    }
                    None => break,
                }
            }
        }
        self.moves += 1;
        Ok(())
    }

    pub fn play(&mut self, src: Source, dst: Dest) -> Result<(), String> {
        match (src, dst) {
            (Source::Waste, Dest::Foundation) => {
                let card = *self.waste.last().ok_or("The waste pile is empty.")?;
                if !self.fits_foundation(&card) {
                    return Err(format!("The {} can't go on its foundation yet.", card.name()));
                }
                self.waste.pop();
                self.foundations[card.suit.index()].push(card);
                self.add_points(10, 5);
            }

            (Source::Waste, Dest::Tableau(to)) => {
                let card = *self.waste.last().ok_or("The waste pile is empty.")?;
                if !Self::fits_tableau(&card, &self.tableau[to]) {
                    return Err(format!("The {} can't go on column {}.", card.name(), to + 1));
                }
                self.waste.pop();
                self.tableau[to].push(card);
                self.add_points(5, 0);
            }

            (Source::Tableau(from), Dest::Foundation) => {
                let card = *self.tableau[from]
                    .last()
                    .ok_or(format!("Column {} is empty.", from + 1))?;
                if !self.fits_foundation(&card) {
                    return Err(format!("The {} can't go on its foundation yet.", card.name()));
                }
                self.tableau[from].pop();
                self.foundations[card.suit.index()].push(card);
                self.add_points(10, 5);
                self.flip_top(from);
            }

            (Source::Tableau(from), Dest::Tableau(to)) => {
                if from == to {
                    return Err("Pick two different columns.".into());
                }
                let column = &self.tableau[from];
                if column.is_empty() {
                    return Err(format!("Column {} is empty.", from + 1));
                }
                // Look through the face-up cards for the one that fits the destination;
                // that card and everything on top of it moves together.
                let first_up = column.iter().position(|c| c.face_up).unwrap_or(column.len());
                let start = (first_up..column.len())
                    .find(|&i| Self::fits_tableau(&column[i], &self.tableau[to]))
                    .ok_or(format!(
                        "No cards in column {} can go on column {}.",
                        from + 1,
                        to + 1
                    ))?;
                let run = self.tableau[from].split_off(start);
                self.tableau[to].extend(run);
                self.flip_top(from);
            }

            (Source::Foundation(suit), Dest::Tableau(to)) => {
                let card = *self.foundations[suit]
                    .last()
                    .ok_or(format!("The {} foundation is empty.", SUITS[suit].name()))?;
                if !Self::fits_tableau(&card, &self.tableau[to]) {
                    return Err(format!("The {} can't go on column {}.", card.name(), to + 1));
                }
                self.foundations[suit].pop();
                self.tableau[to].push(card);
                self.add_points(-15, -5);
            }

            (Source::Foundation(_), Dest::Foundation) => {
                return Err("That card is already on a foundation.".into());
            }
        }
        self.moves += 1;
        Ok(())
    }

    /// Move the card at position `start` in column `from`, plus every card on top of it.
    /// Used by drag and drop, where the player picks the exact card.
    pub fn move_run(&mut self, from: usize, start: usize, to: Dest) -> Result<(), String> {
        let column = &self.tableau[from];
        let card = *column.get(start).ok_or("There's no card there.")?;
        if !card.face_up {
            return Err("That card is face down.".into());
        }
        let is_top = start + 1 == column.len();
        match to {
            Dest::Foundation => {
                if !is_top {
                    return Err("Only the top card of a column can go on a foundation.".into());
                }
                self.play(Source::Tableau(from), Dest::Foundation)
            }
            Dest::Tableau(to) => {
                if to == from {
                    return Err("That's the same column.".into());
                }
                if !Self::fits_tableau(&card, &self.tableau[to]) {
                    return Err(format!("The {} can't go on column {}.", card.name(), to + 1));
                }
                let run = self.tableau[from].split_off(start);
                self.tableau[to].extend(run);
                self.flip_top(from);
                self.moves += 1;
                Ok(())
            }
        }
    }

    /// Make any move. A failed move leaves the game unchanged.
    pub fn apply(&mut self, m: Move) -> Result<(), String> {
        match m {
            Move::Draw => self.draw(),
            Move::FromWaste(to) => self.play(Source::Waste, to),
            Move::FromFoundation { suit, to } => self.play(Source::Foundation(suit), Dest::Tableau(to)),
            Move::FromColumn { col, start, to } => self.move_run(col, start, to),
        }
    }

    /// Move every card that can go to the foundations. Returns how many moved.
    pub fn auto_foundation(&mut self) -> usize {
        let mut moved = 0;
        loop {
            let before = moved;
            if self.play(Source::Waste, Dest::Foundation).is_ok() {
                moved += 1;
            }
            for col in 0..7 {
                if self.play(Source::Tableau(col), Dest::Foundation).is_ok() {
                    moved += 1;
                }
            }
            if moved == before {
                return moved;
            }
        }
    }

    /// True when every card is face up and the stock and waste are empty,
    /// so the game can be finished automatically.
    pub fn can_auto_finish(&self) -> bool {
        !self.is_won()
            && self.stock.is_empty()
            && self.waste.is_empty()
            && self.tableau.iter().flatten().all(|c| c.face_up)
    }

    /// Every move the rules allow right now (drawing included).
    pub fn legal_moves(&self) -> Vec<Move> {
        let mut out = Vec::new();
        if let Some(card) = self.waste.last() {
            if self.fits_foundation(card) {
                out.push(Move::FromWaste(Dest::Foundation));
            }
            for to in 0..7 {
                if Self::fits_tableau(card, &self.tableau[to]) {
                    out.push(Move::FromWaste(Dest::Tableau(to)));
                }
            }
        }
        for col in 0..7 {
            let column = &self.tableau[col];
            let first_up = column.iter().position(|c| c.face_up).unwrap_or(column.len());
            for start in first_up..column.len() {
                let card = &column[start];
                if start + 1 == column.len() && self.fits_foundation(card) {
                    out.push(Move::FromColumn { col, start, to: Dest::Foundation });
                }
                for to in 0..7 {
                    if to != col && Self::fits_tableau(card, &self.tableau[to]) {
                        out.push(Move::FromColumn { col, start, to: Dest::Tableau(to) });
                    }
                }
            }
        }
        for suit in 0..4 {
            if let Some(card) = self.foundations[suit].last() {
                for to in 0..7 {
                    if Self::fits_tableau(card, &self.tableau[to]) {
                        out.push(Move::FromFoundation { suit, to });
                    }
                }
            }
        }
        if !self.stock.is_empty() || (!self.waste.is_empty() && self.can_recycle()) {
            out.push(Move::Draw);
        }
        out
    }

    /// A move worth making, best first: something to a foundation, then a move that
    /// turns a card over, then other useful moves, then drawing if a playable card
    /// is somewhere in the stock. `None` means no useful move is left.
    pub fn hint(&self) -> Option<Move> {
        let priority = |m: &Move| -> Option<u8> {
            match *m {
                Move::FromWaste(Dest::Foundation) | Move::FromColumn { to: Dest::Foundation, .. } => Some(0),
                Move::FromColumn { col, start, to: Dest::Tableau(to) } => {
                    let column = &self.tableau[col];
                    if start > 0 && !column[start - 1].face_up {
                        Some(1) // turns a card over
                    } else if start > 0 && self.fits_foundation(&column[start - 1]) {
                        Some(2) // uncovers a card that can go to its foundation
                    } else if start == 0 && !self.tableau[to].is_empty() {
                        Some(3) // empties a column
                    } else {
                        None // just shuffles cards between columns
                    }
                }
                Move::FromWaste(Dest::Tableau(_)) => Some(2),
                Move::FromFoundation { .. } | Move::Draw => None,
            }
        };
        let best = self
            .legal_moves()
            .into_iter()
            .filter_map(|m| priority(&m).map(|p| (p, m)))
            .min_by_key(|(p, _)| *p);
        match best {
            Some((_, m)) => Some(m),
            None if self.drawing_helps() => Some(Move::Draw),
            None => None,
        }
    }

    /// Would drawing through the stock reach a card that can be played?
    fn drawing_helps(&self) -> bool {
        let mut g = self.clone();
        let total = g.stock.len() + g.waste.len();
        // Two full passes reach every card drawing can reach.
        for _ in 0..2 * (total / g.draw_count + 2) {
            if g.draw().is_err() {
                return false;
            }
            if let Some(card) = g.waste.last() {
                if g.fits_foundation(card) || (0..7).any(|c| Self::fits_tableau(card, &g.tableau[c])) {
                    return true;
                }
            }
        }
        false
    }

    /// No useful move is left (the game isn't won and can't progress).
    pub fn is_stuck(&self) -> bool {
        !self.is_won() && self.hint().is_none()
    }
}

/// A game number based on the clock, for when the player doesn't pick one.
/// (Web builds have no system clock; the window version uses macroquad's there.)
pub fn time_seed() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(42);
    nanos % 1_000_000_000
}

// ---------------------------------------------------------------------------
// Tests: run with `cargo test`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn up(rank: u8, suit: Suit) -> Card {
        Card::new(rank, suit, true)
    }

    fn down(rank: u8, suit: Suit) -> Card {
        Card::new(rank, suit, false)
    }

    fn all_cards(g: &Game) -> Vec<Card> {
        let mut cards: Vec<Card> = g.stock.iter().chain(&g.waste).copied().collect();
        g.foundations.iter().chain(&g.tableau).for_each(|p| cards.extend(p));
        cards
    }

    #[test]
    fn deal_is_complete_and_correct() {
        let g = Game::new(12345, 1);
        let mut cards = all_cards(&g);
        assert_eq!(cards.len(), 52);
        cards.sort_by_key(|c| (c.suit.index(), c.rank));
        cards.dedup_by_key(|c| (c.suit.index(), c.rank));
        assert_eq!(cards.len(), 52, "every card appears exactly once");

        assert_eq!(g.stock.len(), 24);
        for (i, col) in g.tableau.iter().enumerate() {
            assert_eq!(col.len(), i + 1);
            assert!(col.last().unwrap().face_up);
            assert!(col[..i].iter().all(|c| !c.face_up));
        }
    }

    #[test]
    fn same_seed_same_deal() {
        let a = Game::new(777, 1);
        let b = Game::new(777, 1);
        let c = Game::new(778, 1);
        assert_eq!(all_cards(&a), all_cards(&b));
        assert_ne!(all_cards(&a), all_cards(&c));
    }

    #[test]
    fn tableau_rules() {
        let red_7 = [up(7, Suit::Hearts)];
        assert!(Game::fits_tableau(&up(6, Suit::Spades), &red_7));
        assert!(!Game::fits_tableau(&up(6, Suit::Diamonds), &red_7), "same colour");
        assert!(!Game::fits_tableau(&up(5, Suit::Spades), &red_7), "wrong rank");
        assert!(Game::fits_tableau(&up(13, Suit::Clubs), &[]), "king on empty");
        assert!(!Game::fits_tableau(&up(12, Suit::Clubs), &[]), "only kings on empty");
    }

    #[test]
    fn draw_and_turn_over_keeps_order() {
        let mut g = Game::new(1, 3);
        let original = g.stock.clone();
        while !g.stock.is_empty() {
            g.draw().unwrap();
        }
        assert_eq!(g.waste.len(), 24);
        g.draw().unwrap(); // turn the waste over
        assert!(g.waste.is_empty());
        assert_eq!(g.stock, original);
    }

    #[test]
    fn draw_three_takes_three() {
        let mut g = Game::new(5, 3);
        g.draw().unwrap();
        assert_eq!(g.waste.len(), 3);
        assert_eq!(g.stock.len(), 21);
    }

    #[test]
    fn moves_a_run_between_columns_and_flips() {
        let mut g = Game::empty(1);
        g.tableau[0] = vec![down(2, Suit::Clubs), up(9, Suit::Hearts), up(8, Suit::Spades), up(7, Suit::Diamonds)];
        g.tableau[1] = vec![up(9, Suit::Diamonds)];
        g.play(Source::Tableau(0), Dest::Tableau(1)).unwrap();
        assert_eq!(g.tableau[1].len(), 3, "8 and 7 moved onto the red 9");
        assert_eq!(g.tableau[0], vec![down(2, Suit::Clubs), up(9, Suit::Hearts)]);
    }

    #[test]
    fn flips_card_left_behind() {
        let mut g = Game::empty(1);
        g.tableau[0] = vec![down(5, Suit::Clubs), up(13, Suit::Hearts)];
        g.play(Source::Tableau(0), Dest::Tableau(3)).unwrap();
        assert_eq!(g.tableau[3], vec![up(13, Suit::Hearts)]);
        assert!(g.tableau[0][0].face_up);
    }

    #[test]
    fn foundation_moves() {
        let mut g = Game::empty(1);
        g.waste = vec![up(1, Suit::Hearts)];
        g.tableau[2] = vec![up(3, Suit::Hearts)];
        assert!(g.play(Source::Tableau(2), Dest::Foundation).is_err(), "3 before ace");
        g.play(Source::Waste, Dest::Foundation).unwrap();
        assert_eq!(g.foundations[1].len(), 1);
        g.tableau[4] = vec![up(2, Suit::Hearts)];
        assert_eq!(g.auto_foundation(), 2, "2 then 3 of hearts");
        assert_eq!(g.foundations[1].len(), 3);
    }

    #[test]
    fn invalid_moves_change_nothing() {
        let mut g = Game::new(99, 1);
        let before = all_cards(&g);
        let _ = g.play(Source::Tableau(0), Dest::Tableau(0));
        let _ = g.play(Source::Foundation(0), Dest::Tableau(2));
        assert_eq!(all_cards(&g), before);
        assert_eq!(g.moves, 0);
    }

    #[test]
    fn win_detection() {
        let mut g = Game::empty(1);
        assert!(!g.is_won());
        for suit in SUITS {
            g.foundations[suit.index()] = (1..=13).map(|r| up(r, suit)).collect();
        }
        assert!(g.is_won());
    }

    #[test]
    fn move_run_picks_exact_card() {
        let mut g = Game::empty(1);
        g.tableau[0] = vec![down(4, Suit::Clubs), up(9, Suit::Hearts), up(8, Suit::Spades), up(7, Suit::Diamonds)];
        g.tableau[1] = vec![up(10, Suit::Clubs)];
        g.tableau[2] = vec![up(8, Suit::Clubs)];
        // Dragging the 8 onto column 2's 8 of clubs is not allowed.
        assert!(g.move_run(0, 2, Dest::Tableau(2)).is_err());
        // Dragging the 9 of hearts (with the 8 and 7 on it) onto the black 10 is.
        g.move_run(0, 1, Dest::Tableau(1)).unwrap();
        assert_eq!(g.tableau[1].len(), 4);
        assert_eq!(g.tableau[0], vec![up(4, Suit::Clubs)], "card underneath is flipped");
        // Face-down cards and cards that aren't on top can't go to a foundation.
        g.tableau[3] = vec![down(1, Suit::Hearts)];
        assert!(g.move_run(3, 0, Dest::Foundation).is_err());
        assert!(g.move_run(1, 0, Dest::Foundation).is_err());
        assert_eq!(g.moves, 1);
    }

    #[test]
    fn auto_finish_completes_the_game() {
        // A hand-built endgame: every card face up, stock and waste empty.
        // (Each column holds one suit from king down to ace, which is enough here.)
        let mut g = Game::empty(1);
        for (i, suit) in SUITS.iter().enumerate() {
            g.tableau[i] = (1..=13).rev().map(|r| up(r, *suit)).collect();
        }
        assert!(g.can_auto_finish());
        assert_eq!(g.auto_foundation(), 52, "counts every card moved");
        assert!(g.is_won());
        assert!(!g.can_auto_finish());
    }

    #[test]
    fn standard_scoring() {
        let mut g = Game::empty(1);
        g.waste = vec![up(1, Suit::Hearts), up(12, Suit::Spades)];
        g.tableau[0] = vec![up(13, Suit::Hearts)];
        g.tableau[1] = vec![down(9, Suit::Clubs), up(2, Suit::Hearts)];
        g.play(Source::Waste, Dest::Tableau(0)).unwrap(); // Q on K: +5
        assert_eq!(g.score, 5);
        g.play(Source::Waste, Dest::Foundation).unwrap(); // ace up: +10
        assert_eq!(g.score, 15);
        g.play(Source::Tableau(1), Dest::Foundation).unwrap(); // 2 up (+10), flips the 9 (+5)
        assert_eq!(g.score, 30);
        g.tableau[2] = vec![up(3, Suit::Clubs)];
        g.play(Source::Foundation(1), Dest::Tableau(2)).unwrap(); // back down: -15
        assert_eq!(g.score, 15);
    }

    #[test]
    fn recycle_penalty_never_below_zero() {
        let mut g = Game::new(3, 1);
        g.score = 30;
        while !g.stock.is_empty() {
            g.draw().unwrap();
        }
        g.draw().unwrap(); // turn the waste over: -100, but stops at 0
        assert_eq!(g.score, 0);
        assert_eq!(g.recycles, 1);
    }

    #[test]
    fn vegas_scoring_and_pass_limits() {
        let mut g = Game::new(3, 1).with_scoring(Scoring::Vegas);
        assert_eq!(g.score, -52);
        while !g.stock.is_empty() {
            g.draw().unwrap();
        }
        assert!(!g.can_recycle());
        assert!(g.draw().is_err(), "draw-1 Vegas allows a single pass");

        let mut g3 = Game::new(3, 3).with_scoring(Scoring::Vegas);
        for _ in 0..2 {
            while !g3.stock.is_empty() {
                g3.draw().unwrap();
            }
            g3.draw().unwrap(); // second and third passes are allowed
        }
        while !g3.stock.is_empty() {
            g3.draw().unwrap();
        }
        assert!(g3.draw().is_err(), "draw-3 Vegas allows three passes");

        let mut v = Game::empty(1).with_scoring(Scoring::Vegas);
        v.waste = vec![up(1, Suit::Clubs)];
        v.play(Source::Waste, Dest::Foundation).unwrap();
        assert_eq!(v.score, -47, "$5 per card on a foundation");
    }

    #[test]
    fn legal_moves_all_apply() {
        for seed in 0..40 {
            let g = Game::new(seed, 1 + 2 * (seed as usize % 2));
            for m in g.legal_moves() {
                let mut copy = g.clone();
                assert!(copy.apply(m).is_ok(), "seed {}: {:?} should be legal", seed, m);
            }
        }
    }

    #[test]
    fn hint_prefers_foundation_then_flips() {
        let mut g = Game::empty(1);
        g.tableau[0] = vec![down(5, Suit::Clubs), up(9, Suit::Hearts)];
        g.tableau[1] = vec![up(10, Suit::Spades)];
        g.tableau[2] = vec![up(1, Suit::Diamonds)];
        assert_eq!(g.hint(), Some(Move::FromColumn { col: 2, start: 0, to: Dest::Foundation }));
        g.apply(g.hint().unwrap()).unwrap();
        assert_eq!(g.hint(), Some(Move::FromColumn { col: 0, start: 1, to: Dest::Tableau(1) }));
    }

    #[test]
    fn hint_suggests_drawing_only_when_it_helps() {
        let mut g = Game::empty(1);
        g.tableau[0] = vec![up(13, Suit::Spades)];
        g.stock = vec![down(5, Suit::Clubs), down(12, Suit::Hearts), down(7, Suit::Clubs)];
        assert_eq!(g.hint(), Some(Move::Draw), "the queen of hearts is in the stock");
        g.stock = vec![down(5, Suit::Clubs), down(7, Suit::Clubs)];
        assert_eq!(g.hint(), None);
        assert!(g.is_stuck());
    }

    #[test]
    fn hints_never_loop_and_usually_progress() {
        // Following hints must always make progress: it never cycles forever.
        for seed in 0..30 {
            let mut g = Game::new(seed, 1);
            let mut steps = 0;
            while let Some(m) = g.hint() {
                g.apply(m).unwrap();
                steps += 1;
                assert!(steps < 2000, "seed {} kept hinting without end", seed);
            }
            assert!(g.is_won() || g.is_stuck());
        }
    }
}
