# GameForge

GameForge is a desktop command center for classic games. The home screen groups games
into categories (Card, Board, Brain, Logic Puzzles and Word). Each game has a Help menu
for new players.

Status: Phase 0 (project foundation). The window opens with no games yet. The roadmap
lives in the "GameForge roadmap" Claude document.

## Requirements

- Rust 1.95 or newer (`rustup update stable`)
- Windows x86-64, Linux x86-64 or Linux ARM64
- Linux only: X11 or Wayland development libraries, for example on Debian or Ubuntu:

  ```sh
  sudo apt-get install libxkbcommon-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev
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
```

CI runs these checks on Windows x86-64, Linux x86-64 and Linux ARM64 for every push and pull request.

## Layout

| Path | Contents |
| --- | --- |
| `crates/gameforge` | The executable: window, screens, navigation, `egui_kittest` UI tests |
| `crates/gameforge_core` | Shared engines with no GUI code: cards, boards, grids, AI |
| `assets/` | Application icon (`icon.png` for the window, `icon.ico` embedded in the Windows `.exe`) |

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
