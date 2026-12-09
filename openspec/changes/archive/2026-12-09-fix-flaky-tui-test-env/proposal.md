---
execution:
  version: 1
  depends_on: []
---
# Proposal

## Why

The jcode-tui unit tests fail some of the time in a parallel `cargo test` run. They failed 5 of 12 runs with filter `helpers herdr`, and 8 of 12 with filter `tui::app::helpers`. This blocks a trusted green gate for merges such as the v1.5.0 merge. Research: [flaky-tui-tests-2026-12-09.md](../../../docs/research/flaky-tui-tests-2026-12-09.md).

There are two causes, both in test code that came from upstream:

1. `clipboard_helper.rs` `ordering_tests::StubPath` replaces the process-wide `jcode_env` overlay `PATH` with a stub directory. Other tests that run at the same time and start `git`, `sh`, `sleep`, `head` or `cat` through `jcode_env::command` then fail with `NotFound`.
2. `helpers_tests.rs` `detected_resume_terminal_recognizes_handterm_term_program` reads the real environment. Inside a herdr pane, `HERDR_ENV` and `HERDR_PANE_ID` take priority over `TERM_PROGRAM`, so the test fails every time it runs in herdr.

## What Changes

- The clipboard ordering tests start each stub helper by its absolute path in a temporary directory. They no longer change `PATH`. A helper that is not stubbed resolves to a path that does not exist, so it behaves like a missing binary.
- The handterm test removes `HERDR_ENV` and `HERDR_PANE_ID` from the overlay for its duration, using an RAII guard, before it asserts.
- No production code changes. No upstream PR (the user decided this is a fork-only fix).

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities
<!-- none: test-only change, no spec-level behavior changes. `.openspec.yaml` sets `skip_specs: true`. -->

## Impact

- `crates/jcode-tui/src/tui/app/helpers/clipboard_helper.rs` (the `ordering_tests` module only)
- `crates/jcode-tui/src/tui/app/helpers_tests.rs` (the handterm test and the local `EnvVarGuard`)
- Not in scope: the `PATH` handling of `herdr.rs` `PathHerdrStub`. It adds its directory to the front of `PATH` and keeps the rest, so it only failed as a victim. The other 29 bare-name spawn sites also stay unchanged. In scope, test code only: the ETXTBSY probe in `herdr.rs` script stubs and the `ensure_test_jcode_home_if_unset` back-off (design decisions 3 and 4).

## Linear

- Issue: none: fork-local test hygiene found during the v1.5.0 merge, not tracked in Linear
- Initiative: none
- Scope slice: none
- Acceptance boundary: none
