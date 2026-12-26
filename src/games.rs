//! The shared table model. Every game is a list of piles laid out on the table;
//! the window version only needs this interface to draw, animate and play any of them.
//!
//! Each game describes:
//! - its piles (in a fixed order, so a pile is identified by its number),
//! - where each pile sits and how its cards spread out (the layout),
//! - which cards may be picked up and where they may go (the rules).

use crate::freecell::FreeCell;
use crate::pyramid::Pyramid;
use crate::spider::Spider;
use crate::tripeaks::TriPeaks;
use crate::{Card, Dest, Game as Klondike, Move as KMove, Scoring, Source, Suit, SUITS};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Variant {
    Klondike,
    FreeCell,
    Spider,
    Pyramid,
    TriPeaks,
}

impl Variant {
    pub const ALL: [Variant; 5] = [Variant::Klondike, Variant::FreeCell, Variant::Spider, Variant::Pyramid, Variant::TriPeaks];

    pub fn name(self) -> &'static str {
        match self {
            Variant::Klondike => "Klondike",
            Variant::FreeCell => "FreeCell",
            Variant::Spider => "Spider",
            Variant::Pyramid => "Pyramid",
            Variant::TriPeaks => "TriPeaks",
        }
    }

    /// Short name used in the save and statistics files.
    pub fn key(self) -> &'static str {
        match self {
            Variant::Klondike => "klondike",
            Variant::FreeCell => "freecell",
            Variant::Spider => "spider",
            Variant::Pyramid => "pyramid",
            Variant::TriPeaks => "tripeaks",
        }
    }

    pub fn from_key(key: &str) -> Option<Variant> {
        Variant::ALL.iter().copied().find(|v| v.key() == key)
    }

    /// Whether "winnable deals only" can be guaranteed (the solver handles this game).
    pub fn has_solver(self) -> bool {
        self != Variant::Spider
    }

    /// The levels statistics are kept for: a key for the file and a short label. A game
    /// without choices that change its difficulty has just one.
    pub fn levels(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Variant::Klondike => K_LEVELS,
            Variant::Spider => crate::spider::LEVELS,
            _ => &[("standard", "Standard")],
        }
    }

    /// How to play, in a few lines, for the Rules panel.
    pub fn rules(self) -> &'static [&'static str] {
        match self {
            Variant::Klondike => &[
                "Goal: move every card to the four foundations (top right), ace to king by suit.",
                "Columns build down in alternating colours: a black 6 on a red 7.",
                "You can move a card with everything on top of it. Only kings go in empty columns.",
                "Click the stock (top left) to draw. Draw 1 or Draw 3 is set in Settings.",
                "Scoring: Standard, or Vegas ($52 a game, $5 per card on a foundation).",
            ],
            Variant::FreeCell => &[
                "Goal: move every card to the four foundations, ace to king by suit.",
                "All cards are dealt face up. Columns build down in alternating colours.",
                "The four free cells (top left) each hold one card.",
                "You can move several cards at once if there are enough free cells and empty",
                "columns to move them one by one. Almost every deal can be won.",
            ],
            Variant::Spider => &[
                "Goal: build eight runs from king down to ace in the same suit.",
                "A card can go on any card one rank higher, whatever its suit.",
                "Only runs of the same suit move together. A finished king-to-ace run is",
                "removed automatically. Click the stock (bottom right) to deal a card to every",
                "column; no column may be empty. 1, 2 or 4 suits is set in Settings.",
            ],
            Variant::Pyramid => &[
                "Goal: clear the pyramid by removing pairs of cards that add up to 13.",
                "Jack = 11, queen = 12, and a king (13) is removed on its own.",
                "Only cards not covered by others can be used, plus the top of the waste.",
                "Drag one card onto its partner, or click a card to pair it automatically.",
                "Click the stock to draw. You can go through the stock three times.",
            ],
            Variant::TriPeaks => &[
                "Goal: clear the three peaks.",
                "Move an uncovered card to the waste pile if it is one rank above or below",
                "the waste card (king and ace connect). Click a card to play it.",
                "Long runs score more points. Click the stock to turn up a new waste card,",
                "which ends the run and costs 5 points.",
            ],
        }
    }
}

/// The game settings that change how a game is dealt or played.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub draw_count: usize, // Klondike: 1 or 3
    pub scoring: Scoring,  // Klondike: Standard or Vegas
    pub spider_suits: u8,  // Spider: 1, 2 or 4
}

impl Default for Options {
    fn default() -> Options {
        Options { draw_count: 1, scoring: Scoring::Standard, spider_suits: 1 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PileKind {
    Stock,
    Waste,
    Foundation,
    Tableau,
    Cell, // FreeCell's free cells
    Slot, // one card in the pyramid or the peaks
}

/// How a pile's cards spread out on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fan {
    Stack,        // all on top of each other
    Down,         // spread downwards (columns)
    Waste(usize), // the last few spread to the right
    Deals,        // Spider's stock: one small step per deal left
}

/// What to show on an empty pile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Marker {
    None,
    Suit(Suit),
    Letter(&'static str),
}

/// Where a pile sits, in card widths from the top-left of the table (a card is 1 x 1.4).
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub kind: PileKind,
    pub fan: Fan,
    pub marker: Marker,
    pub fan_limit: Option<f32>, // a column may spread down only to here (else to the window's bottom)
}

impl Spot {
    pub fn new(x: f32, y: f32, kind: PileKind, fan: Fan) -> Spot {
        Spot { x, y, kind, fan, marker: Marker::None, fan_limit: None }
    }

