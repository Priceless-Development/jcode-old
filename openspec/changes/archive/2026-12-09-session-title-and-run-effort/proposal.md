## Why
### PER-115: the visible title is the first prompt
- The red bar in the PER-115 screenshot is a herdr tab label written by the dots script, not by jcode. `to-mux-lib` `session_title` reads `.meta.title` (the first-prompt fallback) and `session_label` prints `<animal>: ${t:0:60}` (`~/dev/personal/dots/homelab/local-bin/.local/bin/to-mux-lib:61-74`).
- Jcode already resolves a better title: rename (`custom_title`), then todo-derived title, then prompt title (`crates/jcode-base/src/process_title.rs:59-69` `terminal_display_title_for_id`; `crates/jcode-todo-policy/src/lib.rs:980` `derive_session_title`). The terminal title, picker and recent index use it. 94% of the last 300 sessions have a todo-derived title, median 17 chars (`scratch/per125/title.md` §1.8).
- No CLI exposes that title, so external consumers cannot read it.
- Title cuts count chars, not display cells: `prompt_title` 64 chars (`crates/jcode-session-types/src/title.rs:7`, `:30`), `terminal_session_label` and window title 48 chars (`process_title.rs:35-43`, `:53`, `:82`). This breaks the AGENTS.md TUI rule for CJK and emoji.
- `plan.title` guidance is "Session name, 2-5 specific words" with no form and no refresh rule (`crates/jcode-app-core/src/tool/todo.rs:1128-1131`).
- Issue text correction: PER-115 says "plug the generated title in as `custom_title` of `resolve_session_name`". That is wrong. `custom_title` is the user `/rename` slot (`session.rs:928-934`), so a generated value there becomes sticky and blocks refinement. `resolve_session_name` (change `improve-session-name-projection`) returns the name (`chick`), not the title. This change does not depend on that change. If both land, they share the truncation helper only.

### PER-8: no per-run effort
- `Command::Run` has only `json`, `ndjson`, `message` (`src/cli/args.rs:215-227`); dispatch passes no effort (`src/cli/dispatch.rs:455-473`).
- `run` hosts its `Agent` in-process (`src/cli/commands.rs:2321-2363`), so `Agent::set_reasoning_effort` (`crates/jcode-app-core/src/agent/provider.rs:392`) applies directly. It validates against the provider ladder and returns an error for unsupported levels (`openrouter_provider_impl.rs:498-525`).
- `RunCommandReport` and the ndjson `done` event do not report the effort (`src/cli/commands.rs:1821-1827`, `:3083-3100`).
- Issue text correction: PER-8 names `anthropic_reasoning_effort = "low"`. The omni route is `open-ai-compatible` and reads `openai_reasoning_effort`. Both settings are `"high"` today (`config.toml:184-185`, `:204-216`).

## What Changes
- One display-cell truncation helper with a single `…`, used by `prompt_title` and `process_title.rs` in place of the char cuts.
- TodoWrite `plan.title` guidance: `<topic>: <activity>`, about 30 cells or less, update when focus changes.
- New read-only `jcode session title <SESSION> [--json]` beside `session rename` (`src/cli/args_management.rs:18`). It prints the resolved title and, with `--json`, the description (`plan.user_intention`), `null` when absent.
- Cross-repo (dots): `to-mux-lib` `session_title` calls that command and falls back to the current jq path. The tab label is the title alone when one exists, else the animal name (D1).
- `jcode run --effort <LEVEL>`, applied after provider setup and session restore, before the first turn. Invalid levels fail before any request.
- `reasoning_effort` in the `--json` result and the `--ndjson` `done` event.

## Capabilities
### New Capabilities
- `session-title-display`: title source, cell-width truncation, title command, herdr tab label.
- `run-reasoning-effort`: per-run effort flag and its report field.
### Modified Capabilities
None.

## Impact
- Code: `crates/jcode-session-types/src/title.rs` (+ `unicode-width = "0.2"` in its `Cargo.toml`, already in `Cargo.lock`), `crates/jcode-base/src/process_title.rs`, `crates/jcode-app-core/src/tool/todo.rs`, `src/cli/args.rs`, `src/cli/args_management.rs`, `src/cli/dispatch.rs`, `src/cli/commands.rs`, tests beside each.
- Cross-repo: `~/dev/personal/dots/homelab/local-bin/.local/bin/to-mux-lib`, `tests/test_to_mux_lib.py`. Separate commit in the dots repo.
- No config schema change, no new persisted field, no new model call, no migration.

## Non-scope
- LLM title generation, a refresh throttle and a new description field (rejected alternative in `scratch/per-115/`): cost, latency and a new model dependency, and it still needs the dots change to be visible. LLM fallback for the 6% of sessions with no plan is a possible follow-up only.
- Adding the todo title to `Session::display_title` or name lookup. `resume_tests.rs:214-259` forbids it.
- Picker description row (D2). Every picker item would grow from 2 to 3 rows. The description stays reachable through `jcode session title --json` and the existing `intent:` search hint (`session_picker/render.rs:422-432`).
- `--effort` with `--resume`: the flag is applied like any other run. No special persistence rules.
- Swarm spawn effort, global default changes, renaming `JCODE_OPENAI_REASONING_EFFORT`.
- Proof that the Omni gateway forwards `reasoning_effort` upstream. UNKNOWN; the report shows only what jcode sent.

## Decisions (default recorded, owner may override)
- D1. Tab label prefix: no `<animal>:` prefix when a title exists; the animal name alone otherwise. Matches the window-title policy (`process_title.rs:71-73`) and the issue's "after" screenshot.
- D2. Picker description row: not built (see Non-scope).
