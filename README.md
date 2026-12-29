# GameForge

GameForge is a desktop command center for classic games. The home screen groups games into
categories (Card, Board, Brain, Logic Puzzles, Word Games and Arcade). Each game has a
Help menu for new players.

Status: 2.0.0 plus unreleased additions. All 59 games in the catalog are playable:
Solitaire, FreeCell, Spider Solitaire, Pyramid, Three Peaks, War, Go Fish, Crazy Eights,
Blackjack, Hearts, Spades, Euchre, Gin Rummy, Cribbage, Poker (Five-Card Draw), Texas Hold
'em, Hangman, Word Search, Word Guess, Anagram, Letter Grid, Minesweeper, Sudoku, Math
Sudoku, Killer Sudoku, Kakuro, Memory Match, Code Breaker, Chess Puzzles, Go Problems,
Nonograms, Slitherlink, Tic-Tac-Toe, Connect Four, Chess, Chess Lessons, Shogi, Shogi
Lessons, Reversi, Checkers, Mancala, Nine Men's Morris, Gomoku, Hex, Dominoes, Dots and
Boxes, Backgammon, Five Dice, Sea Battle, Go (9 x 9), Go Lessons, Lights Out, the 15
Puzzle, Number Merge, Tower of Hanoi, Tile Pairs, Snake, Brick Breaker and Block Drop. Downloads for Windows and
Linux are on the GitHub Releases page. The roadmap lives in the "GameForge roadmap" Claude
document.

## Using the launcher

- Click a category, then a game. Tab moves between tiles, and Enter or Space opens one.
- Search from the box at the top of Home (Ctrl+F jumps to it): matching games replace the
  category tiles as you type, by name, kind of game or category, and Enter opens the best
  match. Escape or Clear empties it.
- Favorites: press Favorite at the top of a game, or right-click a game's tile, to keep it
  in the Favorites tile on Home. A game opened from Favorites or a search goes back there.
- The first time a game opens, a short welcome shows its goal and an Open Help button.
  Settings can show these again.
- Escape goes back one screen, and closes the Help window first when it is open.
- Leaving a game unfinished, or closing the app, saves it: opening that game again picks up
  where you left off, and New game starts afresh. Each game keeps one saved game; daily
  challenges and network games are not saved.
- Every game plays from the keyboard: arrow keys move a blue highlight between squares,
  cards or piles, Enter or Space acts on it like a click, and F does a right-click's job
  (flag a mine, mark a square empty). Tab reaches the buttons. Each Help window lists these.
- Game controllers work the same way: the D-pad or left stick moves the highlight, A acts
  like Enter, X like F, B goes back like Escape, and the shoulder buttons move between
  buttons like Tab and Shift+Tab.
- Screen readers can read every board: each square, card, pile, peg or die says what is on
  it ("e4: white knight", "Column 3: Queen of hearts, top card"), and the one under the
  keyboard highlight is marked selected. Tricks, the poker board, seat panels, guess rows
  and hands are read out too.
- Zoom with Ctrl + scroll wheel, Ctrl + = and Ctrl + -, or from Settings.
- Settings also picks the theme (Dark, Light, Dark Blue or Gray), the card back, the Chess
  and Checkers board colors, what the Shogi pieces show (the kanji of a traditional set
  with small English names below, the kanji alone, or English letters), and can turn
  animations and sound effects off. Color-blind friendly colors switch to a four-color
  deck (green clubs, blue diamonds, vermilion hearts, black spades) and to Okabe-Ito
  colors for Code Breaker pegs and Minesweeper numbers. Choices are saved.
- Sound effects: a knock for each piece placed, a snap for each card played, and a chime
  for a win (falling notes for a loss, level ones for a draw). The sounds are made in code,
  so there are no sound files.
- Chess, Shogi and Go list the moves played beside the board. Click a move to look at
  the position after it, then Back to the game to carry on. Copy PGN (Chess) and Copy SGF
  (Go) put the game on the clipboard in the format other chess and Go programs read.
- Hints in every game but War (which has no choices to make), Memory Match (where
  remembering is the game) and the arcade games: the two-player board games frame the move
  the computer would play (not in network games), the puzzles and solitaires show a next
  step, and the card games, Backgammon, Five Dice and Sea Battle suggest what the computer
  would do in your place, judged only from what you can see.
- Arcade games run in real time: Snake (eat 30 apples), Brick Breaker (clear the wall with
  three balls, steering by mouse or keys) and Block Drop (clear 40 rows of falling
  shapes). Each keeps your best score; P pauses, and they pause by themselves when the
  window loses focus or a saved game reopens.
- Daily offers the same Sudoku, Minesweeper board and Solitaire deal to everyone each day
  (new ones at midnight UTC), with a streak for each.
- LAN plays the two-player board games between two computers on the same network: one
  player presses Host and reads out the address shown, the other types it and presses
  Join. The host moves first (in Backgammon the host plays White and the opening roll
  decides, with both computers rolling the same dice from a seed the host sends); Chess,
  Shogi and Checkers turn the board around for the second player. Hosting listens on TCP
  port 47474 (or a free port, which the address then includes) only until someone joins,
  and your firewall may ask first.
