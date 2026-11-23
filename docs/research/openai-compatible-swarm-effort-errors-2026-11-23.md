# OpenAI-compatible swarm effort and quota failures

2026-11-23 · Explore · research only.

## Outcome

Determine whether the reported `gpt-6-luna` errors share one cause and identify the smallest next investigation. This brief does not approve a code or provider change.

## Recommendation

Treat the errors as two independent failures. Current source already translates the `swarm` sentinel before serialization in the relevant OpenAI-compatible provider runtime, so a current-source defect is not established. First identify the exact runtime/build and route used by the failing request, then capture the outbound model and reasoning fields in one isolated reproduction. The `gh` 402 is exhausted monthly quota; do not retry or alter billing/provider access as part of this code investigation.

## Evidence

- Local log `logs/jcode-2026-11-22.log`, lines 305588-305590, records the `cx/gpt-6-luna` HTTP 400 at 2026-11-23 07:42:35 local time. Its message says `swarm` is not accepted and lists the real effort values (`none`, `minimal`, `low`, `medium`, `high`, `xhigh`, `max`).
- The same log, line 306320, records a later compound failure: `cx/gpt-6-luna` again returned the 400 for literal `swarm`, then `gh/gpt-6-luna` returned HTTP 402 with `You have exceeded your monthly quota (reset after 24h)`. This establishes separate route outcomes, not a common cause.
- Current `config.omni.toml` sets `[agents].swarm_effort = "high"`, `swarm_root_effort = "max"`, and `swarm_model = "omni:gpt-6-luna"`. This is a dirty, user-owned configuration file and was not changed. Config source alone does not establish the effective values used by the logged daemon.
- Source defines `swarm` as an internal sentinel (`crates/jcode-base/src/prompt.rs:96-115`). The direct OpenAI runtime maps it to a configured root effort before building its Responses payload (`crates/jcode-provider-openai-runtime/src/lib.rs:1179-1213`, `:1394-1466`). The OpenAI-compatible/OpenRouter runtime also resolves the sentinel before serialization (`crates/jcode-provider-openrouter-runtime/src/openrouter_provider_impl.rs:202-205`); tests cover the supported wire formats (`crates/jcode-provider-openrouter-runtime/src/openrouter_wire_tests.rs:228-275`).
- Therefore, the observed literal `swarm` is inconsistent with those normal paths. The leading explanations are a different/stale running runtime or a route/wrapper that handles effort separately. Logs do not record the outgoing reasoning field, so neither explanation is proven. The repository is dirty and the running daemon's exact binary/config snapshot was not verified.
- The 402 is an upstream quota response from the `gh` route. It is not caused by the `cx` effort value and cannot be repaired by Jcode serialization. Local code classifies exhausted quota as terminal, not retryable (`crates/jcode-provider-openai-runtime/src/openai_stream_runtime_model_errors.rs`).

## Adversarial check and alternatives

- The `cx` 400 conflicts with current-source conversion, so first confirm which runtime and route produced it.
- Do not change the user config to `high` as a workaround without identifying which setting supplied the literal. It could hide the failure and disable swarm mode.
- Do not treat the `gh` 402 as an effort-serialization regression or keep retrying it. The message states quota exhaustion.
- A broader automatic fallback from `cx` 400 to `gh` 402 would still fail and could waste requests. Any fallback policy needs separate error-class semantics and is outside this investigation.

## Bounded next investigation

Use a dedicated test session/private socket and the exact daemon binary/config that reproduces the problem. Spawn one `omni:gpt-6-luna` worker in swarm mode; capture only the outgoing model and reasoning fields (redact prompts, credentials, and unrelated headers). Verify that the `cx` request carries a real effort from the supported set, then exercise the same request through each route/wrapper involved in the error. If the normal path sends a real value but `cx` reports `swarm`, investigate route-side rewriting or stale runtime state. Do not use the quota-exhausted `gh` route as the acceptance path.

Acceptance: no request to a provider contains `swarm` as a wire effort; the selected real effort matches the configured swarm root effort after provider capability mapping; quota exhaustion remains a separate terminal failure.

## Limits

No model request, provider login, quota check, billing change, daemon restart, code edit, or test run was performed. Graft source lookup and direct source inspection were used; its graph refreshed during the read-only query. No external docs were needed because the provider error itself enumerates accepted values and the code paths/tests are local.
