# One entrypoint. Agents and humans run the same targets.
CARGO ?= cargo

.PHONY: setup dev verify verify-full fix drive artifacts clean install

setup: ## Install pinned deps and build debug binary (enables drive)
	$(CARGO) build --locked

dev: ## Run the app (debug, with logs to stderr)
	$(CARGO) run --locked

verify: ## Fast inner loop: fmt + clippy + boundaries + tests, writes artifact bundle
	@bash scripts/verify.sh

verify-full: verify ## Everything: release build + snapshot smoke via drive
	$(CARGO) build --release --locked
	@TASKMGR_BIN=target/release/taskmgr bash scripts/drive.sh smoke

fix: ## Safe autofixes only (format). Never hides a failure.
	$(CARGO) fmt

drive: ## Runtime driver: make drive ARGS="state|smoke|toggle|up|down|shot|logs|perf"
	@bash scripts/drive.sh $(ARGS)

artifacts: ## Print latest artifact bundle path
	@readlink -f .agent/artifacts/latest 2>/dev/null || echo ".agent/artifacts/latest (none yet)"

clean: ## Remove generated state without touching source
	rm -rf target .agent/artifacts .agent/app.pid .agent/app.log

install: ## Local user install + rofi .desktop (release build required)
	@bash scripts/install.sh
