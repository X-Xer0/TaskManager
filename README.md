# TaskManager

A Rust system monitor built with egui for Arch Linux on Hyprland/Wayland. One
binary (`taskmgr`), tray-resident, launched from rofi.

It never fakes a number: unreadable kernel counters render as `-`, never as
zero.

## Features

- Live process table: CPU, memory, disk I/O, network connections, nice, state
- System graphs: per-core CPU, memory, network, and disk rates
- Temperature (hwmon) and battery (power_supply) when the kernel exposes them
- Process details, priority (renice), and kill — always behind a confirmation,
  with PID-existence rechecked before any signal (PID <= 1 refused)
- Services and Startup tabs (read-only views of systemd/autostart entries)
- System tray (StatusNotifierItem via `ksni`): close hides to tray, clicking
  restores; a second launch toggles the running window
- Theme follows the system palette (portal, then Qt/GTK fallbacks)
- Headless JSON snapshot for scripting/diagnostics

## Requirements

- Linux with `/proc` and `/sys` kernel interfaces (developed on Arch + Hyprland/Wayland)
- Rust (edition 2024) with Cargo
- A StatusNotifierItem host (e.g. Waybar) for the tray icon
- `grim` only if you use the `shot` driver command

No root is required. Data the kernel restricts (e.g. other users' process I/O)
shows as `-` by design.

## Build and run

```sh
make setup                                   # cargo build --locked
make dev                                     # cargo run --locked
make verify                                  # fmt + clippy (-D warnings) + boundary checks + tests
make install                                 # user-local install: binary + rofi .desktop
```

`make install` builds the release binary, installs it to `~/.local/bin`,
installs `packaging/taskmgr.desktop` to your applications dir, and appends a
Hyprland float window rule (backing up your rules file first). Launch it from
rofi as "Task Manager".

## CLI

```
taskmgr              Open the window (or toggle it if already running)
taskmgr --tray-only  Start hidden in the system tray
taskmgr --toggle     Show or hide the running instance
taskmgr --snapshot   Print one JSON system snapshot and exit
taskmgr --version    Print version
taskmgr --help       Print help
```

Example snapshot:

```sh
taskmgr --snapshot | head -c 500
make drive ARGS="smoke"    # snapshot smoke check via the driver script
```

## Architecture

Sampling runs off the UI thread; the UI only renders snapshots.

- `src/domain/` — pure types, kernel parsers, rate math, formatting. std only, no file IO, no `/proc` paths.
- `src/infra/` — kernel IO (`/proc`, hwmon, battery), theme sources, persisted state, systemd/autostart hosts, process control, tray, single-instance socket. May import domain, never egui/eframe.
- `src/ui/` — egui rendering: graphs, table, tabs, dialogs. May import domain + infra.
- `src/main.rs` — wiring only: CLI flags, threads, channels, eframe boot.
- `scripts/` — verify, boundary checks, driver CLI, installer.
- `docs/` — rule ledger, feature map.

These boundaries are checked by `scripts/check-boundaries.sh` as part of
`make verify` (domain isolation, no `unwrap()` in domain/infra, no
`#[allow]` suppressions, warnings denied).

## Persisted state

Window size/visibility and UI preferences are stored tolerantly (unknown keys
ignored, bad values clamped) under your user state directory
(`~/.local/state/taskmgr/state.txt`). Deleting it resets UI state.

## License

MIT — see [LICENSE](LICENSE).
