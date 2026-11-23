# Cache timer UI for the main agent (omni route)

Date: 2026-11-23. Status: explore, no implementation.

## Finding

The countdown UI already exists. It does not show on the `omni` route because the route has no TTL.

- Render: `crates/jcode-tui/src/tui/ui_input_status_rendering.rs` (~L700). It shows `⏳ cache 4m 130K` while warm and `🧊 cache cold (130K tok) 1h 1m` after expiry.
- Gate: `CacheTtlInfo::expiry_notification_active()` in `tui/mod.rs` (~L1418). It needs `!is_estimate`, and the TTL must be in its final window: `(ttl/10).clamp(60,600)`.
- Redraw: `cache_cold_countdown_redraw_active` in `redraw_schedule.rs`.
- Source: `cache_ttl_status()` in `app/tui_state.rs` (~L2189). It returns `None` when `baseline.cache_ttl_secs` is `None`.
- TTL: `cache_ttl_for_provider_model` in `jcode-base/src/provider/mod.rs` (~L3036). It matches only `anthropic|claude|openrouter|jcode subscription|gemini` and OpenAI auth routes. The `omni` profile falls to `_ => None`.

Live evidence from `~/.jcode/logs`: every `KV_CACHE_USAGE provider=omni` line has `ttl_secs=None`. This holds for `gpt-6.2-sol`, `gpt-6-luna` and `claude-opus-5.5`.

## Provider TTL facts

| Upstream (through omni) | TTL | Hard expiry? | Source |
| --- | --- | --- | --- |
| Claude | 5m by default, 1h with `ttl:"1h"`. A hit refreshes it. The lifetime counts from request start. | Yes | Anthropic prompt-caching docs |
| Claude through OmniRoute | OmniRoute sets `ttl:"1h"` when `cache_control` has no TTL. See the bundled chunk `function(a){...d.ttl=b?"5m":"1h"}`. | Probably. Jcode cannot confirm this, because the usage it receives has no `ephemeral_1h_input_tokens` and `cache_write=0`. | OmniRoute 3.8.54 dist |
| OpenAI/Codex (Sol, Luna) | In-memory cache, typically 5 to 10m, up to 1h. Jcode already flags this as an estimate (`cache_ttl_is_estimate`). | No | `openai.rs` comments, existing policy |
| Azure Foundry DeepSeek | Not documented. The cache is keyed by `prompt_cache_key`. | Unknown | MS Learn (earlier session) |

## Options

A. **Per-model TTL in config** for named profiles. Example: `[providers.omni] cache_ttl = { "claude-*" = 3600 }`. Explicit, no guessing. Cost: a new config key, plus parsing in `cache_ttl_for_provider_model`, which takes only a provider string today.
B. **Infer from the model family** on named OpenAI-compatible profiles: `claude-*` gives 3600 (OmniRoute default), `gpt-*` gives an estimate, all others give `None`. No config is needed. Risk: the 1h assumption is OmniRoute-specific, so another proxy could use 5m and the timer would then lie.
C. **Infer from usage:** read `cache_creation.ephemeral_1h_input_tokens` when the gateway passes it through. This is the most truthful option, but the omni Responses path currently reports `cache_write=0`, so it is blocked on OmniRoute passthrough.
D. **TTL-free idle indicator:** show `idle 3m` (time since the last call completed) in the info widget KV cache panel, for every route. No provider knowledge is needed and it never makes a false expiry claim. It does not say when the cache dies.

Separate axis: **visibility**. Today the indicator appears only in the final 10% window, which is 6m for a 1h TTL. An always-visible indicator would need a new placement. The info widget title already reads `KV cache 93% yield`, and `idle 3m` or `4m left` could sit beside it.

## Adversarial checks

- A timer for an estimated TTL contradicts the existing policy comment: "an estimate says nothing about when the provider will actually evict cache". That rules out a countdown for Sol and Luna, and option D sidesteps the problem.
- Option B is falsifiable. Idle a Claude omni session for 6 to 59m, then send a prompt. If `read_pct` is about 0 with `miss=expired`, the 1h assumption is wrong.
- Swarm workers use `omni:` too. Main-agent scope means TUI only, which matches the existing code: the status line belongs to the session's own TUI.

## Recommendation

Use D + A-lite. Add an always-visible `idle Nm` to the KV cache panel for every route, and give the countdown a 3600s TTL for `claude-*` on `omni`, through a per-profile config field such as `cache_ttl_secs = 3600`. One config field avoids hardcoding OmniRoute behavior (B). Validate with the idle probe above before trusting the 1h value.
