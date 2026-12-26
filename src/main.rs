//! Solitaire in a window, drawn with macroquad: Klondike, FreeCell, Spider, Pyramid
//! and TriPeaks. The rules live in the library (src/lib.rs and the game files);
//! this program draws the table, animates the cards and turns input into moves.
//!
//! Mouse: drag cards; click a card to send it to the best place; right-click to send it
//! to its foundation; click the stock to draw.
//! Keys: arrows to choose a card, Enter or Space to pick it up and put it down,
//! D draw, U or Ctrl+Z undo, Y or Ctrl+Y redo, H hint, W where the win slipped away, A auto, F finish, N new game, R restart,
//! P pause, M music, S sound effects, Esc close a panel or let go of a card.

// In release builds on Windows, don't open a console window next to the game.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod board;
mod cards;
mod draw;
mod effects;
mod icon;
mod panels;
mod phone;
mod review;
mod settings;
mod sound;
mod update;

use board::{Area, Board, Key, Placed, Shape, BUTTON_LABEL_SIZE, HEADER_LABELS};
use phone::wording;
use draw::*;
use effects::{Cascade, CascadeState, Effect, Fx, Particles, Sounds};
use macroquad::prelude::*;
use settings::{Animations, Settings, Stats};
use solitaire::games::{save_history, split_history, AnyGame, GMove, Options, PileKind, Saved, Variant};
use solitaire::{solver, Card, SUITS};
use sound::Sfx;
use std::collections::{HashMap, HashSet};
use std::f32::consts::PI;

// Timings, in seconds (shortened by the Animations setting).
const MOVE_TIME: f64 = 0.18;
const FLIP_TIME: f64 = 0.22;
const DEAL_STAGGER: f64 = 0.028;
const AUTO_STAGGER: f64 = 0.035;
const MESSAGE_TIME: f64 = 3.5;
/// On a touch screen, holding a card this long sends it to its foundation.
const HOLD_TIME: f64 = 0.45;
/// How long the note about a new version stays, in seconds.
const UPDATE_NOTE_TIME: f64 = 20.0;
/// How long the Undo button's warning lasts, in seconds.
const UNDO_ALERT_TIME: f64 = 6.0;
/// Seconds between moves when the game finishes itself (shorter with faster animations).
const FINISH_STEP: f64 = 0.16;
const HINT_TIME: f64 = 3.0;
/// Pause the clock after this long without any input.
const IDLE_PAUSE: f64 = 120.0;

/// The font, built into the program so it looks the same on every computer.
const FONT_BYTES: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");

fn window_conf() -> Conf {
    let (width, height) = start_size();
    #[allow(unused_mut)]
    let mut conf = Conf {
        window_title: "MoBe Solitaire".to_owned(),
        window_width: width,
        window_height: height,
        window_resizable: true,
        high_dpi: true,  // draw at full resolution on scaled (125%, 150%...) displays
        sample_count: 4, // smooth edges
        icon: Some(make_icon()),
        ..Default::default()
    };
    // On Android, draw only when asked to (the main loop asks after each frame while the
    // app is on screen). Otherwise it would keep the processor busy in the background.
    #[cfg(target_os = "android")]
    {
        conf.platform.blocking_event_loop = true;
        // MainActivity sets up the full screen itself. (On Android, miniquad's default is
        // to ask the activity for it, through a method the activity must have.)
        conf.fullscreen = false;
    }
    conf
}

/// The window size to start with: 1100 x 820, or smaller so it fits on the screen.
/// (A 1366 x 768 laptop at 125% scaling only has room for about 1050 x 540.)
/// The window can always be resized or maximized afterwards.
fn start_size() -> (i32, i32) {
    let (mut w, mut h) = (1100, 820);
    if let Some((free_w, free_h)) = screen_work_area() {
        // Leave room for the window's title bar and borders.
        w = w.min(free_w - 40);
        h = h.min(free_h - 70);
    }
    (w.max(640), h.max(460))
}

/// The part of the screen not covered by the taskbar, in Windows' scaled units
/// (the same units as the window size above).
#[cfg(windows)]
fn screen_work_area() -> Option<(i32, i32)> {
    use std::ffi::c_void;
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, win_ini: u32) -> i32;
        fn GetDC(window: *mut c_void) -> *mut c_void;
        fn ReleaseDC(window: *mut c_void, dc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetDeviceCaps(dc: *mut c_void, index: i32) -> i32;
    }
    const SPI_GETWORKAREA: u32 = 0x0030;
    const LOGPIXELSX: i32 = 88;
    // SAFETY: plain Win32 queries that only fill in the structures given to them.
    unsafe {
        let mut area = Rect { left: 0, top: 0, right: 0, bottom: 0 };
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut Rect as *mut c_void, 0) == 0 {
            return None;
        }
        // If Windows reports real pixels, convert them to scaled units.
        let screen = GetDC(std::ptr::null_mut());
        let dpi = if screen.is_null() {
            96
        } else {
            let dpi = GetDeviceCaps(screen, LOGPIXELSX);
            ReleaseDC(std::ptr::null_mut(), screen);
            dpi
        };
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let w = ((area.right - area.left) as f32 / scale) as i32;
        let h = ((area.bottom - area.top) as f32 / scale) as i32;
        (w > 0 && h > 0).then_some((w, h))
    }
}

#[cfg(not(windows))]
fn screen_work_area() -> Option<(i32, i32)> {
    None
}


fn make_icon() -> macroquad::miniquad::conf::Icon {
    macroquad::miniquad::conf::Icon {
        small: icon::icon_pixels(16).try_into().expect("16x16 icon"),
        medium: icon::icon_pixels(32).try_into().expect("32x32 icon"),
        big: icon::icon_pixels(64).try_into().expect("64x64 icon"),
    }
}

/// A new game number. Web builds have no system clock, so they use macroquad's.
fn new_seed() -> u64 {
    #[cfg(not(target_arch = "wasm32"))]
    {
        solitaire::time_seed()
    }
    #[cfg(target_arch = "wasm32")]
    {
        (macroquad::miniquad::date::now() * 1000.0) as u64 % 1_000_000_000
    }
}

fn format_time(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn format_money(dollars: i32) -> String {
    if dollars < 0 {
        format!("-${}", -dollars)
    } else {
        format!("${}", dollars)
    }
}

// ---------------------------------------------------------------------------
// Animation: every card's position before and after a change is compared,
// and anything that moved or turned over slides or flips into place.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Order {
    Normal, // all at once
    Rank,   // aces first: for Auto
    Deal,   // row by row: for dealing a new game
}

struct Anim {
    card: Card, // the card as it ends up
    from: Vec2,
    to: Vec2,
    from_face: bool,
    start: f64,
    dur: f64,
    z: usize,
}

impl Anim {
    fn done(&self, now: f64) -> bool {
        now >= self.start + self.dur
    }

    /// Current position, which face shows, and the sideways squeeze for flipping.
    fn current(&self, now: f64) -> (Vec2, bool, f32) {
        let t = ((now - self.start) / self.dur).clamp(0.0, 1.0) as f32;
        let eased = 1.0 - (1.0 - t).powi(3);
        let pos = self.from + (self.to - self.from) * eased;
        if self.from_face == self.card.face_up {
            (pos, self.card.face_up, 1.0)
        } else {
            let face = if t < 0.5 { self.from_face } else { self.card.face_up };
            (pos, face, (t * PI).cos().abs())
        }
    }
}

// ---------------------------------------------------------------------------
// The game on screen
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Game,
    Undo,
    Redo,
    Hint,
    Auto,
    Pause,
    Stats,
    Settings,
    Music,
    Sound,
}

const BUTTONS: [Button; 10] =
    [Button::Game, Button::Undo, Button::Redo, Button::Hint, Button::Auto, Button::Pause, Button::Stats, Button::Settings, Button::Music, Button::Sound];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
    None,
    Game,
    Settings,
    Stats,
    Rules,
    Number,
    Calendar,
    Updates,
    Leave, // asks before dropping a game in progress
}

/// Cards the player has picked up with the mouse.
struct Drag {
    pile: usize,
    start: usize,
    cards: Vec<Card>,
    grab: Vec2,  // where on the card the mouse grabbed it
    begin: Vec2, // mouse position when the button went down
    moved: bool, // false while it's still just a click
    since: f64,  // when the button went down
}

/// What's under the mouse.
enum Hit {
    Stock,
    Card(usize, usize, Vec2), // pile, position in pile, top-left corner
}

/// A deal being prepared in the background (searching for a winnable one).
/// The strip at the bottom of the window: a message, or a button.
#[derive(Clone, Copy)]
enum Note<'a> {
    Text(&'a str),
    Finish,
    LookBack,
    Update,
}

impl Note<'_> {
    fn text(&self) -> &str {
        match self {
            Note::Text(t) => t,
            Note::Finish => wording("Finish the game (F)", "Finish the game"),
            Note::LookBack => App::look_back_label(),
            Note::Update => "A new version is available",
        }
    }
}

/// What the solver found about whether a position can be won, shown in the header.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Outlook {
    Winnable,
    /// The solver tried everything it considers and found no win.
    NoWin,
    /// Too big a search to settle quickly.
    Unclear,
}

impl Outlook {
    fn label(self) -> &'static str {
        match self {
            Outlook::Winnable => "Winnable",
            Outlook::NoWin => "No win found",
            Outlook::Unclear => "Can't tell",
        }
    }

    fn colour(self) -> Color {
        match self {
            Outlook::Winnable => Color::new(0.55, 0.86, 0.60, 1.0),
            Outlook::NoWin => Color::new(0.96, 0.72, 0.36, 1.0),
            Outlook::Unclear => TEXT_SOFT,
        }
    }
}

/// A hint search running in the background.
struct Planner {
    /// The exact layout the search started from.
    layout: u64,
    /// Each result, and whether it's the last: a quick search, then, if that one gave up,
    /// a deep one.
    rx: std::sync::mpsc::Receiver<(solver::Search, bool)>,
    /// Tells the search to stop: its position is no longer on the table.
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The quick search has finished without settling it; the deep one is running.
    deep: bool,
}

