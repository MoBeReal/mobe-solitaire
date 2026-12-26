//! Settings, statistics and the saved game, kept in small text files:
//! %APPDATA%\Solitaire on Windows, ~/Library/Application Support/Solitaire on Mac,
//! ~/.config/Solitaire on Linux.

use solitaire::games::{Options, Variant};
use solitaire::Scoring;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Animations {
    Full,
    Fast,
    Minimal,
}

impl Animations {
    pub fn name(self) -> &'static str {
        match self {
            Animations::Full => "full",
            Animations::Fast => "fast",
            Animations::Minimal => "minimal",
        }
    }

    /// How long moves take, compared with Full.
    pub fn speed(self) -> f64 {
        match self {
            Animations::Full => 1.0,
            Animations::Fast => 0.5,
            Animations::Minimal => 0.3,
        }
    }
}

/// How card faces are drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardStyle {
    /// Like a real deck: pips, illustrated face cards, indices in two corners.
    Classic,
    /// One big suit symbol and a lettered frame: plain and easy to read when small.
    Simple,
    /// Very large rank and suit in the corner, for easier reading.
    LargeIndex,
}

impl CardStyle {
    pub fn name(self) -> &'static str {
        match self {
            CardStyle::Classic => "classic",
            CardStyle::Simple => "simple",
            CardStyle::LargeIndex => "large",
        }
    }

    pub fn from_name(name: &str) -> CardStyle {
        match name {
            "simple" => CardStyle::Simple,
            "large" => CardStyle::LargeIndex,
            _ => CardStyle::Classic,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub variant: Variant,
    pub options: Options,
    pub winnable: bool,
    /// Show in the header whether the current game can still be won.
    pub show_winnable: bool,
    pub auto_move: bool,
    pub sound: bool,
    pub music: bool,
    pub sound_volume: f32, // 0 to 1
    pub music_volume: f32, // 0 to 1
    pub animations: Animations,
    pub celebration: bool,
    pub table: usize,
    pub back: usize,
    pub four_colour: bool,
    pub large_text: bool,
    pub card_style: CardStyle,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            variant: Variant::Klondike,
            options: Options::default(),
            winnable: false,
            show_winnable: true,
            auto_move: false,
            sound: true,
            music: true,
            sound_volume: 1.0,
            music_volume: 0.8,
            animations: Animations::Full,
            celebration: true,
            table: 0,
            back: 0,
            four_colour: false,
            large_text: false,
            // Cards are small on a phone, so start with the large rank and suit there.
            card_style: if cfg!(target_os = "android") { CardStyle::LargeIndex } else { CardStyle::Classic },
        }
    }
}

/// Statistics for one game, or for one level of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameStats {
    pub played: u32,
    pub won: u32,
    pub streak: u32,
    pub best_streak: u32,
    pub best_time: Option<u32>,
    pub best_moves: Option<u32>,
    pub best_score: Option<i32>,
    /// Wins without asking for a hint. Kept since the levels are.
    pub won_no_hints: u32,
}

