# Developing MoBe Solitaire

Written in Rust with [macroquad](https://macroquad.rs).

- `cargo run --release -- --seed 2026` replays a deal of the current game.
- `cargo run --release --bin solitaire-text` starts the text version, which has Klondike only.
- `cargo test --release` runs the tests.
- Set `SOLITAIRE_DIR` to keep saved games in another folder while trying things out. The usual ones are `%APPDATA%\Solitaire`, `~/Library/Application Support/Solitaire` and `~/.config/Solitaire`.
- `cargo test dump_sounds -- --ignored` writes the sounds and music as WAV files.
- On Linux, install the ALSA development package first (`libasound2-dev` on Ubuntu).

## Android

GitHub builds the app on every push, with `android/build.sh`. The top of that file says how to build it yourself on Linux, WSL or a Mac. To see the phone layout on a computer, set `SOLITAIRE_PHONE` to `1` and make the window tall and narrow.

## Signing

Android only installs an update signed with the same key as the installed app. Releases are signed with the repository secrets `ANDROID_KEYSTORE` (the key file as Base64) and `ANDROID_KEYSTORE_PASSWORD`. A release stops without them, and other builds get a temporary key. Never commit the key, and keep a backup.

## Scoring

- **Klondike, Standard** (as in Windows Solitaire): +5 waste to column, +10 per card on a foundation, +5 for turning a column card over, −15 for taking a card back off a foundation, −100 for turning the waste over in draw 1 (−20 in draw 3), −2 every 10 seconds, and a time bonus on a win.
- **Klondike, Vegas**: each game costs $52 and each card on a foundation pays $5. One pass through the deck in draw 1, three in draw 3. Your running Vegas total is kept in the statistics.
- **Spider**: start at 500, −1 per move, +100 per finished run.
- **Pyramid**: +10 per pair, +5 per king, +50 for clearing the pyramid.
- **TriPeaks**: each card in a run scores one more than the last; +15 for each of the first two peaks and +30 for the third; turning up a stock card ends the run and costs 5. A win that needed many stock cards can still score below zero.
- **FreeCell**: moves and time only.

## The solver

- **Winnable** means that a win exists, also counting the face-down cards. **No win found** almost always means the game is lost, but isn't a proof, because the solver skips moves that almost never help. **Can't tell** means it gave up after about ten seconds.
- A win counts as without hints if no hint was shown at any time in that deal. Seeing where the win slipped away counts as a hint; **Auto** and **Finish the game** don't.
- Up to version 0.8.1, an odd deal number (except in FreeCell) dealt the same cards as the even number before it.
- The `web` folder holds the page for a future browser version. It isn't set up for the new games yet.

## Code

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

## Releases

1. Set the version in `Cargo.toml` and `android/Cargo.toml`, run `cargo build` so that `Cargo.lock` follows, and commit.
2. Push, then push a matching tag, such as `v0.10.1`.

GitHub builds the `.exe` and the `.apk` and publishes them. It stops if the tag doesn't match the version. Keep the endings of the file names, because the updater looks for them.
