//! Klondike solitaire, text version. The rules live in src/lib.rs.
//!
//! Run with `cargo run --release --bin solitaire-text`.

use solitaire::{Card, Dest, Game, Source, Suit, SUITS, time_seed};
use std::io::{self, BufRead, Write};

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Draw,
    Move(Source, Dest),
    Auto,
    Undo,
    New,
    Help,
    Quit,
}

const HELP: &str = "\
Goal: build each suit up from ace to king on the four foundations.
Columns build down in alternating colours (black 6 on red 7). Only kings go on empty columns.

Commands (spaces are optional, so \"w3\" works like \"w 3\"):
  d        draw from the stock (turns the waste over when the stock is empty)
  w 3      move the waste's top card to column 3
  w f      move the waste's top card to its foundation
  2 5      move cards from column 2 to column 5 (the right group is picked for you)
  2 f      move column 2's top card to its foundation
  fh 4     move the top heart from its foundation back to column 4 (fs, fh, fd, fc)
  a        move every card that can go to the foundations
  u        undo the last move
  n        start a new game
  h        show this help
  q        quit";

fn parse_source(token: &str) -> Result<Source, String> {
    let chars: Vec<char> = token.chars().collect();
    match chars.as_slice() {
        ['w'] => Ok(Source::Waste),
        [c @ '1'..='7'] => Ok(Source::Tableau(*c as usize - '1' as usize)),
        ['f', s] => Suit::from_letter(*s)
            .map(|suit| Source::Foundation(suit.index()))
            .ok_or(format!("\"{}\" isn't a foundation. Use fs, fh, fd or fc.", token)),
        _ => Err(format!(
            "\"{}\" isn't something you can move from. Use w, 1-7, or fs/fh/fd/fc.",
            token
        )),
    }
}

fn parse_dest(token: &str) -> Result<Dest, String> {
    let chars: Vec<char> = token.chars().collect();
    match chars.as_slice() {
        ['f'] => Ok(Dest::Foundation),
        [c @ '1'..='7'] => Ok(Dest::Tableau(*c as usize - '1' as usize)),
        _ => Err(format!(
            "\"{}\" isn't somewhere you can move to. Use 1-7 or f.",
            token
        )),
    }
}

fn parse_command(input: &str) -> Result<Command, String> {
    let lower = input.trim().to_lowercase();
    let tokens: Vec<&str> = lower.split_whitespace().collect();
    match tokens.as_slice() {
        [] => Err("Type a command, or h for help.".into()),
        ["d"] | ["draw"] => Ok(Command::Draw),
        ["a"] | ["auto"] => Ok(Command::Auto),
        ["u"] | ["undo"] => Ok(Command::Undo),
        ["n"] | ["new"] => Ok(Command::New),
        ["h"] | ["help"] | ["?"] => Ok(Command::Help),
        ["q"] | ["quit"] | ["exit"] => Ok(Command::Quit),
        [from, to] => Ok(Command::Move(parse_source(from)?, parse_dest(to)?)),
        [compact] => {
            // Written without a space: "w3", "25", "2f", "fh4".
            let split = if compact.starts_with('f') && compact.chars().count() == 3 {
                2
            } else if compact.chars().count() == 2 {
                1
            } else {
                return Err(format!("I don't know \"{}\". Type h for help.", compact));
            };
            let (from, to) = compact.split_at(split);
            Ok(Command::Move(parse_source(from)?, parse_dest(to)?))
        }
        _ => Err("Too many words. Type h for help.".into()),
    }
}

// ---------------------------------------------------------------------------
// Display
// ---------------------------------------------------------------------------

struct Style {
    ascii: bool,
    color: bool,
}

const RED: &str = "\x1b[31m";
const DIM: &str = "\x1b[2m";
const BOLD: &str = "\x1b[1m";
const RESET: &str = "\x1b[0m";

impl Style {
    /// A card padded to `width` visible characters (colour codes don't count).
    fn card(&self, card: &Card, width: usize) -> String {
        if !card.face_up {
            return self.paint(DIM, "##", width);
        }
        let text = format!("{}{}", card.rank_str(), card.suit.symbol(self.ascii));
        let colour = if card.suit.is_red() { RED } else { "" };
        self.paint(colour, &text, width)
    }

    fn paint(&self, code: &str, text: &str, width: usize) -> String {
        let pad = " ".repeat(width.saturating_sub(text.chars().count()));
        if self.color && !code.is_empty() {
            format!("{}{}{}{}", code, text, RESET, pad)
        } else {
            format!("{}{}", text, pad)
        }
    }
}

fn render(game: &Game, style: &Style, seed: u64) -> String {
    const COL: usize = 6;
    let mut out = String::new();

    if style.color {
        out.push_str("\x1b[2J\x1b[H"); // clear the screen
    } else {
        out.push('\n');
    }

    out.push_str(&style.paint(BOLD, "KLONDIKE SOLITAIRE", 0));
    out.push_str(&format!(
        "   game #{}  |  draw {}  |  moves: {}  |  score: {}\n\n",
        seed, game.draw_count, game.moves, game.score
    ));

    // Stock and waste.
    let stock = if game.stock.is_empty() {
        "empty (d turns the waste over)".to_string()
    } else {
        format!("{} {} cards", style.paint(DIM, "##", 0), game.stock.len())
    };
    out.push_str(&format!("  Stock: {}\n", stock));

    out.push_str("  Waste (w): ");
    if game.waste.is_empty() {
        out.push_str("--");
    } else {
        let shown = game.waste.len().min(3);
        let visible = &game.waste[game.waste.len() - shown..];
        for (i, card) in visible.iter().enumerate() {
            if i + 1 == shown {
                out.push('[');
                out.push_str(&style.card(card, 0));
                out.push(']');
            } else {
                out.push_str(&style.card(card, 0));
                out.push(' ');
            }
        }
        out.push_str("   <- the card in [ ] is playable");
    }
    out.push('\n');

    // Foundations.
    out.push_str("  Foundations:");
    for suit in SUITS {
        out.push_str(&format!("   f{}: ", suit.letter()));
        match game.foundations[suit.index()].last() {
            Some(card) => out.push_str(&style.card(card, 3)),
            None => out.push_str(&style.paint(DIM, &format!("-{}", suit.symbol(style.ascii)), 3)),
        }
    }
    out.push_str("\n\n");

    // Tableau.
    out.push_str("  ");
    for col in 1..=7 {
        out.push_str(&style.paint(BOLD, &col.to_string(), COL));
    }
    out.push('\n');
    let rows = game.tableau.iter().map(|c| c.len()).max().unwrap_or(0);
    for row in 0..rows {
        out.push_str("  ");
        for column in &game.tableau {
            match column.get(row) {
                Some(card) => out.push_str(&style.card(card, COL)),
                None => out.push_str(&" ".repeat(COL)),
            }
        }
        out.push('\n');
    }
    if rows == 0 {
        out.push_str("  (all columns are empty)\n");
    }
    out.push('\n');
    out
}

// ---------------------------------------------------------------------------
// Program options and main loop
// ---------------------------------------------------------------------------

struct Options {
    draw_count: usize,
    seed: Option<u64>,
    style: Style,
}

const USAGE: &str = "\
Usage: solitaire [options]

  --draw3      draw three cards at a time (harder; default is one)
  --seed N     play game number N (the same number always deals the same cards)
  --ascii      show suits as S H D C instead of symbols
  --no-color   turn off colours and screen clearing
  --help       show this message";

fn parse_args() -> Result<Options, String> {
    let mut opts = Options {
        draw_count: 1,
        seed: None,
        style: Style { ascii: false, color: true },
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--draw3" => opts.draw_count = 3,
            "--ascii" => opts.style.ascii = true,
            "--no-color" | "--no-colour" => opts.style.color = false,
            "--seed" => {
                let value = args.next().ok_or("--seed needs a number")?;
                opts.seed = Some(value.parse().map_err(|_| format!("\"{}\" isn't a number", value))?);
            }
            "--help" | "-h" => return Err(USAGE.to_string()),
            other => return Err(format!("Unknown option \"{}\".\n\n{}", other, USAGE)),
        }
    }
    Ok(opts)
}

