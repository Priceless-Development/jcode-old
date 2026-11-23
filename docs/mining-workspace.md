# Workspace memory and context design mining

**Scope:** design evidence only. No implementation, Git mutation, installation, worktree, plugin type command, live Hindsight bank call, or disclosure of private data. Working identity verified as the Jcode source checkout `/home/nyaptor/.jcode` (`origin=https://github.com/leonardoacosta/jcode.git`). This note belongs to the assigned scratch path only.

## Recommendation

Keep workspace identity as verified provenance, not a new universal config root. Reuse Jcode's existing `add-config-composition` contract for explicit file composition and `workspace-aware-context` for workspace matching and target verification. Add a narrowly scoped follow-up design task to reconcile their interaction: global user settings establish defaults; ordered workspace rules are user-owned policy; repository and subdirectory config are local settings only when explicitly discovered/selected by the config contract; session/run overrides remain ephemeral and strongest. Record the supplying source for every effective setting and memory action. Unknown or conflicting workspace identity means no workspace-scoped automatic memory read/write or workspace hints, not a guessed identity.

Use native memory tool/API integration and compact context blocks, not Tern-style side panels. Tern's file blocks are a terminal display/editing affordance, not a model context, policy provenance, or persistence contract.

## Evidence and transferable patterns

### OMP layered settings

Installed source: `~/.bun/install/global/node_modules/@oh-my-pi/pi-coding-agent/src/config/settings.ts`.

- `:65-66`: named provenance layers (`env`, `runtime`, `overlay`, `project`, `global`, `default`). **Adopt** explicit provenance vocabulary and machine-readable source metadata; **adapt** names/semantics to Jcode instead of copying OMP's agent-specific layers.
- `:135-149`: project read retains `sourcePaths`; reload modes distinguish strict failure from keep-last-good. **Adopt** source-set tracking and observable reload state. **Reject as workspace default** keep-last-good for security-sensitive memory scope: stale workspace grants can outlive identity changes. Fail closed for automatic cross-session retrieval/store if current source set cannot be established.
- `:159-171`: cwd, agentDir, readOnly, overrides, and explicit configFiles are separate inputs. **Adopt** explicit separation between location, read-only discovery, and run overrides. **Reject** any implicit meaning that a cwd change grants trust or memory access.
- `:879-892`: effective precedence is runtime > config overlay > project > global > parent > default, and `getProvenance` identifies the supplying layer. **Adopt** winner provenance; **adapt** policy precedence to Jcode's safety rules, keeping explicit user/run opt-out strongest and workspace scoping as a filter, not a lower-level permission grant.
- `:1288-1318`: `cloneForCwd` reloads project scope while retaining global/explicit overlays and reapplying overrides. **Adopt** scope re-evaluation on cwd/repository change; **adapt** by recomputing verified repo/workspace identity and memory bank on every target transition, with no blind copying of prior workspace authority.
- `:1553-1591`: exposes resolved overlay files and separate cloned global/project settings. **Adopt** inspectable, immutable effective snapshots and source paths. Do not return mutable internal settings or values containing secrets in diagnostics.
- `:2410-2453`: resolves one absolute cwd for discovery, merges project capability items and retains source paths. **Adopt** one canonical scope root per resolution and path-aware provenance. The code itself notes incomplete level metadata for nested user-scoped sources; **do not** infer provenance from path strings alone.
- `:2495-2537`: explicit overlays load in given order and missing/malformed files error rather than silently falling back. **Adopt** deterministic explicit inputs and safe failure. **Adapt** failures according to consumer: display may degrade with a visible status, but memory actions cannot silently use a previous workspace bank.

### OMP advisor/watchdog search path

Installed source: `~/.bun/install/global/node_modules/@oh-my-pi/pi-coding-agent/src/advisor/watchdog.ts`.