/// A win, as the statistics see it.
#[derive(Clone, Copy, Debug)]
pub struct Win {
    pub secs: u32,
    pub moves: u32,
    pub score: Option<i32>, // points, not Vegas dollars
    pub hinted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stats {
    pub games: HashMap<Variant, GameStats>,
    /// The same, split by level. Games from before levels were kept are only in `games`.
    pub levels: HashMap<(Variant, &'static str), GameStats>,
    pub vegas_bank: i32,
    pub daily_last: u32, // date of the last daily challenge won (yyyymmdd)
    pub daily_streak: u32,
    pub daily_best: u32,
    pub daily_wins: u32,
}

impl Stats {
    pub fn game(&mut self, v: Variant) -> &mut GameStats {
        self.games.entry(v).or_default()
    }

    pub fn get(&self, v: Variant) -> GameStats {
        self.games.get(&v).cloned().unwrap_or_default()
    }

    pub fn get_level(&self, v: Variant, level: &'static str) -> GameStats {
        self.levels.get(&(v, level)).cloned().unwrap_or_default()
    }

    /// Games played and won since levels and hints have been kept.
    pub fn tracked(&self, v: Variant) -> (u32, u32) {
        self.levels.iter().filter(|(k, _)| k.0 == v).fold((0, 0), |(p, w), (_, g)| (p + g.played, w + g.won))
    }

    /// Update a game's totals and its level alike.
    fn both(&mut self, v: Variant, level: &'static str, change: impl Fn(&mut GameStats)) {
        change(self.game(v));
        change(self.levels.entry((v, level)).or_default());
    }

    pub fn record_played(&mut self, v: Variant, level: &'static str) {
        self.both(v, level, |g| g.played += 1);
    }

    pub fn record_loss(&mut self, v: Variant, level: &'static str) {
        self.both(v, level, |g| g.streak = 0);
    }

    pub fn record_win(&mut self, v: Variant, level: &'static str, win: Win) {
        self.both(v, level, |g| {
            g.won += 1;
            g.won_no_hints += !win.hinted as u32;
            g.streak += 1;
            g.best_streak = g.best_streak.max(g.streak);
            g.best_time = Some(g.best_time.map_or(win.secs, |b| b.min(win.secs)));
            g.best_moves = Some(g.best_moves.map_or(win.moves, |b| b.min(win.moves)));
            if let Some(s) = win.score {
                g.best_score = Some(g.best_score.map_or(s, |b| b.max(s)));
            }
        });
    }

    /// A game in progress, saved before levels were kept, is already in the totals:
    /// add it to its level too.
    pub fn adopt_played(&mut self, v: Variant, level: &'static str) {
        self.levels.entry((v, level)).or_default().played += 1;
    }

    /// Clear a game's statistics, at every level.
    pub fn reset(&mut self, v: Variant) {
        self.games.remove(&v);
        self.levels.retain(|k, _| k.0 != v);
        if v == Variant::Klondike {
            self.vegas_bank = 0;
        }
    }
}

fn on_off(b: bool) -> &'static str {
    if b {
        "on"
    } else {
        "off"
    }
}

/// Everything as text, for the file.
pub fn to_text(s: &Settings, st: &Stats) -> String {
    let mut out = String::from("# Solitaire settings and statistics\n");
    let o = &s.options;
    for (k, v) in [
        ("game", s.variant.key().to_string()),
        ("draw", o.draw_count.to_string()),
        ("scoring", if o.scoring == Scoring::Vegas { "vegas" } else { "standard" }.to_string()),
        ("spider_suits", o.spider_suits.to_string()),
        ("winnable", on_off(s.winnable).to_string()),
        ("show_winnable", on_off(s.show_winnable).to_string()),
        ("auto_move", on_off(s.auto_move).to_string()),
        ("sound", on_off(s.sound).to_string()),
        ("music", on_off(s.music).to_string()),
        ("sound_volume", format!("{:.2}", s.sound_volume)),
        ("music_volume", format!("{:.2}", s.music_volume)),
        ("animations", s.animations.name().to_string()),
        ("celebration", on_off(s.celebration).to_string()),
        ("table", s.table.to_string()),
        ("back", s.back.to_string()),
        ("four_colour", on_off(s.four_colour).to_string()),
        ("large_text", on_off(s.large_text).to_string()),
        ("card_style", s.card_style.name().to_string()),
        ("vegas_bank", st.vegas_bank.to_string()),
        ("daily_last", st.daily_last.to_string()),
        ("daily_streak", st.daily_streak.to_string()),
        ("daily_best", st.daily_best.to_string()),
        ("daily_wins", st.daily_wins.to_string()),
    ] {
        out.push_str(&format!("{}={}\n", k, v));
    }
    let mut write_stats = |prefix: &str, g: &GameStats| {
        let opt = |x: Option<String>| x.unwrap_or_default();
        for (k, val) in [
            ("played", g.played.to_string()),
            ("won", g.won.to_string()),
            ("streak", g.streak.to_string()),
            ("best_streak", g.best_streak.to_string()),
            ("best_time", opt(g.best_time.map(|x| x.to_string()))),
            ("best_moves", opt(g.best_moves.map(|x| x.to_string()))),
            ("best_score", opt(g.best_score.map(|x| x.to_string()))),
            ("won_no_hints", g.won_no_hints.to_string()),
        ] {
            out.push_str(&format!("{}.{}={}\n", prefix, k, val));
        }
    };
    for v in Variant::ALL {
        write_stats(v.key(), &st.get(v));
        for (level, _) in v.levels() {
            if let Some(g) = st.levels.get(&(v, *level)) {
                write_stats(&format!("{}.{}", v.key(), level), g);
            }
        }
    }
    out
}

/// Read the file. Unknown or damaged lines are ignored. Files from earlier versions
/// (statistics without a game name) count as Klondike.
pub fn from_text(text: &str) -> (Settings, Stats) {
    let mut s = Settings::default();
    let mut st = Stats::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        let on = v != "off";
        let (variant, field) = match k.split_once('.') {
            Some((g, f)) => match Variant::from_key(g) {
                Some(var) => (Some(var), f),
                None => continue,
            },
            None => (None, k),
        };
        if let Some(var) = variant {
            match field.split_once('.') {
                Some((key, field)) => {
                    if let Some((level, _)) = var.levels().iter().find(|l| l.0 == key) {
                        set_game_stat(st.levels.entry((var, *level)).or_default(), field, v);
                    }
                }
                None => set_game_stat(st.game(var), field, v),
            }
            continue;
        }
        match field {
            "game" => s.variant = Variant::from_key(v).unwrap_or(Variant::Klondike),
            "draw" => s.options.draw_count = if v == "3" { 3 } else { 1 },
            "scoring" => s.options.scoring = if v == "vegas" { Scoring::Vegas } else { Scoring::Standard },
            "spider_suits" => s.options.spider_suits = v.parse().ok().filter(|n| matches!(n, 1 | 2 | 4)).unwrap_or(1),
            "winnable" => s.winnable = on,
            "show_winnable" => s.show_winnable = on,
            "auto_move" => s.auto_move = on,
            "sound" => s.sound = on,
            "music" => s.music = on,
            "sound_volume" => s.sound_volume = v.parse::<f32>().unwrap_or(1.0).clamp(0.0, 1.0),
            "music_volume" => s.music_volume = v.parse::<f32>().unwrap_or(0.8).clamp(0.0, 1.0),
            "animations" => {
                s.animations = match v {
                    "fast" => Animations::Fast,
                    "minimal" => Animations::Minimal,
                    _ => Animations::Full,
                }
            }
            "celebration" => s.celebration = on,
            "table" => s.table = v.parse().unwrap_or(0),
            "back" => s.back = v.parse().unwrap_or(0),
            "four_colour" => s.four_colour = on,
            "large_text" => s.large_text = on,
            "card_style" => s.card_style = CardStyle::from_name(v),
            "vegas_bank" => st.vegas_bank = v.parse().unwrap_or(0),
            "daily_last" => st.daily_last = v.parse().unwrap_or(0),
            "daily_streak" => st.daily_streak = v.parse().unwrap_or(0),
            "daily_best" => st.daily_best = v.parse().unwrap_or(0),
            "daily_wins" => st.daily_wins = v.parse().unwrap_or(0),
            // Earlier versions: Klondike statistics without a prefix.
            other => set_game_stat(st.game(Variant::Klondike), other, v),
        }
    }
    (s, st)
}

