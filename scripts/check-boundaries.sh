#!/usr/bin/env bash
# Deterministic constraints (Bootstrap Phase 2). Every failure names the legal path.
set -u
fail=0

check() { # id, pattern, dir, cause, fix
  local id="$1" pattern="$2" dir="$3" cause="$4" fix="$5"
  local hits
  hits=$(grep -rnE "$pattern" "$dir" --include='*.rs' 2>/dev/null || true)
  if [ -n "$hits" ]; then
    while IFS= read -r line; do
      echo "FAIL $id · $line · $cause · $fix"
    done <<< "$hits"
    fail=1
  fi
}

check "boundary/domain-isolation" 'egui|eframe' src/domain \
  "domain must not import GUI crates" "move rendering to src/ui/; domain speaks in plain types"
check "boundary/infra-no-gui" 'egui|eframe' src/infra \
  "infra must not depend on the GUI" "return plain data or AppEvent values; src/ui/ owns egui"
check "boundary/no-proc-paths-in-ui-domain" '/proc/' src/ui \
  "UI must not read kernel files directly" "call src/infra/ and render the returned types"
check "boundary/no-proc-paths-in-ui-domain" '/proc/' src/domain \
  "domain must not read kernel files directly" "put file IO in src/infra/procfs.rs; parse strings in domain"
check "no-unwrap" '\.unwrap\(\)' src/domain \
  "unwrap panics on kernel-shaped surprises; parsers return Option" "use Option/Result propagation or unwrap_or with a stated default"
check "no-unwrap" '\.unwrap\(\)' src/infra \
  "unwrap panics on kernel-shaped surprises" "propagate errors instead of panicking"
check "no-suppressions" '#\[allow' src \
  "suppressions need a reason and expiry; greenfield baseline is zero" "fix the lint or add a ledger row in docs/agent-rules.md first"

exit $fail
