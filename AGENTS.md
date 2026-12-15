# TaskManager

Rust egui task manager for Arch + Hyprland/Wayland. One binary, tray-resident, launched from rofi.
It must never fake a number: unreadable kernel counters render as `-`, never as zero.

## Run
- setup: `make setup`
- dev: `make dev`
- verify: `make verify`   # must pass before any commit
- verify-full: `make verify-full`
- drive: `make drive ARGS="smoke"` (state, toggle, up, down, shot, logs, perf)
- install: `make install` (local user install + rofi .desktop)

## Invariants (max 10)
1. Domain stays pure: no GUI crates, no file IO, no `/proc` paths — enforced by `scripts/check-boundaries.sh` rule `boundary/domain-isolation`.
2. Infra never imports egui/eframe — enforced by `boundary/infra-no-gui`.
3. UI never reads `/proc` directly — enforced by `boundary/no-proc-paths-in-ui-domain`.
4. No `unwrap()` in domain/infra — enforced by `no-unwrap` in `scripts/check-boundaries.sh`.
5. No `#[allow]` suppressions (greenfield baseline zero) — enforced by `no-suppressions`.
6. Warnings are errors — enforced by `make verify` (`cargo clippy -- -D warnings`).
7. Process signals recheck existence and refuse pid <= 1 — enforced by tests in `src/infra/control.rs`.
8. Kernel parsers never panic on truncated input — enforced by fixture + truncation tests in `src/domain/parse.rs`.
9. Sampling runs off the UI thread; UI only renders snapshots — enforced by module layout (`src/infra/procfs.rs` owns the Sampler).
10. Persisted state is tolerant: unknown keys ignored, bad values clamped — enforced by `src/infra/state.rs` load path.

## Map
- `src/domain/` — pure types, parsers, rate math, formatting. Imports: std only.
- `src/infra/` — kernel IO (procfs, hwmon, battery), theme sources, state file, systemd/autostart hosts, process control, tray (ksni), single-instance socket. May import domain.
- `src/ui/` — egui rendering: graphs, table, tabs, dialogs, palette-to-visuals. May import domain + infra.
- `src/main.rs` — wiring only: CLI flags, threads, channels, eframe boot.
- `scripts/` — verify, boundary checks, driver CLI, installer.
- `docs/` — rule ledger, feature map.
- `.agent/` — recon, phase evidence logs, artifact bundles (gitignored outputs under `artifacts/`).

## Definition of done
- `make verify` green, artifact bundle under `.agent/artifacts/latest/`
- no new suppressions
- behavior changes ship with a test or a driver smoke row in `docs/feature-map.yaml`

## Escalate
- destructive signal defaults, new network-facing surface, deploy/install target changes, new paid service
