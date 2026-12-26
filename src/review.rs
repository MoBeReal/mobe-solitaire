//! Looking back at a lost game: finding the move that lost the win, showing that moment
//! on the table, and playing a winning line from there. The player's own game waits
//! untouched meanwhile, and nothing shown here counts in the statistics.

use crate::board::{Area, Board, Shape};
use crate::draw::*;
use crate::effects::Fx;
use crate::phone::{self, wording};
use crate::settings::Animations;
use crate::sound::Sfx;
use crate::{App, Order, Outlook, Panel};
use macroquad::prelude::*;
use solitaire::games::{AnyGame, GMove};
use solitaire::solver::{self, LookBack};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

/// The move that lost the win.
const LOST_MOVE: Color = Color { r: 1.00, g: 0.42, b: 0.20, a: 1.0 };
/// Seconds before each step of the solution, to see what is about to move.
const STEP_TIME: f64 = 0.85;
/// Turning up a stock card needs less thought.
const DRAW_TIME: f64 = 0.35;

/// A look back through the game, running in the background.
pub struct Search {
    /// The exact layout it started from: it's dropped once the game moves on.
    layout: u64,
    /// The place in the history of the first position searched.
    first: usize,
    rx: mpsc::Receiver<LookBack>,
    stop: Arc<AtomicBool>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The moment on show. `App::game` holds what is on the table, and the player's own game
/// waits here.
pub struct Review {
    game: AnyGame,
    /// The place in the history of the last position that could be won.
    at: usize,
    /// The next move certainly lost it (or else the solver can't tell exactly when).
    exact: bool,
    /// The player's move from there.
    played: Option<GMove>,
    solution: Vec<GMove>,
    /// How many steps of the solution have been played.
    step: usize,
    playing: bool,
    next_at: f64,
    /// When the review began: the clock stands still from here.
    pub since: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Choice {
    /// Play the solution, or pause it.
    Play,
    /// Leave the review and carry on from the position where the win was still there.
    TryIt,
    Back,
}

impl App {
    /// Whether to offer a look back: the game seems lost, and there are moves to look through.
    pub fn offers_look_back(&self) -> bool {
        let lost = match self.outlook() {
            Some(o) => o == Outlook::NoWin && (self.settings.show_winnable || self.stuck),
            None => self.stuck,
        };
        lost && !self.never_winnable && self.look_back.is_none() && self.review.is_none() && self.game.variant().has_solver() && !self.history.is_empty()
    }

    /// Start looking for the move that lost the win.
    pub fn start_look_back(&mut self) {
        self.panel = Panel::None;
        if self.look_back.is_some() || self.review.is_some() || self.game.is_won() {
            return;
        }
        if !self.game.variant().has_solver() {
            self.say(format!("{} is too large to look back through.", self.game.variant().name()));
            return;
        }
        if self.history.is_empty() {
            self.say("There are no moves to look back through yet.");
            return;
        }
        if self.outlook() == Some(Outlook::Winnable) {
            self.say_still_winnable();
            return;
        }
        // Restarting keeps the moves before it for Undo, but they belong to another try.
        let first = self.history.iter().rposition(|g| g.moves() == 0).unwrap_or(0);
        let line: Vec<AnyGame> = self.history[first..].iter().chain([&self.game]).cloned().collect();
        let known: Vec<Option<bool>> = line
            .iter()
            .map(|g| match self.outlooks.get(&solver::layout_key(g)) {
                Some(Outlook::Winnable) => Some(true),
                Some(Outlook::NoWin) => Some(false),
                _ => None,
            })
            .collect();
        // A phone runs on a battery, and is slower.
        let (deep, width) = if phone::is_phone() { (solver::DEEP_BUDGET / 8, 100) } else { (solver::DEEP_BUDGET / 2, 300) };
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::spawn(move || {
            let _ = tx.send(solver::look_back(&line, &known, deep, width, &stopped));
        });
        self.look_back = Some(Search { layout: solver::layout_key(&self.game), first, rx, stop });
        self.message.clear();
    }

    fn say_still_winnable(&mut self) {
        self.say("You can still win from here. Hint shows the next step.");
    }