- `:57-64`: documents a bounded search from user agent dir through cwd ancestors to repo root/home, both standalone and `.omp/` candidates, user-first and ancestor-to-leaf. **Adopt** explicit, deterministic scopes and ordering; **reject** copying implicit all-ancestor discovery for durable memory policy because it makes hidden parent config unexpectedly authoritative.
- `:66-103`: asks VCS for repo root, then walks ancestor directories; failure logs and continues. **Adapt** root detection as evidence only. If repository identity is unresolved, classify unknown; do not treat an arbitrary ancestor as trusted repo root.
- `:105-133`: filters candidates, marks user/project levels, computes depth, sorts; non-missing read failures warn. **Adopt** source records and explicit order. **Reject** path-depth sorting as the authority model: first resolve verified repository/workspace boundary, then determine which selected sources apply.
- `:140-147`: expands imports and turns each watchdog file into an `<attention>` system-prompt block. **Adopt** compact, bounded, clearly delimited context blocks with source labels. **Reject** treating arbitrary imported text as instructions to tools or as permission to call/store memory.

### Tern CLI (installed binary, no source found)

`tern --version` reports `tern 0.9.18 (6f1fa0f)`. `tern --help` and `tern open --help` were read only. The help documents `tern open [--split right|down|--tab|--preview] [--wait] PATH...`, opening files in terminal file blocks; `--preview` keeps focus, and `--wait` blocks until opened blocks close. No `tern open` action was run because it can alter a user-visible window. No plugin type command was run because it writes. Source-level behavior beyond this CLI contract is unknown.

**Decision:** reject side panels/file blocks as Jcode memory architecture. They can aid a human inspecting source, but do not solve scoped retrieval, retention, provenance, consent, or session continuity. A native context block should be inspectable in prompt/debug output and should state workspace/source and uncertainty without dumping private memory.

### Hindsight Hermes integration (pinned upstream evidence)

