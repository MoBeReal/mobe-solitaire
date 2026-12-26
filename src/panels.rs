//! The Game menu, Settings, Statistics and Rules panels.
//!
//! Each panel is described as a list of widgets (where they are and what they do);
//! the same list is used to draw it and to handle clicks, so the two always agree.

use crate::board::{Area, Board};
use crate::draw::*;
use crate::settings::{self, Animations, CardStyle};
use crate::phone::{is_phone, wording};
use crate::sound::Sfx;
use crate::update::{self, State};
use crate::{format_money, format_time, App, Panel};
use macroquad::prelude::*;
use solitaire::games::{Options, Variant};
use solitaire::Scoring;
use std::collections::BTreeSet;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    Nothing,
    Close,
    Games,
    Choose(Variant),
    NewGame,
    Restart,
    LookBack,
    Daily,
    Calendar,
    Month(i64),
    PlayDay(u32),
    Rules,
    ByNumber,
    Updates,
    CheckUpdates(bool),
    CheckNow,
    Update,
    ReleasePage,
    NumberGame(Variant),
    NumberDraw(usize),
    NumberScoring(Scoring),
    NumberSuits(u8),
    Digit(char),
    EraseDigit,
    ClearDigits,
    PlayNumber,
    Draw(usize),
    Scoring(Scoring),
    Suits(u8),
    Winnable(bool),
    ShowWinnable(bool),
    AutoMove(bool),
    Music(bool),
    Sound(bool),
    MusicVolume,
    SoundVolume,
    Anim(Animations),
    Celebration(bool),
    Table(usize),
    Back(usize),
    FourColour(bool),
    Large(bool),
    CardStyle(settings::CardStyle),
    TestSound,
    StatsLevel(Option<&'static str>),
    ResetStats,
    /// Yes, drop the game in progress and start the new one.
    Leave,
}

/// Deal numbers have up to nine digits, like the ones the game picks itself.
const MAX_DIGITS: usize = 9;

/// The "Play a deal by number" panel: which game, which options and the number so far.
pub struct NumberEntry {
    pub variant: Variant,
    pub options: Options,
    digits: String,
}

impl NumberEntry {
    pub fn new(variant: Variant, options: Options) -> NumberEntry {
        NumberEntry { variant, options, digits: String::new() }
    }

    /// The number entered, if there is one.
    pub fn number(&self) -> Option<u64> {
        self.digits.parse().ok()
    }

