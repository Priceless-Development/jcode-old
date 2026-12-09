# /judge

One-shot review of the recent work. A judge session reads the parent conversation, checks the work against a rubric, and sends one message to the parent.

- **Where:** [commands_review.rs:1037](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L1037) `handle_judge_command_local`, [commands_review.rs:592](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L592) `build_judge_startup_message`, [commands_review.rs:8](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L8) `review_session_read_only_guardrails`, [commands_review.rs:17](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L17) `judge_session_visible_context_notice`
- **Reviews:** A clone of the parent session. The clone holds a user-visible mirror: user prompts, visible assistant replies, and shallow summaries of tool calls. Deep tool output is omitted, so the judge checks claims against the repo and tests.
- **Rubric:** Intent alignment, completeness, initiative, approach quality, correctness, validation quality, and missed next steps. It calls out work that stopped after one pass when more follow-through was needed.
- **Feedback:** One DM to the parent through `communicate` with action `dm`. It says whether judgment was needed, whether the work is complete and well executed, lists findings with severity and file paths, names missing follow-through, or says `Looks good`.
- **Read-only:** Guardrails forbid edits, writes, patches, and destructive git or bash. Follow-up work goes into the DM.

**Source: `handle_judge_command_local`** ([commands_review.rs:1037](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L1037))

````rust
pub(super) fn handle_judge_command_local(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/judge") {
        return false;
    }

    let rest = trimmed.strip_prefix("/judge").unwrap_or_default().trim();

    if rest.is_empty() {
        if let Err(error) = launch_judge_once_local(app) {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to launch judge: {}",
                error
            )));
            app.set_status_notice("Judge launch failed");
        }
        return true;
    }

    app.push_display_message(DisplayMessage::error("Usage: /judge".to_string()));
    true
}
````

**Source: `build_judge_startup_message`** ([commands_review.rs:592](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L592))

````rust
pub(super) fn build_judge_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the one-shot judge for parent session `{}`.\n\
Your job is to inspect the recent work, determine whether a judgment pass is needed, and perform that judgment if needed.\n\
{}\
\n\
First read only the conversation history you actually need:\n\
1. Use `conversation_search` with `stats=true` to learn the history size.\n\
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).\n\
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request, constraints, preferences, or acceptance criteria.\n\
\n\
{}\
Then determine whether a judgment pass is needed. It is needed if the recent work likely changed code, docs, tests, tooling behavior, repo state, or made claims about what was completed. If the recent turn was purely conversational or administrative, no judgment is needed.\n\
\n\
If no judgment is needed:\n\
- Send exactly one DM to session `{}` using `communicate` with action `dm`.\n\
- Briefly explain why no judgment was needed.\n\
- Then stop.\n\
\n\
If judgment is needed:\n\
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, focused file reads, and relevant tests or validation commands when warranted.\n\
- Evaluate: intent alignment, completeness, initiative, approach quality, correctness, validation quality, and whether obvious next steps were missed.\n\
- Prefer concrete findings over vague commentary. Call out if the work stopped after one pass when more follow-through was clearly needed.\n\
- When finished, send exactly one DM to session `{}` summarizing:\n\
  - whether judgment was needed\n\
  - whether the work looks complete and well-executed\n\
  - any findings with severity and file paths when relevant\n\
  - specific missing follow-through or better next steps if the execution was incomplete or low-agency\n\
  - or `Looks good` if the work is aligned, thoughtful, and complete\n\
- After sending the DM, stop.\n\
\n\
Do not ask the user anything unless absolutely necessary. Keep your own session concise.",
        parent_session_id,
        judge_session_visible_context_notice(),
        review_session_read_only_guardrails(),
        parent_session_id,
        parent_session_id
    )
}
````

**Source: `review_session_read_only_guardrails`** ([commands_review.rs:8](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L8))

````rust
fn review_session_read_only_guardrails() -> &'static str {
    "Important constraints for this session:\n\
- This session is analysis-only. Do not do the work yourself.\n\
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.\n\
- Do not continue implementation, fix issues, or take follow-up actions yourself.\n\
- If additional work is needed, describe it in your DM to the parent session instead.\n\
\n"
}
````

**Source: `judge_session_visible_context_notice`** ([commands_review.rs:17](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L17))

````rust
fn judge_session_visible_context_notice() -> &'static str {
    "Important context for this judge session:\n\
- This session contains a user-visible mirror of the parent conversation, not the full original implementation context.\n\
- It includes the user's prompts, the assistant's visible replies, and shallow summaries of visible tool calls.\n\
- It intentionally omits deep tool-result details and hidden internal context beyond what the user could see.\n\
- Base your judgment on this mirror, then verify claims by inspecting repo state or tests directly when needed.\n\
\n"
}
````

**Prompt: judge startup message**

````text
You are the one-shot judge for parent session `<parent session id>`.
Your job is to inspect the recent work, determine whether a judgment pass is needed, and perform that judgment if needed.
Important context for this judge session:
- This session contains a user-visible mirror of the parent conversation, not the full original implementation context.
- It includes the user's prompts, the assistant's visible replies, and shallow summaries of visible tool calls.
- It intentionally omits deep tool-result details and hidden internal context beyond what the user could see.
- Base your judgment on this mirror, then verify claims by inspecting repo state or tests directly when needed.


First read only the conversation history you actually need:
1. Use `conversation_search` with `stats=true` to learn the history size.
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request, constraints, preferences, or acceptance criteria.

Important constraints for this session:
- This session is analysis-only. Do not do the work yourself.
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.
- Do not continue implementation, fix issues, or take follow-up actions yourself.
- If additional work is needed, describe it in your DM to the parent session instead.

Then determine whether a judgment pass is needed. It is needed if the recent work likely changed code, docs, tests, tooling behavior, repo state, or made claims about what was completed. If the recent turn was purely conversational or administrative, no judgment is needed.

If no judgment is needed:
- Send exactly one DM to session `<parent session id>` using `communicate` with action `dm`.
- Briefly explain why no judgment was needed.
- Then stop.

If judgment is needed:
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, focused file reads, and relevant tests or validation commands when warranted.
- Evaluate: intent alignment, completeness, initiative, approach quality, correctness, validation quality, and whether obvious next steps were missed.
- Prefer concrete findings over vague commentary. Call out if the work stopped after one pass when more follow-through was clearly needed.
- When finished, send exactly one DM to session `<parent session id>` summarizing:
- whether judgment was needed
- whether the work looks complete and well-executed
- any findings with severity and file paths when relevant
- specific missing follow-through or better next steps if the execution was incomplete or low-agency
- or `Looks good` if the work is aligned, thoughtful, and complete
- After sending the DM, stop.

Do not ask the user anything unless absolutely necessary. Keep your own session concise.
````
