# /autoreview

Automatic version of `/review`. Runs in an automatic window that reviews the parent after work finishes. Same rubric and feedback as `/review`.

- **Where:** [commands_review.rs:984](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L984) `handle_autoreview_command_local`, [commands_review.rs:481](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L481) `build_autoreview_startup_message`, [commands_review.rs:849](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L849) `launch_autoreview_window_local`
- **Reviews:** Same as `/review`.
- **Rubric:** Same as `/review`.
- **Feedback:** One DM to the parent. Starts with findings or `No issues found`.
- **Read-only:** Same guardrails as `/judge`.

**Source: `handle_autoreview_command_local`** ([commands_review.rs:984](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L984))

````rust
pub(super) fn handle_autoreview_command_local(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/autoreview") {
        return false;
    }

    let rest = trimmed
        .strip_prefix("/autoreview")
        .unwrap_or_default()
        .trim();

    if rest.is_empty() || matches!(rest, "status" | "show") {
        app.push_display_message(DisplayMessage::system(autoreview_status_message(app)));
        return true;
    }

    match rest {
        "on" => {
            app.set_autoreview_feature_enabled(true);
            let _ = app.session.save();
            app.push_display_message(DisplayMessage::system(
                "Autoreview enabled for this session.".to_string(),
            ));
            app.set_status_notice("Autoreview: ON");
            true
        }
        "off" => {
            app.set_autoreview_feature_enabled(false);
            let _ = app.session.save();
            app.push_display_message(DisplayMessage::system(
                "Autoreview disabled for this session.".to_string(),
            ));
            app.set_status_notice("Autoreview: OFF");
            true
        }
        "now" => {
            if let Err(error) = launch_autoreview_window_local(app) {
                app.push_display_message(DisplayMessage::error(format!(
                    "Failed to launch autoreview: {}",
                    error
                )));
                app.set_status_notice("Autoreview launch failed");
            }
            true
        }
        _ => {
            app.push_display_message(DisplayMessage::error(
                "Usage: /autoreview [on|off|status|now]".to_string(),
            ));
            true
        }
    }
}
````

**Source: `build_autoreview_startup_message`** ([commands_review.rs:481](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L481))

````rust
pub(super) fn build_autoreview_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the automatic reviewer for parent session `{}`.\n\
Your job is to inspect the just-finished work and decide whether a review is needed.\n\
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

**Source: `launch_autoreview_window_local`** ([commands_review.rs:849](../../../crates/jcode-tui/src/tui/app/commands_review.rs#L849))

````rust
fn launch_autoreview_window_local(app: &mut App) -> anyhow::Result<bool> {
    let parent_session_id = current_feedback_target_session_id(app);
    launch_review_window_local(
        app,
        "autoreview",
        "Autoreview",
        build_autoreview_startup_message(&parent_session_id),
        current_autoreview_model_override(app),
        None,
    )
}
````

**Prompt: autoreview startup message**

````text
You are the automatic reviewer for parent session `<parent session id>`.
Your job is to inspect the just-finished work and decide whether a review is needed.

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
