## 1. Configured TTL (`jcode-config-types`, `jcode-base`)

- [x] 1.1 Red tests in `crates/jcode-base/src/provider/` for the prefix match, longest match, no match, invalid entries, and built-in providers unaffected. Test config lookup without mutating global config shared by parallel tests.
- [x] 1.2 Add `cache_ttl_secs: BTreeMap<String, u64>` (serde default, skip if empty) to `NamedProviderConfig`. Resolve in `cache_ttl_for_provider_model` after the built-in arms via `config().providers.get(provider)`. Built-in names keep priority. `cache_ttl_is_estimate` stays false for configured hits. No signature change.
- [x] 1.3 `cargo test -p jcode-base provider` and `cargo test -p jcode-config-types`.

## 2. Idle indicator (`jcode-tui`)

- [x] 2.1 Red render and state tests in `info_widget_tests.rs` and `app/tests/`: `idle 12m` present on a valid baseline without a TTL, absent when processing or when the baseline is invalid, dropped at narrow width with the rates text unchanged.
- [x] 2.2 Add `idle_secs: Option<u64>` to `CacheHitInfo`. Fill it in `tui_state.rs` from `kv_cache_baseline.completed_at` under the `cache_ttl_status()` identity checks without the `cache_ttl_secs?` gate, `None` while processing. Render ` · idle {format_compact_age}` in `render_kv_cache_rates_line` when it fits. Preserve cached-telemetry widget visibility.
- [x] 2.3 Redraw test in `redraw_schedule` tests: deep idle with a valid baseline yields a redraw on a changed idle-minute label, not on each 5-second tick. Preserve existing countdown repaint.
- [x] 2.4 Run `cargo test -p jcode-tui info_widget`, `cargo test -p jcode-tui redraw_schedule`, and `cargo test -p jcode-tui kv_cache` as separate test filters.

## 3. Integration

- [x] 3.1 Integration test: `KV_CACHE_USAGE` for `omni` + `claude-*` with the configured TTL logs `ttl_secs=Some(3600)`, and idle beyond the TTL classifies as `expired` (`kv_cache_monitor` path). Cover a 5-minute stream: use the request-start time for the configured expiry baseline while retaining response-completion time for idle display. Check current baseline/replay consumers before changing timestamp semantics.
- [x] 3.2 `cargo fmt --check` and clippy on the touched crates. Run the full `cargo test` for the touched crates. The pre-existing `session_cache_affinity_tests` timeout is unrelated and must be noted, not fixed here.
- [x] 3.3 `openspec validate show-prompt-cache-idle-and-ttl --strict`.

## 4. Runtime acceptance

- [ ] 4.1 If later authorized to apply the change, add `cache_ttl_secs = { "claude-*" = 3600 }` under `[providers.omni]` in local `~/.jcode/config.toml` only after comparing its current content (untracked, not committed). Build selfdev and run on an isolated socket per `.agents/AGENTS.md`. Capture debug_socket frames for `idle Nm` on Sol and the `⏳ cache` countdown on Claude; use a test fixture for 55m if a runtime time hook is unavailable. Do not disturb the shared daemon.
BLOCKED (recorded 2026-12-07): runtime acceptance observed the `⏳ cache` countdown and the user-configured label live on an isolated socket (75s profile TTL, not the 3600s path). `idle Nm` cannot be observed in the running TUI: c6b81e712 removed `KvCache` from `WidgetKind::all_by_priority()` and `info_widget_tests.rs` asserts it stays out, so the widget that carries the idle segment is not rendered. Needs a decision: (1) render idle in a visible surface (Overview or status line), (2) re-add `KvCache` to the layout, or (3) amend the spec. 4.1 stays open. Do not archive.

Optional follow-up, not an acceptance gate: if a later execution request permits billable calls, keep a real Claude omni session idle for 6 to 59m, send a prompt, and record `read_pct`/`miss`. A high read is consistent with 1h but does not prove it; near-zero can have other causes. Do not automatically change configured retention on a single miss.

Shared-daemon promotion/reload is separate from this change's isolated acceptance and needs the user's restart authorization.

## 5. Close

- [ ] 5.1 For later implementation: review the diff and independent review result, then commit only scoped hunks with the configured Git identity (`feat(tui): ...`). Preserve the user's dirty `crates/jcode-tui/src/tui/app.rs` hunks.
- [ ] 5.2 Archive only after implementation acceptance, independent review and the selected delivery path; do not archive this proposal as completed.
