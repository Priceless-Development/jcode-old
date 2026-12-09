## Context

`jcode_env` keeps a process-wide overlay of environment variables (`crates/jcode-env/src/lib.rs`). `jcode_env::command` applies the overlay to child processes. Tests that call `crate::env::set_var` therefore change the environment for every test that runs at the same time, unless all of them take `crate::storage::lock_test_env()`. jcode-tui has 29 bare-name spawn sites (`jcode_env::command("git"|"sh"|...)`), and most of their tests do not take that lock.

## Goals / Non-Goals

**Goals:** remove both causes so that `justrust test -p jcode-tui --lib -- helpers herdr` passes reliably, including when run inside herdr.

**Non-Goals:**
- Make all 29 spawn sites lock-safe.
- Change `jcode_env`.
- Change `PathHerdrStub`.
- Open an upstream PR.

## Decisions

1. **Absolute-path stubs instead of a PATH overlay.** `first_helper_that_wins` gets the stub directory and calls `copy_via_clipboard_helper(dir.join(program).to_str(), args, ...)`. A helper that is not stubbed resolves to `dir/<name>`, which does not exist. `spawn` then fails, and the function returns `false`, which is the same contract as a missing binary. `StubPath` becomes a plain `TempDir` holder and does not touch the environment, so the tests no longer need `lock_test_env()`.
   - Rejected: prepending the stub directory to `PATH`. `xsel_takes_over_when_wl_copy_and_xclip_are_missing` would find a real `wl-copy` or `xclip` on the host.
   - Rejected: locking every spawning test. Too many sites, and new tests would forget the lock.
   - Rejected: symlinking tools into the stub directory. A fragile allowlist.
2. **Clear the herdr markers in the handterm test.** Add an `EnvVarGuard::remove(key)` constructor to the existing local guard in `helpers_tests.rs`. `jcode_env::remove_var` hides the real variable. The guard restores the previous value on drop. The test already takes `lock_test_env()`.
   - `HANDTERM_*` does not need clearing, because those variables also resolve to `handterm`.

## Risks / Trade-offs

- [The ordering tests no longer check `PATH` lookup] → `copy_via_clipboard_helper` passes the program unchanged to `Command`. Bare-name lookup is std behavior, and `helper_that_exits_successfully_counts_as_a_copy` and `long_lived_helper_counts_as_a_copy_without_blocking` still cover it with real `cat` and `sleep`.
- [Other tests that change PATH could appear later] → out of scope. The research note records the pattern.