impl Drop for Planner {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

struct Pending {
    variant: Variant,
    daily: Option<u32>,
    rx: std::sync::mpsc::Receiver<u64>,
}

pub struct App {
    settings: Settings,
    stats: Stats,
    game: AnyGame,
    initial: AnyGame, // the deal as it started, for "Restart"
    history: Vec<AnyGame>,
    redo: Vec<AnyGame>,
    seed: u64,
    daily: Option<u32>, // the date, when this is the daily challenge
    daily_late: bool,    // a past day's challenge, started after its day
    calendar_month: u32, // the month the calendar shows (its first day)
    drag: Option<Drag>,
    anims: Vec<Anim>,
    cascade: CascadeState,
    effects: Vec<(f64, Effect)>,
    particles: Particles,
    message: String,
    message_at: f64,
    started_at: Option<f64>, // the clock starts with the first move
    won_at: Option<f64>,
    paused_at: Option<f64>,
    paused_total: f64,
    last_input: f64,
    last_mouse: Vec2,
    counted: bool,  // this game has been counted as played
    recorded: bool, // this game's result is in the statistics
    hinted: bool,   // a hint was shown in this deal (undoing or restarting doesn't clear it)
    hint: Option<(GMove, f64)>,
    /// The solver's winning line, kept so that hint after hint follows one plan.
    plan: Option<solver::Plan>,
    planner: Option<Planner>,
    /// What the solver found for each position seen this game (by exact layout), so
    /// undoing shows the answer again at once.
    outlooks: HashMap<u64, Outlook>,
    /// A move made from a winnable position, waiting for the check of where it led:
    /// the exact layout it led to, and how many moves were in the history then.
    losing_check: Option<(u64, usize)>,
    /// When the Undo button's warning began: a move lost the win.
    undo_alert: Option<f64>,
    /// The game is playing itself out (the player pressed Finish).
    finishing: bool,
    finish_next: f64,
    /// The last answer shown, kept (dimmed) while the next position is being checked.
    last_outlook: std::cell::Cell<Option<Outlook>>,
    /// The player asked for a hint that is waiting on the background search.
    hint_waiting: bool,
    stuck: bool,
    /// Looking for the move that lost the win.
    look_back: Option<review::Search>,
    /// Showing that move, or the solution.
    review: Option<review::Review>,
    /// Looking back found no win even from the first move of this deal.
    never_winnable: bool,
    panel: Panel,
    /// What's been filled in on the "Play a deal by number" panel.
    entry: panels::NumberEntry,
    confirm_reset: bool,
    stats_level: Option<&'static str>, // the level the Stats panel shows; None for all
    leaving: panels::Action, // the new game waiting for an answer in the Leave panel
    slider: Option<panels::Action>,
    focus: Option<(usize, usize)>,    // keyboard: the pile and card in focus
    selected: Option<(usize, usize)>, // keyboard: cards picked up
    keyboard: bool,                   // show the keyboard focus
    sound_working: bool,
    sound_status: String,
    pending: Option<Pending>,
    updates: update::Updates,
}

impl App {
    fn new(b: &Board, seed: Option<u64>) -> App {
        let (settings, stats) = settings::load();
        let game = AnyGame::new(settings.variant, 1, &settings.options);
        let mut app = App {
            entry: panels::NumberEntry::new(settings.variant, settings.options),
            settings,
            stats,
            initial: game.clone(),
            game,
            history: Vec::new(),
            redo: Vec::new(),
            seed: 0,
            daily: None,
            daily_late: false,
            calendar_month: settings::today() / 100 * 100 + 1,
            drag: None,
            anims: Vec::new(),
            cascade: CascadeState::NotStarted,
            effects: Vec::new(),
            particles: Particles::new(new_seed()),
            message: String::new(),
            message_at: -100.0,
            started_at: None,
            won_at: None,
            paused_at: None,
            paused_total: 0.0,
            last_input: 0.0,
            last_mouse: Vec2::default(),
            counted: false,
            recorded: false,
            hinted: false,
            hint: None,
            plan: None,
            planner: None,
            outlooks: HashMap::new(),
            finishing: false,
            finish_next: 0.0,
            losing_check: None,
            undo_alert: None,
            last_outlook: std::cell::Cell::new(None),
            hint_waiting: false,
            stuck: false,
            look_back: None,
            review: None,
            never_winnable: false,
            panel: Panel::None,
            confirm_reset: false,
            stats_level: None,
            leaving: panels::Action::NewGame,
            slider: None,
            focus: None,
            selected: None,
            keyboard: false,
            sound_working: true,
            sound_status: String::new(),
            pending: None,
            updates: update::Updates::new(),
        };
        if seed.is_some() || !app.resume(b) {
            app.new_game(b, app.settings.variant, seed, None);
        }
        if update::just_updated() {
            app.say(format!("Updated to version {}.", update::VERSION));
        }
        app
    }

    fn style(&self) -> Style {
        Style {
            theme: Theme::new(self.settings.table),
            back: self.settings.back,
            four_colour: self.settings.four_colour,
            large_text: self.settings.large_text,
            card_style: self.settings.card_style,
        }
    }

    fn say(&mut self, text: impl Into<String>) {
        self.message = text.into();
        self.message_at = get_time();
    }

    /// Play a sound now.
    fn sfx(&mut self, sfx: Sfx, volume: f32) {
        self.effects.push((get_time(), Effect::Sound(sfx, volume)));
    }

    fn save_settings(&self) {
        settings::save(&self.settings, &self.stats);
    }

    /// Seconds played so far (frozen while paused, and once the game is won).
    fn elapsed(&self) -> u64 {
        match self.started_at {
            Some(start) => {
                let end = self.won_at.or(self.paused_at).or(self.review.as_ref().map(|r| r.since)).unwrap_or_else(get_time);
                (end - start - self.paused_total).max(0.0) as u64
            }
            None => 0,
        }
    }

    /// The score shown on screen. Klondike's standard scoring also loses 2 points every
    /// 10 seconds, and a win earns a time bonus of 700,000 / seconds (over 30 seconds).
    fn display_score(&self) -> Option<i32> {
        let score = self.game.score()?;
        if self.game.variant() != Variant::Klondike || self.game.score_is_money() {
            return Some(score);
        }
        let secs = self.elapsed();
        let mut s = (score - 2 * (secs / 10) as i32).max(0);
        if self.game.is_won() && secs > 30 {
            s += (700_000 / secs) as i32;
        }
        Some(s)
    }

    fn score_text(&self) -> Option<String> {
        let s = self.display_score()?;
        Some(if self.game.score_is_money() { format_money(s) } else { s.to_string() })
    }

    fn options_for(&self, daily: Option<u32>) -> Options {
        // The daily challenge is always Klondike, draw one, standard scoring.
        if daily.is_some() {
            Options::default()
        } else {
            self.settings.options
        }
    }

    // ----- Starting, saving and resuming games -------------------------------

