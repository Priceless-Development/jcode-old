# Flaky jcode-tui tests after the v1.5.0 merge (2026-12-09)

## Intent

The jcode-tui tests failed some of the time after the v1.5.0 merge. Find the cause, decide whether the merge or upstream caused it, and choose a fix.

## Evidence

Measured on `09cfce518` with `justrust test -p jcode-tui --lib --rerun -- <filter>`. Logs were kept in scratch and were not committed.

| Run | Filter | Failed runs | Failing tests |
| --- | --- | --- | --- |
| A | `helpers herdr` | 5/12 | `git_line_cache`, `git_watch`, herdr `capture_*`, herdr label tests, clipboard tests |
| B | `tui::app::helpers` (upstream code only) | 8/12 | `detected_resume_terminal_recognizes_handterm_term_program` 8/8, `git_line_cache` 1, `git_watch` 1 |
| C | `herdr tui::app::helpers --skip ordering_tests --skip handterm_term_program` (122 tests) | 0/10 | none |
| Serial | the 3 first failures, run alone in 1 pass | 0/1 | none |

`upstream/master` (`61ac63227`) has no commits to the files involved since `v1.5.0`. These bugs are still open upstream.

## Root causes

### Cause A: a clipboard test replaces the global PATH (upstream)

- `clipboard_helper.rs` `ordering_tests::StubPath::with` sets the `jcode_env` overlay `PATH` to the stub directory only. It holds `lock_test_env()` while it does this.
- `jcode_env::command` passes the overlay to child processes. Tests that start bare-name programs without taking that lock can therefore run while `PATH` has no `git`, `sh`, `sleep`, `head` or `cat`.
- Symptoms:
  - `git_line_cache` and `git_watch` fail with `NotFound`.
  - The herdr `capture_*` script stubs get no `head` or `sleep`.
  - `copy_via_clipboard_helper("cat"|"sleep")` returns false.
- jcode-tui has 29 bare-name spawn sites, so taking the lock at each caller does not scale.
- The fork's `PathHerdrStub` in `herdr.rs` adds its directory to the front of `PATH` and keeps the rest, so it is not the cause. Its tests only fail as victims of `StubPath`.

### Cause B: the handterm test reads the real environment (upstream, shows inside herdr)

- `helpers_tests.rs:144` sets `TERM_PROGRAM=handterm` and expects `handterm`.
- `detected_resume_terminal_with_client_env` (`jcode-terminal-launch/src/lib.rs:249`) checks `HERDR_ENV` and `HERDR_PANE_ID` first.
- This shell runs inside a herdr pane, so the real environment has both variables and the result is `herdr`. The failure happens every time inside herdr and never outside it, so it is not flaky.

## Alternatives (ranked)

1. **A1: the clipboard ordering tests stop mutating global state.** The test-only `first_helper_that_wins` starts `dir.join(name)` by absolute path, and helpers that are not stubbed get a path that does not exist. Delete `StubPath`.
   - Proof of problem: run A or B.
   - Proof of fix: run A 12 times with 0 failures, and the 4 ordering tests still pass.
   - Risk: low. Test code only.
2. **B1: the handterm test removes `HERDR_ENV`, `HERDR_PANE_ID`, `HANDTERM_SESSION` and `HANDTERM_PID` with `EnvVarGuard`** before it asserts.
   - Proof: the test passes inside herdr, and a herdr-only test still returns `herdr`.
3. A2: `StubPath` adds its directory to the front of `PATH` instead of replacing it.
   - Rejected: `xsel_takes_over_when_wl_copy_and_xclip_are_missing` would then find the real `wl-copy` or `xclip` on machines that have them.
4. A3: take `lock_test_env()` in every test that spawns a subprocess.
   - Rejected: 29 sites, and new tests will forget to take the lock.
5. A4: symlink the needed tools into the stub directory.
   - Rejected: a fragile allowlist.

## Recommendation

Apply A1 and B1 as one test-only fix. Both bugs are upstream, so send it to `1jehuang/jcode` as a PR and cherry-pick it into the fork branch. The merge introduced neither cause and needs no change.

## Unknowns

- Run C covered 122 tests, fewer than run A. A post-fix rerun of run A's exact filter is the real acceptance check.
- Production code never replaces `PATH`, so these bugs do not affect users.