Primary source read: [`vectorize-io/hindsight` at `d56c4acdf59c41957613d399094cdf8c489b060c/hindsight-integrations/hermes/README.md`](https://raw.githubusercontent.com/vectorize-io/hindsight/d56c4acdf59c41957613d399094cdf8c489b060c/hindsight-integrations/hermes/README.md). This is the requested pinned revision/path, not a claim about current upstream `main`.

- README sections “Config”, “Memory Bank”, “Recall”, “Retain”, “Integration”, “Tools”: distinct bank identity, recall limits/types/tags, automatic recall/retain switches, and `hybrid`/`context`/`tools` modes. **Adopt** explicit independent read/recall and write/retain controls, bounded retrieval, and a clear source/target bank identity. **Adapt** the settings to Jcode's own policy/config model, never Hermes config names as Jcode contract.
- `bank_id_template` supports profile/workspace/platform/user/session placeholders. **Adopt cautiously** bank partitioning as a safety boundary. Prefer deterministic workspace bank IDs derived from validated workspace IDs, not raw repo paths, origin strings, user names, or secrets. A template alone is not verification.
- “Tools” identifies retain, recall, reflect; “Integration” separates automatic context injection from tool availability. **Adopt** native callable memory operations plus optional bounded prefetch; do not require all modes to expose write tools. User opt-out must disable both automatic retention and explicit memory writes where appropriate.
- “Cloud”, “Local Embedded”, “Local External”, environment variables and “Local Embedded LLM” establish several deployment and credential paths. **Reject** assuming a single endpoint or backend. Jcode adapter needs an explicit configured provider and secret scope; never put credentials in prompts, logs, source diagnostics, or bank identifiers.
- README says retained conversations invoke extraction/LLM work, and recall can be asynchronous or synchronous. **Adopt** cost/latency visibility and bounded/nonblocking defaults; default to no live calls during design/verification. No bank calls were made.
- README describes memory data outside plugin source and warns about disabling competing memory stores. **Adapt** only as a migration/interoperability note. Do not disable Jcode's existing memory or migrate data without explicit user approval.

The Hindsight README documents a Hermes plugin interface, not a stable Jcode SDK contract. Before implementation, verify the versioned public API, auth handling, retention semantics, deletion/forget support, and test doubles without contacting a live bank.

## Existing proposal fit and reconciliation

### `openspec/changes/add-config-composition`

Inspected `design.md`, `specs/config-composition/spec.md`, `tasks.md`, and `research.md`.

- Strong fit: explicit root `include`, relative/contained files, deterministic ordered merge, raw values merged before one typed deserialization, source paths and winning source, strict failure for policy-sensitive consumers, whole-config fallback only for non-authoritative display, source-set freshness, no auto-migration, and disposable `JCODE_HOME` tests.
- **Adopt as the sole file-composition authority.** Do not add a competing implicit config.d walk or a second memory-specific include mechanism.
- **Adapt for provenance completeness:** winning-value source alone is insufficient for workspace identity. Retain every contributing file and resolution scope (global, verified workspace/repository, subdirectory, run override), including shadowed sources where freshness/security decisions need them.
- **Potential contract gap:** existing design explicitly does not add the consumer semantics of every subsystem. Memory integration should consume strict effective config and source identity; composition must not itself grant workspace identity or access.

### `openspec/changes/workspace-aware-context`

Inspected `proposal.md`, `design.md`, `specs/workspace-context/spec.md`, `specs/workspace-hooks-and-swarm/spec.md`, and `tasks.md`.

- Strong fit: strip origin credentials; ordered user rules; unknown on no repo/no origin/no match; verify the worker's actual target; do not propagate authority solely from coordinator; bounded prompt hint; repository identity is verified before workspace policy.
- **Adopt** the verified workspace resolver as the memory scope input. Reuse its identity rules rather than create a second matcher.
- **Adapt** the existing inheritance rule: same-repository worktree may reuse workspace identity only after actual repository/workspace verification. Different, unknown, or changed target must re-resolve and drop inherited memory scope.
- **Do not conflate** workspace hints (advisory) with permissions. A configured tracker/branch/skills block is not evidence to read or retain memories.
- **Open gap:** existing proposal's approved open choices describe matcher syntax, identity mismatch warning severity, and re-detection timing, but do not decide memory consent, bank partition, subdirectory boundary, shared-workspace access, or forgetting semantics. Those remain explicit implementation design questions, not settled by approval of workspace context.

## Proposed config and precedence model

Do not implement until incorporated into the owning OpenSpec designs. Suggested resolution record:

`effective setting = { value, source_id, source_kind, scope_root, workspace_id?, verified_at, source_set_fingerprint }`

Suggested layers, lowest to highest, subject to existing Jcode contract:

1. global user config: defaults and provider choice; never asserts repository identity;
2. ordered workspace rules from user config: map verified sanitized origin to workspace ID and workspace policy;
3. repository-scoped local config: applies only inside the verified repository, and only if explicitly enabled/selected; cannot override a user-level memory denial or expand provider permissions;
4. subdirectory config: optional, narrower scope only; cannot silently expose parent/sibling memory and cannot expand a workspace access boundary;
5. explicit invocation/session overrides: strongest for ephemeral opt-out/selection; never persisted implicitly.

Precedence needs distinguish ordinary preferences from safety constraints: a lower-precedence denial/consent boundary must not be overwritten by a more specific allow. Prefer a policy meet/intersection: narrowest verified scope, explicit deny wins, unresolved identity denies automatic recall/retain. Source provenance is retained even when values are masked. No automatic ancestor scanning for memory policy. Root and subdir selection must be explicit, stable across cwd changes, and credential-safe.

## Safe defaults to carry forward

- No match, detached/non-repository path, failed VCS resolution, conflicting rules, malformed relevant source, or target change => workspace `unknown`; no automatic workspace-specific recall or retention.
- No live bank API calls in acceptance checks. Use an in-memory fake and assert bank IDs/payloads do not contain tokens, origin userinfo, raw paths, or unrelated private content.
- Bounded recall count/bytes/tokens; no unbounded prompt dumps. Default background/prefetch must be optional and clearly surfaced; sensitive contexts can disable it.
- Automatic retention defaults off until consent, retention/redaction, deletion, and data-boundary decisions are specified. Explicit user-requested storage can be separate and still obey configured policy.
- Provider credentials remain in approved secret storage. Logs include source paths/IDs only when safe, never values, memory text, or secrets.
- Resolve and fingerprint all applicable sources on repository/cwd switch. Never let cache keys use only root config metadata when selected fragments or identity files can change.
- Error behavior is consumer-specific: strict and deny for memory authorization/target selection; safe visible failure for UI; do not silently use last-known-good workspace identity.
- Avoid side panels as a substitute for a provenance-bearing prompt/context block and native memory tools.

## Bounded follow-up tasks and adversarial acceptance checks

1. **Reconcile proposal boundaries:** amend design only, not existing implementation tasks, to state which proposal owns workspace identity, file layering, memory policy, and native Hindsight adapter. Check no duplicate config discovery or workspace matcher.
2. **Define the resolution contract:** specify effective source records, deterministic precedence plus deny/consent intersection, verified identity transitions, repo/subdir/root policy, and safe diagnostics. Test conflict, missing source, cwd switch, nested repo, worktree, detached HEAD, and changed origin.
3. **Define Hindsight adapter boundary:** document exact public endpoints/SDK contract at a pinned version; provider-specific credentials; fake transport; recall limits; retain opt-in; no live-bank acceptance. Test provider outage/auth error and ensure no fallback to a different workspace bank.
4. **Specify consent and lifecycle:** decide retention consent/default, sensitive data redaction, deletion/forget, user opt-out, and behavior on workspace rename/removal. Verify opt-out disables automatic and explicit writes and the deletion route targets only the selected bank.
5. **Build deterministic fixtures:** global + workspace + repo + nested-directory + run override sources, with duplicate/conflicting workspace match, unknown origin, credentials in origin, symlink/path escape, malformed fragment, masked fragment edit, same-length edit, and stale source recovery. Assert winning provenance and all source fingerprints.
6. **Exercise context boundary:** fake memory contains distinct sentinel facts in two banks. Verify A context never returns or retains B sentinel after repo/subdir switch; unknown identity returns neither; explicit scope change takes effect immediately; result length stays bounded; prompt diagnostics disclose labels/provenance but not unrelated memory.
7. **Verify workers and restart:** propagate provenance only; each worker verifies actual target; test same-repo worktree accepted only after verification, other repo/unknown target rejected, cwd mutation during run invalidates scope, restart preserves config but not stale in-memory grant.
8. **Verify no user-visible side effects:** Tern remains an optional human file inspection tool only. No plugin install/type command, no Tern window opening in automated tests, no network/bank calls, no writes to live user config, and no external publishing.

## Unknowns / decisions not settled by evidence

- Does Jcode's existing memory backend expose Hindsight-compatible retain/recall API or a provider interface? Not established here; inspect actual Jcode memory architecture before choosing adapter shape.
- Which scope is intended for personal memories: global user, workspace, repository, subdirectory, or a selected combination? Existing proposals do not answer.
- Is sharing one workspace bank across multiple repositories acceptable? Does a monorepo need one bank or per-package scopes?
- What explicit user consent/retention/deletion controls apply, and should user explicitly requested memory write be available when automatic retention is off?
- Does Hindsight's pinned API support required delete/forget, metadata filters, strict bank isolation, and safe idempotency? README alone is insufficient.
- Which config source owns workspace policy, and how can a checked-out repository config be trusted without allowing it to select a different private bank or weaken user policy?
- How are symlinked workspaces, nested repositories, git worktrees, submodules, and origin changes handled by the existing resolver in actual implementation?
- No Tern source was located; only binary version/help observed. No deeper implementation claims are made.
- OMP is a useful implementation example, not normative Jcode policy; version/update status and broader behavior outside the inspected spans are unknown.