    /// Start a new game. With "winnable deals only" (or for the daily challenge),
    /// a solvable deal is looked for in the background first.
    fn new_game(&mut self, b: &Board, variant: Variant, seed: Option<u64>, daily: Option<u32>) {
        self.record_abandoned();
        self.panel = Panel::None;
        let search = seed.is_none() && (daily.is_some() || (self.settings.winnable && variant.has_solver()));
        if !search {
            self.deal(b, variant, seed.unwrap_or_else(new_seed), daily, self.options_for(daily));
            return;
        }
        let opts = self.options_for(daily);
        let start = new_seed();
        let find = move || match daily {
            Some(date) => solver::daily_seed(date),
            None => solver::find_winnable(variant, &opts, start, 40, solver::DEFAULT_BUDGET).unwrap_or(start),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::spawn(move || {
            let _ = tx.send(find());
        });
        #[cfg(target_arch = "wasm32")]
        let _ = tx.send(find());
        self.pending = Some(Pending { variant, daily, rx });
    }

    /// Deal the game chosen on the "Play a deal by number" panel. Its options are for this
    /// deal only: the player's own settings stay as they are.
    fn play_number(&mut self, b: &Board) {
        let Some(seed) = self.entry.number() else { return };
        self.record_abandoned();
        self.panel = Panel::None;
        self.deal(b, self.entry.variant, seed, None, self.entry.options);
        self.say(format!("{}. Good luck!", self.deal_name()));
    }

    /// The deal on the table, as you'd tell it to a friend: "Klondike #2026, draw 1".
    fn deal_name(&self) -> String {
        let name = format!("{} #{}", self.game.variant().name(), self.seed);
        match self.game.deal_options() {
            Some(options) => format!("{}, {}", name, options),
            None => name,
        }
    }

    fn deal(&mut self, b: &Board, variant: Variant, seed: u64, daily: Option<u32>, options: Options) {
        self.plan = None;
        self.planner = None;
        self.look_back = None;
        self.never_winnable = false;
        self.hint_waiting = false;
        self.outlooks.clear();
        self.last_outlook.set(None);
        self.finishing = false;
        self.losing_check = None;
        self.undo_alert = None;
        self.pending = None;
        self.seed = seed;
        self.daily = daily;
        self.daily_late = daily.is_some_and(|d| d != settings::today());
        self.game = AnyGame::new(variant, seed, &options);
        self.initial = self.game.clone();
        self.history.clear();
        self.redo.clear();
        self.drag = None;
        self.cascade = CascadeState::NotStarted;
        self.started_at = None;
        self.won_at = None;
        self.paused_at = None;
        self.paused_total = 0.0;
        self.counted = false;
        self.recorded = false;
        self.hinted = false;
        self.hint = None;
        self.stuck = false;
        self.focus = None;
        self.selected = None;
        self.particles.clear();
        if self.settings.variant != variant {
            self.settings.variant = variant;
            self.save_settings();
        }

        // Deal animation: every card starts face down on the stock (or the top left).
        let b = Board::new(b.font, &self.game, self.style());
        let after = b.placements(&self.game);
        let deck_pos = self.game.stock_pile().map(|p| b.spot(p)).unwrap_or_else(|| b.spot(0));
        let before = after
            .iter()
            .map(|(k, p)| {
                let start = if p.kind == PileKind::Stock { *p } else { Placed { pos: deck_pos, face_up: false, ..*p } };
                (*k, start)
            })
            .collect();
        self.start_anims(&before, &b, Order::Deal, DEAL_STAGGER, Fx::Deal);
        self.save_current();
    }

    /// Save the game in progress, so it can be picked up next time.
    fn save_current(&self) {
        if self.review.is_some() {
            return; // the player's own game was saved when they last moved
        }
        if self.game.is_won() {
            settings::clear_game();
            return;
        }
        let text = format!(
            "seed={}\nelapsed={}\ncounted={}\nrecorded={}\nhinted={}\ndaily={}\ndaily_late={}\n{}---initial---\n{}{}",
            self.seed,
            self.elapsed(),
            self.counted as u8,
            self.recorded as u8,
            self.hinted as u8,
            self.daily.unwrap_or(0),
            self.daily_late as u8,
            self.game.save_text(),
            self.initial.save_text(),
            save_history(&self.history, &self.redo)
        );
        settings::save_game(&text);
    }

    /// Pick up the game from last time, if there is one.
    fn resume(&mut self, b: &Board) -> bool {
        let Some(text) = settings::load_game() else { return false };
        let (current, initial) = text.split_once("---initial---").unwrap_or((&text, ""));
        let (Some(game), Some(head)) = (AnyGame::load_text(current), Saved::parse(current)) else { return false };
        if game.is_won() {
            return false;
        }
        let (initial, history, redo) = split_history(initial, game.variant());
        self.history = history;
        self.redo = redo;
        self.initial = AnyGame::load_text(initial).filter(|g| g.variant() == game.variant()).unwrap_or_else(|| game.clone());
        self.settings.variant = game.variant();
        self.game = game;
        self.seed = self.initial.deal_number(head.num("seed").unwrap_or(0));
        self.daily = head.num::<u32>("daily").filter(|d| *d > 0);
        self.daily_late = head.num::<u8>("daily_late") == Some(1);
        self.counted = head.num::<u8>("counted") == Some(1);
        self.recorded = head.num::<u8>("recorded") == Some(1);
        let hinted = head.num::<u8>("hinted");
        // Saved by an earlier version: whether it had hints isn't known, so don't claim it had none.
        self.hinted = hinted.map_or(self.counted, |h| h == 1);
        if hinted.is_none() && self.counted && !self.recorded {
            self.stats.adopt_played(self.game.variant(), self.game.level());
            self.save_settings();
        }
        let elapsed: f64 = head.num("elapsed").unwrap_or(0.0);
        self.started_at = (self.game.moves() > 0).then(|| get_time() - elapsed);
        self.stuck = self.game.is_stuck();
        self.save_current();
        let b = Board::new(b.font, &self.game, self.style());
        let placed = b.placements(&self.game);
        let deck = b.spot(0);
        let before = placed.iter().map(|(k, p)| (*k, Placed { pos: deck, face_up: false, ..*p })).collect();
        self.start_anims(&before, &b, Order::Deal, DEAL_STAGGER * 0.5, Fx::Deal);
        self.say("Welcome back: your last game is just as you left it.");
        true
    }

    /// An update is in place: save everything, start the new version and close this one.
    fn start_updated(&mut self) {
        self.save_current();
        self.save_settings();
        if update::start_new_version() {
            macroquad::miniquad::window::order_quit();
        } else {
            self.updates.state = update::State::Installed;
        }
    }

    /// Whether a new game now would throw away one that has been started.
    fn in_progress(&self) -> bool {
        !self.game.is_won() && (self.game.moves() > 0 || (self.counted && !self.recorded))
    }

    /// A game that was started but not won counts as a loss.
    fn record_abandoned(&mut self) {
        if self.counted && !self.recorded {
            let v = self.game.variant();
            self.stats.record_loss(v, self.game.level());
            if v == Variant::Klondike && self.game.score_is_money() {
                self.stats.vegas_bank += self.game.score().unwrap_or(0);
            }
            self.save_settings();
        }
    }

    fn record_win(&mut self) {
        if self.recorded {
            return;
        }
        self.recorded = true;
        let secs = self.elapsed() as u32;
        let score = self.display_score();
        let (v, level) = (self.game.variant(), self.game.level());
        let moves = self.game.moves();
        let money = self.game.score_is_money();
        if !self.counted {
            self.counted = true;
            self.stats.record_played(v, level);
        }
        self.stats.record_win(v, level, settings::Win { secs, moves, score: score.filter(|_| !money), hinted: self.hinted });
        if money {
            self.stats.vegas_bank += score.unwrap_or(0);
        }
        if let Some(date) = self.daily {
            self.stats.daily_won(date, !self.daily_late);
        }
        self.save_settings();
        settings::clear_game();
    }

    /// Bookkeeping after any change to the game.
    fn after_change(&mut self) {
        self.hint = None;
        if self.game.moves() > 0 {
            if self.started_at.is_none() {
                self.started_at = Some(get_time());
            }
            if !self.counted {
                self.counted = true;
                self.stats.record_played(self.game.variant(), self.game.level());
                self.save_settings();
            }
        }
        self.stuck = self.game.is_stuck();
        self.save_current();
    }

    // ----- Changing the game, with animation -------------------------------

    /// Where each card is drawn right now, including cards in mid-animation.
    fn visual_placements(&self, b: &Board) -> HashMap<Key, Placed> {
        let mut map = b.placements(&self.game);
        let now = get_time();
        for a in &self.anims {
            if !a.done(now) {
                let (pos, face_up, _) = a.current(now);
                if let Some(p) = map.get_mut(&a.card.key()) {
                    p.pos = pos;
                    p.face_up = face_up;
                }
            }
        }
        map
    }

    /// Animate every card from where it was (`before`) to where it is now,
    /// and plan the sounds and particles that go with each card landing.
    fn start_anims(&mut self, before: &HashMap<Key, Placed>, b: &Board, order: Order, stagger: f64, fx: Fx) {
        let now = get_time();
        let speed = self.settings.animations.speed();
        let minimal = self.settings.animations == Animations::Minimal;
        let fx = if minimal && fx == Fx::Full { Fx::Quiet } else { fx };
        let after = b.placements(&self.game);
        // Long deals (Spider has 104 cards) speed up, so no deal takes more than ~1.4 s.
        let stagger = if matches!(order, Order::Deal) { stagger.min(1.4 / after.len().max(1) as f64) } else { stagger };
        let stagger = if minimal { stagger * 0.15 } else { stagger * speed };
        let mut changed: Vec<(Key, Placed, Placed)> = after
            .iter()
            .filter_map(|(k, a)| {
                let p = before.get(k)?;
                let moved = (p.pos - a.pos).length() > 0.5;
                (moved || p.face_up != a.face_up).then_some((*k, *p, *a))
            })
            .collect();
        match order {
            Order::Normal => changed.sort_by_key(|c| c.2.z),
            Order::Rank => changed.sort_by_key(|c| (c.0 .1, c.2.z)),
            Order::Deal => changed.sort_by(|x, y| (x.2.pos.y, x.2.pos.x).partial_cmp(&(y.2.pos.y, y.2.pos.x)).unwrap_or(std::cmp::Ordering::Equal)),
        }
        self.anims.clear();
        self.effects.retain(|(at, _)| *at <= now); // cancel what earlier animations had planned
        let mut landings: HashMap<i32, (usize, Area, f64)> = HashMap::new();
        for (i, (k, p, a)) in changed.into_iter().enumerate() {
            let moved = (p.pos - a.pos).length() > 0.5;
            let start = now + stagger * i as f64;
            let dur = if moved { MOVE_TIME * speed } else if minimal { 0.01 } else { FLIP_TIME * speed };
            let end = start + dur;
            let area = b.card_at(a.pos);
            match fx {
                Fx::Deal => {
                    if moved {
                        self.effects.push((end, Effect::Sound(Sfx::Deal, 0.7)));
                    }
                }
                Fx::Full | Fx::Quiet => {
                    if moved {
                        match a.kind {
                            PileKind::Foundation => {
                                self.effects.push((end, Effect::Sound(Sfx::Chime(k.1), 0.9)));
                                if fx == Fx::Full {
                                    self.effects.push((end, Effect::Sparkle(area)));
                                }
                            }
                            PileKind::Tableau | PileKind::Cell | PileKind::Slot => {
                                self.effects.push((end, Effect::Sound(Sfx::Place, 0.9)));
                                let landing = landings.entry(a.pos.x as i32).or_insert((a.z, area, end));
                                if a.z >= landing.0 {
                                    *landing = (a.z, area, end);
                                }
                            }
                            PileKind::Waste if p.kind == PileKind::Slot => {
                                // TriPeaks: a card played onto the waste chimes, like a foundation.
                                self.effects.push((end, Effect::Sound(Sfx::Chime(k.1), 0.9)));
                                if fx == Fx::Full {
                                    self.effects.push((end, Effect::Sparkle(area)));
                                }
                            }
                            PileKind::Waste | PileKind::Stock => {}
                        }
                    }
                    if p.face_up != a.face_up && a.kind != PileKind::Stock {
                        self.effects.push((start + dur * 0.5, Effect::Sound(Sfx::Flip, 0.8)));
                    }
                }
            }
            self.anims.push(Anim { card: Card { face_up: a.face_up, ..card_of(&self.game, k) }, from: p.pos, to: a.pos, from_face: p.face_up, start, dur, z: a.z });
        }
        if fx == Fx::Full {
            for (_, area, end) in landings.into_values() {
                self.effects.push((end, Effect::Dust(area)));
            }
        }
    }

    /// Try a change to the game. If it works, keep it for undo; if not, show why.
    /// `held` gives cards the player was dragging, so they slide from where they were dropped.
    fn perform(&mut self, b: &Board, order: Order, stagger: f64, change: impl FnOnce(&mut AnyGame) -> Result<(), String>, held: Option<(&[Card], Vec2)>) -> bool {
        let mut before = self.visual_placements(b);
        if let Some((cards, pos)) = held {
            for (i, c) in cards.iter().enumerate() {
                if let Some(p) = before.get_mut(&c.key()) {
                    p.pos = pos + vec2(0.0, i as f32 * b.step(true));
                }
            }
        }
        let snapshot = self.game.clone();
        let was_winnable = self.shows_outlook() && self.outlook() == Some(Outlook::Winnable);
        let ok = match change(&mut self.game) {
            Ok(()) => {
                if self.settings.auto_move {
                    self.game.auto_all(true);
                }
                self.history.push(snapshot);
                self.redo.clear();
                self.after_change();
                // Was the win thrown away? The check of the new position will tell.
                self.losing_check = was_winnable.then(|| (solver::layout_key(&self.game), self.history.len()));
                true
            }
            Err(e) => {
                if !e.is_empty() {
                    self.sfx(Sfx::Bonk, 0.8);
                }
                self.say(e);
                false
            }
        };
        // Cards that slide back after a refused move get sound but no dust.
        self.start_anims(&before, b, order, stagger, if ok { Fx::Full } else { Fx::Quiet });
        ok
    }

    fn undo(&mut self, b: &Board) {
        self.undo_alert = None;
        self.losing_check = None;
        let before = self.visual_placements(b);
        match self.history.pop() {
            Some(previous) => {
                self.redo.push(std::mem::replace(&mut self.game, previous));
                self.after_change();
                self.sfx(Sfx::Draw, 0.6);
                self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
            }
            None => {
                self.sfx(Sfx::Bonk, 0.8);
                self.say("Nothing to undo.");
            }
        }
    }

    fn redo_move(&mut self, b: &Board) {
        self.losing_check = None;
        let before = self.visual_placements(b);
        match self.redo.pop() {
            Some(next) => {
                self.history.push(std::mem::replace(&mut self.game, next));
                self.after_change();
                self.sfx(Sfx::Draw, 0.6);
                self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
            }
            None => {
                self.sfx(Sfx::Bonk, 0.8);
                self.say("Nothing to redo.");
            }
        }
    }

    /// Go back to the start of this deal (can be undone).
    fn restart(&mut self, b: &Board) {
        self.panel = Panel::None;
        self.undo_alert = None;
        self.losing_check = None;
        if self.game.moves() == 0 && self.history.is_empty() {
            self.say("This deal hasn't been played yet.");
            return;
        }
        let before = self.visual_placements(b);
        let start = self.initial.clone();
        self.history.push(std::mem::replace(&mut self.game, start));
        self.redo.clear();
        self.won_at = None;
        self.cascade = CascadeState::NotStarted;
        self.after_change();
        self.sfx(Sfx::Draw, 0.8);
        self.start_anims(&before, b, Order::Normal, 0.0, Fx::Quiet);
        self.say("Back to the start of this deal. Undo brings your moves back.");
    }

    fn auto(&mut self, b: &Board) {
        if self.ready_to_finish() {
            self.start_finish();
            return;
        }
        let has_foundations = self.game.layout().spots.iter().any(|s| s.kind == PileKind::Foundation) && self.game.variant() != Variant::Spider && self.game.variant() != Variant::Pyramid;
        if !has_foundations {
            self.say(format!("{} has no Auto: every move is your choice.", self.game.variant().name()));
            return;
        }
        self.perform(
            b,
            Order::Rank,
            AUTO_STAGGER,
            |g| match g.auto_all(false) {
                0 => Err("Nothing can go to the foundations right now.".into()),
                _ => Ok(()),
            },
            None,
        );
    }

    fn stock(&mut self, b: &Board) {
        if self.game.stock_pile().is_none() {
            self.say("This game has no stock.");
            return;
        }
        if self.perform(b, Order::Normal, 0.0, |g| g.apply(GMove::Stock), None) {
            self.sfx(Sfx::Draw, 0.9);
        }
    }

    fn show_hint(&mut self) {
        if self.game.variant().has_solver() {
            let layout = solver::layout_key(&self.game);
            let no_plan = matches!(self.outlooks.get(&layout), Some(Outlook::NoWin | Outlook::Unclear));
            let settled = no_plan || self.planner.as_ref().is_some_and(|p| p.layout == layout && p.deep);
            if let Some(m) = self.plan.as_ref().and_then(|p| p.next(&self.game)) {
                self.give_hint(Some(m));
            } else if settled {
                // The quick search found no plan from here: a simple useful move.
                self.give_hint(None);
            } else {
                // Look for a winning line without freezing the window; the hint follows.
                self.start_planner();
                self.hint_waiting = true;
                self.say("Thinking...");
            }
        } else {
            self.give_hint(None);
        }
    }

    /// Show a hint: the planned move if there is one, otherwise a simple useful move.
    fn give_hint(&mut self, planned: Option<GMove>) {
        match planned.or_else(|| self.game.hint()) {
            Some(m) => {
                self.hint = Some((m, get_time()));
                if !self.hinted {
                    self.hinted = true;
                    self.save_current();
                }
                self.sfx(Sfx::Hint, 0.9);
                if self.message == "Thinking..." {
                    self.message.clear();
                }
            }
            None => {
                self.sfx(Sfx::Bonk, 0.8);
                self.say("No useful moves left. Try Undo, or start a new game.");
            }
        }
    }

    /// Search for a winning line from the current position in the background, unless
    /// that search is already running.
    fn start_planner(&mut self) {
        let layout = solver::layout_key(&self.game);
        if self.planner.as_ref().is_some_and(|p| p.layout == layout) {
            return;
        }
        // Any search for an earlier position stops when its planner is replaced.
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let game = self.game.clone();
        // A phone runs on a battery, so it gives up on hard positions sooner.
        let deep = if phone::is_phone() { solver::DEEP_BUDGET / 4 } else { solver::DEEP_BUDGET };
        let stopped = stop.clone();
        std::thread::spawn(move || {
            let quick = solver::Plan::search_until(&game, solver::DEFAULT_BUDGET, &stopped);
            if !matches!(quick, solver::Search::GaveUp) {
                let _ = tx.send((quick, true));
                return;
            }
            if tx.send((quick, false)).is_err() || stopped.load(std::sync::atomic::Ordering::Relaxed) {
                return;
            }
            let _ = tx.send((solver::Plan::search_until(&game, deep, &stopped), true));
        });
        self.planner = Some(Planner { layout, rx, stop, deep: false });
    }

    /// Collect a finished search: record whether the position can be won, keep its plan,
    /// and give the hint if the player is waiting for it.
    fn check_planner(&mut self) {
        let Some(p) = &mut self.planner else { return };
        let Ok((result, last)) = p.rx.try_recv() else { return };
        let layout = p.layout;
        let fresh = layout == solver::layout_key(&self.game);
        if last {
            self.planner = None;
        } else {
            p.deep = true;
        }
        let (outlook, plan) = match result {
            solver::Search::Win(plan) => (Some(Outlook::Winnable), Some(plan)),
            solver::Search::NoWin => (Some(Outlook::NoWin), None),
            solver::Search::GaveUp if last => (Some(Outlook::Unclear), None),
            solver::Search::GaveUp => (None, None), // the deep search goes on
        };
        if let Some(o) = outlook {
            self.outlooks.insert(layout, o);
        }
        if fresh && plan.is_some() {
            self.plan = plan;
        }
        if self.hint_waiting && self.game.is_won() {
            self.hint_waiting = false;
        } else if self.hint_waiting {
            if fresh {
                // A hint needn't wait for the deep search: without a plan, it's a
                // simple useful move.
                self.hint_waiting = false;
                let m = self.plan.as_ref().and_then(|p| p.next(&self.game));
                self.give_hint(m);
            } else {
                // The cards moved while the search ran: search again from here.
                self.start_planner();
            }
        }
    }

    /// Whether the current position can be won, as far as the solver knows: None while
    /// it's still checking, or when there's nothing to show.
    fn outlook(&self) -> Option<Outlook> {
        // Still on the solver's winning line: no need to look again.
        if self.plan.as_ref().is_some_and(|p| p.next(&self.game).is_some()) {
            return Some(Outlook::Winnable);
        }
        self.outlooks.get(&solver::layout_key(&self.game)).copied()
    }

    /// Whether the header shows if the game can be won (games with a solver, until won).
    fn shows_outlook(&self) -> bool {
        self.settings.show_winnable && self.game.variant().has_solver() && !self.game.is_won() && self.review.is_none()
    }

    /// Keep a check running for the current position until its answer is known.
    fn keep_checking(&mut self) {
        // Also when the game is essentially solved: finishing needs the solver's line.
        let wanted = self.shows_outlook() || self.game.essentially_solved();
        if wanted && self.outlook().is_none() {
            self.start_planner();
        }
    }

    /// Nothing is left to discover and the solver has the winning line: the game can
    /// play itself out.
    fn ready_to_finish(&self) -> bool {
        !self.finishing && self.game.essentially_solved() && self.plan.as_ref().is_some_and(|p| p.next(&self.game).is_some())
    }

    fn start_finish(&mut self) {
        if self.ready_to_finish() {
            self.finishing = true;
            self.finish_next = get_time();
            self.message.clear();
            self.hint = None;
        }
    }

    /// Once the check of a move from a winnable position is in: if it found no win, that
    /// move lost the game, and the Undo button lights up.
    fn check_for_losing_move(&mut self) {
        let Some((layout, moves)) = self.losing_check else { return };
        let here = solver::layout_key(&self.game);
        let outlook = if here == layout { self.outlook() } else { self.outlooks.get(&layout).copied() };
        match outlook {
            Some(Outlook::NoWin) => {
                self.losing_check = None;
                // Undoing back past the move cancels the check, so it's still in the history.
                let undos = self.history.len() + 1 - moves;
                self.undo_alert = Some(get_time());
                self.say(match undos {
                    1 => "That move seems to have lost the win. Undo takes it back.".to_string(),
                    n => format!("A move {n} moves ago seems to have lost the win. Undo {n} times to go back."),
                });
            }
            Some(_) => self.losing_check = None,
            // Still checking, unless the player has moved on and its check was dropped.
            None if here != layout && self.planner.as_ref().is_none_or(|p| p.layout != layout) => self.losing_check = None,
            None => {}
        }
    }

    /// Sparks flying off the Undo button's border while it's warning.
    fn undo_alert_sparks(&mut self, b: &Board) {
        let Some(start) = self.undo_alert else { return };
        let t = get_time() - start;
        if t > UNDO_ALERT_TIME {
            self.undo_alert = None;
            return;
        }
        if self.settings.animations == Animations::Minimal {
            return;
        }
        let Some((_, area, _)) = self.buttons(b).into_iter().find(|(button, _, _)| *button == Button::Undo) else { return };
        let centre = vec2(area.x + area.w / 2.0, area.y + area.h / 2.0);
        // About 40 a second, thinning out towards the end.
        let rate = 40.0 * (1.0 - t / UNDO_ALERT_TIME) as f32;
        let count = (rate * get_frame_time() + self.particles.range(0.0, 1.0)).floor() as usize;
        for _ in 0..count {
            let s = self.particles.range(0.0, 1.0);
            let pos = around_rounded_rect(&area, 6.0 * b.ui, s);
            let out = pos - centre;
            let speed = self.particles.range(60.0, 160.0) * b.ui;
            let vel = out * (speed / out.length().max(1.0));
            self.particles.spark(pos, vel, hue_colour(s - t as f32 * 0.7), b.ui);
        }
    }

    fn stop_finish(&mut self) {
        self.finishing = false;
        self.say(wording("Stopped. Carry on by hand, or press F to finish.", "Stopped. Tap Finish to carry on."));
    }

    /// While finishing: the next move of the winning line, one after another.
    fn step_finish(&mut self, b: &Board) {
        if !self.finishing || self.panel != Panel::None || self.paused_at.is_some() || get_time() < self.finish_next {
            return;
        }
        let next = self.plan.as_ref().and_then(|p| p.next(&self.game));
        match next {
            Some(m) if !self.game.is_won() => {
                self.perform(b, Order::Normal, 0.0, |g| g.apply(m), None);
                self.finish_next = get_time() + FINISH_STEP * self.settings.animations.speed();
            }
            _ => self.finishing = false,
        }
    }

    /// A click on a card: send it to the best place it can go.
    fn quick_move(&mut self, b: &Board, pile: usize, start: usize) {
        let targets = self.game.quick_targets(pile, start);
        self.perform(
            b,
            Order::Normal,
            0.0,
            move |g| {
                for to in targets {
                    // A refused move leaves the game unchanged, so just try the next one.
                    if g.apply(GMove::Cards { from: pile, start, to }).is_ok() {
                        return Ok(());
                    }
                }
                Err("That card has nowhere to go right now.".into())
            },
            None,
        );
    }

    /// A right-click: send the card to its foundation.
    fn foundation_move(&mut self, b: &Board, pile: usize, start: usize) {
        match self.game.foundation_target(pile, start) {
            Some(to) => {
                self.perform(b, Order::Normal, 0.0, |g| g.apply(GMove::Cards { from: pile, start, to }), None);
            }
            None => {
                self.sfx(Sfx::Bonk, 0.8);
                self.say("That card can't go to a foundation.");
            }
        }
    }

    /// Back on screen after `seconds` in the background, which don't count as playing time.
    fn back_from_background(&mut self, seconds: f64) {
        self.last_input = get_time();
        if self.paused_at.is_none() && self.started_at.is_some() && self.won_at.is_none() && self.review.is_none() {
            self.paused_total += seconds;
        }
    }

    fn toggle_pause(&mut self) {
        let now = get_time();
        match self.paused_at.take() {
            Some(at) => self.paused_total += now - at,
            None if self.won_at.is_none() => self.paused_at = Some(now),
            None => {}
        }
    }

    fn press(&mut self, b: &Board, button: Button) {
        self.sfx(Sfx::Click, 0.8);
        if self.paused_at.is_some() && button != Button::Pause {
            self.toggle_pause();
        }
        if self.review.is_some() && !matches!(button, Button::Music | Button::Sound) {
            self.end_review(b);
            if matches!(button, Button::Undo | Button::Redo | Button::Hint | Button::Auto) {
                return; // those were for the cards on show, not the player's own game
            }
        }
        let toggle = |p: Panel, current: Panel| if current == p { Panel::None } else { p };
        match button {
            Button::Game => self.panel = toggle(Panel::Game, self.panel),
            Button::Undo => self.undo(b),
            Button::Redo => self.redo_move(b),
            Button::Hint => self.show_hint(),
            Button::Auto => self.auto(b),
            Button::Pause => self.toggle_pause(),
            Button::Stats => {
                self.panel = toggle(Panel::Stats, self.panel);
                self.confirm_reset = false;
                self.stats_level = None;
            }
            Button::Settings => self.panel = toggle(Panel::Settings, self.panel),
            Button::Sound => {
                self.settings.sound = !self.settings.sound;
                self.save_settings();
                self.say(if self.settings.sound { "Sound effects on." } else { "Sound effects off." });
            }
            Button::Music => {
                self.settings.music = !self.settings.music;
                self.save_settings();
                self.say(if self.settings.music { "Music on." } else { "Music off." });
            }
        }
    }

    // ----- Finding things under the mouse ----------------------------------

    fn buttons(&self, b: &Board) -> Vec<(Button, Area, String)> {
        if b.shape != Shape::Window {
            return self.phone_buttons(b);
        }
        let size = BUTTON_LABEL_SIZE * b.ui;
        let mut x = 10.0 * b.ui;
        let mut out = Vec::new();
        for (i, button) in BUTTONS.iter().enumerate() {
            let label = match button {
                Button::Pause if self.paused_at.is_some() => "Resume".to_string(),
                _ if i < HEADER_LABELS.len() => HEADER_LABELS[i].to_string(),
                _ => String::new(),
            };
            let w = if label.is_empty() { 36.0 * b.ui } else { b.text_size(&label, size).width.max(b.text_size(HEADER_LABELS[i.min(6)], size).width) + 22.0 * b.ui };
            out.push((*button, Area { x, y: 8.0 * b.ui, w, h: 32.0 * b.ui }, label));
            x += w + 6.0 * b.ui;
        }
        out
    }

    /// The card (or stock) under the mouse.
    /// The same buttons in a grid: two rows of five along the bottom of an upright phone,
    /// or five rows of two on the right of one on its side.
    fn phone_buttons(&self, b: &Board) -> Vec<(Button, Area, String)> {
        if self.review.is_some() {
            return Vec::new(); // the review's own buttons are there
        }
        // Upright, the row nearest the thumb has the buttons used most.
        const UPRIGHT: [Button; 10] =
            [Button::Pause, Button::Stats, Button::Settings, Button::Music, Button::Sound, Button::Game, Button::Undo, Button::Redo, Button::Hint, Button::Auto];
        const SIDEWAYS: [Button; 10] =
            [Button::Music, Button::Sound, Button::Pause, Button::Settings, Button::Stats, Button::Game, Button::Auto, Button::Hint, Button::Redo, Button::Undo];
        let (u, t) = (b.ui, b.table);
        let gap = 6.0 * u;
        let (order, cols, space) = if b.shape == Shape::Upright {
            (UPRIGHT, 5, Area { x: 8.0 * u, y: t.y + t.h + gap, w: t.w - 16.0 * u, h: screen_height() - t.y - t.h - 2.0 * gap })
        } else {
            let top = 122.0 * u; // below the information
            (SIDEWAYS, 2, Area { x: t.w + 4.0 * u, y: top, w: screen_width() - t.w - 12.0 * u, h: screen_height() - top - 8.0 * u })
        };
        let rows = order.len() / cols;
        let w = (space.w - gap * (cols as f32 - 1.0)) / cols as f32;
        let h = (space.h - gap * (rows as f32 - 1.0)) / rows as f32;
        order
            .iter()
            .enumerate()
            .map(|(i, &button)| {
                let label = match button {
                    Button::Pause if self.paused_at.is_some() => "Resume",
                    Button::Settings | Button::Music | Button::Sound => "",
                    _ => HEADER_LABELS[BUTTONS.iter().position(|&x| x == button).unwrap()],
                };
                let area = Area { x: space.x + (i % cols) as f32 * (w + gap), y: space.y + (i / cols) as f32 * (h + gap), w, h };
                (button, area, label.to_string())
            })
            .collect()
    }

    fn hit(&self, b: &Board, m: Vec2) -> Option<Hit> {
        let piles = self.game.piles();
        for pile in (0..piles.len()).rev() {
            let spot = b.layout.spots[pile];
            let cards = piles[pile];
            if spot.kind == PileKind::Stock {
                if b.pile_area(&self.game, pile).contains(m) {
                    return Some(Hit::Stock);
                }
                continue;
            }
            let positions = b.card_positions(cards, pile);
            for i in (0..cards.len()).rev() {
                if b.card_at(positions[i]).contains(m) {
                    return self.game.can_pick(pile, i).then_some(Hit::Card(pile, i, positions[i]));
                }
            }
        }
        None
    }

    /// Where dragged cards would land: the pile they overlap most where the move is
    /// allowed, or else simply the one they overlap most (to explain why not).
    fn drop_target(&self, b: &Board, drag: &Drag, m: Vec2) -> Option<usize> {
        let top_left = m - drag.grab;
        let held = b.card_at(top_left);
        let piles = self.game.piles();
        let mut options: Vec<(f32, usize)> = (0..piles.len())
            .filter(|&p| p != drag.pile)
            .filter(|&p| b.layout.spots[p].kind != PileKind::Stock && !(b.layout.spots[p].kind == PileKind::Slot && piles[p].is_empty()))
            .map(|p| {
                let area = if b.layout.spots[p].kind == PileKind::Slot {
                    b.card_at(*b.card_positions(piles[p], p).last().unwrap())
                } else {
                    b.pile_area(&self.game, p)
                };
                (held.overlap(&area), p)
            })
            .filter(|(o, _)| *o > 0.0)
            .collect();
        options.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let legal = |to: usize| self.game.clone().apply(GMove::Cards { from: drag.pile, start: drag.start, to }).is_ok();
        options.iter().find(|(_, p)| legal(*p)).or(options.first()).map(|(_, p)| *p)
    }

    /// The areas a move starts from and goes to, for showing hints.
    fn move_areas(&self, b: &Board, mv: GMove) -> (Area, Option<Area>) {
        let piles = self.game.piles();
        match mv {
            GMove::Stock => (self.game.stock_pile().map(|p| b.pile_area(&self.game, p)).unwrap_or(b.spot_area(0)), None),
            GMove::Cards { from, start, to } => {
                let pos = b.card_positions(piles[from], from);
                let from_area = pos[start.min(pos.len().saturating_sub(1))..].iter().fold(b.card_at(pos[start.min(pos.len().saturating_sub(1))]), |a, p| a.union(&b.card_at(*p)));
                let to_pos = b.card_positions(piles[to], to);
                let to_area = to_pos.last().map(|p| b.card_at(*p)).unwrap_or_else(|| b.spot_area(to));
                (from_area, Some(to_area))
            }
        }
    }

    // ----- Keyboard play ------------------------------------------------------

    /// Every place the keyboard focus can go: the cards that can be reached in each
    /// pile, and empty places.
    fn focus_points(&self, b: &Board) -> Vec<(usize, usize, Vec2)> {
        let piles = self.game.piles();
        let mut out = Vec::new();
        for (pile, cards) in piles.iter().enumerate() {
            let spot = b.layout.spots[pile];
            let pos = b.card_positions(cards, pile);
            if cards.is_empty() {
                if spot.kind != PileKind::Slot {
                    out.push((pile, 0, b.spot(pile)));
                }
                continue;
            }
            match spot.fan {
                solitaire::games::Fan::Down => {
                    for (i, c) in cards.iter().enumerate() {
                        if c.face_up || i + 1 == cards.len() {
                            out.push((pile, i, pos[i]));
                        }
                    }
                }
                _ => {
                    let i = cards.len() - 1;
                    // Pyramid and peak cards that are still covered can't be chosen.
                    if spot.kind != PileKind::Slot || self.game.can_pick(pile, i) || cards[i].face_up {
                        out.push((pile, i, pos[i]));
                    }
                }
            }
        }
        out
    }

    fn move_focus(&mut self, b: &Board, dx: f32, dy: f32) {
        let points = self.focus_points(b);
        if points.is_empty() {
            return;
        }
        let current = self.focus.and_then(|(p, i)| points.iter().find(|(pp, ii, _)| *pp == p && *ii == i)).map(|x| x.2);
        let Some(here) = current else {
            self.focus = points.iter().find(|(p, i, _)| self.game.can_pick(*p, *i)).or(points.first()).map(|(p, i, _)| (*p, *i));
            return;
        };
        // The nearest point in the chosen direction (sideways distance counts extra).
        let best = points
            .iter()
            .filter_map(|(p, i, pos)| {
                let d = *pos - here;
                let ahead = d.x * dx + d.y * dy;
                let side = (d.x * dy - d.y * dx).abs();
                (ahead > 2.0).then_some((ahead + side * 2.5, *p, *i))
            })
            .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((_, p, i)) = best {
            self.focus = Some((p, i));
        }
    }

    /// Enter or Space: pick up the cards in focus, or put picked-up cards down here.
    fn keyboard_activate(&mut self, b: &Board) {
        let Some((pile, idx)) = self.focus else {
            self.move_focus(b, 1.0, 0.0);
            return;
        };
        if b.layout.spots[pile].kind == PileKind::Stock && self.selected.is_none() {
            self.stock(b);
            return;
        }
        match self.selected {
            None => {
                if self.game.can_pick(pile, idx) {
                    self.selected = Some((pile, idx));
                    self.sfx(Sfx::Pick, 0.7);
                } else {
                    self.sfx(Sfx::Bonk, 0.8);
                    self.say("That card can't be picked up.");
                }
            }
            Some((from, start)) if from == pile => {
                // The same pile again: let go, or send it to the best place.
                self.selected = None;
                if start == idx {
                    self.quick_move(b, from, start);
                }
            }
            Some((from, start)) => {
                if self.perform(b, Order::Normal, 0.0, |g| g.apply(GMove::Cards { from, start, to: pile }), None) {
                    self.selected = None;
                    let len = self.game.piles()[pile].len();
                    self.focus = Some((pile, len.saturating_sub(1)));
                }
            }
        }
    }

    // ----- Input, once per frame --------------------------------------------

    fn update(&mut self, b: &Board, sounds: &mut Sounds) {
        let now = get_time();
        let (mx, my) = mouse_position();
        let m = vec2(mx, my);
        self.anims.retain(|a| !a.done(now));

        if self.review.is_none() {
            self.check_planner();
            self.keep_checking();
            self.check_for_losing_move();
            self.undo_alert_sparks(b);
            self.step_finish(b);
            self.check_look_back(b);
        }
        self.step_review(b);
        if self.updates.step(now, self.settings.check_updates) {
            self.start_updated();
        }

        // A winnable deal found in the background?
        if let Some(p) = &self.pending {
            if let Ok(seed) = p.rx.try_recv() {
                let (variant, daily) = (p.variant, p.daily);
                self.deal(b, variant, seed, daily, self.options_for(daily));
                if let Some(date) = daily {
                    let which = if self.daily_late { "Past challenge" } else { "Today's challenge" };
                    self.say(format!("{}: {}. Good luck!", which, settings::date_with_year(date)));
                }
            }
        }

        // Any input at all counts as activity (for the automatic pause).
        let any_key = get_last_key_pressed().is_some();
        let mouse_moved = (m - self.last_mouse).length() > 1.0;
        self.last_mouse = m;
        if any_key || mouse_moved || is_mouse_button_pressed(MouseButton::Left) {
            self.last_input = now;
        }
        if self.paused_at.is_none() && self.started_at.is_some() && self.won_at.is_none() && self.review.is_none() && now - self.last_input > IDLE_PAUSE {
            self.toggle_pause();
            self.say(wording("Paused because you stepped away. Click or press P to continue.", "Paused because you stepped away."));
        }

        // Winning: record it, and start the celebration once the cards have settled.
        if self.game.is_won() && self.review.is_none() {
            if self.won_at.is_none() {
                self.won_at = Some(now);
                self.record_win();
            }
            if matches!(self.cascade, CascadeState::NotStarted) && self.anims.is_empty() {
                if self.settings.celebration && self.settings.animations != Animations::Minimal {
                    self.cascade = CascadeState::Running(Box::new(Cascade::new(self.cascade_cards(b), self.seed)));
                    self.effects.push((now, Effect::Confetti));
                } else {
                    self.cascade = CascadeState::Done;
                }
                self.sfx(Sfx::Win, 1.0);
            }
        } else {
            self.won_at = None; // undo can "un-win"
            self.cascade = CascadeState::NotStarted;
        }
        let (cascade_done, bounces) = match &mut self.cascade {
            CascadeState::Running(c) => {
                let bounces = c.update(b);
                (c.finished(), bounces)
            }
            _ => (false, 0),
        };
        if bounces > 0 {
            self.sfx(Sfx::Bounce, 0.35);
        }
        if cascade_done {
            self.cascade = CascadeState::Done;
        }

        self.keyboard_input(b);
        self.mouse_input(b, m);

        // A few sparks drift up around a hint while it shows.
        if let Some((mv, at)) = self.hint {
            if now - at < HINT_TIME && self.settings.animations != Animations::Minimal {
                let (from, _) = self.move_areas(b, mv);
                if self.particles.range(0.0, 1.0) < 0.6 {
                    self.particles.shimmer(from, b.ui);
                }
            }
        }

        self.run_effects(b, sounds);
        self.particles.update();
    }

    fn keyboard_input(&mut self, b: &Board) {
        if self.drag.is_some() || self.pending.is_some() {
            return;
        }
        if self.review.is_some() && self.panel == Panel::None {
            if is_key_pressed(KeyCode::M) {
                self.press(b, Button::Music);
            } else if is_key_pressed(KeyCode::S) {
                self.press(b, Button::Sound);
            } else {
                self.review_keys(b);
            }
            return;
        }
        // Android's Back button: close or let go of whatever is open, or else leave.
        if is_key_pressed(KeyCode::Back) {
            if self.panel != Panel::None {
                self.panel = Panel::None;
            } else if self.finishing {
                self.stop_finish();
            } else if self.paused_at.is_some() {
                self.toggle_pause();
            } else {
                phone::leave();
            }
            return;
        }
        if self.finishing && get_last_key_pressed().is_some() {
            self.stop_finish();
            return;
        }
        if is_key_pressed(KeyCode::F) && self.panel == Panel::None && self.ready_to_finish() {
            self.start_finish();
            return;
        }
        let ctrl = is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl) || is_key_down(KeyCode::LeftSuper) || is_key_down(KeyCode::RightSuper);
        let shift = is_key_down(KeyCode::LeftShift) || is_key_down(KeyCode::RightShift);
        if is_key_pressed(KeyCode::Escape) {
            if self.panel != Panel::None {
                self.panel = Panel::None;
            } else {
                self.selected = None;
            }
            return;
        }
        if self.panel == Panel::Number {
            self.number_keys(b);
            return;
        }
        if self.panel == Panel::Calendar {
            if is_key_pressed(KeyCode::Left) {
                self.turn_calendar(-1);
            } else if is_key_pressed(KeyCode::Right) {
                self.turn_calendar(1);
            }
        }
        if self.panel != Panel::None {
            // A panel is open: only Esc and the mouse work, except to answer a question.
            if self.panel == Panel::Leave && is_key_pressed(KeyCode::Enter) {
                self.start(b, self.leaving);
            }
            return;
        }
        if self.paused_at.is_some() {
            if is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                self.toggle_pause();
            }
            return;
        }
        let arrows = [(KeyCode::Left, -1.0, 0.0), (KeyCode::Right, 1.0, 0.0), (KeyCode::Up, 0.0, -1.0), (KeyCode::Down, 0.0, 1.0)];
        for (key, dx, dy) in arrows {
            if is_key_pressed(key) {
                self.keyboard = true;
                self.move_focus(b, dx, dy);
                return;
            }
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
            self.keyboard = true;
            self.keyboard_activate(b);
        } else if (ctrl && shift && is_key_pressed(KeyCode::Z)) || (ctrl && is_key_pressed(KeyCode::Y)) || (!ctrl && is_key_pressed(KeyCode::Y)) {
            self.redo_move(b);
        } else if is_key_pressed(KeyCode::U) || (ctrl && is_key_pressed(KeyCode::Z)) {
            self.undo(b);
        } else if is_key_pressed(KeyCode::N) {
            self.start_or_ask(b, panels::Action::NewGame);
        } else if is_key_pressed(KeyCode::R) {
            self.restart(b);
        } else if is_key_pressed(KeyCode::P) {
            self.toggle_pause();
        } else if is_key_pressed(KeyCode::H) {
            self.show_hint();
        } else if is_key_pressed(KeyCode::W) {
            self.start_look_back();
        } else if is_key_pressed(KeyCode::M) {
            self.press(b, Button::Music);
        } else if is_key_pressed(KeyCode::S) {
            self.press(b, Button::Sound);
        } else if is_key_pressed(KeyCode::A) {
            self.auto(b);
        } else if is_key_pressed(KeyCode::D) {
            self.stock(b);
        }
    }

