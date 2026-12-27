# MoBe Solitaire

Five solitaire games in one small program for Windows and Android, written in Rust: **Klondike**, **FreeCell**, **Spider** (1, 2 or 4 suits), **Pyramid** and **TriPeaks**. There are three front ends:

- **Window version** (`src/main.rs`): mouse and keyboard, animated, with music and sound effects, built with the [macroquad](https://macroquad.rs) library.
- **Android version** (`android/`): the same game with a layout made for touch.
- **Text version** (`src/bin/solitaire-text.rs`): Klondike only, played by typing commands in a terminal.

![A game of Klondike in MoBe Solitaire](docs/screenshot.png)

## Download

Get the latest `MoBeSolitaire-…-windows-x64.exe` from [Releases](https://github.com/MoBeReal/mobe-solitaire/releases). There's nothing to install: put it anywhere and double-click it. Windows may warn about an unknown publisher the first time, because the program isn't digitally signed: choose **More info**, then **Run anyway**.

On an Android phone or tablet (Android 8 or later, 64-bit ARM), download the latest `MoBeSolitaire-…-android.apk` from the same page and open it. Android asks once whether your browser or file app may install apps.

After that, the game can [update itself](#updates). It goes online only for that.

## Build it yourself

1. Install Rust from https://rustup.rs (on Windows, the installer also asks you to install the Visual Studio C++ Build Tools).
2. Open a terminal in this folder and run:

```
cargo run --release
```

The first build needs an internet connection so Cargo can download macroquad (and, on Windows, the small `winresource` tool that puts the icon on the .exe). It takes a few minutes, and later builds work offline.

On Linux, sound needs the ALSA development package first (for example `sudo apt install libasound2-dev` on Ubuntu). Windows and Mac need nothing extra.

- Replay a specific deal of the current game: `cargo run --release -- --seed 2026`
- The text version: `cargo run --release --bin solitaire-text`
- Run the tests: `cargo test`

Debug builds (`cargo run` without `--release`) are optimized too, so the solver stays quick while you experiment.

### The Android version

GitHub builds it on every push: open the run under **Actions** and download **MoBeSolitaire-android**. To build it on your own computer (Linux, WSL or a Mac), see the top of `android/build.sh`.

Android only installs an update signed with the same key as the app it replaces, so make one key and keep it. Do this once, on a computer with Java:

```
keytool -genkeypair -keystore mobe.keystore -storetype PKCS12 -alias mobe -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=MoBe Solitaire"
```

Choose a password when it asks. Then, in the GitHub repository's **Settings → Secrets and variables → Actions**, add two secrets:

- `ANDROID_KEYSTORE_PASSWORD`: the password
- `ANDROID_KEYSTORE`: the file as text. In PowerShell, this copies it: `[Convert]::ToBase64String([IO.File]::ReadAllBytes("$PWD\mobe.keystore")) | Set-Clipboard`

Keep `mobe.keystore` and its password somewhere safe, and never commit the file. Without the secrets, builds are signed with a temporary key: they run fine, but each one must be uninstalled before the next can be installed, which erases your statistics.

To try the phone layout on a computer, set the `SOLITAIRE_PHONE` environment variable to `1` and make the window tall and narrow.

## Picking a game

Open **Game** to switch between the five games, start a new deal, restart the current deal from the beginning, play the **daily challenge** or a past one, play **a deal by number**, or read **How to play** for the game you're in. Your last choice of game is remembered.

If you close the window in the middle of a game, it's saved, and the next start picks up exactly where you left off, including Undo and Redo.

Choosing another game, a new deal, a deal by number or a daily challenge (today's or a past one) in the middle of a game asks first, because leaving it counts as a loss and ends your winning streak. **Restart deal** doesn't ask, because Undo takes it back.

### Daily challenge

One deal per day, the same for everyone, and always a deal the solver has shown can be won. It's Klondike (draw 1). The Game panel shows today's date and marks it "(done)" once you've won it. Statistics track your daily wins and your streak of consecutive days.

**Game → Past daily challenges** opens a calendar of every challenge since January 2026. Days you've won have a gold star, and today has a gold border. Pick any day to play it; the buttons below (or the left and right arrow keys) change the month. A past challenge you win gets its star and counts in your daily wins, but only a challenge you start on its own day counts towards the streak. Versions up to 0.8.1 kept only your latest streak, so days won before that streak have no star.

### Play a deal by number

Every deal has a number, so you can challenge a friend to the same cards, on Windows or Android. The bottom of the Game panel shows the number of the deal you're playing, with the options that matter, such as "Klondike #2026, draw 1".

To play a number, open **Game → Play a deal by number**, choose the game and its options (draw and scoring for Klondike, suits for Spider), and type or tap the number, then **Play**. Those options are for that deal only and don't change your Settings. FreeCell numbers are the classic Microsoft ones.

In versions up to 0.8.1, an odd number (except in FreeCell) dealt the same cards as the even number before it. Now every number has its own deal: to play an odd-numbered deal from an old version again, enter the number one lower.

### Winnable deals only

Turn this on in **Settings** and every new deal is checked by the built-in solver first (Klondike, FreeCell, Pyramid and TriPeaks; Spider is too large to check). A "Shuffling for a deal you can win..." message shows for a second or so while it searches.

## How to play

Each game's rules are under **Game → How to play**. In short:

- **Klondike**: build each suit from ace to king on the foundations; columns build down in alternating colours; only kings go in empty columns.
- **FreeCell**: every card is face up; four free cells each hold one card; almost every deal can be won.
- **Spider**: build eight king-to-ace runs in one suit; finished runs are removed; the stock deals a card to every column.
- **Pyramid**: remove pairs that add up to 13 (jack 11, queen 12, kings alone); three passes through the stock.
- **TriPeaks**: play uncovered cards one rank above or below the waste card (king and ace connect) to clear the three peaks.

### Controls

| Action | Mouse | Keyboard |
|---|---|---|
| Move cards | Drag a card (and anything on top of it). A yellow outline shows where it will land. | Arrow keys to pick a card, Enter or Space to pick it up, arrows to choose where, Enter or Space to put it down. Esc cancels. |
| Quick move | Click a card: it goes to the best place it can | |
| Send to foundation | Right-click a card | |
| Draw / deal from the stock | Click the stock | D |
| Hint | **Hint** | H |
| Auto (send cards to the foundations) | **Auto** | A |
| Finish the game (when it's essentially solved) | **Finish the game** in the message bar, or **Auto** | F or A |
| See where the win slipped away | The button at the bottom, or Game → Where did the win slip away? | W |
| Undo | **Undo** (unlimited) | U or Ctrl+Z |
| Redo | **Redo** | Y, Ctrl+Y or Ctrl+Shift+Z |
| Restart this deal | Game → Restart deal (can be undone) | R |
| New game | Game → New game | N |
| Play a deal by number | Game → Play a deal by number | Type the number, Backspace to erase, Enter to play |
| Pause | **Pause** | P (Space or Enter also resume) |
| Statistics | **Stats** | Esc closes any panel |
| Settings | Gear button | |
| Music on/off | Music note button | M |
| Sound effects on/off | Speaker button | S |

**Hints** use the same solver as "winnable deals only". The first hint of a game may show "Thinking..." for a moment while it finds a winning line; after that, each hint is the next step of that line, so following hints all the way wins the game. If you go your own way, it plans again from where you are. If the solver can't find a win, the hint falls back to a simple useful move.

### Finishing a solved game

Once there's nothing left to work out, a **Finish the game** button appears at the bottom of the window. That's when every card in the columns is face up in Klondike (even with cards left in the stock), or every column is in order in FreeCell. Click it, or press F or A, and the game plays the rest of the winning line itself, drawing from the stock as needed, through to the celebration. Click or press any key to stop it part-way and carry on by hand.

### Can this game still be won?

In Klondike, FreeCell, Pyramid and TriPeaks, a small note left of the game's name in the header tells you whether the cards in front of you can still be won. It updates after every move:

- **Winnable** (green): the solver has found a way to win from here.
- **No win found** (amber): the solver tried every move it considers and found no win. That almost always means the game is lost. It isn't a proof, though, because the solver skips moves that almost never help, such as taking a card back off a foundation.
- **Can't tell** (grey): the position is too complex to settle in about ten seconds of searching.

If a single move turns a winnable game into one with no win found, the **Undo** button lights up for a few seconds. It flashes, a ring of colour runs round its border, and sparks fly off it (only the ring with Minimal animations). A message says how many Undos take the move back. Undoing stops it at once. A "Can't tell" result never sets it off.

#### Where the win slipped away

When no win is left, a **See where the win slipped away** button appears at the bottom of the window. Click it, press W, or choose **Game → Where did the win slip away?** The game looks back through your moves (usually in a few seconds) and puts the last position you could have won from on the table. Your move is outlined in orange, and one that still wins in yellow and blue. From there:

- **Play solution** plays a winning line to the end, one step at a time, and can be paused. It's the shortest line a quick search finds, though a shorter one may exist.
- **Try it myself** takes you back to that position to play on, as if you had pressed Undo that many times. Redo brings your moves back.
- **Back to my game** (or Esc) returns to your game just as you left it.

The clock stands still while you look, and the solution never counts as a win in your statistics. It works in Klondike, FreeCell, Pyramid and TriPeaks; Spider is too large for the solver. Some positions, most often in Pyramid, are too complex to settle, and then it says so. If the deal had no win to begin with, it says that too.

While the solver checks a new position, the last answer stays, dimmed. The solver looks at the face-down cards too, so "Winnable" means a win exists, not that any sensible play will find it. To play without knowing, turn off **Show if winnable** in Settings.

The clock **pauses** by itself after two minutes without input, and the cards are hidden while paused.

On a phone:

- **Tap** a card to send it to the best place, or **drag** it. It rises above your finger so you can see it.
- **Touch and hold** a card to send it to its foundation.
- **Tap** the stock to draw.
- **Back** closes a panel, or leaves the game when nothing is open.
- **Turn the phone on its side** for a wider table, which suits Spider and TriPeaks.

The game saves itself when you switch to another app. The clock and the music stop until you come back.

The window opens at a size that fits your screen, and everything adjusts when you resize or maximize it. Buttons and text follow Windows' display scaling (125%, 150%...) and are drawn at the screen's full resolution, but shrink if the window is too small for them.

### Settings

Everything here is remembered between sessions:

- **Klondike**: draw 1 or 3; Standard or Vegas scoring
- **Spider**: 1, 2 or 4 suits
- **Winnable deals only**
- **Show if winnable**: on by default (see above)
- **Auto-move to foundations**: after each move, cards that can't be needed any more go up by themselves
- **Music** and **Sound effects**: on/off, each with its own volume slider
- **Animations**: Full, Fast or Minimal (Minimal suits reduced-motion preferences)
- **Win celebration**: the bouncing-cards cascade, on or off
- **Card style**:
  - **Classic**, like a real deck: suit symbols laid out as on printed cards, illustrated jacks, queens and kings, and the rank and suit in two corners
  - **Simple**: one big suit symbol, easiest to read in a small window
  - **Large**: very large rank and suit, for easier reading
- **Table colour** (green, blue, red, grey, purple) and **card back** (six designs)
- **Four-colour deck**: clubs green and diamonds blue, so suits are easier to tell apart
- **Text size**: Normal or Large

Settings that change the deal (draw count, scoring, suits) apply at once if you haven't moved yet; otherwise they apply to your next game.

### Scoring

- **Klondike, Standard** (as in Windows Solitaire): +5 waste to column, +10 per card on a foundation, +5 for turning a column card over, −15 for taking a card back off a foundation, −100 for turning the waste over in draw 1 (−20 in draw 3), −2 every 10 seconds, and a time bonus on a win.
- **Klondike, Vegas**: each game costs $52 and each card on a foundation pays $5. One pass through the deck in draw 1, three in draw 3. Your running Vegas total is kept in the statistics.
- **Spider**: start at 500, −1 per move, +100 per finished run.
- **Pyramid**: +10 per pair, +5 per king, +50 for clearing the pyramid.
- **TriPeaks**: each card in a run scores one more than the last; +15 for each of the first two peaks and +30 for the third; turning up a stock card ends the run and costs 5. A win that needed many stock cards can still score below zero.
- **FreeCell**: moves and time only.

### Music, sound and effects

Three calm background pieces rotate, each playing twice before the next: **Afternoon** (C major), **Evening** (F major, slower) and **Morning** (G major, brighter). Each loops without a gap.

Cards have soft sounds for picking up, dropping, flipping and drawing; each card reaching a foundation chimes, rising from ace to king. Illegal moves get a dull "bonk" and winning plays a fanfare. Gold sparkles burst from foundation cards, dust puffs where cards drop, and confetti flies when you win.

All music and sounds are generated by the program (`src/sound.rs`); there are no audio files. To export them as WAV files (the music as `Music Afternoon.wav` and so on, in a `sounds` folder):

```
cargo test dump_sounds -- --ignored
```

### Statistics

For each game: played, won, win rate, wins without hints, streaks, fastest win, fewest moves and best score, plus the Vegas total and daily-challenge record. Each game's statistics can be reset separately from the Stats panel, which clears all of its levels.

Klondike and Spider can also be seen by level, with the buttons at the top of the panel: Draw 1, Draw 3, Vegas 1 and Vegas 3 (Vegas, drawing 1 or 3) for Klondike, and 1, 2 or 4 suits for Spider. The daily challenge counts as Draw 1.

A win counts as **without hints** if no hint was shown at any time in that deal, even one you undid or restarted from. Seeing where the win slipped away counts as a hint. **Auto** and **Finish the game** don't count as hints. Games played before levels and hints were tracked stay in the totals, and the panel says how many there are.

A game counts as played once you make a move, and starting a new game before winning counts as a loss (the game asks first).

The files are kept in one folder:

- Windows: `%APPDATA%\Solitaire`
- Mac: `~/Library/Application Support/Solitaire`
- Linux: `~/.config/Solitaire`
- Android: the app's own folder, which uninstalling the app erases

It holds `stats.txt` (statistics and settings), `current-game.txt` (the saved game in progress, with its Undo and Redo) and `sound-check.txt`. Setting the `SOLITAIRE_DIR` environment variable uses a different folder instead.

### Updates

The version is at the bottom of the Game panel, and in **Game → Updates**.

When the game starts (and once a day if it stays open), it asks GitHub whether there's a newer version. If there is, a button at the bottom of the window says so for a few seconds, and **Updates** in the Game panel becomes **Update available**. Nothing is downloaded until you choose **Update now**:

- **Windows**: the new version is downloaded, takes the place of the old one and starts by itself, with your game as you left it. The file keeps its name, so shortcuts still work, even if that name has the old version number in it. If the game is in a folder it can't write to, get the new version from the release page instead.
- **Android**: the new version is downloaded, then Android asks whether to install it. The first time, Android also asks you to allow installs from this game, and may close the game when you do: open it and choose **Update now** again.

Each download is checked against the size and SHA-256 that GitHub gives for it. **What's new** opens the release page in your browser.

To stop the automatic check, turn off **Check at start** on the Updates panel. **Check now** still works. The check sends nothing about you or your games. Versions up to 0.9.0 can't update themselves: download the next one by hand. Mac and Linux have no downloads, so there the game only says that a new version is out.

### If you hear no sound

1. Check that `Cargo.toml` turns on macroquad's audio feature: `macroquad = { version = "0.4", features = ["audio"] }`. Without it, the game runs silently and the debug build prints `warn: macroquad's "audio" feature disabled`.
2. Check the music note and speaker buttons at the top. If they're struck through, press M (music) or S (sound effects). Check the volume sliders in Settings too.
3. Open **Stats**. The **Sound** line says whether the sounds loaded, with the error if they didn't. **Play test sound** plays a short fanfare at full volume, even when muted.
4. In Windows, right-click the speaker icon in the taskbar, open the **Volume mixer**, and check that Solitaire isn't muted or turned down, and that the right output device is selected.
5. Remote desktop sessions don't always pass sound through.

## Sharing it

```
cargo build --release
```

This creates a single file, `target/release/mobe-solitaire.exe` on Windows (`mobe-solitaire` on Mac and Linux). It doesn't need Rust, an installer or any other files: copy it anywhere and double-click it. The font is built in, and release builds on Windows don't open a console window alongside the game.

On Windows, the build also gives the .exe its own icon, so it shows a card in File Explorer, on the taskbar and on desktop shortcuts. If that step fails (for example without the Windows SDK's resource compiler), the build still succeeds and prints a warning; the game just shows a generic program icon in File Explorer.

Windows may warn about running a program from an unknown publisher, because it isn't digitally signed.

Rust writes the path of your user folder into programs it builds. The ones under Releases are built by GitHub, so share those rather than your own build if you'd rather not show it.

The `web` folder holds the page for a future browser version; it isn't set up for the new games yet.

## How the code is organized

- `src/lib.rs`: cards and the Klondike rules (also used by the text version).
- `src/games.rs`: what all five games have in common. Each game describes its piles and table layout, which moves are legal, hints, scoring and saving; the window version draws and animates any game from that description.
- `src/freecell.rs`, `src/spider.rs`, `src/pyramid.rs`, `src/tripeaks.rs`: the other four games. FreeCell deals match the classic Microsoft numbering (deal #1 is the same as in Windows).
- `src/solver.rs`: a depth-first search that proves deals winnable and plans the winning line hints follow; also finds the move that lost a game and a short solution, and picks the daily challenge.
- `src/main.rs`: the window version: input, animation, hints, saving, and drawing the table.
- `src/review.rs`: showing where the win slipped away, and playing the solution.
- `src/board.rs`: card sizes and positions from the window size, scaled for high-resolution displays.
- `src/cards.rs`: the card faces in the three card styles, including the pip layouts and the jack, queen and king pictures.
- `src/draw.rs`: card paper, shadows, suit symbols, card backs, table colours and icons. Like the faces, everything is drawn from shapes, so there are no image files and the cards stay sharp at any size.
- `src/phone.rs`: the touch layout switch, and talking to Android.
- `android/`: the Android app: its Java activity, manifest, icon and build script.
- `src/panels.rs`: the Game, Play a deal by number, Settings, Statistics, How to play, Updates and daily challenge calendar panels.
- `src/update.rs`: looking for a new version on GitHub, downloading and installing it. It finds the files by how their names end, so keep those endings in `.github/workflows/build.yml`.
- `src/settings.rs`: settings, statistics and their files.
- `src/effects.rs`: playing sounds and music, particles, and the win cascade.
- `src/sound.rs`: the synthesized sound effects and the three music pieces.
- `src/icon.rs` and `build.rs`: the card icon for the window and the .exe.
- `src/bin/solitaire-text.rs`: the text version.
- `assets/`: the DejaVu Sans Bold font and its license (free to redistribute).

## License

[MIT](LICENSE). The bundled DejaVu Sans Bold font has its own licence, in `assets/DejaVu-LICENSE.txt`.
