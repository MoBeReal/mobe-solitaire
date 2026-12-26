//! A solver that checks whether a deal can be won, used for "winnable deals only"
//! and the daily challenge.
//!
//! It searches depth-first, trying the most promising moves first, sends cards to the
//! foundations automatically when that's safe, and remembers positions it has already
//! seen. It stops after a set amount of work: "not found" means it gave up, not
//! that the deal is impossible.

use crate::games::{AnyGame, GMove, Options, PileKind, Variant};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Winnable,
    NotFound,
}

/// Positions to examine before giving up.
pub const DEFAULT_BUDGET: usize = 120_000;

pub fn solve(game: &AnyGame, budget: usize) -> Verdict {
    let mut seen: HashSet<u64> = HashSet::new();
    let mut start = game.clone();
    start.auto_all(true);
    if start.is_won() {
        return Verdict::Winnable;
    }
    // Each level holds a position and the moves still to try from it (best last, for pop()).
    let mut moves = start.solver_moves();
    moves.reverse();
    let mut stack: Vec<(AnyGame, Vec<GMove>)> = vec![(start, moves)];
    seen.insert(stack[0].0.position_key());
    let mut work = 0;
    while let Some((pos, todo)) = stack.last_mut() {
        let Some(m) = todo.pop() else {
            stack.pop();
            continue;
        };
        let mut next = pos.clone();
        if next.apply(m).is_err() {
            continue;
        }
        next.auto_all(true);
        if next.is_won() {
            return Verdict::Winnable;
        }
        if !seen.insert(next.position_key()) {
            continue;
        }
        work += 1;
        if work >= budget {
            return Verdict::NotFound;
        }
        let mut moves = next.solver_moves();
        moves.reverse();
        stack.push((next, moves));
    }
    Verdict::NotFound
}

/// The exact layout of a game: every card in every pile, face up or down. Unlike
/// `position_key`, two layouts with the same columns in a different order differ here,
/// which matters because a planned move names its piles by number.
pub fn layout_key(game: &AnyGame) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for pile in game.piles() {
        pile.len().hash(&mut h);
        for c in pile {
            (c.key(), c.face_up).hash(&mut h);
        }
    }
    h.finish()
}

/// A much deeper search, for settling hard positions in the background: up to about
/// ten seconds' work on one core.
pub const DEEP_BUDGET: usize = 2_000_000;

/// How a search for a winning line ended.
pub enum Search {
    Win(Plan),
    /// Every move the solver considers was tried without finding a win. The solver skips
    /// moves that almost never help, so this means "almost certainly lost", not a proof.
    NoWin,
    /// The search was too big to finish within its budget.
    GaveUp,
}

/// A whole winning line found by the solver. Following one fixed line is what makes
/// hints reliable: searching afresh after every move can find a different line each
/// time and wander forever without finishing.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Each step: the layout it starts from, and the move to make there.
    steps: Vec<(u64, GMove)>,
}

impl Plan {
    /// Search for a winning line from this exact position. The solver lets safe cards go
    /// to the foundations after each move, so every step after the first starts from such
    /// a tidied-up layout.
    pub fn find(game: &AnyGame, budget: usize) -> Option<Plan> {
        match Plan::search(game, budget) {
            Search::Win(plan) => Some(plan),
            _ => None,
        }
    }

    /// Like `find`, but also says why no plan came back: the search ran out of moves to
    /// try, or gave up at the budget.
    pub fn search(game: &AnyGame, budget: usize) -> Search {
        Plan::search_until(game, budget, &AtomicBool::new(false))
    }