- Network seats people from other computers at the Hearts, Poker and Texas Hold 'em
  tables: the host presses Host a table, the others join its address, and the host presses
  Start; the computer plays every empty seat and takes over for anyone who leaves. The
  host's computer holds the deck, checks every play, and sends each player only their own
  cards (and the hands turned over at a showdown).
- Tournament, beside the computer levels in every two-player board game, plays three
  rounds in a row: Easy, Medium, then Hard. Winning a round moves on, losing starts again
  from Easy, and a draw replays the round; the status bar shows where you are. Winning the
  Hard round wins the tournament, counted in Stats and toward achievements.
- Achievements lists thirteen goals across games and when each was earned.
- Stats keeps every game's wins, losses, draws, win rate, win streaks and tournament
  titles between sessions, with a reset for one game or all of them. Hand-by-hand games
  such as Blackjack and Crazy Eights count each hand; games between two people at one
  screen are not counted. A Recent chart beside each game shows its last 30 results,
  oldest first: wins rise in blue, losses drop in red and draws are gray marks on the
  line.

## Install

Each [release](https://github.com/Grubester2001/gameforge/releases) has ready-made
downloads; `VERSION` below stands for the release number.

| System | Download | How to install |
| --- | --- | --- |
| Windows x86-64 | `gameforge-VERSION-windows-x86_64-setup.exe` | Run it. It installs for your user only, adds GameForge to the Start menu and can be removed from Settings > Apps. |
| Windows x86-64 | `gameforge-VERSION-windows-x86_64.zip` | Unzip anywhere and run `gameforge.exe`; nothing is installed. |
| Debian, Ubuntu | `gameforge-VERSION-linux-ARCH.deb` | `sudo apt install ./gameforge-VERSION-linux-ARCH.deb` |
| Any Linux | `gameforge-VERSION-linux-ARCH.flatpak` | `flatpak install --user gameforge-VERSION-linux-ARCH.flatpak`, then `flatpak run io.github.Grubester2001.GameForge` |
| Any Linux | `gameforge-VERSION-linux-ARCH.AppImage` | `chmod +x` it and run it. |
| Any Linux | `gameforge-VERSION-linux-ARCH.tar.gz` | Unpack and run `gameforge`. |
| macOS (Apple silicon, unsupported) | `gameforge-VERSION-macos-arm64.zip` | Unzip and open `GameForge.app`; it is unsigned, so right-click it and choose Open the first time. |

`ARCH` is `x86_64` or `arm64`. The Flatpak needs the Flathub remote for its runtime
(`flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo`).
The packaging files (Flatpak manifest, AppStream metadata, Inno Setup script and macOS
`Info.plist`) live in `packaging/`, and the `.deb` is described under
`[package.metadata.deb]` in `crates/gameforge/Cargo.toml`.

## Requirements

To build from source:

- Rust 1.95 or newer (`rustup update stable`)
- Windows x86-64, Linux x86-64 or Linux ARM64
- Linux only: X11 or Wayland development libraries, ALSA's for sound and udev's for game
  controllers, for example on Debian or Ubuntu:

  ```sh
  sudo apt-get install libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libasound2-dev libudev-dev
  ```

## Build and run

```sh
cargo run --release
```

The release binary is written to `target/release/gameforge` (`gameforge.exe` on Windows).

## Develop

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo bench --workspace
```

`cargo bench` times the engines (shuffling, hand odds, puzzle generation, one Hard
computer move per board game, which must stay under 2 s) and one frame of the busiest
screens (which must stay well under the 16.7 ms of a 60 fps frame).

CI runs these checks on Windows x86-64, Linux x86-64 and Linux ARM64 for every push and pull request.

## Layout

| Path | Contents |
| --- | --- |
| `crates/gameforge` | The executable: window, screens, navigation, `egui_kittest` UI tests |
| `crates/gameforge_core` | Shared engines with no GUI code: cards, boards, grids, AI |
| `crates/gameforge_core/data/words` | Built-in English word lists for the word games |
| `crates/gameforge_core/data/chess` | Mate-in-two puzzle positions, one FEN per line |
| `crates/gameforge_core/examples` | `mate_in_two`, which generates the chess puzzles |
| `assets/` | Application icon (`icon.png` for the window, `icon.ico` embedded in the Windows `.exe`) |
| `packaging/` | Desktop entry, Flatpak manifest, AppStream metadata, Inno Setup script, macOS `Info.plist` |

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

The word lists in `crates/gameforge_core/data/words` are derived from SCOWL, Copyright
2000-2018 by Kevin Atkinson, and are distributed under its permission notice in
[SCOWL-COPYRIGHT.txt](crates/gameforge_core/data/words/SCOWL-COPYRIGHT.txt).

The Shogi piece kanji in `assets/fonts/shogi-kanji.otf` are a subset of Noto Serif JP,
Copyright 2017-2024 Adobe (http://www.adobe.com/), distributed under the SIL Open Font
License 1.1 in [OFL.txt](assets/fonts/OFL.txt).
