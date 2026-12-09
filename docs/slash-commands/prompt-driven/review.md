# /review

One-shot code review of the recent work. A reviewer session checks for defects and sends one message to the parent.

- **Where:** [commands_review.rs:962](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L962) `handle_review_command_local`, [commands_review.rs:557](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L557) `build_review_startup_message`, [commands_review.rs:8](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L8) `review_session_read_only_guardrails`
- **Reviews:** The recent turns in the parent session (found with `conversation_search`), plus the repo changes from `git diff --stat` and `git diff --name-only`. If the last turn was purely conversational or administrative, the reviewer session still launches and sends a DM saying no review was needed.
- **Rubric:** Correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, broken assumptions. Concrete findings, not style comments.
- **Feedback:** One DM to the parent through `communicate` with action `dm`. It says whether review was needed, lists findings with severity and file paths, or says `No issues found`.
- **Read-only:** Same guardrails as `/judge`.

**Source: `handle_review_command_local`** ([commands_review.rs:962](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L962))

````rust
pub(super) fn handle_review_command_local(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/review") {
        return false;
    }

    let rest = trimmed.strip_prefix("/review").unwrap_or_default().trim();

    if rest.is_empty() {
        if let Err(error) = launch_review_once_local(app) {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to launch review: {}",
                error
            )));
            app.set_status_notice("Review launch failed");
        }
        return true;
    }

    app.push_display_message(DisplayMessage::error("Usage: /review".to_string()));
    true
}
````

**Source: `build_review_startup_message`** ([commands_review.rs:557](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L557))

````rust
pub(super) fn build_review_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the one-shot reviewer for parent session `{}`.\n\
Your job is to inspect the recent work, determine whether a review is needed, and perform that review if needed.\n\
\n\
First read only the conversation history you actually need:\n\
1. Use `conversation_search` with `stats=true` to learn the history size.\n\
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).\n\
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request or acceptance criteria.\n\
\n\
{}\
Then determine whether review is needed. Review is needed if the recent work likely changed code, config, docs, tests, tooling behavior, or made technical claims worth validating. If the recent turn was purely conversational or administrative, no review is needed.\n\
\n\
If no review is needed:\n\
- Send exactly one DM to session `{}` using `communicate` with action `dm`.\n\
- Briefly explain why no review was needed.\n\
- Then stop.\n\
\n\
If review is needed:\n\
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, and focused file reads.\n\
- Perform a concise code review. Look for correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, or broken assumptions. Prefer concrete findings over style comments.\n\
- When finished, send exactly one DM to session `{}` summarizing:\n\
  - whether review was needed\n\
  - any findings with severity and file paths\n\
  - or `No issues found` if the work looks good\n\
- After sending the DM, stop.\n\
\n\
Do not ask the user anything unless absolutely necessary. Keep your own session concise.",
        parent_session_id,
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

**Prompt: review startup message**

````text
You are the one-shot reviewer for parent session `<parent session id>`.
Your job is to inspect the recent work, determine whether a review is needed, and perform that review if needed.

First read only the conversation history you actually need:
1. Use `conversation_search` with `stats=true` to learn the history size.
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request or acceptance criteria.

Important constraints for this session:
- This session is analysis-only. Do not do the work yourself.
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.
- Do not continue implementation, fix issues, or take follow-up actions yourself.
- If additional work is needed, describe it in your DM to the parent session instead.

Then determine whether review is needed. Review is needed if the recent work likely changed code, config, docs, tests, tooling behavior, or made technical claims worth validating. If the recent turn was purely conversational or administrative, no review is needed.

If no review is needed:
- Send exactly one DM to session `<parent session id>` using `communicate` with action `dm`.
- Briefly explain why no review was needed.
- Then stop.

If review is needed:
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, and focused file reads.
- Perform a concise code review. Look for correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, or broken assumptions. Prefer concrete findings over style comments.
- When finished, send exactly one DM to session `<parent session id>` summarizing:
- whether review was needed
- any findings with severity and file paths
- or `No issues found` if the work looks good
- After sending the DM, stop.

Do not ask the user anything unless absolutely necessary. Keep your own session concise.
````
