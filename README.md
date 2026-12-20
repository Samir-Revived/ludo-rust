# LUDO — a complete animated Ludo game in Rust

Built with [macroquad](https://macroquad.rs). Single window, no assets to install (the font is embedded).

## Play (one click)

On Windows just double-click `Ludo.exe` — no install, no console window, no extra files.
(If SmartScreen warns about an unknown publisher: More info → Run anyway.)

## Build from source

```bash
cargo run --release
```

Requires Rust (https://rustup.rs). Works on Windows, macOS and Linux.
If you ever hit a dependency error on an older Rust, update Rust (`rustup update`) and delete `Cargo.lock`.

## Features

* **Start menu**: Play with Friends (2 / 3 / 4 players, pass-and-play) or Solo vs Bots
  (choose how many bots, your colour, and **Easy / Medium / Hard** difficulty), plus an optional Blockade rule.
* **Animations**: tumbling, bouncing dice; tokens hop square by square; captured tokens
  fly back to their yard with a screen shake; dust, bursts and confetti.
* **Full rules**: need a 6 to leave the yard; exact roll to finish; 6 = roll again;
  three 6s in a row forfeits the turn; capture sends a token home (+ bonus roll);
  start & star squares are safe; reaching home gives a bonus roll; no legal move = turn passes;
  optional blockades (two same-colour tokens can't be passed or landed on);
  play continues for 1st/2nd/3rd place with a results screen.
* **Bots**: Easy = random. Medium = captures, leaves yard, finishes, prefers safe squares.
  Hard = also reads danger (which opponent tokens can hit it), rescues exposed tokens, hunts targets.

## Controls

| Action | Input |
|---|---|
| Roll dice | Click the dice, or `Space` / `Enter` |
| Move a token | Click a glowing token, or press `1`–`4` |

The window is resizable; the game scales to fit.

## Code layout

| File | Purpose |
|---|---|
| `src/game.rs` | Rules engine + bot AI (pure logic, unit tested: `cargo test`) |
| `src/render.rs` | Board, tokens, dice, particles |
| `src/ui.rs` | Buttons / switches / text helpers |
| `src/main.rs` | Screens and the turn state machine |

## Android (APK)

The code compiles for Android (`aarch64` + `armv7`). To get an installable APK without installing anything locally,
use the included GitHub Actions workflow:

1. Create a free GitHub account and a new repository; upload the contents of this folder (keep `.github/`).
2. Open the repo's **Actions** tab -> **Build Android APK** -> **Run workflow**.
3. When it finishes, download the `ludo-apk` artifact (a zip containing `ludo.apk`).
4. Copy the APK to your phone and open it (allow "install unknown apps" when asked).

Or build locally with Docker:

```bash
docker run --rm -v "$(pwd)":/root/src -w /root/src notfl3/cargo-apk cargo quad-apk build --release
# result: target/android-artifacts/release/apk/ludo.apk
```

Notes: the APK is debug-signed, which is fine for sideloading. For Google Play you need a release keystore and an AAB.
The game runs in landscape; touch input acts as the mouse (tap the dice, tap a glowing token).

apk https://github.com/Samir-Revived/ludo-rust/actions/runs/50610846085/artifacts/17359742379
