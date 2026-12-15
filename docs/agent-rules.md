# Rule ledger

| ID | Rule | Why | Enforcement | Scope | Added | Review |
|---|---|---|---|---|---|---|
| R-01 | Domain imports std only (no egui/eframe) | Pure parsers survive toolkit churn on rolling releases | `boundary/domain-isolation` in `scripts/check-boundaries.sh` | src/domain | 2026-12-11 | 2027-03 |
| R-02 | Infra never imports egui/eframe | Tray/socket code must run before and without the GUI | `boundary/infra-no-gui` | src/infra | 2026-12-11 | 2027-03 |
| R-03 | No `/proc` paths in ui/domain | One blessed IO layer keeps sampling honest and testable | `boundary/no-proc-paths-in-ui-domain` | src/ui, src/domain | 2026-12-11 | 2027-03 |
| R-04 | No `unwrap()` in domain/infra | Kernel-shaped surprises must degrade, not panic | `no-unwrap` | src/domain, src/infra | 2026-12-11 | 2027-03 |
| R-05 | No `#[allow]` suppressions | Suppressions hide the next real warning | `no-suppressions` | src/ | 2026-12-11 | 2027-03 |
| R-06 | Warnings denied in verify | Dead code and API drift surface immediately | `cargo clippy -- -D warnings` in `scripts/verify.sh` | all | 2026-12-11 | 2027-03 |
| J-01 | Prefer one blessed sampler path over ad-hoc reads | judgment | code review | src/infra | 2026-12-11 | 2027-03 |
| J-02 | Confirm before every process signal | judgment | code review + dialog in `src/ui/mod.rs` | src/ui | 2026-12-11 | 2027-03 |