    pub fn marker(mut self, marker: Marker) -> Spot {
        self.marker = marker;
        self
    }

    pub fn limit(mut self, y: f32) -> Spot {
        self.fan_limit = Some(y);
        self
    }
}

pub struct TableLayout {
    pub spots: Vec<Spot>,
    pub width: f32,              // in card widths, including margins
    pub height: f32,             // the minimum height needed, in card widths
    pub info: Option<[f32; 4]>,  // x, y, width, height of a free area for moves/score/time
}

/// A move: click the stock, or move the cards from `start` up in pile `from` onto pile `to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GMove {
    Stock,
    Cards { from: usize, start: usize, to: usize },
}

/// The rules every game provides.
pub trait Patience {
    fn variant(&self) -> Variant;
    /// The key of this game's level: one of its variant's `levels`.
    fn level(&self) -> &'static str {
        "standard"
    }
    fn piles(&self) -> Vec<&[Card]>;
    fn layout(&self) -> TableLayout;
    /// May the player pick up the cards from `start` to the top of `pile`?
    fn can_pick(&self, pile: usize, start: usize) -> bool;
    /// Make a move; a refused move leaves the game unchanged and says why.
    fn apply(&mut self, mv: GMove) -> Result<(), String>;
    /// Every move the rules allow now.
    fn legal_moves(&self) -> Vec<GMove>;
    /// A good move to suggest, or None if nothing useful is left.
    fn hint(&self) -> Option<GMove>;
    fn is_won(&self) -> bool;
    fn moves(&self) -> u32;
    /// Points (or dollars), if the game keeps score.
    fn score(&self) -> Option<i32>;
    fn score_is_money(&self) -> bool {
        false
    }
    /// Where a click on this card should try to send it, best first.
    fn quick_targets(&self, pile: usize, start: usize) -> Vec<usize>;
    /// Where a right-click sends the card (normally its foundation).
    fn foundation_target(&self, _pile: usize, _start: usize) -> Option<usize> {
        None
    }
    /// One card that can go to a foundation now. With `safe_only`, only when it can
    /// never be needed in the columns again (for automatic moves).
    fn auto_move(&self, _safe_only: bool) -> Option<GMove> {
        None
    }
    /// Everything is in place, so Auto can finish the game.
    fn can_auto_finish(&self) -> bool {
        false
    }
    /// Nothing is left to discover and the rest is routine, so the game can offer to
    /// play itself out (following the solver's winning line).
    fn essentially_solved(&self) -> bool {
        false
    }
    /// Can the empty stock be clicked to turn the waste over?
    fn can_recycle(&self) -> bool {
        false
    }
    /// A short extra status, e.g. "Deals left 3".
    fn status(&self) -> Option<String> {
        None
    }
    /// Moves for the solver to try, best first. Defaults to all legal moves.
    fn solver_moves(&self) -> Vec<GMove> {
        self.legal_moves()
    }
    /// A number identifying the position (for the solver's memory).
    fn position_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        for pile in self.piles() {
            for c in pile {
                c.key().hash(&mut h);
                c.face_up.hash(&mut h);
            }
            0xFFu8.hash(&mut h);
        }
        h.finish()
    }
    /// The game as text, for saving.
    fn save(&self) -> String;
}

#[derive(Clone, Debug)]
pub enum AnyGame {
    Klondike(Klondike),
    FreeCell(FreeCell),
    Spider(Spider),
    Pyramid(Pyramid),
    TriPeaks(TriPeaks),
}

impl std::ops::Deref for AnyGame {
    type Target = dyn Patience;
    fn deref(&self) -> &(dyn Patience + 'static) {
        match self {
            AnyGame::Klondike(g) => g,
            AnyGame::FreeCell(g) => g,
            AnyGame::Spider(g) => g,
            AnyGame::Pyramid(g) => g,
            AnyGame::TriPeaks(g) => g,
        }
    }
}

impl std::ops::DerefMut for AnyGame {
    fn deref_mut(&mut self) -> &mut (dyn Patience + 'static) {
        match self {
            AnyGame::Klondike(g) => g,
            AnyGame::FreeCell(g) => g,
            AnyGame::Spider(g) => g,
            AnyGame::Pyramid(g) => g,
            AnyGame::TriPeaks(g) => g,
        }
    }
}