    /// Collect a finished look back, once nothing else is going on.
    pub fn check_look_back(&mut self, b: &Board) {
        let Some(search) = &self.look_back else { return };
        if search.layout != solver::layout_key(&self.game) {
            self.look_back = None;
            return;
        }
        if self.panel != Panel::None || self.paused_at.is_some() || self.drag.is_some() || self.finishing {
            return;
        }
        let Ok(found) = search.rx.try_recv() else { return };
        let first = search.first;
        self.look_back = None;
        match found {
            LookBack::Slipped(slip) => {
                let at = first + slip.at;
                let after = self.history.get(at + 1).unwrap_or(&self.game);
                let played = solver::move_between(&self.history[at], after).filter(|m| slip.solution.first() != Some(m));
                // Seeing the solution is as good as a hint.
                self.hinted = true;
                self.save_current();
                let before = self.visual_placements(b);
                let shown = self.history[at].clone();
                self.review = Some(Review {
                    game: std::mem::replace(&mut self.game, shown),
                    at,
                    exact: slip.exact,
                    played,
                    solution: slip.solution,
                    step: 0,
                    playing: false,
                    next_at: 0.0,
                    since: get_time(),
                });
                self.hint = None;
                self.hint_waiting = false;
                self.undo_alert = None;
                self.losing_check = None;
                self.selected = None;
                self.focus = None;
                self.keyboard = false;
                self.message.clear();
                self.sfx(Sfx::Hint, 0.9);
                self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
            }
            LookBack::StillWinnable => self.say_still_winnable(),
            LookBack::NeverWinnable if self.history[first].moves() == 0 => {
                self.never_winnable = true;
                self.say("No win found even from the first move, so it wasn't your play.");
            }
            LookBack::NeverWinnable => self.say("No win found from any position Undo can reach."),
            LookBack::CantTell => self.say("Can't tell: these positions are too complex to settle."),
        }
    }

    /// Leave the review, and put the player's own game back on the table.
    pub fn end_review(&mut self, b: &Board) {
        let before = self.visual_placements(b);
        let Some(review) = self.review.take() else { return };
        self.game = review.game;
        self.paused_total += get_time() - review.since;
        self.last_input = get_time();
        self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
    }

    pub fn review_choice(&mut self, b: &Board, choice: Choice) {
        let Some(review) = &mut self.review else { return };
        match choice {
            Choice::Play if review.step == review.solution.len() => {
                // Again, from the beginning.
                review.step = 0;
                review.playing = true;
                review.next_at = get_time() + STEP_TIME;
                let start = self.history[review.at].clone();
                let before = self.visual_placements(b);
                self.game = start;
                self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
            }
            Choice::Play => {
                review.playing = !review.playing;
                review.next_at = get_time() + STEP_TIME * 0.5;
            }
            Choice::TryIt => {
                let at = review.at;
                let before = self.visual_placements(b);
                self.end_review(b);
                // The same as pressing Undo that many times, so Redo leads back.
                while self.history.len() > at {
                    let previous = self.history.pop().unwrap();
                    self.redo.push(std::mem::replace(&mut self.game, previous));
                }
                self.after_change();
                self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
                self.say("Over to you: the win is still there. Redo brings your moves back.");
            }
            Choice::Back => self.end_review(b),
        }
    }

    /// While the solution plays: its next step, when it's time.
    pub fn step_review(&mut self, b: &Board) {
        let now = get_time();
        let Some(review) = &mut self.review else { return };
        if !review.playing || now < review.next_at || self.panel != Panel::None {
            return;
        }
        let Some(&m) = review.solution.get(review.step) else { return };
        review.step += 1;
        // Minimal animations are for less movement, not for a faster solution.
        let pace = if self.settings.animations == Animations::Fast { 0.6 } else { 1.0 };
        review.next_at = now + pace * if review.solution.get(review.step) == Some(&GMove::Stock) { DRAW_TIME } else { STEP_TIME };
        review.playing = review.step < review.solution.len();
        let before = self.visual_placements(b);
        if self.game.apply(m).is_err() {
            self.end_review(b); // can't happen: the solver made these very moves
            return;
        }
        self.game.auto_all(true);
        if m == GMove::Stock {
            self.sfx(Sfx::Draw, 0.7);
        }
        self.start_anims(&before, b, Order::Normal, 0.0, Fx::Full);
    }