fn set_game_stat(g: &mut GameStats, field: &str, v: &str) {
    match field {
        "played" => g.played = v.parse().unwrap_or(0),
        "won" => g.won = v.parse().unwrap_or(0),
        "streak" => g.streak = v.parse().unwrap_or(0),
        "best_streak" => g.best_streak = v.parse().unwrap_or(0),
        "best_time" => g.best_time = v.parse().ok(),
        "best_moves" => g.best_moves = v.parse().ok(),
        "best_score" => g.best_score = v.parse().ok(),
        "won_no_hints" => g.won_no_hints = v.parse().unwrap_or(0),
        _ => {}
    }
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn folder() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(p) = std::env::var_os("SOLITAIRE_DIR") {
        return Some(PathBuf::from(p));
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))
    };
    base.map(|b| b.join("Solitaire"))
}

fn read(name: &str) -> Option<String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::fs::read_to_string(folder()?.join(name)).ok()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = name;
        None
    }
}

fn write(name: &str, text: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = folder() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(name), text);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (name, text);
}

fn remove(name: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(dir) = folder() {
        let _ = std::fs::remove_file(dir.join(name));
    }
    #[cfg(target_arch = "wasm32")]
    let _ = name;
}

pub fn load() -> (Settings, Stats) {
    read("stats.txt").map(|t| from_text(&t)).unwrap_or_default()
}

