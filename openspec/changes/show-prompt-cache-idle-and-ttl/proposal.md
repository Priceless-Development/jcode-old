---
execution:
  version: 1
  depends_on: []
---
# Proposal

Unlinked change, not a roadmap outcome binding. Research: [cache-timer-omni-2026-11-23.md](../../../docs/research/cache-timer-omni-2026-11-23.md).

## Why

The main-agent TUI already has a prompt-cache countdown (`⏳ cache 4m 247K`, `🧊 cache cold ...`) in `ui_input_status_rendering.rs`, but users on named OpenAI-compatible profiles never see it. `cache_ttl_for_provider_model` (`crates/jcode-base/src/provider/mod.rs`) maps the profile name `omni` to `_ => None`. Every `KV_CACHE_USAGE provider=omni` log line shows `ttl_secs=None` for Sol, Luna and Opus. There is also no indicator for routes whose TTL is only an estimate, so nothing tells the user how long the session has been idle relative to the cache.

## What Changes

1. **Idle indicator, any route with a cache baseline.** The existing KV cache info widget body row gains `· idle Nm` (time since the last completed request that established the baseline). It is hidden while a request is in flight and after a provider/model/session/generation change, using the baseline validity checks from `cache_ttl_status()` without requiring a known TTL. It never claims expiry, so it is truthful for estimated TTLs (Sol, Luna). The widget still requires cache telemetry to be visible.
2. **Per-profile configured TTL.** `[providers.<name>] cache_ttl_secs` maps a model id or trailing-`*` prefix to seconds, for example `{ "claude-*" = 3600 }`. `cache_ttl_for_provider_model` consults it for named profiles, and the longest match wins. A configured TTL is treated as a known TTL (`is_estimate = false`), so the existing countdown, cold notice, redraw wakeup and `expired` miss classification work unchanged. This is a user-supplied policy assumption, not proof of provider eviction.

## Capabilities

### New Capabilities

- `prompt-cache-timer`: idle indicator and configured per-profile cache TTL.

## Impact

- `crates/jcode-config-types/src/lib.rs`: a `NamedProviderConfig` field.
- `crates/jcode-base/src/provider/mod.rs`: TTL lookup.
- `crates/jcode-tui/src/tui/info_widget.rs`, `info_widget_cache.rs`, `app/tui_state.rs`: idle data and render.
- `crates/jcode-tui/src/tui/redraw_schedule.rs`: minute-boundary redraw while deep idle.
- Callers of `cache_ttl_for_provider_model` (`agent.rs`, `app.rs`, `cache_request.rs`, `state_ui.rs`) gain the configured value with no signature change.

## Scope

In: the two items above and unit/render tests. Applying the proposed config to local `~/.jcode/config.toml` belongs to a later execution request; that file is untracked user config and is not part of this proposal write.

Out:
- Inferring TTL from model family without config.
- Reading `ephemeral_1h_input_tokens` (blocked: omni streams report `cache_write=0`).
- An always-visible countdown outside the existing last-10% window.
- Cache keepalive or pre-warm requests.
- OmniRoute changes.
- Swarm worker widgets.
- Remote SSH clients whose local config lacks the entry. These keep current behavior, because the TUI reads its own config.

## Resolved defaults

1. Idle text lives in the KV cache widget body row, not in the notification line. The notification line stays reserved for actionable expiry.
2. The config key sits at profile level as a pattern map, not on `[[providers.x.models]]`. A `models` entry sets `JCODE_OPENROUTER_STATIC_MODELS` and can alter the catalog.
3. Patterns support an exact id or a single trailing `*` only. No regex, no new dependency.
4. A configured TTL is treated as hard expiry by the existing UI and miss classifier. Label it as user-supplied policy in diagnostics; a later live idle probe can challenge, not prove, the `omni` value.
5. When the row is too narrow, the idle segment is dropped before the existing rates are truncated.

## Risks

- OmniRoute's default of 1h for Claude is read from bundled 3.8.54 code and is not observable in Jcode usage. If it is wrong, the countdown overstates warmth. Mitigation: config is opt-in, and task 4.2 can disprove the value.
- If the minute-boundary redraw is added carelessly, it can defeat deep-idle power savings. Limit idle-only full-frame redraw to a changed minute label, not every 5-second deep-idle tick.
