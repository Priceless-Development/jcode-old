## 1. Reproduce

- [x] 1.1 Inside a herdr pane on the current HEAD, run `justrust test -p jcode-tui --lib --rerun -- helpers herdr` 12 times. Record at least one failing run where `git_line_cache`, `git_watch` or herdr `capture_*` fails with `NotFound`, or where `detected_resume_terminal_recognizes_handterm_term_program` returns `left: Some("herdr")`. Logs go under `$JCODE_SCRATCH_DIR`.

## 2. Fix

- [x] 2.1 In `crates/jcode-tui/src/tui/app/helpers/clipboard_helper.rs` `ordering_tests`, pass the stub directory to `first_helper_that_wins` and start helpers by absolute path. Remove the `PATH` set/restore and the now-unneeded `lock_test_env()` calls. Verify that `rg -n 'set_var\("PATH"' crates/jcode-tui/src/tui/app/helpers/clipboard_helper.rs` returns nothing and `justrust test -p jcode-tui --lib -- clipboard_helper` passes all 4 ordering tests and the 3 helper tests.
- [x] 2.2 In `crates/jcode-tui/src/tui/app/helpers_tests.rs`, add `EnvVarGuard::remove(key)` and use it to clear `HERDR_ENV` and `HERDR_PANE_ID` in `detected_resume_terminal_recognizes_handterm_term_program`. Verify that `justrust test -p jcode-tui --lib -- detected_resume_terminal_recognizes_handterm_term_program` passes inside herdr, where `HERDR_ENV` is set.

## 3. Verify

- [x] 3.1 Inside herdr, run `justrust test -p jcode-tui --lib --rerun -- helpers herdr` 12 times. The fix passes when 0 of 12 runs fail and the test count matches the 1.1 baseline.
- [x] 3.2 `cargo fmt --check -p jcode-tui` and `justrust clippy -p jcode-tui --all-targets` show no new warnings in the touched files.

## 4. Close

- [ ] 4.1 Commit only the two test files and this change, as `test(tui): stop clipboard stubs and handterm test leaking env into parallel tests`, with the configured Git identity. Leave other agents' uncommitted files alone. Push to `origin` only (fork). Do not open an upstream PR.
- [ ] 4.2 Archive the change after 3.1 passes.
