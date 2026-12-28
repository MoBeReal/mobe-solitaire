# MoBe Solitaire

Five solitaire games in one small program for Windows and Android: **Klondike**, **FreeCell**, **Spider**, **Pyramid** and **TriPeaks**.

![A game of Klondike in MoBe Solitaire](docs/screenshot.png)

## Download

**Windows:** get the latest `MoBeSolitaire-…-windows-x64.exe` from [Releases](https://github.com/MoBeReal/mobe-solitaire/releases). There's nothing to install: put it anywhere and double-click it. Windows may warn about an unknown publisher the first time, because the program isn't digitally signed: choose **More info**, then **Run anyway**.

**Android:** open the `MoBeSolitaire-…-android.apk` from the same page. Android asks once to allow installing apps from your browser. You need Android 8 or later and a 64-bit phone or tablet.

## Features

- **Daily challenge:** one winnable Klondike deal a day, the same for everyone, with a calendar of past ones.
- **Deal by number:** send a friend the number to play the same cards. FreeCell numbers are the classic Microsoft ones.
- **Winnable deals only**, a setting for every game except Spider.
- **Can this game still be won?** A note at the top answers after every move, except in Spider. When a win is lost, **See where the win slipped away** shows the move and plays a solution.
- **Hints** that lead to a win when the solver finds one, and unlimited undo.
- **Statistics** for each game and level.
- **Settings** for scoring, card styles, a four-colour deck, large text, animations and sound.

Each game's rules are under **Game → How to play**. Your game is saved when you close the window. Starting another one in the middle of a game counts as a loss, so the game asks first.

## Controls

| Action | Mouse | Keyboard |
|---|---|---|
| Move cards | Drag a card, or click it to send it to the best place | Arrows, then Enter or Space |
| Send to foundation | Right-click a card | |
| Draw or deal | Click the stock | D |
| Undo, redo | **Undo**, **Redo** | U, Y |
| Hint | **Hint** | H |
| Send cards to the foundations | **Auto** | A |
| Finish a solved game | **Finish the game** | F |
| See where the win slipped away | Button at the bottom | W |
| New game, restart | **Game** | N, R |
| Pause, music, sound effects | Buttons at the top | P, M, S |

On a phone, tap a card to send it to the best place, or drag it. Touch and hold sends it to its foundation. Turn the phone on its side for a wider table.

## No sound?

Check that the music and speaker buttons at the top aren't struck through. Then open **Stats**, where **Play test sound** plays even when muted. If you still hear nothing, check the Windows volume mixer.

## Updates

The game asks GitHub for a newer version when it starts, and once a day while it's open. Nothing is downloaded until you choose **Update now** under **Game → Updates**. **Check at start** there turns this off.

## Your data

On Windows, statistics, settings and the saved game are in `%APPDATA%\Solitaire`. On Android they're in the app's own storage, which uninstalling erases. Nothing about you or your games is sent anywhere.

## Build

Install [Rust](https://rustup.rs), then:

```
cargo run --release
```

See [DEVELOPING.md](docs/DEVELOPING.md) for Android, the text version, scoring, the code and releases.

## License

[MIT](LICENSE). The DejaVu Sans Bold font has its own license, in `assets/DejaVu-LICENSE.txt`.