pub fn save(s: &Settings, st: &Stats) {
    write("stats.txt", &to_text(s, st));
}

pub fn write_sound_check(status: &str) {
    write("sound-check.txt", &format!("{}\n", status));
}

/// The game in progress, so it can be picked up next time.
pub fn save_game(text: &str) {
    write("current-game.txt", text);
}

pub fn load_game() -> Option<String> {
    read("current-game.txt")
}

pub fn clear_game() {
    remove("current-game.txt");
}

// ---------------------------------------------------------------------------
// Dates, for the daily challenge
// ---------------------------------------------------------------------------

/// Today's date on this computer or phone, as a number like 20261211.
pub fn today() -> u32 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTime {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            millis: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(time: *mut SystemTime);
        }
        let mut t = SystemTime { year: 0, month: 0, day_of_week: 0, day: 0, hour: 0, minute: 0, second: 0, millis: 0 };
        // SAFETY: fills in the structure it is given.
        unsafe { GetLocalTime(&mut t) };
        t.year as u32 * 10_000 + t.month as u32 * 100 + t.day as u32
    }
    #[cfg(target_os = "android")]
    {
        // The first fields of C's `struct tm`; the rest is only there to leave room.
        #[repr(C)]
        struct Tm {
            sec: i32,
            min: i32,
            hour: i32,
            day: i32,
            month: i32, // 0 = January
            year: i32,  // since 1900
            rest: [u64; 8],
        }
        extern "C" {
            fn localtime_r(time: *const i64, out: *mut Tm) -> *mut Tm;
        }
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let mut t = Tm { sec: 0, min: 0, hour: 0, day: 1, month: 0, year: 70, rest: [0; 8] };
        // SAFETY: reads the time and fills in the structure, which is large enough. (The
        // app is 64-bit only, where C's time_t is an i64.)
        unsafe { localtime_r(&secs, &mut t) };
        (t.year + 1900) as u32 * 10_000 + (t.month + 1) as u32 * 100 + t.day as u32
    }
    #[cfg(not(any(windows, target_os = "android")))]
    {
        // Elsewhere: the date in UTC.
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        from_days((secs / 86_400) as i64)
    }
}

/// Days since 1970-01-01 to a yyyymmdd date (Howard Hinnant's method).
pub fn from_days(z: i64) -> u32 {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y * 10_000 + m * 100 + d) as u32
}

