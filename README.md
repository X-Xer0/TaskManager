<h1 align="center">TaskManager</h1>

<p align="center">A Rust system monitor for Linux that shows processes, CPU, memory, network, and disk use.</p>

---

[Quick start](#quick-start) · [What is inside](#what-is-inside) · [Project layout](#project-layout) · [License](#license)

---

TaskManager, binary name `taskmgr`, is a small system monitor built with egui
for Arch Linux on Hyprland and Wayland. It lives in the system tray and shows
live numbers read from the Linux kernel. When a value cannot be read, it
shows `-` rather than inventing a zero.

## Quick start

You need Rust with Cargo (the code uses edition 2024). From the repo root:

```bash
make setup
make verify
cargo run --locked -- --snapshot
```

`make setup` builds the debug binary, `make verify` runs formatting,
linting, boundary checks, and tests, and the last command prints one JSON
snapshot of the system and exits, without opening a window. To use the
window, run `make dev` instead.

Gotcha: this is a Linux program. It reads `/proc` and `/sys`, was developed
on Arch with Hyprland/Wayland, and needs no root access. The tray icon needs
a StatusNotifierItem host such as Waybar. `make install` installs the release
binary to `~/.local/bin` with a desktop entry.

## What is inside

- Live process table with CPU, memory, disk I/O, network connections, nice
  value, and state, plus per-core CPU, memory, network, and disk graphs.
- Temperature and battery readings when the kernel exposes them, and
  read-only Services and Startup tabs based on systemd and autostart entries.
- Process actions for changing priority and killing a process, each behind a
  confirmation, with the process ID checked again before any signal is sent.
- Command-line flags: `--tray-only` starts hidden in the tray, `--toggle`
  shows or hides the running window, `--snapshot` prints one JSON snapshot
  and exits, and `--version` and `--help` print information and exit.

The code is split into [src/domain](src/domain) for pure types and parsers,
[src/infra](src/infra) for reading the kernel and other system data,
[src/ui](src/ui) for the egui window, and
[src/main.rs](src/main.rs) for wiring them together. Rules and a feature map
are in [docs/agent-rules.md](docs/agent-rules.md) and
[docs/feature-map.yaml](docs/feature-map.yaml), and
[tests/snapshot_cli.rs](tests/snapshot_cli.rs) tests the snapshot command.

## Project layout

```
TaskManager/
├── Cargo.toml        # package and dependencies
├── Makefile          # setup, dev, verify, and install targets
├── src/              # domain, infra, and ui code, plus main.rs
├── scripts/          # verify, driver, boundary checks, installer
├── tests/            # snapshot command test
├── docs/             # agent rules and feature map
└── packaging/        # desktop entry for taskmgr
```

Window size and visibility preferences are stored under
`~/.local/state/taskmgr/state.txt`; deleting that file resets them.

## License

This project is under the MIT License, as stated in [LICENSE](LICENSE).