impl AnyGame {
    pub fn new(variant: Variant, seed: u64, opts: &Options) -> AnyGame {
        match variant {
            Variant::Klondike => AnyGame::Klondike(Klondike::new(seed, opts.draw_count).with_scoring(opts.scoring)),
            Variant::FreeCell => AnyGame::FreeCell(FreeCell::new(seed)),
            Variant::Spider => AnyGame::Spider(Spider::new(seed, opts.spider_suits)),
            Variant::Pyramid => AnyGame::Pyramid(Pyramid::new(seed)),
            Variant::TriPeaks => AnyGame::TriPeaks(TriPeaks::new(seed)),
        }
    }

    /// The options that change how this deal plays, e.g. "draw 3" or "2 suits". Two people
    /// comparing a deal by number need the same ones.
    pub fn deal_options(&self) -> Option<String> {
        match self {
            AnyGame::Klondike(g) if g.scoring == Scoring::Vegas => Some(format!("draw {}, Vegas", g.draw_count)),
            AnyGame::Klondike(g) => Some(format!("draw {}", g.draw_count)),
            AnyGame::Spider(g) => Some(format!("{} suit{}", g.suits, if g.suits == 1 { "" } else { "s" })),
            _ => None,
        }
    }

    /// The number that deals this game, which must be freshly dealt, given the one saved with
    /// it. Up to version 0.8.1, an odd number (except in FreeCell) dealt the same cards as the
    /// even one before it, so a game saved then may really be that even number.
    pub fn deal_number(&self, saved: u64) -> u64 {
        let options = match self {
            AnyGame::Spider(g) => Options { spider_suits: g.suits, ..Options::default() },
            _ => Options::default(),
        };
        let deals_this = |seed: u64| AnyGame::new(self.variant(), seed, &options).piles() == self.piles();
        let even = saved & !1;
        if !deals_this(saved) && deals_this(even) {
            even
        } else {
            saved
        }
    }

    /// No useful move is left and the game isn't won.
    pub fn is_stuck(&self) -> bool {
        !self.is_won() && self.hint().is_none()
    }

    pub fn stock_pile(&self) -> Option<usize> {
        self.layout().spots.iter().position(|s| s.kind == PileKind::Stock)
    }

    /// Move every card that can go to a foundation. Returns how many moved.
    pub fn auto_all(&mut self, safe_only: bool) -> usize {
        let mut moved = 0;
        while let Some(m) = self.auto_move(safe_only) {
            if self.apply(m).is_err() || moved > 200 {
                break;
            }
            moved += 1;
        }
        moved
    }

    /// Cards not yet on a foundation (or cleared away).
    pub fn cards_left(&self) -> usize {
        let layout = self.layout();
        let piles = self.piles();
        let cleared: usize = match self.variant() {
            Variant::TriPeaks => {
                // Cards in the peaks are what's left to clear.
                return layout.spots.iter().zip(&piles).filter(|(s, _)| s.kind == PileKind::Slot).map(|(_, p)| p.len()).sum();
            }
            Variant::Pyramid => {
                return layout.spots.iter().zip(&piles).filter(|(s, _)| s.kind == PileKind::Slot).map(|(_, p)| p.len()).sum();
            }
            _ => layout.spots.iter().zip(&piles).filter(|(s, _)| s.kind == PileKind::Foundation).map(|(_, p)| p.len()).sum(),
        };
        piles.iter().map(|p| p.len()).sum::<usize>() - cleared
    }

    pub fn save_text(&self) -> String {
        format!("variant={}\n{}", self.variant().key(), self.save())
    }

    pub fn load_text(text: &str) -> Option<AnyGame> {
        let saved = Saved::parse(text)?;
        let variant = Variant::from_key(saved.get("variant")?)?;
        match variant {
            Variant::Klondike => load_klondike(&saved).map(AnyGame::Klondike),
            Variant::FreeCell => FreeCell::load(&saved).map(AnyGame::FreeCell),
            Variant::Spider => Spider::load(&saved).map(AnyGame::Spider),
            Variant::Pyramid => Pyramid::load(&saved).map(AnyGame::Pyramid),
            Variant::TriPeaks => TriPeaks::load(&saved).map(AnyGame::TriPeaks),
        }
    }
}

const UNDO: &str = "---undo---";
const REDO: &str = "---redo---";

/// The positions Undo and Redo lead back to, oldest first, to go at the end of a saved game.
pub fn save_history(undo: &[AnyGame], redo: &[AnyGame]) -> String {
    let part = |mark: &str, games: &[AnyGame]| -> String { games.iter().map(|g| format!("{}\n{}", mark, g.save_text())).collect() };
    part(UNDO, undo) + &part(REDO, redo)
}