    fn mouse_input(&mut self, b: &Board, m: Vec2) {
        if self.finishing && (is_mouse_button_pressed(MouseButton::Left) || is_mouse_button_pressed(MouseButton::Right)) {
            self.stop_finish();
            return;
        }
        if is_mouse_button_pressed(MouseButton::Left) {
            self.keyboard = false;
            let pressed = self.note(b, get_time()).filter(|(_, area, _)| area.contains(m) && self.panel == Panel::None && self.paused_at.is_none());
            match pressed {
                Some((Note::Finish, _, _)) => {
                    self.start_finish();
                    return;
                }
                Some((Note::LookBack, _, _)) => {
                    self.sfx(Sfx::Click, 0.8);
                    self.start_look_back();
                    return;
                }
                Some((Note::Update, _, _)) => {
                    self.sfx(Sfx::Click, 0.8);
                    self.open_updates();
                    return;
                }
                _ => {}
            }
            // On a phone, an open panel covers the buttons.
            let covered = b.shape != Shape::Window && self.panel != Panel::None;
            let button = self.buttons(b).into_iter().find(|(_, area, _)| !covered && area.contains(m));
            if let Some((button, _, _)) = button {
                self.press(b, button);
                return;
            }
            if self.pending.is_some() {
                return;
            }
            if self.panel != Panel::None {
                self.panel_press(b, m);
                return;
            }
            if self.review.is_some() {
                if let Some(choice) = self.review_button(b, m) {
                    self.sfx(Sfx::Click, 0.8);
                    self.review_choice(b, choice);
                }
                return;
            }
            if self.paused_at.is_some() {
                self.toggle_pause();
                return;
            }
            if matches!(self.cascade, CascadeState::Running(_)) {
                self.cascade = CascadeState::Done; // click to skip the celebration
                return;
            }
            if self.won_at.is_some() {
                if b.shape != Shape::Window && matches!(self.cascade, CascadeState::Done) && self.win_button(b).contains(m) {
                    self.new_game(b, self.game.variant(), None, None);
                }
                return;
            }
            self.selected = None;
            match self.hit(b, m) {
                Some(Hit::Stock) => self.stock(b),
                Some(Hit::Card(pile, start, pos)) => {
                    let cards = self.game.piles()[pile][start..].to_vec();
                    let keys: HashSet<Key> = cards.iter().map(|c| c.key()).collect();
                    self.anims.retain(|a| !keys.contains(&a.card.key()));
                    self.drag = Some(Drag { pile, start, cards, grab: m - pos, begin: m, moved: false, since: get_time() });
                    self.sfx(Sfx::Pick, 0.7);
                }
                None => {}
            }
        }

        if is_mouse_button_pressed(MouseButton::Right) && self.panel == Panel::None && self.paused_at.is_none() && self.won_at.is_none() && self.drag.is_none() && self.review.is_none() {
            if let Some(Hit::Card(pile, start, _)) = self.hit(b, m) {
                self.foundation_move(b, pile, start);
            }
        }

        if self.slider.is_some() {
            if is_mouse_button_down(MouseButton::Left) {
                self.panel_drag(b, m);
            } else {
                self.slider = None;
                self.save_settings();
            }
        }

        if let Some(drag) = &mut self.drag {
            // Fingers are less steady than a mouse.
            let steady = if b.shape == Shape::Window { 5.0 } else { 9.0 };
            if !drag.moved && (m - drag.begin).length() > steady * b.ui {
                drag.moved = true;
                if b.shape != Shape::Window {
                    drag.grab.y += b.ch * 0.25; // lift the cards clear of the finger
                }
            }
        }
        // Touch and hold does what right-clicking does.
        let held = self.drag.as_ref().filter(|d| b.shape != Shape::Window && !d.moved && get_time() - d.since > HOLD_TIME).map(|d| (d.pile, d.start));
        if let Some((pile, start)) = held {
            self.drag = None;
            self.foundation_move(b, pile, start);
        }

        if is_mouse_button_released(MouseButton::Left) {
            if let Some(drag) = self.drag.take() {
                if !drag.moved {
                    self.quick_move(b, drag.pile, drag.start);
                } else {
                    let held = Some((&drag.cards[..], m - drag.grab));
                    match self.drop_target(b, &drag, m) {
                        Some(to) => {
                            let (from, start) = (drag.pile, drag.start);
                            self.perform(b, Order::Normal, 0.0, |g| g.apply(GMove::Cards { from, start, to }), held);
                        }
                        // Dropped somewhere that isn't a pile: slide back.
                        None => {
                            self.perform(b, Order::Normal, 0.0, |_| Err(String::new()), held);
                            self.message.clear();
                        }
                    }
                }
            }
        }
    }

