//! A solver that checks whether a deal can be won, used for "winnable deals only"
//! and the daily challenge.
//!
//! It searches depth-first, trying the most promising moves first, sends cards to the
//! foundations automatically when that's safe, and remembers positions it has already
//! seen. It stops after a set amount of work: "not found" means it gave up, not
//! that the deal is impossible.

use crate::games::{AnyGame, Options, Variant};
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
    let mut stack: Vec<(AnyGame, Vec<crate::games::GMove>)> = vec![(start, moves)];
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
    steps: Vec<(u64, crate::games::GMove)>,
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
        let mut stack: Vec<(AnyGame, Vec<crate::games::GMove>, Option<crate::games::GMove>)> = vec![(start, moves, None)];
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
    pub fn next(&self, game: &AnyGame) -> Option<crate::games::GMove> {
        let applies = |m: crate::games::GMove| game.clone().apply(m).is_ok();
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

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }
}

/// The first move of a winning line the solver finds.
pub fn best_move(game: &AnyGame, budget: usize) -> Option<crate::games::GMove> {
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

    #[test]
    fn daily_is_stable() {
        // The cards of these days in version 0.8.1. Its numbers for them were 39566570,
        // 856102986 and 485891791; an odd one is now the even number before it.
        assert_eq!(daily_seed(20261211), 39_566_570);
        assert_eq!(daily_seed(20261226), 856_102_986);
        assert_eq!(daily_seed(20271231), 485_891_790);
    }
}
