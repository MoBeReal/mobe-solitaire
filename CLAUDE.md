# MoBe Solitaire

Klondike, FreeCell, Spider, Pyramid and TriPeaks for Windows and Android, in Rust with macroquad 0.4. Public repository.

## Commands

```
cargo run --release
cargo run --release -- --seed 2026          # replay a deal
cargo run --release --bin solitaire-text    # text version, Klondike only
cargo test --release --locked
```

Phone layout on a computer (PowerShell): `$env:SOLITAIRE_PHONE=1; cargo run --release`, with a tall, narrow window.

## Things to know

- `src/games.rs` holds what the five games share: each game describes its piles, moves, hints, scoring and saving, and the window draws any game from that. Put game-specific code in the game's own file, not in `src/main.rs`. Klondike's rules are in `src/lib.rs`.
- `src/solver.rs` drives hints, winnable deals and the daily challenge. The daily deal must stay the same for everyone.
- FreeCell deal numbers match the classic Microsoft ones. Keep that.
- Saved games and statistics are in `%APPDATA%\Solitaire`. Set `SOLITAIRE_DIR` to another folder when testing, and keep older files readable.
- Cards are drawn from shapes and all sound is made in code. There are no image or audio files.
- The version is in both `Cargo.toml` and `android/Cargo.toml`. Keep them the same.
- GitHub builds the Android app with `android/build.sh`, which needs Linux. Never commit a `.keystore` file.
- `previous_versions/` is an archive, ignored by Git. Don't edit it.
- `../mobe-capsize` and `../mobe-keel` borrowed code from here. A bug fixed here may exist there too.

## Decisions

- The browser version (`web/`) is deferred.

## Working rules

- No personal information in any file: no real name, employer, email address or local user path. The public name is MoBeReal.
- Commit, push or tag only when asked. Commits use the name MoBeReal and its GitHub noreply address.
- There is no `rustfmt.toml`. Match the style around the change, and don't reformat whole files.
- `README.md` is for users: keep it short, with the same headings as the other projects. `docs/DEVELOPING.md` has the code map, signing and releases: read it before exploring. Update both when behaviour, options or files change.
- Releases: set the version in `Cargo.toml`, run `cargo build` so `Cargo.lock` follows, commit, then push a matching `v*` tag. GitHub builds and publishes it, and stops if the tag and version differ.
- Share the .exe that GitHub builds. A local build contains the Windows user folder name.