    /// The cards that jump off in the win cascade: from the foundations (or, in TriPeaks,
    /// the waste), top cards first, taking turns between piles.
    fn cascade_cards(&self, b: &Board) -> Vec<(Card, Vec2)> {
        let piles = self.game.piles();
        let kinds: Vec<PileKind> = b.layout.spots.iter().map(|s| s.kind).collect();
        let source = if kinds.contains(&PileKind::Foundation) { PileKind::Foundation } else { PileKind::Waste };
        let mut stacks: Vec<(Vec<Card>, Vec2)> = (0..piles.len()).filter(|&p| kinds[p] == source).map(|p| (piles[p].to_vec(), b.spot(p))).collect();
        let mut out = Vec::new();
        while stacks.iter().any(|(s, _)| !s.is_empty()) {
            for (s, pos) in stacks.iter_mut() {
                if let Some(c) = s.pop() {
                    out.push((c, *pos));
                }
            }
        }
        out
    }

    /// Play the sounds and start the particle bursts whose time has come.
    fn run_effects(&mut self, b: &Board, sounds: &mut Sounds) {
        let now = get_time();
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.effects).into_iter().partition(|(at, _)| *at <= now);
        self.effects = later;
        let quiet = self.settings.animations == Animations::Minimal;
        for (_, effect) in due {
            match effect {
                Effect::Sound(sfx, volume) => {
                    if self.settings.sound {
                        sounds.play(sfx, volume * self.settings.sound_volume);
                    }
                }
                Effect::TestSound => sounds.play_test(),
                Effect::Sparkle(area) if !quiet => self.particles.sparkle(area, b.ui),
                Effect::Dust(area) if !quiet => self.particles.dust(area, b.ui),
                Effect::Confetti if !quiet => self.particles.confetti(b.ui),
                _ => {}
            }
        }
    }

    // ----- Drawing, once per frame -------------------------------------------

    fn draw(&self, b: &Board) {
        let theme = b.style.theme;
        clear_background(theme.table);
        let now = get_time();
        let m = pointer();

        if self.pending.is_some() {
            self.draw_header(b, m);
            let c = b.table.centre();
            b.text_fit("Shuffling for a deal you can win...", &Area { x: b.table.x, y: c.y - 20.0 * b.ui, w: b.table.w, h: 40.0 * b.ui }, 24.0 * b.ui, TEXT_LIGHT);
            let dots = ((now * 3.0) as usize) % 4;
            b.text_centered(&".".repeat(dots), c.x, c.y + 30.0 * b.ui, 24.0 * b.ui, TEXT_SOFT);
            return;
        }
        if self.paused_at.is_some() {
            self.draw_header(b, m);
            self.draw_paused(b);
            return;
        }

        // Cards drawn elsewhere this frame: moving, held by the mouse, or flying off.
        let mut skip: HashSet<Key> = self.anims.iter().filter(|a| !a.done(now)).map(|a| a.card.key()).collect();
        if let Some(drag) = &self.drag {
            skip.extend(drag.cards.iter().map(|c| c.key()));
        }
        match &self.cascade {
            CascadeState::Running(c) => skip.extend(c.launched.iter().copied()),
            CascadeState::Done if self.game.is_won() => {
                let piles = self.game.piles();
                for (p, s) in b.layout.spots.iter().enumerate() {
                    if matches!(s.kind, PileKind::Foundation | PileKind::Waste) {
                        skip.extend(piles[p].iter().map(|c| c.key()));
                    }
                }
            }
            _ => {}
        }

        self.draw_header(b, m);
        self.draw_piles(b, &skip);
        self.draw_scoreboard(b);
        self.draw_highlights(b, m, now);
        self.draw_review_moves(b, now);

        // Moving cards: ones still waiting to start first, then by stacking order.
        let mut moving: Vec<&Anim> = self.anims.iter().filter(|a| !a.done(now)).collect();
        moving.sort_by_key(|a| (a.start <= now, a.z));
        for a in moving {
            let (pos, face_up, squeeze) = a.current(now);
            draw_card_squeezed(b, &Card { face_up, ..a.card }, pos.x, pos.y, squeeze);
        }

        // Cards in the player's hand, with a shadow.
        if let Some(drag) = &self.drag {
            let pos = m - drag.grab;
            let run_h = b.ch + (drag.cards.len() - 1) as f32 * b.step(true);
            card_shadow(b, pos.x, pos.y, run_h, 1.0);
            for (k, card) in drag.cards.iter().enumerate() {
                draw_card(b, card, pos.x, pos.y + k as f32 * b.step(true));
            }
        }

        if let CascadeState::Running(c) = &self.cascade {
            c.draw(b);
        }
        self.particles.draw();
        self.draw_note(b, now);
        self.draw_review(b, m);

        if matches!(self.cascade, CascadeState::Done) && self.game.is_won() && self.panel == Panel::None {
            self.draw_win_panel(b);
        }
        if self.panel != Panel::None {
            self.draw_panel(b, m);
        }
    }

    fn draw_piles(&self, b: &Board, skip: &HashSet<Key>) {
        let piles = self.game.piles();
        // Empty places first, then the cards: where places overlap (Spider's finished
        // runs), an empty place must not cover the pile before it.
        for cards_pass in [false, true] {
            for (pile, cards) in piles.iter().enumerate() {
                self.draw_pile(b, skip, pile, cards, cards_pass);
            }
        }
    }

    /// One pile: its empty place (on the first pass) or its cards (on the second).
    fn draw_pile(&self, b: &Board, skip: &HashSet<Key>, pile: usize, cards: &[Card], cards_pass: bool) {
        let theme = b.style.theme;
        let piles = self.game.piles();
        let spot = b.layout.spots[pile];
        let visible: Vec<usize> = (0..cards.len()).filter(|&i| !skip.contains(&cards[i].key())).collect();
        if visible.is_empty() == cards_pass {
            return;
        }
        let positions = b.card_positions(cards, pile);
        if visible.is_empty() {
            if spot.kind == PileKind::Slot {
                return; // an emptied place in the pyramid or peaks: nothing there
            }
            let area = b.spot_area(pile);
            draw_slot(b, &area);
            match spot.marker {
                solitaire::games::Marker::Suit(s) => draw_suit(s, area.x + b.cw / 2.0, area.y + b.ch / 2.0, b.cw * 0.45, theme.slot_mark),
                solitaire::games::Marker::Letter(t) => b.text_centered(t, area.x + b.cw / 2.0, area.y + b.ch / 2.0, b.cw * 0.4, theme.slot_mark),
                solitaire::games::Marker::None => {}
            }
            if spot.kind == PileKind::Stock && self.game.can_recycle() && piles.iter().enumerate().any(|(p, c)| b.layout.spots[p].kind == PileKind::Waste && !c.is_empty()) {
                draw_circle_lines(area.x + b.cw / 2.0, area.y + b.ch / 2.0, b.cw * 0.22, 4.0 * b.ui, theme.slot_mark);
            }
            return;
        }
        match spot.fan {
            solitaire::games::Fan::Down | solitaire::games::Fan::Deals => {
                for &i in &visible {
                    draw_card(b, &cards[i], positions[i].x, positions[i].y);
                }
            }
            solitaire::games::Fan::Waste(show) => {
                // The fanned cards, on the pile of the cards under them.
                let from = cards.len().saturating_sub(show.max(1) + 1);
                let under = visible.iter().filter(|&&i| i <= from).count();
                for &i in visible.iter().filter(|&&i| i >= from) {
                    let p = positions[i];
                    let edges = i == from && draw_stack_edges(b, p.x, p.y, under);
                    draw_card_ex(b, &cards[i], p.x, p.y, !edges);
                }
            }
            solitaire::games::Fan::Stack if spot.kind == PileKind::Slot => {
                let i = *visible.last().unwrap();
                draw_card_ex(b, &cards[i], positions[i].x, positions[i].y, false);
            }
            solitaire::games::Fan::Stack => {
                // The top card, on the edges of the cards under it.
                let i = *visible.last().unwrap();
                let p = positions[i];
                let edges = draw_stack_edges(b, p.x, p.y, visible.len());
                draw_card_ex(b, &cards[i], p.x, p.y, !edges);
            }
        }
    }

    fn draw_highlights(&self, b: &Board, m: Vec2, now: f64) {
        // Hint: the cards to move (yellow) and where they go (blue), pulsing.
        if let Some((mv, at)) = self.hint {
            if now - at < HINT_TIME {
                let alpha = 0.55 + 0.45 * ((now - at) as f32 * 7.0).sin();
                let (from, to) = self.move_areas(b, mv);
                outline(b, &from, with_alpha(HIGHLIGHT, alpha));
                if let Some(to) = to {
                    outline(b, &to, with_alpha(HINT_TARGET, alpha));
                }
            }
        }
        // Where dragged cards would land, if that's allowed.
        if let Some(drag) = &self.drag {
            if drag.moved {
                if let Some(to) = self.drop_target(b, drag, m) {
                    if self.game.clone().apply(GMove::Cards { from: drag.pile, start: drag.start, to }).is_ok() {
                        let pos = b.card_positions(self.game.piles()[to], to);
                        let area = pos.last().map(|p| b.card_at(*p)).unwrap_or_else(|| b.spot_area(to));
                        outline(b, &area, HIGHLIGHT);
                    }
                }
            }
        }
        // Keyboard: cards picked up (yellow) and the focus (blue).
        let piles = self.game.piles();
        if let Some((p, i)) = self.selected {
            let pos = b.card_positions(piles[p], p);
            if i < pos.len() {
                let area = pos[i..].iter().fold(b.card_at(pos[i]), |a, q| a.union(&b.card_at(*q)));
                outline(b, &area, HIGHLIGHT);
            }
        }
        if self.keyboard {
            if let Some((p, i)) = self.focus {
                let pos = b.card_positions(piles[p], p);
                let area = pos.get(i).map(|q| {
                    // Only the visible strip of a covered card in a column.
                    let next = pos.get(i + 1).map(|n| n.y - q.y).unwrap_or(b.ch);
                    Area { x: q.x, y: q.y, w: b.cw, h: next.min(b.ch) }
                });
                let area = area.unwrap_or_else(|| b.spot_area(p));
                let pulse = 0.65 + 0.35 * ((now * 5.0) as f32).sin();
                outline(b, &area, with_alpha(FOCUS, pulse));
            }
        }
    }

    fn draw_header(&self, b: &Board, m: Vec2) {
        let theme = b.style.theme;
        match b.shape {
            Shape::Window => draw_rectangle(0.0, 0.0, screen_width(), b.header_h, theme.header),
            Shape::Upright => {
                draw_rectangle(0.0, 0.0, screen_width(), b.header_h, theme.header);
                let y = b.table.y + b.table.h;
                draw_rectangle(0.0, y, screen_width(), screen_height() - y, theme.header);
            }
            Shape::Sideways => draw_rectangle(b.table.w, 0.0, screen_width() - b.table.w, screen_height(), theme.header),
        }
        let size = BUTTON_LABEL_SIZE * b.ui;
        let buttons = self.buttons(b);
        for (button, area, label) in &buttons {
            let active = match button {
                Button::Game => matches!(self.panel, Panel::Game | Panel::Calendar),
                Button::Stats => self.panel == Panel::Stats,
                Button::Settings => self.panel == Panel::Settings,
                Button::Pause => self.paused_at.is_some(),
                _ => false,
            };
            let disabled = match button {
                _ if self.review.is_some() => matches!(button, Button::Undo | Button::Redo | Button::Hint | Button::Auto),
                Button::Undo => self.history.is_empty(),
                Button::Redo => self.redo.is_empty(),
                _ => false,
            };
            let mut color = if active { theme.button_on } else if area.contains(m) && !disabled { theme.button_hover } else { theme.button };
            let alert = if *button == Button::Undo { self.undo_alert.map(|start| (get_time() - start) as f32) } else { None };
            if let Some(t) = alert {
                // Flashing towards a warm colour, fading out over the last second.
                let fade = (UNDO_ALERT_TIME as f32 - t).clamp(0.0, 1.0);
                let pulse = (0.5 + 0.5 * (t * 2.0 * std::f32::consts::PI * 1.4).sin()) * fade;
                let warm = Color::new(0.85, 0.36, 0.20, 1.0);
                color = Color::new(color.r + (warm.r - color.r) * pulse, color.g + (warm.g - color.g) * pulse, color.b + (warm.b - color.b) * pulse, 1.0);
            }
            rounded_rect(area.x, area.y, area.w, area.h, 6.0 * b.ui, color);
            if let Some(t) = alert {
                // A ring of colour travelling round the border.
                let fade = (UNDO_ALERT_TIME as f32 - t).clamp(0.0, 1.0);
                let ring = Area { x: area.x - 2.0 * b.ui, y: area.y - 2.0 * b.ui, w: area.w + 4.0 * b.ui, h: area.h + 4.0 * b.ui };
                let n = 64;
                for i in 0..n {
                    // Each piece overlaps the next a little, so the ring has no gaps.
                    let (s0, s1) = (i as f32 / n as f32, (i as f32 + 1.4) / n as f32);
                    let (p, q) = (around_rounded_rect(&ring, 8.0 * b.ui, s0), around_rounded_rect(&ring, 8.0 * b.ui, s1));
                    draw_line(p.x, p.y, q.x, q.y, 3.0 * b.ui, with_alpha(hue_colour(s0 - t * 0.7), fade));
                }
            }
            let text_colour = if disabled { TEXT_SOFT } else { TEXT_LIGHT };
            match button {
                Button::Sound => draw_speaker(area, self.settings.sound, b.ui),
                Button::Music => draw_music_note(area, self.settings.music, b.ui),
                Button::Settings => draw_gear(area, b.ui, color),
                _ => b.text_centered(label, area.x + area.w / 2.0, area.y + area.h / 2.0, size, text_colour),
            }
        }
        if b.shape != Shape::Window {
            self.draw_phone_info(b);
            return;
        }
        // On the right: the game's name and number, or moves and time if this game
        // has no free spot on the table for them.
        let end = buttons.last().map(|(_, a, _)| a.x + a.w).unwrap_or(0.0);
        let room = screen_width() - end - 24.0 * b.ui;
        let name = match self.daily {
            Some(d) => format!("Daily challenge, {}", settings::date_with_year(d)),
            None => format!("{} #{}", self.game.variant().name(), self.seed),
        };
        let mut choices = Vec::new();
        if b.info_area().is_none() {
            let time = format_time(self.elapsed());
            choices.push(format!("{}    Moves {}    {}", name, self.game.moves(), time));
            choices.push(format!("Moves {}    {}", self.game.moves(), time));
        }
        choices.push(name);
        choices.push(self.game.variant().name().to_string());
        // Before the name, whether the game can be won: a coloured dot and a word.
        let small = size * 0.9;
        let outlook = self.outlook_shown();
        let outlook_w = outlook.map_or(0.0, |(label, _, _)| b.text_size(label, small).width + 14.0 * b.ui);
        let gap = 18.0 * b.ui;
        let mut fits = choices.iter().find(|t| b.text_size(t, size).width + outlook_w + gap <= room);
        let mut with_outlook = outlook.is_some();
        if fits.is_none() {
            fits = choices.iter().find(|t| b.text_size(t, size).width <= room);
            with_outlook = false;
        }
        if let Some(text) = fits {
            let w = b.text_size(text, size).width;
            let right = screen_width() - 14.0 * b.ui;
            b.text_centered(text, right - w / 2.0, b.header_h / 2.0, size, TEXT_SOFT);
            if let (true, Some((label, colour, alpha))) = (with_outlook, outlook) {
                let x = right - w - gap - outlook_w;
                let y = b.header_h / 2.0;
                draw_circle(x + 4.0 * b.ui, y, 4.0 * b.ui, with_alpha(colour, alpha));
                let lw = b.text_size(label, small).width;
                b.text_centered(label, x + 14.0 * b.ui + lw / 2.0, y, small, with_alpha(colour, alpha * 0.9));
            }
        }
    }

    /// Moves, score, time (and the game's own note) in the free spot on the table.
    /// The game's name, whether it can be won, moves, score and time: across the top of an
    /// upright phone, or at the top of the strip on the right.
    fn draw_phone_info(&self, b: &Board) {
        let u = b.ui;
        let name = match self.daily {
            Some(d) => format!("Daily, {}", settings::date_with_year(d)),
            None => self.game.variant().name().to_string(),
        };
        let mut facts = vec![format!("Moves {}", self.game.moves())];
        facts.extend(self.score_text().map(|s| format!("Score {}", s)));
        facts.push(format_time(self.elapsed()));
        facts.extend(self.game.status());
        let outlook = self.outlook_shown();
        let dot = |x: f32, y: f32, size: f32| {
            if let Some((label, colour, alpha)) = outlook {
                draw_circle(x + 4.0 * u, y, 4.0 * u, with_alpha(colour, alpha));
                let w = b.text_size(label, size).width;
                b.text_centered(label, x + 13.0 * u + w / 2.0, y, size, with_alpha(colour, alpha * 0.9));
            }
        };
        if b.shape == Shape::Upright {
            let w = b.text_size(&name, 17.0 * u).width;
            b.text_centered(&name, 12.0 * u + w / 2.0, 16.0 * u, 17.0 * u, TEXT_LIGHT);
            if let Some((label, _, _)) = outlook {
                dot(screen_width() - 25.0 * u - b.text_size(label, 14.0 * u).width, 16.0 * u, 14.0 * u);
            }
            // The facts, spread evenly.
            let size = 14.0 * u;
            let each = screen_width() / facts.len() as f32;
            for (i, f) in facts.iter().enumerate() {
                b.text_fit(f, &Area { x: i as f32 * each, y: 28.0 * u, w: each, h: 18.0 * u }, size, TEXT_SOFT);
            }
        } else {
            let (x, w) = (b.table.w, screen_width() - b.table.w);
            b.text_fit(&name, &Area { x, y: 8.0 * u, w, h: 22.0 * u }, 17.0 * u, TEXT_LIGHT);
            if let Some((label, _, _)) = outlook {
                let size = 13.0 * u;
                dot(x + (w - 13.0 * u - b.text_size(label, size).width) / 2.0, 39.0 * u, size);
            }
            for (i, f) in facts.iter().enumerate() {
                // Two to a line.
                let cell = Area { x: x + (i % 2) as f32 * w / 2.0, y: (52.0 + (i / 2) as f32 * 22.0) * u, w: w / 2.0, h: 20.0 * u };
                b.text_fit(f, &cell, 13.0 * u, TEXT_SOFT);
            }
        }
    }

    /// The note on whether the game can be won: its text, colour and strength. While a new
    /// position is being checked, the last answer stays, dimmed.
    fn outlook_shown(&self) -> Option<(&'static str, Color, f32)> {
        if !self.shows_outlook() {
            return None;
        }
        Some(match self.outlook() {
            Some(o) => {
                self.last_outlook.set(Some(o));
                (o.label(), o.colour(), 1.0)
            }
            None => match self.last_outlook.get() {
                Some(o) => (o.label(), o.colour(), 0.45),
                None => ("Checking", TEXT_SOFT, 0.6),
            },
        })
    }

    fn draw_scoreboard(&self, b: &Board) {
        let Some(mut area) = b.info_area() else { return };
        // Stay clear of any cards spreading into the spot (Klondike's draw-3 waste fan).
        let piles = self.game.piles();
        for (p, cards) in piles.iter().enumerate() {
            for pos in b.card_positions(cards, p) {
                let card = b.card_at(pos);
                if card.overlap(&area) > 0.0 && card.x < area.x + area.w / 2.0 {
                    let right = card.x + card.w + 6.0 * b.ui;
                    area.w -= right - area.x;
                    area.x = right;
                }
            }
        }
        if area.w <= 10.0 {
            return;
        }
        let mut lines: Vec<(&str, String)> = vec![("Moves", self.game.moves().to_string())];
        if let Some(s) = self.score_text() {
            lines.push(("Score", s));
        }
        lines.push(("Time", format_time(self.elapsed())));
        let extra = self.game.status();
        let texts: Vec<String> = lines.iter().map(|(l, v)| format!("{} {}", l, v)).chain(extra.clone()).collect();
        let mut size = (17.0 * b.ui).min(b.cw * 0.16);
        let widest = texts.iter().map(|t| b.text_size(t, size).width).fold(0.0, f32::max);
        if widest > area.w {
            size *= area.w / widest;
        }
        let line_h = size * 1.55;
        let cx = area.x + area.w / 2.0;
        let mut cy = area.y + area.h / 2.0 - line_h * (texts.len() as f32 - 1.0) / 2.0;
        for (i, text) in texts.iter().enumerate() {
            let d = b.text_size(text, size);
            let x = cx - d.width / 2.0;
            let baseline = cy - d.height / 2.0 + d.offset_y;
            match lines.get(i) {
                Some((label, value)) => {
                    let label_w = b.text_size(&format!("{} ", label), size).width;
                    b.text(label, x, baseline, size, TEXT_SOFT);
                    b.text(value, x + label_w, baseline, size, TEXT_LIGHT);
                }
                None => b.text(text, x, baseline, size, TEXT_SOFT),
            }
            cy += line_h;
        }
    }

    /// What the strip at the bottom of the window shows now, where, and at what size.
    fn note(&self, b: &Board, now: f64) -> Option<(Note<'_>, Area, f32)> {
        let note = if self.review.is_some() {
            return None;
        } else if !self.message.is_empty() && now - self.message_at < MESSAGE_TIME {
            Note::Text(self.message.as_str())
        } else if self.won_at.is_some() {
            return None;
        } else if self.finishing {
            Note::Text(wording("Finishing the game... (click or press a key to stop)", "Finishing the game... (tap to stop)"))
        } else if self.selected.is_some() {
            Note::Text("Move to where the cards should go and press Enter (Esc lets go).")
        } else if self.ready_to_finish() {
            Note::Finish
        } else if self.game.can_auto_finish() {
            Note::Text(wording("Everything is in order. Press Auto (or A) to finish.", "Everything is in order. Tap Auto to finish."))
        } else if self.look_back.is_some() {
            Note::Text("Looking back through your moves...")
        } else if self.offers_look_back() && (self.stuck || b.shape != Shape::Sideways) {
            Note::LookBack // on its side, a phone has no room for it below the cards
        } else if self.stuck {
            Note::Text("No useful moves left. Try Undo, or start a new game.")
        } else if !self.sound_working && now < 12.0 {
            Note::Text(wording("Sound isn't working on this computer. Open Stats for details.", "Sound isn't working. Open Stats for details."))
        } else if self.updates.noticed_at.is_some_and(|at| now - at < UPDATE_NOTE_TIME) {
            Note::Update
        } else {
            return None;
        };
        let text = note.text();
        let room = b.table.w - if b.shape == Shape::Window { 60.0 } else { 44.0 } * b.ui;
        let natural = b.text_size(text, 19.0 * b.ui).width;
        let size = 19.0 * b.ui * (room / natural).min(1.0);
        let w = b.text_size(text, size).width + 36.0 * b.ui;
        let h = 38.0 * b.ui;
        let area = Area { x: b.table.x + (b.table.w - w) / 2.0, y: b.table.y + b.table.h - h - 10.0 * b.ui, w, h };
        Some((note, area, size))
    }

    /// The message strip at the bottom of the window. When the game can finish itself,
    /// it's a button.
    fn draw_note(&self, b: &Board, now: f64) {
        let Some((note, a, size)) = self.note(b, now) else { return };
        let theme = b.style.theme;
        let colour = match note {
            Note::Finish | Note::LookBack | Note::Update if a.contains(pointer()) => theme.button_hover,
            Note::Finish | Note::Update => theme.button_on,
            Note::LookBack => theme.button,
            Note::Text(_) => theme.panel,
        };
        rounded_rect(a.x, a.y, a.w, a.h, a.h / 2.0, colour);
        b.text_centered(note.text(), a.x + a.w / 2.0, a.y + a.h / 2.0, size, TEXT_LIGHT);
    }

    fn draw_paused(&self, b: &Board) {
        let (w, h) = ((420.0 * b.ui).min(b.table.w - 40.0 * b.ui), 170.0 * b.ui);
        let middle = if b.shape == Shape::Window { vec2(screen_width() / 2.0, screen_height() / 2.0) } else { b.table.centre() };
        let (x, y, cx) = (middle.x - w / 2.0, middle.y - h / 2.0, middle.x);
        rounded_rect(x, y, w, h, 16.0 * b.ui, b.style.theme.panel);
        b.text_centered("Paused", cx, y + 50.0 * b.ui, 40.0 * b.ui, HIGHLIGHT);
        b.text_centered(&format!("Time so far: {}", format_time(self.elapsed())), cx, y + 98.0 * b.ui, 20.0 * b.ui, TEXT_LIGHT);
        b.text_centered(wording("Click anywhere or press P to continue", "Tap anywhere to continue"), cx, y + 136.0 * b.ui, 17.0 * b.ui, TEXT_SOFT);
    }

    fn draw_win_panel(&self, b: &Board) {
        let (sw, sh) = (screen_width(), screen_height());
        let u = b.ui;
        let t = b.table;
        draw_rectangle(t.x, t.y, t.w, t.h, DIM_SCREEN);
        let (w, h) = ((470.0 * u).min(t.w - 40.0 * u), 250.0 * u);
        let (x, y) = if b.shape == Shape::Window { ((sw - w) / 2.0, (sh - h) / 2.0) } else { (t.centre().x - w / 2.0, t.centre().y - h / 2.0) };
        let mid = x + w / 2.0;
        rounded_rect(x, y, w, h, 16.0 * u, b.style.theme.panel);
        let title = if self.daily.is_some() { "Daily challenge done!" } else { "You won!" };
        b.text_fit(title, &Area { x, y: y + 27.0 * u, w, h: 50.0 * u }, 42.0 * u, HIGHLIGHT);
        let area = |yy: f32| Area { x, y: y + yy * u - 15.0 * u, w, h: 30.0 * u };
        let name = format!("{} #{}", self.game.variant().name(), self.seed);
        b.text_fit(&format!("{}: {} moves in {}", name, self.game.moves(), format_time(self.elapsed())), &area(104.0), 21.0 * u, TEXT_LIGHT);
        let mut line = match (self.score_text(), self.game.score_is_money()) {
            (Some(s), true) => format!("Vegas: {}   (total {})", s, format_money(self.stats.vegas_bank)),
            (Some(s), false) => format!("Score: {}", s),
            (None, _) => String::new(),
        };
        if let (Some(date), true) = (self.daily, self.daily_late) {
            line = format!("{}   (daily challenges won: {})", settings::date_with_year(date), self.stats.daily_wins);
        } else if self.daily.is_some() {
            line = format!("Daily streak: {} day{}", self.stats.daily_streak, if self.stats.daily_streak == 1 { "" } else { "s" });
        }
        b.text_fit(&line, &area(142.0), 20.0 * u, TEXT_LIGHT);
        if b.shape == Shape::Window {
            b.text_fit("Press N for a new game, or open Game for something else", &area(200.0), 17.0 * u, TEXT_SOFT);
        } else {
            let a = self.win_button(b);
            rounded_rect(a.x, a.y, a.w, a.h, 8.0 * u, b.style.theme.button_on);
            b.text_centered("New game", mid, a.y + a.h / 2.0, 19.0 * u, TEXT_LIGHT);
        }
    }

    /// The New game button on the win panel (on a phone).
    fn win_button(&self, b: &Board) -> Area {
        let (u, c) = (b.ui, b.table.centre());
        Area { x: c.x - 85.0 * u, y: c.y + 50.0 * u, w: 170.0 * u, h: 48.0 * u }
    }
}