    /// Outline the moves being talked about: at the start, the one that lost the win and
    /// one that keeps it; while the solution plays, the next step.
    pub fn draw_review_moves(&self, b: &Board, now: f64) {
        let Some(review) = &self.review else { return };
        if self.anims.iter().any(|a| !a.done(now)) {
            return;
        }
        let pulse = 0.75 + 0.25 * ((now - review.since) as f32 * 4.0).sin();
        if let Some(&next) = review.solution.get(review.step) {
            let (from, to) = self.move_areas(b, next);
            outline(b, &from, with_alpha(HIGHLIGHT, pulse));
            if let Some(to) = to {
                outline(b, &to, with_alpha(HINT_TARGET, pulse));
            }
        }
        if let Some(played) = review.played.filter(|_| review.step == 0 && !review.playing) {
            // A little larger, to stay visible around a card both moves use.
            let (from, to) = self.move_areas(b, played);
            let grow = 5.0 * b.ui;
            for a in [Some(from), to].into_iter().flatten() {
                outline(b, &Area { x: a.x - grow, y: a.y - grow, w: a.w + 2.0 * grow, h: a.h + 2.0 * grow }, LOST_MOVE);
            }
        }
    }

    /// What the review says: a heading and an explanation.
    fn review_text(&self) -> (String, &'static str) {
        let Some(review) = &self.review else { return Default::default() };
        let total = review.solution.len();
        let steps = |n: usize| if n == 1 { "1 step".to_string() } else { format!("{n} steps") };
        if review.step == total {
            return (format!("Won in {}.", steps(total)), "Your own game is waiting, just as you left it.");
        }
        if review.step > 0 || review.playing {
            return (format!("The solution: step {} of {}", review.step, total), "Yellow to blue: the next step.");
        }
        let ago = match self.history.len() - review.at {
            1 => "1 move ago".to_string(),
            n => format!("{n} moves ago"),
        };
        if !review.exact {
            return (format!("You could still win here, {ago}."), "The solver can't tell exactly which move after this lost it.");
        }
        let colours = match (review.played, review.solution.first()) {
            (Some(_), Some(GMove::Stock)) => "Orange: your move. Yellow: draw instead, to win.",
            (Some(_), _) => "Orange: your move. Yellow to blue: a winning move.",
            (None, Some(GMove::Stock)) => "Yellow: draw, to win.",
            (None, _) => "Yellow to blue: a winning move.",
        };
        (format!("The win slipped away here, {ago}."), colours)
    }