/// Take the Undo and Redo positions off the end of a saved game: what's left of the text,
/// then the two lists. If any position is damaged, or from another game, its list is empty.
pub fn split_history(text: &str, variant: Variant) -> (&str, Vec<AnyGame>, Vec<AnyGame>) {
    let end = [UNDO, REDO].iter().filter_map(|m| text.find(m)).min().unwrap_or(text.len());
    let (rest, history) = text.split_at(end);
    let (undo, redo) = history.split_at(history.find(REDO).unwrap_or(history.len()));
    let read = |part: &str, mark: &str| -> Vec<AnyGame> {
        let games = part.split(mark).skip(1).map(|t| AnyGame::load_text(t).filter(|g| g.variant() == variant));
        games.collect::<Option<_>>().unwrap_or_default()
    };
    (rest, read(undo, UNDO), read(redo, REDO))
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/// Can `card` go on `below` in a column built down in alternating colours?
pub fn alternating_fits(card: &Card, below: &Card) -> bool {
    below.face_up && below.suit.is_red() != card.suit.is_red() && below.rank == card.rank + 1
}

/// Is it safe to send this card up, because no card that could still be placed on it
/// in a column is in play? True when both foundations of the other colour have at least
/// `rank - 1` cards. `counts[i]` is how many cards the foundation of `SUITS[i]` holds.
pub fn safe_for_foundation(card: &Card, counts: [usize; 4]) -> bool {
    card.rank <= 2
        || SUITS
            .iter()
            .zip(counts)
            .filter(|(s, _)| s.is_red() != card.suit.is_red())
            .all(|(_, n)| n + 1 >= card.rank as usize)
}

/// "AS", "10H", "QD": a card as text. Face-down cards start with '#', and cards from
/// a second deck end with ".n".
pub fn encode_card(c: &Card) -> String {
    let mut s = String::new();
    if !c.face_up {
        s.push('#');
    }
    s.push_str(c.rank_str());
    s.push(c.suit.letter().to_ascii_uppercase());
    if c.deck > 0 {
        s.push_str(&format!(".{}", c.deck));
    }
    s
}

pub fn decode_card(text: &str) -> Option<Card> {
    let (face_up, rest) = match text.strip_prefix('#') {
        Some(r) => (false, r),
        None => (true, text),
    };
    let (body, deck) = match rest.split_once('.') {
        Some((b, d)) => (b, d.parse().ok()?),
        None => (rest, 0),
    };
    let suit_char = body.chars().last()?.to_ascii_lowercase();
    let suit = Suit::from_letter(suit_char)?;
    let rank_text = &body[..body.len() - 1];
    let rank = match rank_text {
        "A" => 1,
        "J" => 11,
        "Q" => 12,
        "K" => 13,
        n => n.parse().ok().filter(|r| (2..=10).contains(r))?,
    };
    Some(Card { rank, suit, face_up, deck })
}

pub fn encode_pile(pile: &[Card]) -> String {
    if pile.is_empty() {
        "-".to_string()
    } else {
        pile.iter().map(encode_card).collect::<Vec<_>>().join(" ")
    }
}

pub fn decode_pile(text: &str) -> Option<Vec<Card>> {
    let text = text.trim();
    if text == "-" || text.is_empty() {
        return Some(Vec::new());
    }
    text.split_whitespace().map(decode_card).collect()
}

/// A saved game: "key=value" lines plus "pile=..." lines in order.
pub struct Saved {
    pub fields: Vec<(String, String)>,
    pub piles: Vec<Vec<Card>>,
}

impl Saved {
    pub fn parse(text: &str) -> Option<Saved> {
        let mut fields = Vec::new();
        let mut piles = Vec::new();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            if k.trim() == "pile" {
                piles.push(decode_pile(v)?);
            } else {
                fields.push((k.trim().to_string(), v.trim().to_string()));
            }
        }
        Some(Saved { fields, piles })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub fn num<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.get(key)?.parse().ok()
    }
}

pub fn save_lines(fields: &[(&str, String)], piles: &[&[Card]]) -> String {
    let mut out = String::new();
    for (k, v) in fields {
        out.push_str(&format!("{}={}\n", k, v));
    }
    for p in piles {
        out.push_str(&format!("pile={}\n", encode_pile(p)));
    }
    out
}

/// Check that a loaded set of piles holds exactly the cards it should (no cheating
/// or damage in the save file).
pub fn cards_are_complete(piles: &[Vec<Card>], decks: u8, suits_of: impl Fn(u8) -> Suit) -> bool {
    let mut seen = std::collections::HashSet::new();
    for c in piles.iter().flatten() {
        if !seen.insert(c.key()) {
            return false;
        }
    }
    let expected = decks as usize * 13;
    seen.len() == expected && (0..decks).all(|d| (1..=13).all(|r| seen.contains(&(suits_of(d).index(), r, d))))
}

/// The standard single deck: every suit once, deck number 0.
pub fn one_deck_complete(piles: &[Vec<Card>]) -> bool {
    let mut seen = std::collections::HashSet::new();
    for c in piles.iter().flatten() {
        if c.deck != 0 || !seen.insert(c.key()) {
            return false;
        }
    }
    seen.len() == 52
}

/// Fisher-Yates shuffle of a fresh deck (or several).
pub fn shuffled(seed: u64, mut deck: Vec<Card>) -> Vec<Card> {
    let mut rng = crate::Rng::new(seed);
    for i in (1..deck.len()).rev() {
        let j = rng.below(i + 1);
        deck.swap(i, j);
    }
    deck
}