/// Older Windows consoles need colour codes switched on explicitly.
#[cfg(windows)]
fn enable_ansi_colours() {
    type Handle = *mut std::ffi::c_void;
    extern "system" {
        fn GetStdHandle(std_handle: u32) -> Handle;
        fn GetConsoleMode(handle: Handle, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: Handle, mode: u32) -> i32;
    }
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    // SAFETY: standard Win32 console calls on this process's own output handle.
    unsafe {
        let handle = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0u32;
        if GetConsoleMode(handle, &mut mode) != 0 {
            SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
        }
    }
}

#[cfg(not(windows))]
fn enable_ansi_colours() {}

fn main() {
    let opts = match parse_args() {
        Ok(opts) => opts,
        Err(message) => {
            println!("{}", message);
            return;
        }
    };
    if opts.style.color {
        enable_ansi_colours();
    }

    let mut seed = opts.seed.unwrap_or_else(time_seed);
    let mut game = Game::new(seed, opts.draw_count);
    let mut history: Vec<Game> = Vec::new();
    let mut message = String::from("New game. Type h for help.");
    let stdin = io::stdin();

    loop {
        print!("{}", render(&game, &opts.style, seed));
        if game.is_won() {
            println!("You won in {} moves! Type n for a new game or q to quit.", game.moves);
        } else if !message.is_empty() {
            println!("{}", message);
        }
        print!("> ");
        io::stdout().flush().ok();

        let mut line = String::new();
        if stdin.lock().read_line(&mut line).unwrap_or(0) == 0 {
            break; // end of input
        }

        message.clear();
        match parse_command(&line) {
            Err(e) => message = e,
            Ok(Command::Quit) => break,
            Ok(Command::Help) => message = HELP.to_string(),
            Ok(Command::New) => {
                seed = time_seed();
                game = Game::new(seed, opts.draw_count);
                history.clear();
                message = "New game.".into();
            }
            Ok(Command::Undo) => match history.pop() {
                Some(previous) => {
                    game = previous;
                    message = "Undone.".into();
                }
                None => message = "Nothing to undo.".into(),
            },
            Ok(Command::Auto) => {
                let before = game.clone();
                match game.auto_foundation() {
                    0 => message = "Nothing can go to the foundations right now.".into(),
                    n => {
                        history.push(before);
                        message = format!("Moved {} card(s) to the foundations.", n);
                    }
                }
            }
            Ok(Command::Draw) => {
                let before = game.clone();
                match game.draw() {
                    Ok(()) => history.push(before),
                    Err(e) => message = e,
                }
            }
            Ok(Command::Move(src, dst)) => {
                let before = game.clone();
                match game.play(src, dst) {
                    Ok(()) => history.push(before),
                    Err(e) => message = e,
                }
            }
        }
    }
    println!("Thanks for playing!");
}

// ---------------------------------------------------------------------------
// Tests: run with `cargo test`
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_parsing() {
        use Command::*;
        assert_eq!(parse_command("d"), Ok(Draw));
        assert_eq!(parse_command("w 3"), Ok(Move(Source::Waste, Dest::Tableau(2))));
        assert_eq!(parse_command("W3"), Ok(Move(Source::Waste, Dest::Tableau(2))));
        assert_eq!(parse_command("25"), Ok(Move(Source::Tableau(1), Dest::Tableau(4))));
        assert_eq!(parse_command("2f"), Ok(Move(Source::Tableau(1), Dest::Foundation)));
        assert_eq!(parse_command("fh 4"), Ok(Move(Source::Foundation(1), Dest::Tableau(3))));
        assert_eq!(parse_command("fh4"), Ok(Move(Source::Foundation(1), Dest::Tableau(3))));
        assert!(parse_command("9 1").is_err());
        assert!(parse_command("w x").is_err());
        assert!(parse_command("").is_err());
    }
}