    /// The review's strip: its background, its lines of text and its buttons. In a window it
    /// takes the place of messages along the bottom; on a phone, of the usual buttons.
    fn review_strip(&self, b: &Board) -> (Area, [Area; 2], Vec<(Choice, Area, String)>) {
        let Some(review) = &self.review else { return (Area { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, [b.table; 2], Vec::new()) };
        let u = b.ui;
        let (sw, sh, t) = (screen_width(), screen_height(), b.table);
        let play = if review.playing {
            "Pause"
        } else if review.step == review.solution.len() {
            "Play again"
        } else if review.step > 0 {
            "Resume"
        } else {
            "Play solution"
        };
        let labels = [(Choice::Play, play), (Choice::TryIt, "Try it myself"), (Choice::Back, "Back to my game")];
        let gap = 6.0 * u;
        let (back, lines, first, across): (Area, [Area; 2], Area, bool) = match b.shape {
            Shape::Window => {
                let back = Area { x: 0.0, y: sh - 54.0 * u, w: sw, h: 54.0 * u };
                let w = 142.0 * u;
                let x = sw - 3.0 * w - 3.0 * gap;
                let line = |y: f32| Area { x: 4.0 * u, y: back.y + y * u, w: x - 8.0 * u, h: 22.0 * u };
                (back, [line(5.0), line(27.0)], Area { x, y: back.y + 10.0 * u, w, h: 34.0 * u }, true)
            }
            Shape::Upright => {
                let y = t.y + t.h;
                let line = |dy: f32| Area { x: 4.0 * u, y: y + dy * u, w: sw - 8.0 * u, h: 22.0 * u };
                let w = (sw - 16.0 * u - 2.0 * gap) / 3.0;
                (Area { x: 0.0, y, w: sw, h: sh - y }, [line(5.0), line(27.0)], Area { x: 8.0 * u, y: y + 54.0 * u, w, h: 46.0 * u }, true)
            }
            Shape::Sideways => {
                let (x, w) = (t.w + 4.0 * u, sw - t.w - 12.0 * u);
                let y = 122.0 * u;
                                (Area { x: t.w, y, w: sw - t.w, h: sh - y }, [Area { x, y, w, h: 0.0 }; 2], Area { x, y: sh - 3.0 * 48.0 * u - 2.0 * gap - 8.0 * u, w, h: 48.0 * u }, false)
            }
        };
        let buttons = labels
            .iter()
            .enumerate()
            .map(|(i, (choice, label))| {
                let i = i as f32;
                let (dx, dy) = if across { (i * (first.w + gap), 0.0) } else { (0.0, i * (first.h + gap)) };
                (*choice, Area { x: first.x + dx, y: first.y + dy, ..first }, label.to_string())
            })
            .collect();
        (back, lines, buttons)
    }

    /// The review button at `m`.
    pub fn review_button(&self, b: &Board, m: Vec2) -> Option<Choice> {
        self.review_strip(b).2.into_iter().find(|(_, area, _)| area.contains(m)).map(|(choice, _, _)| choice)
    }

    pub fn draw_review(&self, b: &Board, m: Vec2) {
        if self.review.is_none() {
            return;
        }
        let theme = b.style.theme;
        let (back, lines, buttons) = self.review_strip(b);
        draw_rectangle(back.x, back.y, back.w, back.h, theme.header);
        let (heading, detail) = self.review_text();
        let sizes = [17.0 * b.ui, 14.0 * b.ui];
        let mut below = lines[0].y; // wrapped lines follow on from each other
        for ((text, area), (size, colour)) in [heading.as_str(), detail].iter().zip(&lines).zip(sizes.into_iter().zip([TEXT_LIGHT, TEXT_SOFT])) {
            if b.shape == Shape::Sideways {
                below = self.draw_wrapped(b, text, &Area { y: below, ..*area }, size * 0.9, colour) + 4.0 * b.ui;
            } else {
                b.text_fit(text, area, size, colour);
            }
        }
        for (choice, a, label) in buttons {
            let colour = if a.contains(m) {
                theme.button_hover
            } else if choice == Choice::Play {
                theme.button_on
            } else {
                theme.button
            };
            rounded_rect(a.x, a.y, a.w, a.h, 6.0 * b.ui, colour);
            b.text_fit(&label, &a, 15.0 * b.ui, TEXT_LIGHT);
        }
    }

    /// Text on as many centred lines as it needs, from the top of the area. Returns where
    /// they end.
    fn draw_wrapped(&self, b: &Board, text: &str, area: &Area, size: f32, colour: Color) -> f32 {
        let mut lines = vec![String::new()];
        for word in text.split_whitespace() {
            let line = lines.last_mut().unwrap();
            let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if line.is_empty() || b.text_size(&longer, size).width <= area.w {
                *line = longer;
            } else {
                lines.push(word.to_string());
            }
        }
        for (i, line) in lines.iter().enumerate() {
            b.text_fit(line, &Area { y: area.y + i as f32 * size * 1.3, h: size * 1.3, ..*area }, size, colour);
        }
        area.y + lines.len() as f32 * size * 1.3
    }

    /// Keys during a review.
    pub fn review_keys(&mut self, b: &Board) {
        if is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::Back) {
            self.end_review(b);
        } else if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
            self.review_choice(b, Choice::Play);
        }
    }

    /// The offer in the message strip.
    pub fn look_back_label() -> &'static str {
        wording("See where the win slipped away (W)", "See where the win slipped away")
    }
}