    /// `search`, stopping early (as if over budget) once `stop` is set, so a search that
    /// is no longer needed doesn't keep the computer busy.
    pub fn search_until(game: &AnyGame, budget: usize, stop: &AtomicBool) -> Search {
        let mut seen: HashSet<u64> = HashSet::new();
        let start = game.clone();
        let mut moves = start.solver_moves();
        moves.reverse();
        seen.insert(start.position_key());
        // (position, moves left to try, the move that led here)
        let mut stack: Vec<(AnyGame, Vec<GMove>, Option<GMove>)> = vec![(start, moves, None)];
        let mut work = 0;
        while let Some((pos, todo, _)) = stack.last_mut() {
            let Some(m) = todo.pop() else {
                stack.pop();
                continue;
            };
            let mut next = pos.clone();
            if next.apply(m).is_err() {
                continue;
            }
            next.auto_all(true);
            if next.is_won() {
                // The stack is the path from the start: each level's move leads to the next.
                let mut steps = Vec::with_capacity(stack.len());
                for i in 0..stack.len() {
                    let step = if i + 1 < stack.len() { stack[i + 1].2.unwrap() } else { m };
                    steps.push((layout_key(&stack[i].0), step));
                }
                return Search::Win(Plan { steps });
            }
            if !seen.insert(next.position_key()) {
                continue;
            }
            work += 1;
            if work >= budget || (work % 4096 == 0 && stop.load(Ordering::Relaxed)) {
                return Search::GaveUp;
            }
            let mut moves = next.solver_moves();
            moves.reverse();
            stack.push((next, moves, Some(m)));
        }
        Search::NoWin
    }

    /// The planned move for this position, if the game is still on the plan. A player who
    /// has turned automatic moves off may simply not have sent the safe cards up yet: then
    /// the next safe foundation move is the hint, since it leads back onto the plan.
    pub fn next(&self, game: &AnyGame) -> Option<GMove> {
        let applies = |m: GMove| game.clone().apply(m).is_ok();
        // A line can pass through the same layout twice (in Klondike, going through the
        // whole stock and turning it over puts every card back where it was): carry on
        // from the furthest point, or the game would go round again.
        let key = layout_key(game);
        if let Some(&(_, m)) = self.steps.iter().rev().find(|(k, _)| *k == key) {
            return applies(m).then_some(m);
        }
        let m = game.auto_move(true)?;
        let mut tidied = game.clone();
        tidied.auto_all(true);
        let key = layout_key(&tidied);
        (applies(m) && (tidied.is_won() || self.steps.iter().any(|(k, _)| *k == key))).then_some(m)
    }

