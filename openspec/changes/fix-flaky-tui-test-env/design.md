## Context

`jcode_env` keeps a process-wide overlay of environment variables (`crates/jcode-env/src/lib.rs`). `jcode_env::command` applies the overlay to child processes. Tests that call `crate::env::set_var` therefore change the environment for every test that runs at the same time, unless all of them take `crate::storage::lock_test_env()`. jcode-tui has 29 bare-name spawn sites (`jcode_env::command("git"|"sh"|...)`), and most of their tests do not take that lock.

## Goals / Non-Goals

**Goals:** remove both causes so that `justrust test -p jcode-tui --lib -- helpers herdr` passes reliably, including when run inside herdr.

**Non-Goals:**
- Make all 29 spawn sites lock-safe.
- Change `jcode_env`.
- Change `PathHerdrStub`'s `PATH` handling (it only failed as a victim). Its script write now goes through the shared `install_stub` helper (decision 3), which is a test-only change.
- Open an upstream PR.

## Decisions

1. **Absolute-path stubs instead of a PATH overlay.** `first_helper_that_wins` gets the stub directory and calls `copy_via_clipboard_helper(dir.join(program).to_str(), args, ...)`. A helper that is not stubbed resolves to `dir/<name>`, which does not exist. `spawn` then fails, and the function returns `false`, which is the same contract as a missing binary. `StubPath` becomes a plain `TempDir` holder and does not touch the environment, so the tests no longer need `lock_test_env()`.
   - Rejected: prepending the stub directory to `PATH`. `xsel_takes_over_when_wl_copy_and_xclip_are_missing` would find a real `wl-copy` or `xclip` on the host.
   - Rejected: locking every spawning test. Too many sites, and new tests would forget the lock.
   - Rejected: symlinking tools into the stub directory. A fragile allowlist.
   - Second cause (found in the 12x herdr loop, 4/12 failed): once the ordering tests stopped taking `lock_test_env()`, they ran fully in parallel with other tests. A test thread that `fork()`s while a stub's write fd is still open lets the child inherit that fd until its `exec`. Exec'ing the stub in that window fails with `ETXTBSY` ("Text file busy"; captured with a temporary `eprintln` of the spawn error), `copy_via_clipboard_helper` returns `false`, and `wayland_still_wins_...` / `xsel_takes_over_...` see `None`. Fix, test code only: `StubPath::with` calls `wait_until_executable` after `chmod`. It probes the stub with a real exec and retries on `ExecutableFileBusy`. One successful probe proves no forked child still holds a write fd on that inode, and none can appear later. No sleep-and-hope and no change to production code. Not chosen: re-taking `lock_test_env()` (does not stop forks from unlocked tests, so it would not fix it).
2. **Clear the herdr markers in the handterm test.** Add an `EnvVarGuard::remove(key)` constructor to the existing local guard in `helpers_tests.rs`. `jcode_env::remove_var` hides the real variable. The guard restores the previous value on drop. The test already takes `lock_test_env()`.
   - `HANDTERM_*` does not need clearing, because those variables also resolve to `handterm`.

3. **Probe-exec every script stub in `herdr.rs` tests.** The same ETXTBSY race as in decision 1 hit the herdr fixtures (`script_herdr`, `FakeHerdr`, `LabelHerdr`, `PathHerdrStub`, and the two inline PATH stubs). It was proven with a temporary `eprintln` of the spawn error (`Os { code: 26, kind: ExecutableFileBusy }`) and failed `capture_*` tests. A test-only `install_stub(bin, script)` writes the script, `chmod`s it, and probe-execs it, retrying on `ExecutableFileBusy`. The probe sets `JCODE_STUB_PROBE=1` and an injected second script line exits at once, so the probe has no side effects (no `calls.log` entry).
4. **`ensure_test_jcode_home_if_unset` backs off when the env lock is held.** `create_test_app` calls it without the lock. When a lock holder on another thread had scoped `JCODE_HOME` to a tempdir, the function could observe it unset in the gap and overwrite it with the shared per-process home. `gather_ambient_info_filters_to_session_reminders_when_ambient_disabled` then read an empty queue (the queue file existed in its tempdir, the manager saw 0 items). The function now returns when `try_lock()` fails. Experiment before the change: 5/60 failures; with early return: 0/60.

## Risks / Trade-offs

- [The ordering tests no longer check `PATH` lookup] → `copy_via_clipboard_helper` passes the program unchanged to `Command`. Bare-name lookup is std behavior, and `helper_that_exits_successfully_counts_as_a_copy` and `long_lived_helper_counts_as_a_copy_without_blocking` still cover it with real `cat` and `sleep`.
- [Other tests that change PATH could appear later] → out of scope. The research note records the pattern.