pub fn full_deck(face_up: bool) -> Vec<Card> {
    let mut deck = Vec::with_capacity(52);
    for suit in SUITS {
        for rank in 1..=13 {
            deck.push(Card::new(rank, suit, face_up));
        }
    }
    deck
}

// ---------------------------------------------------------------------------
// Klondike on the shared table
//
// Piles: 0 stock, 1 waste, 2-5 foundations (spades, hearts, diamonds, clubs), 6-12 columns.
// ---------------------------------------------------------------------------

const K_WASTE: usize = 1;
const K_FOUND: usize = 2;
const K_COLS: usize = 6;

fn k_dest(to: usize) -> Option<Dest> {
    match to {
        K_FOUND..=5 => Some(Dest::Foundation),
        K_COLS..=12 => Some(Dest::Tableau(to - K_COLS)),
        _ => None,
    }
}

fn k_gmove(g: &Klondike, m: KMove) -> GMove {
    let dest = |d: Dest, card: Option<&Card>| match d {
        Dest::Foundation => K_FOUND + card.map_or(0, |c| c.suit.index()),
        Dest::Tableau(c) => K_COLS + c,
    };
    match m {
        KMove::Draw => GMove::Stock,
        KMove::FromWaste(d) => GMove::Cards { from: K_WASTE, start: g.waste.len().saturating_sub(1), to: dest(d, g.waste.last()) },
        KMove::FromFoundation { suit, to } => {
            GMove::Cards { from: K_FOUND + suit, start: g.foundations[suit].len().saturating_sub(1), to: K_COLS + to }
        }
        KMove::FromColumn { col, start, to } => GMove::Cards { from: K_COLS + col, start, to: dest(to, g.tableau[col].get(start)) },
    }
}

/// Vegas is a level of its own because it limits the passes through the stock.
const K_LEVELS: &[(&str, &str)] = &[("draw1", "Draw 1"), ("draw3", "Draw 3"), ("vegas1", "Vegas 1"), ("vegas3", "Vegas 3")];

impl Patience for Klondike {
    fn variant(&self) -> Variant {
        Variant::Klondike
    }