    /// The moves of the line, each to be followed by the safe foundation moves.
    pub fn moves(&self) -> Vec<GMove> {
        self.steps.iter().map(|&(_, m)| m).collect()
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// The moves of a win from `start`, each followed by the safe foundation moves
/// (`auto_all(true)`). Tries to be short: the line the search finds first wanders, since
/// it takes the first win it meets.
///
/// A beam search: positions are grouped by how many moves they took, and only the most
/// promising `width` of each group are carried on. `limit` is the length to beat.
pub fn short_win(start: &AnyGame, limit: usize, width: usize, stop: &AtomicBool) -> Option<Vec<GMove>> {
    let waste = start.layout().spots.iter().position(|s| s.kind == PileKind::Waste);
    // Every position reached, as the one before it and the moves between them.
    let mut trail: Vec<(usize, Vec<GMove>)> = vec![(0, Vec::new())];
    let mut groups: Vec<Vec<(usize, u64, usize, AnyGame)>> = (0..limit).map(|_| Vec::new()).collect();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut best: Option<(usize, usize)> = None; // length, place in the trail
    if limit == 0 {
        return None;
    }
    groups[0].push((0, start.position_key(), 0, start.clone()));
    for used in 0..limit {
        if best.is_some_and(|(len, _)| len <= used + 1) {
            break;
        }
        let mut group = std::mem::take(&mut groups[used]);
        // The key settles ties, so the same position always gives the same line.
        group.sort_by_key(|(left, key, _, _)| (*left, *key));
        let mut kept = 0;
        for (_, key, from, pos) in group {
            if kept == width || stop.load(Ordering::Relaxed) {
                break;
            }
            if !seen.insert(key) {
                continue;
            }
            kept += 1;
            // Turning up stock cards only matters for the waste card it ends on, so the
            // draws and the move that uses the waste count as one step of the search.
            let mut drawn = pos;
            let mut draws = 0;
            let mut turned: HashSet<u64> = HashSet::new();
            loop {
                for m in drawn.solver_moves() {
                    let GMove::Cards { from: a, to: z, .. } = m else { continue };
                    if draws > 0 && waste != Some(a) && waste != Some(z) {
                        continue;
                    }
                    let len = used + draws + 1;
                    if len >= best.map_or(limit, |(l, _)| l) {
                        continue;
                    }
                    let mut next = drawn.clone();
                    if next.apply(m).is_err() {
                        continue;
                    }
                    next.auto_all(true);
                    let won = next.is_won();
                    let key = next.position_key();
                    if !won && seen.contains(&key) {
                        continue;
                    }
                    let mut moves = vec![GMove::Stock; draws];
                    moves.push(m);
                    trail.push((from, moves));
                    let place = trail.len() - 1;
                    if won {
                        best = Some((len, place));
                    } else {
                        groups[len].push((work_left(&next), key, place, next));
                    }
                }
                if !turned.insert(drawn.position_key()) || drawn.apply(GMove::Stock).is_err() {
                    break;
                }
                draws += 1;
                // A safe card turned up goes straight to its foundation, as it will in play.
                if drawn.auto_all(true) > 0 {
                    let len = used + draws;
                    if len < best.map_or(limit, |(l, _)| l) {
                        trail.push((from, vec![GMove::Stock; draws]));
                        let place = trail.len() - 1;
                        if drawn.is_won() {
                            best = Some((len, place));
                        } else {
                            groups[len].push((work_left(&drawn), drawn.position_key(), place, drawn));
                        }
                    }
                    break;
                }
            }
        }
    }
    let (_, mut place) = best?;
    let mut parts = Vec::new();
    while place != 0 {
        let (before, moves) = &trail[place];
        parts.push(moves.clone());
        place = *before;
    }
    parts.reverse();
    Some(parts.concat())
}

/// Roughly how much is left to do: cards to clear, cards to turn over, and cards in the
/// way of a lower one in their column.
fn work_left(game: &AnyGame) -> usize {
    let columns: usize = game
        .layout()
        .spots
        .iter()
        .zip(game.piles())
        .filter(|(s, _)| s.kind == PileKind::Tableau)
        .map(|(_, pile)| {
            let mut lowest = u8::MAX;
            let mut n = 0;
            for c in pile {
                n += (c.rank > lowest) as usize + 2 * !c.face_up as usize;
                lowest = lowest.min(c.rank);
            }
            n
        })
        .sum();
    2 * game.cards_left() + columns
}

/// The last position a game could still be won from, and how.
pub struct Slip {
    /// Its place in the list of positions.
    pub at: usize,
    /// The very next position has no win, so the move between them lost the game.
    /// Otherwise the solver couldn't settle the positions just after this one.
    pub exact: bool,
    /// A winning line from there, each move followed by the safe foundation moves.
    pub solution: Vec<GMove>,
}

/// What looking back through a game found.
pub enum LookBack {
    Slipped(Slip),
    /// The last position can still be won.
    StillWinnable,
    /// No win was found from any position, not even the first.
    NeverWinnable,
    /// The positions were too complex to settle, or the search was stopped.
    CantTell,
}

/// Searches that may run to the full deep budget without an answer before `look_back`
/// makes do with what it has.
const DEEP_TRIES: usize = 3;

/// Find where a win slipped away. `line` holds every position of the game so far, oldest
/// first, ending with the current one. `known` holds what earlier searches found for each:
/// Some(true) for a win, Some(false) for none.
///
/// A lost game stays lost, so this halves the stretch between the last win and the first
/// loss until they meet, with quick searches first. A position too complex to settle can't
/// say which half to look in, so it counts first as not lost, to find the first loss, and
/// then as not won, to find the last win. `width` is for `short_win`.
pub fn look_back(line: &[AnyGame], known: &[Option<bool>], deep: usize, width: usize, stop: &AtomicBool) -> LookBack {
    let Some(last) = line.len().checked_sub(1) else { return LookBack::CantTell };
    if line[last].is_won() {
        return LookBack::StillWinnable;
    }
    let mut known = known.to_vec();
    let mut plan: Option<(usize, Plan)> = None;
    let mut tries = 0;
    for budget in [DEFAULT_BUDGET, deep] {
        let mut unsettled = vec![false; line.len()];
        for seeking_loss in [true, false] {
            // The answer lies from `from` up to, but not including, `to`.
            let win = known.iter().rposition(|k| *k == Some(true));
            let mut from = win.map_or(0, |w| w + 1);
            let mut to = (from..=last).find(|&i| known[i] == Some(false)).unwrap_or(line.len());
            while from < to {
                // The current position first: it's the quickest to settle.
                let i = if to > last { last } else { (from + to) / 2 };
                if known[i].is_none() && !unsettled[i] && tries < DEEP_TRIES {
                    match Plan::search_until(&line[i], budget, stop) {
                        Search::Win(p) => {
                            known[i] = Some(true);
                            plan = Some((i, p));
                        }
                        Search::NoWin => known[i] = Some(false),
                        Search::GaveUp => {
                            unsettled[i] = true;
                            tries += (budget > DEFAULT_BUDGET) as usize;
                        }
                    }
                    if stop.load(Ordering::Relaxed) {
                        return LookBack::CantTell;
                    }
                }
                if known[i].map_or(seeking_loss, |won| won) {
                    from = i + 1;
                } else {
                    to = i;
                }
            }
        }
    }
    let Some(at) = known.iter().rposition(|k| *k == Some(true)) else {
        return if known[0] == Some(false) { LookBack::NeverWinnable } else { LookBack::CantTell };
    };
    if at == last {
        return LookBack::StillWinnable;
    }
    // A win known from before comes without its line.
    let plan = plan.filter(|(i, _)| *i == at).map(|(_, p)| p).or_else(|| match Plan::search_until(&line[at], DEEP_BUDGET, stop) {
        Search::Win(p) => Some(p),
        _ => None,
    });
    let Some(plan) = plan else { return LookBack::CantTell };
    let solution = short_win(&line[at], plan.len(), width, stop).unwrap_or_else(|| plan.moves());
    LookBack::Slipped(Slip { at, exact: known[at + 1] == Some(false), solution })
}

/// The move that leads from one position to the next, by itself or with the safe
/// foundation moves after it. None if it was several moves at once (Auto).
pub fn move_between(before: &AnyGame, after: &AnyGame) -> Option<GMove> {
    let key = layout_key(after);
    before.legal_moves().into_iter().find(|&m| {
        let mut g = before.clone();
        g.apply(m).is_ok() && (layout_key(&g) == key || (g.auto_all(true) > 0 && layout_key(&g) == key))
    })
}

/// The first move of a winning line the solver finds.
pub fn best_move(game: &AnyGame, budget: usize) -> Option<GMove> {
    Plan::find(game, budget).map(|p| p.steps[0].1)
}

/// Starting from `first_seed`, find a deal the solver can win. Returns the seed, or None
/// if none of the `tries` deals could be shown winnable.
pub fn find_winnable(variant: Variant, opts: &Options, first_seed: u64, tries: u64, budget: usize) -> Option<u64> {
    (0..tries).map(|k| first_seed.wrapping_add(k * 7919) % 1_000_000_000).find(|&seed| solve(&AnyGame::new(variant, seed, opts), budget) == Verdict::Winnable)
}

/// The daily challenge's game number for a date like 20261211: the first winnable
/// Klondike (draw 1) deal from a number based on the date, so it's the same everywhere.
pub fn daily_seed(date: u32) -> u64 {
    let base = (date as u64).wrapping_mul(2_654_435_761) % 1_000_000_000;
    let opts = Options::default();
    // Up to version 0.8.1, an odd number dealt the same cards as the even one before it.
    // Looking only at even numbers keeps every day's cards the same in all versions.
    let mut numbers = (0..40).map(|k| (base + k * 7919) % 1_000_000_000 & !1);
    numbers.find(|&seed| solve(&AnyGame::new(Variant::Klondike, seed, &opts), DEFAULT_BUDGET) == Verdict::Winnable).unwrap_or(base & !1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Card, Game, SUITS};

    #[test]
    fn solves_a_simple_endgame() {
        let mut g = Game::empty(1);
        for (i, suit) in SUITS.iter().enumerate() {
            g.tableau[i] = (1..=13).rev().map(|r| Card::new(r, *suit, true)).collect();
        }
        assert_eq!(solve(&AnyGame::Klondike(g), 1000), Verdict::Winnable);
    }

    #[test]
    fn finds_winnable_deals_in_each_game() {
        let opts = Options::default();
        for v in [Variant::Klondike, Variant::FreeCell, Variant::Pyramid, Variant::TriPeaks] {
            let seed = find_winnable(v, &opts, 1000, 60, DEFAULT_BUDGET);
            assert!(seed.is_some(), "no winnable {:?} deal found", v);
        }
    }

    #[test]
    fn a_found_deal_really_is_winnable_by_replaying() {
        // FreeCell #1 is a well-known winnable deal.
        assert_eq!(solve(&AnyGame::new(Variant::FreeCell, 1, &Options::default()), DEFAULT_BUDGET), Verdict::Winnable);
    }

    #[test]
    fn best_move_keeps_the_game_winnable() {
        let g = AnyGame::new(Variant::FreeCell, 1, &Options::default());
        let m = best_move(&g, DEFAULT_BUDGET).expect("a move toward the win");
        let mut after = g.clone();
        after.apply(m).unwrap();
        assert_eq!(solve(&after, DEFAULT_BUDGET), Verdict::Winnable);
    }

    #[test]
    fn following_a_plan_wins() {
        // Play hint after hint, re-planning only when off the plan, as the app does.
        let opts = Options::default();
        for (v, seed) in [(Variant::FreeCell, 1), (Variant::Klondike, 2000), (Variant::Pyramid, 3000), (Variant::TriPeaks, 1000)] {
            let mut g = AnyGame::new(v, seed, &opts);
            let mut plan = Plan::find(&g, DEFAULT_BUDGET).expect("a winning line");
            let mut searches = 1;
            for _ in 0..1000 {
                if g.is_won() {
                    break;
                }
                let m = match plan.next(&g) {
                    Some(m) => m,
                    None => {
                        searches += 1;
                        plan = Plan::find(&g, DEFAULT_BUDGET).expect("still winnable");
                        plan.next(&g).expect("a fresh plan fits")
                    }
                };
                g.apply(m).unwrap();
            }
            assert!(g.is_won(), "{:?} #{} not won by following the plan", v, seed);
            assert_eq!(searches, 1, "{:?} #{} went off its own plan", v, seed);
        }
    }

    #[test]
    fn following_a_plan_with_auto_moves_wins() {
        // As the app plays with automatic moves on (and as Finish plays): every move of
        // the line, then the safe moves, without ever needing a new plan.
        for (v, seed) in [(Variant::Klondike, 2000), (Variant::Klondike, 1), (Variant::Klondike, 3), (Variant::FreeCell, 1)] {
            let mut g = AnyGame::new(v, seed, &Options::default());
            let plan = Plan::find(&g, DEFAULT_BUDGET).expect("a winning line");
            for _ in 0..1000 {
                if g.is_won() {
                    break;
                }
                let m = plan.next(&g).unwrap_or_else(|| panic!("{v:?} #{seed} went off its own plan"));
                g.apply(m).unwrap();
                g.auto_all(true);
            }
            assert!(g.is_won(), "{v:?} #{seed} not won");
        }
    }

    #[test]
    fn plan_waits_for_safe_moves_when_auto_is_on() {
        // With automatic moves on, the app tidies up after each move just like the solver.
        let mut g = AnyGame::new(Variant::FreeCell, 1, &Options::default());
        let plan = Plan::find(&g, DEFAULT_BUDGET).unwrap();
        for _ in 0..plan.len() {
            let m = plan.next(&g).expect("still on the plan");
            g.apply(m).unwrap();
            g.auto_all(true);
        }
        assert!(g.is_won());
    }

    /// Play moves the way the solution is shown: each one, then the safe foundation moves.
    fn play_out(start: &AnyGame, moves: &[GMove]) -> AnyGame {
        let mut g = start.clone();
        for &m in moves {
            g.apply(m).unwrap();
            g.auto_all(true);
        }
        g
    }

    #[test]
    fn short_wins_win_and_are_shorter() {
        let never = AtomicBool::new(false);
        let draw3 = Options { draw_count: 3, scoring: crate::Scoring::Vegas, ..Options::default() };
        for (v, seed, opts) in [
            (Variant::Klondike, 0, Options::default()),
            (Variant::Klondike, 0, draw3),
            (Variant::FreeCell, 8, Options::default()),
            (Variant::TriPeaks, 6, Options::default()),
        ] {
            let g = AnyGame::new(v, seed, &opts);
            let first = Plan::find(&g, DEFAULT_BUDGET).expect("a winning line").moves();
            assert!(play_out(&g, &first).is_won());
            let short = short_win(&g, first.len(), 100, &never).expect("a shorter line");
            assert!(short.len() < first.len(), "{v:?} #{seed}");
            assert!(play_out(&g, &short).is_won(), "{v:?} #{seed}");
        }
    }

    /// Play hint after hint without looking ahead, keeping every position.
    fn careless_game(v: Variant, seed: u64) -> Vec<AnyGame> {
        let mut line = vec![AnyGame::new(v, seed, &Options::default())];
        while let Some(m) = line.last().unwrap().hint() {
            let mut next = line.last().unwrap().clone();
            next.apply(m).unwrap();
            line.push(next);
        }
        line
    }

    #[test]
    fn look_back_finds_the_losing_move() {
        let never = AtomicBool::new(false);
        for (v, seed) in [
            (Variant::Klondike, 2),
            (Variant::Klondike, 4),
            (Variant::FreeCell, 10),
            (Variant::FreeCell, 32),
            (Variant::Pyramid, 102),
            (Variant::Pyramid, 110),
            (Variant::TriPeaks, 10),
            (Variant::TriPeaks, 22),
        ] {
            let line = careless_game(v, seed);
            assert!(!line.last().unwrap().is_won());
            let found = look_back(&line, &vec![None; line.len()], DEFAULT_BUDGET, 30, &never);
            let LookBack::Slipped(slip) = found else { panic!("{v:?} #{seed}: nothing found") };
            assert!(play_out(&line[slip.at], &slip.solution).is_won(), "{v:?} #{seed}");
            assert!(slip.exact, "{v:?} #{seed}");
            assert!(matches!(Plan::search(&line[slip.at + 1], DEFAULT_BUDGET), Search::NoWin), "{v:?} #{seed}");
            let m = move_between(&line[slip.at], &line[slip.at + 1]).expect("the move that was made");
            let mut after = line[slip.at].clone();
            after.apply(m).unwrap();
            assert_eq!(layout_key(&after), layout_key(&line[slip.at + 1]));
        }
    }

    #[test]
    fn look_back_knows_when_nothing_slipped() {
        let never = AtomicBool::new(false);
        // Only the first card drawn, from a deal that can be won.
        let start = AnyGame::new(Variant::Klondike, 2000, &Options::default());
        let mut next = start.clone();
        next.apply(GMove::Stock).unwrap();
        assert!(matches!(look_back(&[start, next], &[None, None], DEFAULT_BUDGET, 30, &never), LookBack::StillWinnable));
        // Two kings in each other's way: lost from the start.
        let mut g = Game::empty(1);
        g.tableau[0] = vec![Card::new(1, SUITS[0], false), Card::new(13, SUITS[1], true)];
        g.tableau[1] = vec![Card::new(2, SUITS[0], true), Card::new(13, SUITS[2], true)];
        for c in 2..7 {
            g.tableau[c] = vec![Card::new(13, SUITS[c % 4], true)];
        }
        let lost = AnyGame::Klondike(g);
        assert!(matches!(look_back(&[lost.clone(), lost], &[None, None], DEFAULT_BUDGET, 30, &never), LookBack::NeverWinnable));
    }

    #[test]
    fn daily_is_stable() {
        // The cards of these days in version 0.8.1. Its numbers for them were 39566570,
        // 856102986 and 485891791; an odd one is now the even number before it.
        assert_eq!(daily_seed(20261211), 39_566_570);
        assert_eq!(daily_seed(20261226), 856_102_986);
        assert_eq!(daily_seed(20271231), 485_891_790);
    }
}