/// A yyyymmdd date to days since 1970-01-01.
pub fn to_days(date: u32) -> i64 {
    let (y, m, d) = ((date / 10_000) as i64, ((date / 100) % 100) as i64, (date % 100) as i64);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// "Dec 11" for 20261211.
pub fn short_date(date: u32) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let m = ((date / 100) % 100).clamp(1, 12) as usize;
    format!("{} {}", MONTHS[m - 1], date % 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_survives_saving() {
        let s = Settings {
            variant: Variant::Spider,
            options: Options { draw_count: 3, scoring: Scoring::Vegas, spider_suits: 2 },
            winnable: true,
            show_winnable: false,
            music_volume: 0.35,
            animations: Animations::Fast,
            table: 3,
            back: 2,
            four_colour: true,
            card_style: CardStyle::LargeIndex,
            ..Default::default()
        };
        let mut st = Stats::default();
        *st.game(Variant::FreeCell) = GameStats { played: 5, won: 4, streak: 2, best_streak: 3, best_time: Some(200), best_moves: Some(90), best_score: None, won_no_hints: 1 };
        st.vegas_bank = -37;
        st.daily_last = 20261211;
        st.daily_streak = 4;
        let (s2, st2) = from_text(&to_text(&s, &st));
        assert_eq!(s2, s);
        assert_eq!(st2.get(Variant::FreeCell), st.get(Variant::FreeCell));
        assert_eq!((st2.vegas_bank, st2.daily_last, st2.daily_streak), (-37, 20261211, 4));
    }

    #[test]
    fn old_files_still_load() {
        let (s, st) = from_text("played=12\nwon=5\ndraw=3\nscoring=vegas\nsound=off\nmusic=on\n");
        assert_eq!(st.get(Variant::Klondike).played, 12);
        assert_eq!(s.options.draw_count, 3);
        assert!(!s.sound);
    }

    #[test]
    fn levels_and_hints_are_kept_apart() {
        // A file from before levels were kept.
        let (s, mut st) = from_text("klondike.played=10\nklondike.won=4\nklondike.streak=2\nklondike.best_time=100\n");
        let k = Variant::Klondike;
        assert_eq!(st.tracked(k), (0, 0));
        st.record_played(k, "draw1");
        st.record_win(k, "draw1", Win { secs: 200, moves: 120, score: Some(500), hinted: false });
        st.record_played(k, "draw3");
        st.record_win(k, "draw3", Win { secs: 90, moves: 130, score: Some(400), hinted: true });
        st.record_played(k, "draw3");
        st.record_loss(k, "draw3");
        let (_, st) = from_text(&to_text(&s, &st));
        let all = st.get(k);
        assert_eq!((all.played, all.won, all.won_no_hints), (13, 6, 1));
        assert_eq!((all.streak, all.best_streak, all.best_time), (0, 4, Some(90)));
        assert_eq!(st.tracked(k), (3, 2));
        let one = st.get_level(k, "draw1");
        assert_eq!((one.played, one.won, one.won_no_hints, one.streak, one.best_time), (1, 1, 1, 1, Some(200)));
        let three = st.get_level(k, "draw3");
        assert_eq!((three.played, three.won, three.won_no_hints, three.streak, three.best_streak), (2, 1, 0, 0, 1));
    }

    #[test]
    fn resetting_clears_one_game_at_every_level() {
        let mut st = Stats::default();
        st.record_played(Variant::Spider, "suits4");
        st.record_played(Variant::FreeCell, "standard");
        st.reset(Variant::Spider);
        assert_eq!((st.get(Variant::Spider).played, st.tracked(Variant::Spider)), (0, (0, 0)));
        assert_eq!((st.get(Variant::FreeCell).played, st.tracked(Variant::FreeCell)), (1, (1, 0)));
    }

    #[test]
    fn dates() {
        assert_eq!(from_days(0), 19700101);
        assert_eq!(from_days(to_days(20261211)), 20261211);
        assert_eq!(to_days(20270101) - to_days(20261231), 1);
        assert_eq!(to_days(20240301) - to_days(20240228), 2, "leap year");
        assert_eq!(short_date(20261211), "Dec 11");
    }
}