    fn level(&self) -> &'static str {
        match (self.scoring, self.draw_count) {
            (Scoring::Standard, 3) => "draw3",
            (Scoring::Standard, _) => "draw1",
            (Scoring::Vegas, 3) => "vegas3",
            (Scoring::Vegas, _) => "vegas1",
        }
    }

    fn piles(&self) -> Vec<&[Card]> {
        let mut v: Vec<&[Card]> = vec![&self.stock, &self.waste];
        v.extend(self.foundations.iter().map(|f| f.as_slice()));
        v.extend(self.tableau.iter().map(|c| c.as_slice()));
        v
    }

    fn layout(&self) -> TableLayout {
        let col = |i: usize| 0.2 + 1.2 * i as f32;
        let mut spots = vec![
            Spot::new(col(0), 0.0, PileKind::Stock, Fan::Stack),
            Spot::new(col(1), 0.0, PileKind::Waste, Fan::Waste(self.draw_count)),
        ];
        for (i, suit) in SUITS.iter().enumerate() {
            spots.push(Spot::new(col(3 + i), 0.0, PileKind::Foundation, Fan::Stack).marker(Marker::Suit(*suit)));
        }
        for i in 0..7 {
            spots.push(Spot::new(col(i), 1.65, PileKind::Tableau, Fan::Down));
        }
        TableLayout { spots, width: 8.4, height: 7.28, info: Some([col(2), 0.0, 1.0, 1.4]) }
    }

    fn can_pick(&self, pile: usize, start: usize) -> bool {
        match pile {
            K_WASTE => start + 1 == self.waste.len(),
            K_FOUND..=5 => start + 1 == self.foundations[pile - K_FOUND].len(),
            K_COLS..=12 => self.tableau[pile - K_COLS].get(start).is_some_and(|c| c.face_up),
            _ => false,
        }
    }

    fn apply(&mut self, mv: GMove) -> Result<(), String> {
        match mv {
            GMove::Stock => self.draw(),
            GMove::Cards { from, start, to } => {
                if from == to {
                    return Err("That's the same pile.".into());
                }
                let dest = k_dest(to).ok_or("Cards can't go there.")?;
                match from {
                    K_WASTE => self.play(Source::Waste, dest),
                    K_FOUND..=5 => match dest {
                        Dest::Tableau(_) => self.play(Source::Foundation(from - K_FOUND), dest),
                        Dest::Foundation => Err("That card is already on a foundation.".into()),
                    },
                    K_COLS..=12 => self.move_run(from - K_COLS, start, dest),
                    _ => Err("Those cards can't be moved.".into()),
                }
            }
        }
    }

    fn legal_moves(&self) -> Vec<GMove> {
        Klondike::legal_moves(self).into_iter().map(|m| k_gmove(self, m)).collect()
    }

    fn hint(&self) -> Option<GMove> {
        Klondike::hint(self).map(|m| k_gmove(self, m))
    }

    fn is_won(&self) -> bool {
        Klondike::is_won(self)
    }

    fn moves(&self) -> u32 {
        self.moves
    }

    fn score(&self) -> Option<i32> {
        Some(self.score)
    }

    fn score_is_money(&self) -> bool {
        self.scoring == Scoring::Vegas
    }

    fn quick_targets(&self, pile: usize, start: usize) -> Vec<usize> {
        let piles = self.piles();
        let Some(card) = piles.get(pile).and_then(|p| p.get(start)) else { return Vec::new() };
        let mut out = Vec::new();
        if !(K_FOUND..K_COLS).contains(&pile) {
            out.push(K_FOUND + card.suit.index());
        }
        let whole_column = pile >= K_COLS && start == 0;
        for want_empty in [false, true] {
            for c in 0..7 {
                let to = K_COLS + c;
                let empty = self.tableau[c].is_empty();
                if to != pile && empty == want_empty && !(empty && whole_column) {
                    out.push(to);
                }
            }
        }
        out
    }

    fn foundation_target(&self, pile: usize, start: usize) -> Option<usize> {
        let piles = self.piles();
        let card = piles.get(pile)?.get(start)?;
        (!(K_FOUND..K_COLS).contains(&pile)).then_some(K_FOUND + card.suit.index())
    }

    fn auto_move(&self, safe_only: bool) -> Option<GMove> {
        let counts = [0, 1, 2, 3].map(|i| self.foundations[i].len());
        let ok = |c: &Card| self.fits_foundation(c) && (!safe_only || safe_for_foundation(c, counts));
        for col in 0..7 {
            if let Some(c) = self.tableau[col].last() {
                if c.face_up && ok(c) {
                    return Some(GMove::Cards { from: K_COLS + col, start: self.tableau[col].len() - 1, to: K_FOUND + c.suit.index() });
                }
            }
        }
        if let Some(c) = self.waste.last() {
            if ok(c) {
                return Some(GMove::Cards { from: K_WASTE, start: self.waste.len() - 1, to: K_FOUND + c.suit.index() });
            }
        }
        None
    }

    fn can_auto_finish(&self) -> bool {
        Klondike::can_auto_finish(self)
    }

    fn essentially_solved(&self) -> bool {
        // Every card in the columns is face up (the stock and waste may still hold cards).
        !self.is_won() && self.tableau.iter().flatten().all(|c| c.face_up)
    }

    fn can_recycle(&self) -> bool {
        Klondike::can_recycle(self)
    }

    fn status(&self) -> Option<String> {
        let limit = self.scoring.pass_limit(self.draw_count)?;
        Some(format!("Passes left {}", limit.saturating_sub(self.recycles + 1)))
    }

    fn solver_moves(&self) -> Vec<GMove> {
        // Skip moves that can't help, and try the most promising first.
        let mut ranked: Vec<(u8, GMove)> = Vec::new();
        for m in Klondike::legal_moves(self) {
            let rank = match m {
                KMove::FromColumn { to: Dest::Foundation, .. } => 0,
                KMove::FromWaste(Dest::Foundation) => 1,
                KMove::FromColumn { col, start, to: Dest::Tableau(to) } => {
                    let column = &self.tableau[col];
                    if start > 0 && !column[start - 1].face_up {
                        2 // turns a card over
                    } else if start > 0 && self.fits_foundation(&column[start - 1]) {
                        3
                    } else if start == 0 && !self.tableau[to].is_empty() {
                        4 // empties a column
                    } else {
                        continue;
                    }
                }
                KMove::FromWaste(Dest::Tableau(_)) => 5,
                KMove::FromFoundation { .. } => continue,
                KMove::Draw => 6,
            };
            ranked.push((rank, k_gmove(self, m)));
        }
        ranked.sort_by_key(|(r, _)| *r);
        ranked.into_iter().map(|(_, m)| m).collect()
    }

    fn save(&self) -> String {
        save_lines(
            &[
                ("draw", self.draw_count.to_string()),
                ("scoring", self.scoring.name().to_lowercase()),
                ("moves", self.moves.to_string()),
                ("score", self.score.to_string()),
                ("recycles", self.recycles.to_string()),
            ],
            &self.piles(),
        )
    }
}