/// The card with this key, wherever it is in the game.
fn card_of(game: &AnyGame, k: Key) -> Card {
    game.piles().iter().flat_map(|p| p.iter()).find(|c| c.key() == k).copied().unwrap_or(Card { rank: k.1, suit: SUITS[k.0], face_up: true, deck: k.2 })
}

/// Command-line option: `--seed N` replays a deal of the last game played.
fn seed_option() -> Option<u64> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "--seed").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

/// Where the mouse is, for highlighting what's under it. On a touch screen there's only
/// something there while a finger is down.
fn pointer() -> Vec2 {
    if phone::is_phone() && !is_mouse_button_down(MouseButton::Left) {
        return vec2(-1.0e6, -1.0e6);
    }
    mouse_position().into()
}

#[macroquad::main(window_conf)]
async fn main() {
    phone::record_crashes();
    let font = load_ttf_font_from_bytes(FONT_BYTES).expect("the bundled font should load");
    let style = |s: &Settings| Style { theme: Theme::new(s.table), back: s.back, four_colour: s.four_colour, large_text: s.large_text, card_style: s.card_style };
    {
        // Something to look at while the sounds and music are made (a moment, once).
        let (s, _) = settings::load();
        let blank = AnyGame::new(Variant::Klondike, 1, &Options::default());
        let b = Board::new(&font, &blank, style(&s));
        clear_background(Theme::new(s.table).table);
        phone::ask_for_next_frame();
        b.text_centered("Shuffling the deck...", screen_width() / 2.0, screen_height() / 2.0, 26.0 * b.ui, TEXT_LIGHT);
        next_frame().await;
    }
    let mut sounds = Sounds::load().await;
    let mut app = {
        let (s, _) = settings::load();
        let blank = AnyGame::new(s.variant, 1, &s.options);
        App::new(&Board::new(&font, &blank, style(&s)), seed_option())
    };
    app.sound_working = sounds.working;
    app.sound_status = sounds.status.clone();
    let mut away_since: Option<f64> = None;
    loop {
        if phone::on_screen() {
            if let Some(at) = away_since.take() {
                app.back_from_background(get_time() - at);
            }
            phone::ask_for_next_frame();
        } else if away_since.is_none() {
            // Leaving the screen: save, since Android may close the app at any time. No
            // more frames come after this one until the app is back.
            away_since = Some(get_time());
            app.save_current();
            app.save_settings();
        }
        let board = Board::new(&font, &app.game, app.style());
        app.update(&board, &mut sounds);
        // The game may have changed (a new deal or game): draw with a fresh layout.
        let board = Board::new(&font, &app.game, app.style());
        app.draw(&board);
        sounds.update_music(app.settings.music, app.settings.music_volume).await;
        next_frame().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_sizes_are_right() {
        let _ = make_icon(); // would panic if a size were wrong
        let ico = icon::ico_file(&[16, 32, 48, 256]);
        assert_eq!(&ico[0..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 4);
    }

    #[test]
    fn money_format() {
        assert_eq!(format_money(-52), "-$52");
        assert_eq!(format_money(208), "$208");
    }
}
