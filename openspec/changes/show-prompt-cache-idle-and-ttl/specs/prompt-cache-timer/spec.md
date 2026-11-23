## ADDED Requirements

### Requirement: Idle indicator
The KV cache info widget SHALL show the time since the last completed request that established the current cache baseline as `idle Nm` on its body row, for any provider route with a valid baseline, without requiring a known TTL. It SHALL NOT state or imply cache expiry. The existing cache-telemetry widget visibility rules SHALL remain unchanged.

#### Scenario: Idle on an estimated-TTL route
- **WHEN** the active route is `omni` with model `gpt-6.2-sol`, the last request completed 12 minutes ago and no request is in flight
- **THEN** the KV cache body row contains `idle 12m` and the notification line shows no `⏳` or `🧊` cache text

#### Scenario: Request in flight
- **WHEN** a request is processing
- **THEN** the body row omits the idle segment

#### Scenario: Baseline invalid
- **WHEN** the session, cache generation, provider or model differs from the stored baseline
- **THEN** the body row omits the idle segment

#### Scenario: Narrow widget
- **WHEN** the widget inner width cannot fit the rates plus the idle segment
- **THEN** the idle segment is dropped and the existing `last N% · session N%` text renders unchanged

#### Scenario: Idle text advances while deep idle
- **WHEN** the TUI is deep idle with a valid baseline and the idle minute value changes
- **THEN** the widget repaints on the next deep-idle tick after the displayed minute changes, without repainting on every deep-idle tick solely for the idle indicator

### Requirement: Configured per-profile cache TTL
A named provider profile SHALL accept `cache_ttl_secs`, a map from a model id or trailing-`*` prefix to positive seconds. TTL lookup for that profile SHALL return the longest matching valid entry. Jcode SHALL treat configured values as a known, non-estimated policy while labeling them as user-configured rather than provider-verified. Where the provider measures retention from request start, the countdown SHALL NOT overstate the remaining time by starting at response completion.

#### Scenario: Prefix match enables countdown
- **WHEN** `[providers.omni] cache_ttl_secs = { "claude-*" = 3600 }`, the model is `claude-opus-5.5`, and the last request completed 55 minutes ago
- **THEN** `cache_ttl_for_provider_model("omni", Some("claude-opus-5.5"))` returns `Some(3600)`, `cache_ttl_is_estimate` is false for it, and the notification line shows no more than `⏳ cache 5m` (less if the prior response took time)

#### Scenario: Expiry after configured TTL
- **WHEN** the same configuration applies and the next request starts 61 minutes after the baseline completed with a low read
- **THEN** the notification line had shown `🧊 cache cold`, and the miss reason is `expired`

#### Scenario: Longest match wins
- **WHEN** entries `"claude-*" = 3600` and `"claude-haiku-*" = 300` exist and the model is `claude-haiku-5.5`
- **THEN** the TTL is 300

#### Scenario: No match keeps current behavior
- **WHEN** the model is `gpt-6.2-sol` and no entry matches
- **THEN** TTL lookup returns `None` and no countdown appears

#### Scenario: Invalid entries are rejected
- **WHEN** an entry has value 0, an empty pattern, or a `*` that is not the final character
- **THEN** that entry is ignored with a logged warning, and other entries still apply

#### Scenario: Long response does not extend expiry
- **WHEN** a Claude request starts with a 3600s configured TTL and streams for 5 minutes before completing
- **THEN** the next countdown uses at most 55 minutes from completion, not a fresh 60 minutes

#### Scenario: Built-in providers unaffected
- **WHEN** the provider is `anthropic`, `openrouter`, `gemini` or an OpenAI auth route
- **THEN** TTL lookup and estimate status match pre-change behavior, even if a profile with the same name defines `cache_ttl_secs`