fn load_klondike(s: &Saved) -> Option<Klondike> {
    if s.piles.len() != 13 || !one_deck_complete(&s.piles) {
        return None;
    }
    let draw = s.num::<usize>("draw").filter(|d| *d == 1 || *d == 3)?;
    let mut g = Klondike::empty(draw);
    g.scoring = if s.get("scoring")? == "vegas" { Scoring::Vegas } else { Scoring::Standard };
    g.moves = s.num("moves")?;
    g.score = s.num("score")?;
    g.recycles = s.num("recycles")?;
    g.stock = s.piles[0].clone();
    g.waste = s.piles[1].clone();
    for i in 0..4 {
        g.foundations[i] = s.piles[2 + i].clone();
    }
    for i in 0..7 {
        g.tableau[i] = s.piles[6 + i].clone();
    }
    Some(g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_survive_text() {
        for c in [Card::new(1, Suit::Spades, true), Card::new(10, Suit::Hearts, false), Card { rank: 12, suit: Suit::Clubs, face_up: true, deck: 5 }] {
            assert_eq!(decode_card(&encode_card(&c)), Some(c));
        }
        assert_eq!(decode_card("1S"), None);
        assert_eq!(decode_card("11H"), None);
        assert_eq!(decode_card("XQ"), None);
    }

    #[test]
    fn every_game_saves_and_loads() {
        let opts = Options { draw_count: 3, scoring: Scoring::Vegas, spider_suits: 2 };
        for v in Variant::ALL {
            let mut g = AnyGame::new(v, 77, &opts);
            // Make a few moves so the save isn't just a fresh deal.
            for _ in 0..5 {
                if let Some(m) = g.hint() {
                    g.apply(m).unwrap();
                }
            }
            let text = g.save_text();
            let back = AnyGame::load_text(&text).unwrap_or_else(|| panic!("{:?} didn't load", v));
            assert_eq!(back.save_text(), text, "{:?}", v);
        }
        assert!(AnyGame::load_text("variant=klondike\ndraw=1\n").is_none());
    }

    #[test]
    fn every_level_is_listed() {
        let mut seen = std::collections::HashSet::new();
        for v in Variant::ALL {
            for draw_count in [1, 3] {
                for scoring in [Scoring::Standard, Scoring::Vegas] {
                    for spider_suits in [1, 2, 4] {
                        let g = AnyGame::new(v, 1, &Options { draw_count, scoring, spider_suits });
                        assert!(v.levels().iter().any(|l| l.0 == g.level()), "{:?} {}", v, g.level());
                        seen.insert((v, g.level()));
                    }
                }
            }
        }
        assert_eq!(seen.len(), Variant::ALL.iter().map(|v| v.levels().len()).sum::<usize>());
    }

    #[test]
    fn undo_and_redo_survive_saving() {
        let texts = |games: &[AnyGame]| games.iter().map(|g| g.save_text()).collect::<Vec<_>>();
        for v in Variant::ALL {
            // Every position of a whole game, played by following the hints.
            for seed in 0..12 {
                let mut games = vec![AnyGame::new(v, seed, &Options::default())];
                while let Some(m) = games.last().unwrap().hint() {
                    let mut next = games.last().unwrap().clone();
                    next.apply(m).unwrap();
                    games.push(next);
                }
                let (undo, redo) = games.split_at(games.len() / 2);
                let head = format!("seed=5\n{}", games[0].save_text());
                let text = format!("{}{}", head, save_history(undo, redo));
                let (rest, undo_back, redo_back) = split_history(&text, v);
                assert_eq!(rest, head);
                assert_eq!(texts(&undo_back), texts(undo), "{:?} seed {}", v, seed);
                assert_eq!(texts(&redo_back), texts(redo), "{:?} seed {}", v, seed);
            }
        }
        let g = AnyGame::new(Variant::Klondike, 5, &Options::default());
        let head = g.save_text();
        let both = format!("{}{}", head, save_history(&[g.clone(), g.clone()], &[g.clone()]));
        let sizes = |text: &str, v: Variant| {
            let (rest, undo, redo) = split_history(text, v);
            assert_eq!(rest, head);
            (undo.len(), redo.len())
        };
        assert_eq!(sizes(&both, Variant::Klondike), (2, 1));
        assert_eq!(sizes(&both, Variant::FreeCell), (0, 0), "another game");
        assert_eq!(sizes(&head, Variant::Klondike), (0, 0), "a game saved by an earlier version");
        assert_eq!(sizes(&format!("{}{}", head, save_history(&[], &[g.clone()])), Variant::Klondike), (0, 1));
        // A damaged position empties its own list only.
        let first = both.find(UNDO).unwrap();
        let damaged = format!("{}{}", &both[..first], both[first..].replacen("draw=1", "draw=9", 1));
        assert_eq!(sizes(&damaged, Variant::Klondike), (0, 1));
    }

    #[test]
    fn layouts_match_piles() {
        for v in Variant::ALL {
            let g = AnyGame::new(v, 5, &Options::default());
            assert_eq!(g.layout().spots.len(), g.piles().len(), "{:?}", v);
        }
    }

    #[test]
    fn deal_numbers_never_change() {
        // People swap deal numbers between computers, phones and versions, so a number must
        // always deal the same cards. If this fails, fix the dealing, not the test.
        let deals = [
            (Variant::Klondike, 1, "7S JC QH AC 7H 3C 10H 9D QS AH", "6H 4C JS 3D 8D 5H 2S"),
            (Variant::FreeCell, 1, "KS KC JD 4H JH 2D 4S", "6D JC KD QS 4C QC"),
            (Variant::Spider, 1, "4S.1 3S 9S JS.1 2S.1 JS.5 5S.1 3S.5 QS.6 8S.4", "2S.4 2S.5 4S 6S.3 7S.4"),
            (Variant::Spider, 2, "4H.1 3S 9S JH.1 2H.1 JH.5 5H.1 3H.5 QS.6 8S.4", "2S.4 2H.5 4S 6H.3 7S.4"),
            (Variant::Spider, 4, "4H.1 3S 9S JH.1 2H.1 JH.5 5H.1 3H.5 QD.6 8S.4", "2S.4 2H.5 4S 6C.3 7S.4"),
            (Variant::Pyramid, 1, "7S JC QH AC 7H 3C 10H 9D QS AH", "2S"),
            (Variant::TriPeaks, 1, "7S JC QH AC 7H 3C 10H 9D QS AH", "2S"),
        ];
        for (v, spider_suits, first, last) in deals {
            let number = if v == Variant::FreeCell { 123_456_789 } else { 123_456_788 };
            let g = AnyGame::new(v, number, &Options { spider_suits, ..Options::default() });
            let piles: Vec<String> = g.piles().iter().filter(|p| !p.is_empty()).map(|p| encode_pile(p).replace('#', "")).collect();
            assert!(piles[0].starts_with(first), "{:?}: {}", v, piles[0]);
            assert_eq!(piles.last().unwrap(), last, "{:?}", v);
        }
        // An odd number, which up to version 0.8.1 dealt the same as the one before it.
        let odd = AnyGame::new(Variant::Klondike, 123_456_789, &Options::default());
        assert_eq!(encode_pile(odd.piles().last().unwrap()).replace('#', ""), "7C 9C QC KS 2C 5C 3D");
    }

    #[test]
    fn every_number_is_its_own_deal() {
        for v in Variant::ALL {
            let deals: std::collections::HashSet<String> = (0..2000).map(|n| AnyGame::new(v, n, &Options { spider_suits: 4, ..Options::default() }).save_text()).collect();
            assert_eq!(deals.len(), 2000, "{:?}", v);
        }
    }

    #[test]
    fn old_saved_games_get_their_own_number() {
        for v in Variant::ALL {
            let opts = Options { draw_count: 3, scoring: Scoring::Vegas, spider_suits: 2 };
            for number in [2026, 2027] {
                assert_eq!(AnyGame::new(v, number, &opts).deal_number(number), number, "{:?}", v);
            }
            if v != Variant::FreeCell {
                // Saved as #2027 by version 0.8.1, which dealt #2026's cards.
                assert_eq!(AnyGame::new(v, 2026, &opts).deal_number(2027), 2026, "{:?}", v);
            }
            // A game that doesn't match either number keeps the one it has.
            assert_eq!(AnyGame::new(v, 5000, &opts).deal_number(2027), 2027, "{:?}", v);
        }
    }

    #[test]
    fn legal_moves_apply_in_every_game() {
        for v in Variant::ALL {
            for seed in 0..15 {
                let g = AnyGame::new(v, seed, &Options { spider_suits: 4, ..Options::default() });
                for m in g.legal_moves() {
                    let mut copy = g.clone();
                    assert!(copy.apply(m).is_ok(), "{:?} seed {}: {:?}", v, seed, m);
                }
            }
        }
    }

    #[test]
    fn hints_always_progress() {
        for v in Variant::ALL {
            for seed in 0..12 {
                let mut g = AnyGame::new(v, seed, &Options::default());
                let mut steps = 0;
                while let Some(m) = g.hint() {
                    g.apply(m).unwrap_or_else(|e| panic!("{:?} seed {} hint {:?} failed: {}", v, seed, m, e));
                    steps += 1;
                    assert!(steps < 3000, "{:?} seed {} kept hinting", v, seed);
                }
                assert!(g.is_won() || g.is_stuck());
            }
        }
    }

    #[test]
    fn klondike_adapter_moves() {
        let mut k = Klondike::empty(1);
        k.waste = vec![Card::new(1, Suit::Hearts, true)];
        k.tableau[0] = vec![Card::new(13, Suit::Spades, true)];
        let mut g = AnyGame::Klondike(k);
        // A card dropped on any foundation goes to its own suit's foundation.
        g.apply(GMove::Cards { from: 1, start: 0, to: 2 }).unwrap();
        assert_eq!(g.piles()[2 + Suit::Hearts.index()].len(), 1);
        assert!(g.apply(GMove::Cards { from: 6, start: 0, to: 6 }).is_err());
        assert_eq!(g.foundation_target(6, 0), Some(2));
    }

    #[test]
    fn safe_moves() {
        // Spades 4, hearts 2, diamonds 3, clubs 3 on the foundations.
        let counts = [4, 2, 3, 3];
        // A red 4 is safe: both black foundations have reached 3.
        assert!(safe_for_foundation(&Card::new(4, Suit::Diamonds, true), counts));
        // A black 5 isn't: hearts are only at 2, so a red 4 may still need it.
        assert!(!safe_for_foundation(&Card::new(5, Suit::Spades, true), counts));
        assert!(safe_for_foundation(&Card::new(2, Suit::Clubs, true), counts));
    }
}