    fn add(&mut self, digit: char) {
        if self.digits == "0" {
            self.digits.clear();
        }
        if digit.is_ascii_digit() && self.digits.len() < MAX_DIGITS {
            self.digits.push(digit);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Title,
    Label,
    Note,
    Value,
    Entry { empty: bool },
    Button { on: bool },
    Slider(f32),
    TableSwatch(usize, bool),
    BackSwatch(usize, bool),
    WeekDay,
    Day { won: bool, today: bool, open: bool },
}

struct Widget {
    area: Area,
    look: Look,
    text: String,
    action: Action,
}

/// Lays out rows of widgets inside a panel.
struct Rows<'a, 'b> {
    b: &'a Board<'b>,
    x: f32,
    w: f32,
    y: f32,
    u: f32,
    /// Where a second column should start, if there must be one (otherwise wherever suits).
    split: Option<f32>,
    out: Vec<Widget>,
}

const NOTE_SIZE: f32 = 14.5;
const SLIDER_VALUE_W: f32 = 62.0;

impl<'a, 'b> Rows<'a, 'b> {
    fn new(b: &'a Board<'b>, panel: &Area) -> Rows<'a, 'b> {
        let u = b.ui;
        Rows { b, x: panel.x + 22.0 * u, w: panel.w - 44.0 * u, y: panel.y + 16.0 * u, u, split: None, out: Vec::new() }
    }

    /// The finished panel: as tall as its contents, centred below the header.
    fn finish(mut self, mut panel: Area) -> (Area, Vec<Widget>) {
        let mut h = self.y - panel.y + 10.0 * self.u;
        let room = screen_height() - self.b.panel_top;
        if h > room && is_phone() {
            h = self.two_columns(&mut panel);
        }
        let y = self.b.panel_top + ((room - h) / 2.0).max(8.0 * self.u);
        let shift = y - panel.y;
        for w in &mut self.out {
            w.area.y += shift;
        }
        (Area { y, h, ..panel }, self.out)
    }

    /// Too tall for a phone on its side: move the lower half of the rows (below the title)
    /// into a second column, widening the panel. Returns the new height.
    fn two_columns(&mut self, panel: &mut Area) -> f32 {
        let gap = 24.0 * self.u;
        let first = self.out.iter().filter(|w| w.look != Look::Title).map(|w| w.area.y).fold(f32::MAX, f32::min);
        // Start the second column at the row that leaves the taller column shortest.
        let taller = |split: f32| (split - first).max(self.y - split);
        let best_split = || self.out.iter().map(|w| w.area.y).filter(|&y| y > first).fold(self.y, |best, y| if taller(y) < taller(best) { y } else { best });
        let split = self.split.unwrap_or_else(best_split);
        let wide = 2.0 * self.w + gap;
        for w in &mut self.out {
            if w.look == Look::Title {
                w.area.w = wide;
            } else if w.area.y >= split - 0.5 {
                w.area.x += self.w + gap;
                w.area.y -= split - first;
            }
        }
        let widened = self.w + gap;
        panel.w += widened;
        panel.x -= widened / 2.0;
        for w in &mut self.out {
            w.area.x -= widened / 2.0;
        }
        let bottom = self.out.iter().map(|w| w.area.y + w.area.h).fold(0.0, f32::max);
        bottom - panel.y + 14.0 * self.u
    }

    fn push(&mut self, area: Area, look: Look, text: impl Into<String>, action: Action) {
        self.out.push(Widget { area, look, text: text.into(), action });
    }

    fn title(&mut self, text: &str) {
        let a = Area { x: self.x, y: self.y, w: self.w, h: 40.0 * self.u };
        self.push(a, Look::Title, text, Action::Nothing);
        self.y += 46.0 * self.u;
    }

    /// A paragraph of small text, wrapped to the panel's width.
    fn note(&mut self, text: &str) {
        let size = NOTE_SIZE * self.u;
        let mut line = String::new();
        let mut lines = Vec::new();
        for word in text.split_whitespace() {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{} {}", line, word) };
            if self.b.text_size(&candidate, size).width > self.w && !line.is_empty() {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
        for l in lines {
            let a = Area { x: self.x, y: self.y, w: self.w, h: 21.0 * self.u };
            self.push(a, Look::Note, l, Action::Nothing);
            self.y += 21.0 * self.u;
        }
        self.y += 3.0 * self.u;
    }

    /// A full-width button (or several side by side).
    fn buttons(&mut self, items: &[(&str, Action, bool)]) {
        let gap = 8.0 * self.u;
        let w = (self.w - gap * (items.len() as f32 - 1.0)) / items.len() as f32;
        for (i, (text, action, on)) in items.iter().enumerate() {
            let a = Area { x: self.x + i as f32 * (w + gap), y: self.y, w, h: 34.0 * self.u };
            self.push(a, Look::Button { on: *on }, *text, *action);
        }
        self.y += 42.0 * self.u;
    }

    /// The box showing the number being entered.
    fn entry(&mut self, digits: &str) {
        let a = Area { x: self.x, y: self.y, w: self.w, h: 40.0 * self.u };
        let text = if digits.is_empty() { wording("Type the deal's number", "Enter the deal's number").to_string() } else { format!("#{}", digits) };
        self.push(a, Look::Entry { empty: digits.is_empty() }, text, Action::Nothing);
        self.y += 48.0 * self.u;
    }

    /// A label on the left and a choice of options on the right.
    fn choice(&mut self, label: &str, items: &[(&str, Action, bool)]) {
        let h = 30.0 * self.u;
        let label_w = self.w * 0.46;
        self.push(Area { x: self.x, y: self.y, w: label_w, h }, Look::Label, label, Action::Nothing);
        let gap = 5.0 * self.u;
        let room = self.w - label_w;
        let w = (room - gap * (items.len() as f32 - 1.0)) / items.len() as f32;
        for (i, (text, action, on)) in items.iter().enumerate() {
            let a = Area { x: self.x + label_w + i as f32 * (w + gap), y: self.y, w, h };
            self.push(a, Look::Button { on: *on }, *text, *action);
        }
        self.y += h + 7.0 * self.u;
    }

    fn on_off(&mut self, label: &str, value: bool, make: fn(bool) -> Action) {
        self.choice(label, &[("Off", make(false), !value), ("On", make(true), value)]);
    }

    /// A label, an on/off switch and a volume slider.
    fn volume(&mut self, label: &str, on: bool, make: fn(bool) -> Action, level: f32, slider: Action) {
        let h = 30.0 * self.u;
        let label_w = self.w * 0.30;
        self.push(Area { x: self.x, y: self.y, w: label_w, h }, Look::Label, label, Action::Nothing);
        let sw = 46.0 * self.u;
        let toggle = Area { x: self.x + label_w, y: self.y, w: sw, h };
        self.push(toggle, Look::Button { on }, if on { "On" } else { "Off" }, make(!on));
        let sx = toggle.x + sw + 12.0 * self.u;
        let a = Area { x: sx, y: self.y, w: self.x + self.w - sx, h };
        self.push(a, Look::Slider(level), format!("{}%", (level * 100.0).round()), slider);
        self.y += h + 7.0 * self.u;
    }

    fn swatches(&mut self, label: &str, count: usize, selected: usize, backs: bool) {
        let h = 34.0 * self.u;
        let label_w = self.w * 0.46;
        self.push(Area { x: self.x, y: self.y, w: label_w, h }, Look::Label, label, Action::Nothing);
        let gap = 6.0 * self.u;
        let room = self.w - label_w;
        let w = ((room - gap * (count as f32 - 1.0)) / count as f32).min(h * 1.3);
        for i in 0..count {
            let a = Area { x: self.x + label_w + i as f32 * (w + gap), y: self.y, w, h };
            if backs {
                self.push(a, Look::BackSwatch(i, i == selected), CARD_BACKS[i].0, Action::Back(i));
            } else {
                self.push(a, Look::TableSwatch(i, i == selected), TABLE_COLOURS[i].0, Action::Table(i));
            }
        }
        self.y += h + 7.0 * self.u;
    }

    /// A label with a value on the right (statistics).
    fn stat(&mut self, label: &str, value: String) {
        let h = 26.0 * self.u;
        self.push(Area { x: self.x, y: self.y, w: self.w * 0.6, h }, Look::Label, label, Action::Nothing);
        self.push(Area { x: self.x + self.w * 0.6, y: self.y, w: self.w * 0.4, h }, Look::Value, value, Action::Nothing);
        self.y += h + 2.0 * self.u;
    }

    /// A month of daily challenges, a row per week from Monday. Always six rows, so that
    /// what's below stays put from month to month.
    fn month(&mut self, month: u32, today: u32, won: &BTreeSet<u32>) {
        let gap = 5.0 * self.u;
        let w = (self.w - 6.0 * gap) / 7.0;
        let h = 36.0 * self.u;
        let x = self.x;
        let column = |i: usize| x + i as f32 * (w + gap);
        for (i, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].iter().enumerate() {
            self.push(Area { x: column(i), y: self.y, w, h: 20.0 * self.u }, Look::WeekDay, *name, Action::Nothing);
        }
        self.y += 24.0 * self.u;
        let first = settings::weekday(month);
        let days = settings::to_days(settings::next_month(month, 1)) - settings::to_days(month);
        for k in 0..days as usize {
            let date = month + k as u32;
            let cell = first + k;
            let a = Area { x: column(cell % 7), y: self.y + (cell / 7) as f32 * (h + gap), w, h };
            let open = date <= today;
            let look = Look::Day { won: won.contains(&date), today: date == today, open };
            self.push(a, look, (k + 1).to_string(), if open { Action::PlayDay(date) } else { Action::Nothing });
        }
        self.y += 6.0 * (h + gap) + 3.0 * self.u;
    }

    fn gap(&mut self, px: f32) {
        self.y += px * self.u;
    }
}

impl App {
    /// The panel's frame: centred below the header, as tall as it needs.
    fn panel_area(&self, b: &Board, width: f32, height: f32) -> Area {
        let (sw, sh) = (screen_width(), screen_height());
        // On a phone, always as wide as an upright one allows (on its side there may be two
        // columns of this width).
        let width = if is_phone() { 378.0 } else { width };
        let w = (width * b.ui).min(sw - 20.0 * b.ui);
        let h = (height * b.ui).min(sh - b.panel_top - 16.0 * b.ui);
        Area { x: (sw - w) / 2.0, y: b.panel_top + ((sh - b.panel_top - h) / 2.0).max(8.0 * b.ui), w, h }
    }

    fn widgets(&self, b: &Board) -> (Area, Vec<Widget>) {
        let s = &self.settings;
        match self.panel {
            Panel::Game => {
                let panel = self.panel_area(b, 440.0, 450.0);
                let mut r = Rows::new(b, &panel);
                r.title("Games");
                let current = self.game.variant();
                for pair in Variant::ALL.chunks(2) {
                    let items: Vec<(&str, Action, bool)> = pair.iter().map(|v| (v.name(), Action::Choose(*v), *v == current && self.daily.is_none())).collect();
                    r.buttons(&items);
                }
                r.gap(6.0);
                r.buttons(&[("New game", Action::NewGame, false), ("Restart deal", Action::Restart, false)]);
                if current.has_solver() {
                    r.buttons(&[("Where did the win slip away?", Action::LookBack, false)]);
                }
                let today = settings::today();
                let done = self.stats.daily_days.contains(&today);
                let daily = format!("Daily challenge, {}{}", settings::short_date(today), if done { "  (done)" } else { "" });
                r.buttons(&[(&daily, Action::Daily, self.daily == Some(today))]);
                r.buttons(&[("Past daily challenges", Action::Calendar, false)]);
                r.buttons(&[("Play a deal by number", Action::ByNumber, false)]);
                let newer = self.updates.newer.is_some();
                r.buttons(&[("How to play", Action::Rules, false), (if newer { "Update available" } else { "Updates" }, Action::Updates, newer)]);
                r.buttons(&[("Close", Action::Close, false)]);
                if self.pending.is_none() {
                    r.note(&format!("This deal: {}", self.deal_name()));
                }
                r.note(&format!("MoBe Solitaire {}", update::VERSION));
                r.finish(panel)
            }
            Panel::Number => {
                let panel = self.panel_area(b, 440.0, 560.0);
                let mut r = Rows::new(b, &panel);
                r.title("Play a deal by number");
                let e = &self.entry;
                for row in Variant::ALL.chunks(3) {
                    let items: Vec<(&str, Action, bool)> = row.iter().map(|v| (v.name(), Action::NumberGame(*v), *v == e.variant)).collect();
                    r.buttons(&items);
                }
                let o = &e.options;
                match e.variant {
                    Variant::Klondike => {
                        r.choice("Draw", &[("1", Action::NumberDraw(1), o.draw_count == 1), ("3", Action::NumberDraw(3), o.draw_count == 3)]);
                        r.choice(
                            "Scoring",
                            &[("Standard", Action::NumberScoring(Scoring::Standard), o.scoring == Scoring::Standard), ("Vegas", Action::NumberScoring(Scoring::Vegas), o.scoring == Scoring::Vegas)],
                        );
                    }
                    Variant::Spider => {
                        r.choice("Suits", &[("1", Action::NumberSuits(1), o.spider_suits == 1), ("2", Action::NumberSuits(2), o.spider_suits == 2), ("4", Action::NumberSuits(4), o.spider_suits == 4)]);
                    }
                    _ => {}
                }
                r.entry(&e.digits);
                for row in [["1", "2", "3"], ["4", "5", "6"], ["7", "8", "9"]] {
                    r.buttons(&row.map(|d| (d, Action::Digit(d.chars().next().unwrap_or('0')), false)));
                }
                r.buttons(&[("Clear", Action::ClearDigits, false), ("0", Action::Digit('0'), false), ("Erase", Action::EraseDigit, false)]);
                r.gap(4.0);
                r.buttons(&[("Play", Action::PlayNumber, e.number().is_some()), ("Close", Action::Close, false)]);
                r.finish(panel)
            }
            Panel::Updates => {
                let panel = self.panel_area(b, 440.0, 340.0);
                let mut r = Rows::new(b, &panel);
                r.title("Updates");
                let up = &self.updates;
                r.stat("This version", update::VERSION.to_string());
                let latest = match (&up.newer, &up.state) {
                    (Some(release), _) => release.version.clone(),
                    (None, State::UpToDate) => update::VERSION.to_string(),
                    _ => "-".to_string(),
                };
                r.stat("Latest version", latest);
                r.gap(4.0);
                let has_file = up.newer.as_ref().is_some_and(|release| release.file.is_some());
                r.note(match &up.state {
                    State::Idle => "Look for a new version of the game.",
                    State::Checking => "Looking for a new version...",
                    State::UpToDate => "You have the latest version.",
                    State::Found | State::Downloading if has_file => wording(
                        "The game restarts by itself when the update is ready, and keeps your game and statistics.",
                        "Android asks before it installs the update. Your game and statistics are kept.",
                    ),
                    State::Found | State::Downloading => "A new version is out. Get it from the release page.",
                    State::Ready => "Install it when Android asks. The first time, Android also asks to allow installs from this game.",
                    State::Installed => "The update is in place. Close the game and open it again.",
                    State::Failed(why) => why,
                });
                r.gap(4.0);
                let percent = format!("Downloading... {}%", (up.progress() * 100.0) as u32);
                match &up.state {
                    State::Checking => r.buttons(&[("Checking...", Action::Nothing, false)]),
                    State::Downloading => r.buttons(&[(&percent, Action::Nothing, false)]),
                    State::Installed => {}
                    State::Ready => r.buttons(&[("Install", Action::Update, true)]),
                    _ if has_file => r.buttons(&[("Update now", Action::Update, true)]),
                    _ => r.buttons(&[("Check now", Action::CheckNow, false)]),
                }
                r.buttons(&[(if up.newer.is_some() { "What's new" } else { "Release page" }, Action::ReleasePage, false)]);
                r.gap(4.0);
                r.on_off("Check at start", s.check_updates, Action::CheckUpdates);
                r.note("Checking asks GitHub for the latest version. Nothing about you or your games is sent.");
                r.gap(4.0);
                r.buttons(&[("Back", Action::Games, false), ("Close", Action::Close, false)]);
                r.finish(panel)
            }
            Panel::Settings => {
                let panel = self.panel_area(b, 560.0, 640.0);
                let mut r = Rows::new(b, &panel);
                r.title("Settings");
                let o = &s.options;
                r.choice("Klondike: draw", &[("1", Action::Draw(1), o.draw_count == 1), ("3", Action::Draw(3), o.draw_count == 3)]);
                r.choice(
                    "Klondike: scoring",
                    &[("Standard", Action::Scoring(Scoring::Standard), o.scoring == Scoring::Standard), ("Vegas", Action::Scoring(Scoring::Vegas), o.scoring == Scoring::Vegas)],
                );
                r.choice("Spider: suits", &[("1", Action::Suits(1), o.spider_suits == 1), ("2", Action::Suits(2), o.spider_suits == 2), ("4", Action::Suits(4), o.spider_suits == 4)]);
                r.on_off("Winnable deals only", s.winnable, Action::Winnable);
                r.on_off("Show if winnable", s.show_winnable, Action::ShowWinnable);
                r.on_off(wording("Auto-move to foundations", "Auto-move cards"), s.auto_move, Action::AutoMove);
                r.volume("Music", s.music, Action::Music, s.music_volume, Action::MusicVolume);
                r.volume("Sound effects", s.sound, Action::Sound, s.sound_volume, Action::SoundVolume);
                r.choice(
                    "Animations",
                    &[
                        ("Full", Action::Anim(Animations::Full), s.animations == Animations::Full),
                        ("Fast", Action::Anim(Animations::Fast), s.animations == Animations::Fast),
                        ("Minimal", Action::Anim(Animations::Minimal), s.animations == Animations::Minimal),
                    ],
                );
                r.on_off("Win celebration", s.celebration, Action::Celebration);
                r.swatches("Table colour", TABLE_COLOURS.len(), s.table, false);
                r.choice(
                    "Card style",
                    &[
                        ("Classic", Action::CardStyle(CardStyle::Classic), s.card_style == CardStyle::Classic),
                        ("Simple", Action::CardStyle(CardStyle::Simple), s.card_style == CardStyle::Simple),
                        ("Large", Action::CardStyle(CardStyle::LargeIndex), s.card_style == CardStyle::LargeIndex),
                    ],
                );
                r.swatches("Card back", CARD_BACKS.len(), s.back, true);
                r.on_off("Four-colour deck", s.four_colour, Action::FourColour);
                r.choice("Text size", &[("Normal", Action::Large(false), !s.large_text), ("Large", Action::Large(true), s.large_text)]);
                r.gap(4.0);
                r.buttons(&[("Close", Action::Close, false)]);
                r.finish(panel)
            }
            Panel::Stats => {
                let panel = self.panel_area(b, 440.0, 610.0);
                let mut r = Rows::new(b, &panel);
                let v = self.game.variant();
                r.title(&format!("{} statistics", v.name()));
                let levels = v.levels();
                let level = self.stats_level.filter(|_| levels.len() > 1);
                if levels.len() > 1 {
                    let mut items = vec![("All", Action::StatsLevel(None), level.is_none())];
                    items.extend(levels.iter().map(|(key, label)| (*label, Action::StatsLevel(Some(key)), level == Some(*key))));
                    r.buttons(&items);
                }
                let g = level.map_or_else(|| self.stats.get(v), |l| self.stats.get_level(v, l));
                let (tracked_played, tracked_won) = self.stats.tracked(v);
                let rate = (g.won * 100 + g.played / 2).checked_div(g.played).unwrap_or(0);
                let none = || "-".to_string();
                r.stat("Games played", g.played.to_string());
                r.stat("Games won", format!("{}  ({}%)", g.won, rate));
                // Hints weren't kept at first, so this is out of the wins since they are.
                let known = if level.is_some() { g.won } else { tracked_won };
                r.stat("Won without hints", if known > 0 { format!("{} of {}", g.won_no_hints, known) } else { none() });
                r.stat("Current streak", g.streak.to_string());
                r.stat("Best streak", g.best_streak.to_string());
                r.stat("Fastest win", g.best_time.map(|t| format_time(t as u64)).unwrap_or_else(none));
                r.stat("Fewest moves", g.best_moves.map(|t| t.to_string()).unwrap_or_else(none));
                if v != Variant::FreeCell {
                    r.stat("Best score", g.best_score.map(|t| t.to_string()).unwrap_or_else(none));
                }
                if v == Variant::Klondike {
                    // Every level has the same rows, so the buttons stay put when switching.
                    let vegas = level.map_or(true, |l| l.starts_with("vegas"));
                    r.stat("Vegas total", if vegas { format_money(self.stats.vegas_bank) } else { none() });
                }
                let earlier = self.stats.get(v).played.saturating_sub(tracked_played);
                if earlier > 0 {
                    let games = if earlier == 1 { "1 earlier game".to_string() } else { format!("{} earlier games", earlier) };
                    r.note(&if levels.len() > 1 {
                        format!("{} from before levels and hints were tracked: counted under All only.", games)
                    } else {
                        format!("{} from before hints were tracked.", games)
                    });
                }
                r.gap(6.0);
                let st = &self.stats;
                r.stat("Daily challenges won", st.daily_wins.to_string());
                r.stat("Daily streak (best)", format!("{}  ({})", st.daily_streak, st.daily_best));
                r.gap(6.0);
                r.stat("Sound", if self.sound_working { "Working" } else { "Not working" }.to_string());
                r.note(&self.sound_status);
                r.gap(4.0);
                let reset = if self.confirm_reset { wording("Click again to reset", "Tap to confirm").to_string() } else { format!("Reset all {}", v.name()) };
                r.buttons(&[("Play test sound", Action::TestSound, false), (&reset, Action::ResetStats, false)]);
                r.buttons(&[("Close", Action::Close, false)]);
                r.finish(panel)
            }
            Panel::Rules => {
                let panel = self.panel_area(b, 600.0, 520.0);
                let mut r = Rows::new(b, &panel);
                let v = self.game.variant();
                r.title(&format!("How to play {}", v.name()));
                let rules = v.rules().join(" ");
                r.note(&if is_phone() { rules.replace("Click", "Tap").replace("click", "tap") } else { rules });
                r.gap(10.0);
                if is_phone() {
                    r.note("Drag cards, or tap a card to send it to the best place. Touch and hold a card to send it to its foundation. Tap the stock to draw.");
                    r.note("Turn the phone on its side for a wider table.");
                } else {
                    r.note("Drag cards, or click a card to send it to the best place. Right-click a card to send it to its foundation.");
                    r.note("Keyboard: the arrow keys choose a card, and Enter (or Space) picks it up and puts it down.");
                    r.note("Keys: D draw, U undo, Y redo, H hint, W where the win slipped away, A auto, F finish, N new game, R restart, P pause, M music, S sound effects, Esc closes panels.");
                }
                r.gap(10.0);
                r.buttons(&[("Close", Action::Close, false)]);
                r.finish(panel)
            }
            Panel::Calendar => {
                let panel = self.panel_area(b, 440.0, 520.0);
                let mut r = Rows::new(b, &panel);
                let (month, today) = (self.calendar_month, settings::today());
                r.title(&format!("{} {}", settings::month_name(month), month / 10_000));
                r.month(month, today, &self.stats.daily_days);
                r.split = Some(r.y);
                let name = |step: i64| settings::month_name(settings::next_month(month, step));
                let (before, after) = (format!("\u{2039} {}", name(-1)), format!("{} \u{203a}", name(1)));
                let turn = |step: i64| if self.can_turn_calendar(step) { Action::Month(step) } else { Action::Nothing };
                r.buttons(&[(&before, turn(-1), false), (&after, turn(1), false)]);
                let won = self.stats.daily_days.iter().filter(|d| *d / 100 == month / 100).count();
                r.stat("Won this month", won.to_string());
                r.note("Pick a day to play its challenge. Only those started on their own day count towards your streak.");
                r.gap(4.0);
                r.buttons(&[("Back", Action::Games, false), ("Close", Action::Close, false)]);
                r.finish(panel)
            }
            Panel::Leave => {
                let panel = self.panel_area(b, 440.0, 220.0);
                let mut r = Rows::new(b, &panel);
                r.title("Leave this game?");
                let streak = self.stats.get(self.game.variant()).streak;
                r.note(&if !self.counted || self.recorded {
                    "Your game in progress will be gone. It won't change your statistics.".to_string()
                } else if streak > 0 {
                    format!("It will count as a loss and end your winning streak of {}.", streak)
                } else {
                    "It will count as a loss.".to_string()
                });
                if !is_phone() {
                    r.note("Enter starts the new game. Esc keeps this one.");
                }
                r.gap(6.0);
                r.buttons(&[("Keep playing", Action::Close, true), ("New game", Action::Leave, false)]);
                r.finish(panel)
            }
            Panel::None => (Area { x: 0.0, y: 0.0, w: 0.0, h: 0.0 }, Vec::new()),
        }
    }

    pub fn draw_panel(&self, b: &Board, m: Vec2) {
        let (sw, sh) = (screen_width(), screen_height());
        let theme = b.style.theme;
        let u = b.ui;
        draw_rectangle(0.0, b.panel_top, sw, sh - b.panel_top, DIM_SCREEN);
        let (panel, widgets) = self.widgets(b);
        rounded_rect(panel.x, panel.y, panel.w, panel.h, 14.0 * u, theme.panel);
        for w in &widgets {
            let a = &w.area;
            let size = 16.0 * u;
            match w.look {
                Look::Title => b.text_fit(&w.text, a, 26.0 * u, HIGHLIGHT),
                Look::Label => {
                    let d = b.text_size(&w.text, size);
                    let room = a.w - 6.0 * u;
                    let size = if d.width > room { size * room / d.width } else { size };
                    let d = b.text_size(&w.text, size);
                    b.text(&w.text, a.x, a.y + a.h / 2.0 - d.height / 2.0 + d.offset_y, size, TEXT_SOFT);
                }
                Look::Note => {
                    let small = NOTE_SIZE * u;
                    let d = b.text_size(&w.text, small);
                    b.text(&w.text, a.x, a.y + a.h / 2.0 - d.height / 2.0 + d.offset_y, small, TEXT_LIGHT);
                }
                Look::Value => {
                    let d = b.text_size(&w.text, size);
                    b.text(&w.text, a.x + a.w - d.width, a.y + a.h / 2.0 - d.height / 2.0 + d.offset_y, size, TEXT_LIGHT);
                }
                Look::Entry { empty } => {
                    rounded_rect(a.x, a.y, a.w, a.h, 6.0 * u, theme.slot);
                    if empty {
                        b.text_fit(&w.text, a, size, TEXT_SOFT);
                    } else {
                        b.text_fit(&w.text, a, 24.0 * u, HIGHLIGHT);
                    }
                }
                Look::Button { .. } if w.action == Action::Nothing => b.text_fit(&w.text, a, size, with_alpha(TEXT_SOFT, 0.45)),
                Look::WeekDay => b.text_fit(&w.text, a, 13.0 * u, TEXT_SOFT),
                Look::Day { open: false, .. } => b.text_fit(&w.text, a, size, with_alpha(TEXT_SOFT, 0.45)),
                Look::Day { won, today, .. } => {
                    if today {
                        rounded_rect(a.x - 2.5 * u, a.y - 2.5 * u, a.w + 5.0 * u, a.h + 5.0 * u, 8.0 * u, HIGHLIGHT);
                    }
                    let colour = if a.contains(m) { theme.button_hover } else if won { theme.button_on } else { theme.button };
                    rounded_rect(a.x, a.y, a.w, a.h, 6.0 * u, colour);
                    if won {
                        // The number moves over for a gold star.
                        b.text_centered(&w.text, a.x + a.w * 0.34, a.y + a.h / 2.0, size, TEXT_LIGHT);
                        b.text_centered("\u{2605}", a.x + a.w * 0.78, a.y + a.h / 2.0, 15.0 * u, HIGHLIGHT);
                    } else {
                        b.text_fit(&w.text, a, size, TEXT_LIGHT);
                    }
                }
                Look::Button { on } => {
                    let colour = if on { theme.button_on } else if a.contains(m) { theme.button_hover } else { theme.button };
                    rounded_rect(a.x, a.y, a.w, a.h, 6.0 * u, colour);
                    b.text_fit(&w.text, a, size, TEXT_LIGHT);
                }
                Look::Slider(level) => {
                    let track_y = a.y + a.h / 2.0;
                    let value_w = SLIDER_VALUE_W * u;
                    let track_w = a.w - value_w;
                    rounded_rect(a.x, track_y - 3.0 * u, track_w, 6.0 * u, 3.0 * u, theme.slot);
                    rounded_rect(a.x, track_y - 3.0 * u, track_w * level, 6.0 * u, 3.0 * u, theme.button_on);
                    draw_circle(a.x + track_w * level, track_y, 9.0 * u, TEXT_LIGHT);
                    let d = b.text_size(&w.text, size);
                    b.text(&w.text, a.x + a.w - d.width, track_y - d.height / 2.0 + d.offset_y, size, TEXT_LIGHT);
                }
                Look::TableSwatch(i, on) => {
                    if on {
                        rounded_rect(a.x - 3.0 * u, a.y - 3.0 * u, a.w + 6.0 * u, a.h + 6.0 * u, 7.0 * u, HIGHLIGHT);
                    }
                    rounded_rect(a.x, a.y, a.w, a.h, 6.0 * u, TABLE_COLOURS[i].1);
                }
                Look::BackSwatch(i, on) => {
                    // A small card showing the real design.
                    let (cw, ch) = (a.h * 0.72, a.h);
                    let cx = a.x + (a.w - cw) / 2.0;
                    if on {
                        rounded_rect(cx - 3.0 * u, a.y - 3.0 * u, cw + 6.0 * u, ch + 6.0 * u, cw * 0.1 + 3.0 * u, HIGHLIGHT);
                    }
                    rounded_rect(cx, a.y, cw, ch, cw * 0.1, CARD_FACE);
                    let m = cw * 0.07;
                    draw_back_pattern(b, cx + m, a.y + m, cw - 2.0 * m, ch - 2.0 * m, i);
                }
            }
        }
    }

    pub fn panel_press(&mut self, b: &Board, m: Vec2) {
        let (panel, widgets) = self.widgets(b);
        if !panel.contains(m) {
            self.panel = Panel::None;
            return;
        }
        let Some(w) = widgets.iter().find(|w| w.action != Action::Nothing && w.area.contains(m)) else { return };
        let action = w.action;
        if matches!(action, Action::MusicVolume | Action::SoundVolume) {
            self.slider = Some(action);
            self.panel_drag(b, m);
            return;
        }
        self.sfx(Sfx::Click, 0.8);
        self.act(b, action);
    }

    /// Typing on the "Play a deal by number" panel.
    pub fn number_keys(&mut self, b: &Board) {
        // Typed characters suit every keyboard layout, but Android only sends keys.
        while let Some(c) = get_char_pressed() {
            self.entry.add(c);
        }
        if cfg!(target_os = "android") {
            let row = [KeyCode::Key0, KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4, KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9];
            for (digit, key) in ('0'..='9').zip(row) {
                if is_key_pressed(key) {
                    self.entry.add(digit);
                }
            }
        }
        if is_key_pressed(KeyCode::Backspace) {
            self.entry.digits.pop();
        }
        if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::KpEnter) {
            self.number_done(b);
        }
    }

    /// Dragging a volume slider.
    pub fn panel_drag(&mut self, b: &Board, m: Vec2) {
        let Some(slider) = self.slider else { return };
        let (_, widgets) = self.widgets(b);
        let Some(w) = widgets.iter().find(|w| w.action == slider) else { return };
        let track_w = w.area.w - SLIDER_VALUE_W * b.ui;
        let level = ((m.x - w.area.x) / track_w).clamp(0.0, 1.0);
        let level = (level * 20.0).round() / 20.0; // steps of 5%
        match slider {
            Action::MusicVolume => {
                self.settings.music_volume = level;
                self.settings.music = level > 0.0 || self.settings.music;
            }
            Action::SoundVolume => {
                let changed = (self.settings.sound_volume - level).abs() > 0.001;
                self.settings.sound_volume = level;
                if changed {
                    self.sfx(Sfx::Click, 1.0); // hear the new level
                }
            }
            _ => {}
        }
    }

    /// Play on the "Play a deal by number" panel, once there is a number.
    fn number_done(&mut self, b: &Board) {
        if self.entry.number().is_some() {
            self.start_or_ask(b, Action::PlayNumber);
        } else {
            self.sfx(Sfx::Bonk, 0.8);
            self.say("Enter the deal's number first.");
        }
    }

    fn can_turn_calendar(&self, step: i64) -> bool {
        let to = settings::next_month(self.calendar_month, step);
        (settings::FIRST_DAILY..=settings::today()).contains(&to)
    }

    /// Show the month before (-1) or after (1) on the calendar.
    pub fn turn_calendar(&mut self, step: i64) {
        if self.can_turn_calendar(step) {
            self.calendar_month = settings::next_month(self.calendar_month, step);
        }
    }

    /// Start a new game (`Choose`, `NewGame`, `Daily`, `PlayDay` or `PlayNumber`), asking first if
    /// that would drop a game in progress.
    pub fn start_or_ask(&mut self, b: &Board, action: Action) {
        if self.in_progress() {
            self.leaving = action;
            self.panel = Panel::Leave;
        } else {
            self.start(b, action);
        }
    }

    pub fn start(&mut self, b: &Board, action: Action) {
        match action {
            Action::Choose(v) => self.new_game(b, v, None, None),
            Action::Daily => self.new_game(b, Variant::Klondike, None, Some(settings::today())),
            Action::PlayNumber => self.play_number(b),
            Action::PlayDay(date) => self.new_game(b, Variant::Klondike, None, Some(date)),
            _ => self.new_game(b, self.game.variant(), None, None),
        }
    }

    /// The Updates panel, which looks for a new version if that hasn't been done yet.
    pub fn open_updates(&mut self) {
        self.panel = Panel::Updates;
        self.updates.noticed_at = None;
        if self.updates.state == State::Idle || self.updates.state == State::Checking {
            self.updates.check(get_time(), false);
        }
    }

    fn act(&mut self, b: &Board, action: Action) {
        let s = &mut self.settings;
        // Changes that affect how a game is dealt start a fresh deal if the current one
        // hasn't been played yet; otherwise they apply to the next game.
        let mut redeal: Option<Variant> = None;
        let mut note = None;
        match action {
            Action::Nothing => {}
            Action::Close => self.panel = Panel::None,
            Action::Choose(_) | Action::NewGame | Action::Daily => {
                self.start_or_ask(b, action);
                return;
            }
            Action::Leave => {
                self.start(b, self.leaving);
                return;
            }
            Action::Restart => {
                self.restart(b);
                return;
            }
            Action::Calendar => {
                self.calendar_month = settings::today() / 100 * 100 + 1;
                self.panel = Panel::Calendar;
            }
            Action::Games => self.panel = Panel::Game,
            Action::Month(step) => {
                self.turn_calendar(step);
                return;
            }
            Action::PlayDay(date) => {
                if self.daily == Some(date) && !self.game.is_won() {
                    self.panel = Panel::None; // already playing it
                } else {
                    self.start_or_ask(b, action);
                }
                return;
            }
            Action::LookBack => {
                self.start_look_back();
                return;
            }
            Action::Rules => self.panel = Panel::Rules,
            Action::ByNumber => {
                self.entry = NumberEntry::new(self.game.variant(), s.options);
                while get_char_pressed().is_some() {} // forget keys typed before
                self.panel = Panel::Number;
                return;
            }
            Action::Updates => {
                self.open_updates();
                return;
            }
            Action::CheckUpdates(on) => s.check_updates = on,
            Action::CheckNow => {
                self.updates.check(get_time(), false);
                return;
            }
            Action::Update => {
                if self.updates.state != State::Ready {
                    self.updates.download();
                } else if self.updates.install() {
                    self.start_updated();
                }
                return;
            }
            Action::ReleasePage => {
                if !update::open_release_page() {
                    self.say("Couldn't open the browser.");
                }
                return;
            }
            Action::NumberGame(v) => self.entry.variant = v,
            Action::NumberDraw(n) => self.entry.options.draw_count = n,
            Action::NumberScoring(sc) => self.entry.options.scoring = sc,
            Action::NumberSuits(n) => self.entry.options.spider_suits = n,
            Action::Digit(d) => self.entry.add(d),
            Action::EraseDigit => {
                self.entry.digits.pop();
            }
            Action::ClearDigits => self.entry.digits.clear(),
            Action::PlayNumber => {
                self.number_done(b);
                return;
            }
            Action::Draw(n) => {
                s.options.draw_count = n;
                redeal = Some(Variant::Klondike);
            }
            Action::Scoring(sc) => {
                s.options.scoring = sc;
                redeal = Some(Variant::Klondike);
            }
            Action::Suits(n) => {
                s.options.spider_suits = n;
                redeal = Some(Variant::Spider);
            }
            Action::Winnable(on) => {
                s.winnable = on;
                note = Some(if on { "New deals will be ones the solver can win (Spider deals are always random)." } else { "New deals will be completely random." });
            }
            Action::ShowWinnable(on) => s.show_winnable = on,
            Action::AutoMove(on) => s.auto_move = on,
            Action::Music(on) => s.music = on,
            Action::Sound(on) => s.sound = on,
            Action::MusicVolume | Action::SoundVolume => {}
            Action::Anim(a) => s.animations = a,
            Action::Celebration(on) => s.celebration = on,
            Action::Table(i) => s.table = i,
            Action::Back(i) => s.back = i,
            Action::FourColour(on) => s.four_colour = on,
            Action::Large(on) => s.large_text = on,
            Action::CardStyle(c) => s.card_style = c,
            Action::TestSound => {
                self.effects.push((get_time(), crate::effects::Effect::TestSound));
                self.say(if self.sound_working { "Playing a test sound at full volume." } else { "Sound isn't working, so the test can't play." });
            }
            Action::StatsLevel(level) => {
                self.stats_level = level;
                self.confirm_reset = false;
                return;
            }
            Action::ResetStats => {
                if self.confirm_reset {
                    let v = self.game.variant();
                    self.stats.reset(v);
                    self.confirm_reset = false;
                    self.say(format!("{} statistics reset.", v.name()));
                } else {
                    self.confirm_reset = true;
                }
            }
        }
        self.save_settings();
        if let Some(v) = redeal {
            if self.game.variant() == v && !self.in_progress() && self.game.moves() == 0 && self.daily.is_none() {
                self.new_game(b, v, None, None);
                self.panel = Panel::Settings;
            } else {
                self.say(format!("This applies to your next {} game.", v.name()));
            }
        }
        if let Some(n) = note {
            self.say(n);
        }
    }
}
