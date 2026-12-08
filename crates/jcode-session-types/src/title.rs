//! Fallback session titles derived from the first real user prompt.
//!
//! Sessions without a rename, bookmark label, or todo goal would otherwise
//! show up as an anonymous "New session" everywhere. The first prompt is the
//! most recognizable summary available without spending a model call.

use unicode_width::UnicodeWidthStr;

const MAX_TITLE_CELLS: usize = 64;

/// Fit `text` into `max_cells` Unicode display cells.
///
/// Returns `text` unchanged when it already fits. Otherwise it cuts at a cell
/// boundary and appends one `…` (one cell), so the result is at most
/// `max_cells` wide. Width is measured on the whole prefix, not per char, so
/// VS16 emoji, keycaps and control characters cannot overflow the budget.
pub fn fit_cells(text: &str, max_cells: usize) -> String {
    if UnicodeWidthStr::width(text) <= max_cells {
        return text.to_string();
    }
    if max_cells == 0 {
        return String::new();
    }
    let budget = max_cells - 1;
    let mut end = 0;
    for (idx, ch) in text.char_indices() {
        let next = idx + ch.len_utf8();
        if UnicodeWidthStr::width(&text[..next]) > budget {
            break;
        }
        end = next;
    }
    format!("{}…", text[..end].trim_end())
}

/// Turn a user prompt into a compact one-line title.
///
/// Internal wrappers (`<system-reminder>` blocks, voice `<transcription>`
/// tags) are removed, whitespace is collapsed, and slash commands produce no
/// title because they describe an action rather than the conversation.
pub fn prompt_title(prompt: &str) -> Option<String> {
    let without_reminders = strip_blocks(prompt, "<system-reminder>", "</system-reminder>", false);
    let visible = strip_blocks(
        &without_reminders,
        "<transcription>",
        "</transcription>",
        true,
    );
    let normalized = visible.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.is_empty()
        || normalized.starts_with('/')
        || normalized.starts_with("[Scheduled task]")
    {
        return None;
    }
    Some(fit_cells(&normalized, MAX_TITLE_CELLS))
}

/// Remove complete `open`..`close` segments. With `keep_inner`, only the tags
/// are dropped. Unbalanced text is kept verbatim.
fn strip_blocks(text: &str, open: &str, close: &str, keep_inner: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        let after_open = &rest[start + open.len()..];
        let Some(end) = after_open.find(close) else {
            break;
        };
        out.push_str(&rest[..start]);
        if keep_inner {
            out.push(' ');
            out.push_str(&after_open[..end]);
            out.push(' ');
        }
        rest = &after_open[end + close.len()..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::{fit_cells, prompt_title};
    use unicode_width::UnicodeWidthStr;

    #[test]
    fn prompt_becomes_a_compact_single_line_title() {
        assert_eq!(
            prompt_title("  help me   improve the session sidebar\nplease ").as_deref(),
            Some("help me improve the session sidebar please")
        );
        let long = prompt_title(&"word ".repeat(40)).unwrap();
        assert!(long.ends_with('…'));
        assert!(long.chars().count() <= 65);
    }

    #[test]
    fn wrappers_and_commands_are_not_titles() {
        assert_eq!(
            prompt_title("<transcription>\nRename the sidebar rows.\n</transcription>").as_deref(),
            Some("Rename the sidebar rows.")
        );
        assert_eq!(
            prompt_title("<system-reminder>\n# Session Context\n</system-reminder>"),
            None
        );
        assert_eq!(
            prompt_title("<system-reminder>ctx</system-reminder>\nFix the build").as_deref(),
            Some("Fix the build")
        );
        assert_eq!(prompt_title(" /model gpt-5 "), None);
        assert_eq!(prompt_title("[Scheduled task]\nrun it"), None);
        assert_eq!(prompt_title("   "), None);
    }

    #[test]
    fn fit_cells_cuts_cjk_to_cell_budget() {
        let text = "漢".repeat(40);
        assert_eq!(UnicodeWidthStr::width(text.as_str()), 80);
        let fitted = fit_cells(&text, 48);
        assert!(fitted.ends_with('…'));
        assert!(UnicodeWidthStr::width(fitted.as_str()) <= 48);
        assert_eq!(fitted, format!("{}…", "漢".repeat(23)));
    }

    #[test]
    fn fit_cells_counts_emoji_as_wide() {
        let text = "🚀".repeat(10);
        let fitted = fit_cells(&text, 8);
        assert_eq!(fitted, format!("{}…", "🚀".repeat(3)));
        assert!(UnicodeWidthStr::width(fitted.as_str()) <= 8);
    }

    #[test]
    fn fit_cells_leaves_short_text_unchanged() {
        assert_eq!(
            fit_cells("terminal-bench: setup", 30),
            "terminal-bench: setup"
        );
        assert_eq!(fit_cells("ok", 2), "ok");
    }

    #[test]
    fn fit_cells_handles_zero_and_one_cell_budgets() {
        assert_eq!(fit_cells("abc", 0), "");
        assert_eq!(fit_cells("abc", 1), "…");
        assert_eq!(fit_cells("漢字", 1), "…");
        assert_eq!(fit_cells("", 0), "");
    }

    #[test]
    fn fit_cells_keeps_combining_marks_and_stays_in_budget() {
        // "e" plus a combining acute: the base letter is one cell, the mark is zero.
        let text = "e\u{0301}".repeat(10);
        let fitted = fit_cells(&text, 5);
        assert!(UnicodeWidthStr::width(fitted.as_str()) <= 5);
        assert!(fitted.ends_with('\u{2026}'));
    }

    #[test]
    fn fit_cells_stays_in_budget_across_zwj_emoji_sequences() {
        // A ZWJ family is several emoji joined by zero-width joiners; the cut may land between them.
        // Repeat it so the text is wider than every budget tried below and every call must cut.
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}\u{200D}\u{1F466}";
        let text = format!("{family}{family}{family}{family} family");
        assert!(
            UnicodeWidthStr::width(text.as_str()) > 12,
            "precondition: text must need cutting"
        );
        for max in 1..=12 {
            let fitted = fit_cells(&text, max);
            assert!(
                UnicodeWidthStr::width(fitted.as_str()) <= max,
                "{fitted:?} exceeds {max} cells"
            );
            assert!(fitted.ends_with('\u{2026}'));
        }
    }

    #[test]
    fn fit_cells_stays_in_budget_for_vs16_keycaps_and_controls() {
        let samples = [
            "\u{26A0}\u{FE0F}".repeat(20),
            "1\u{FE0F}\u{20E3}".repeat(20),
            "x\ty\tz long long title".to_string(),
            "line one\nline two is long".to_string(),
        ];
        for text in &samples {
            assert!(UnicodeWidthStr::width(text.as_str()) > 12);
            for max in 1..=12 {
                let fitted = fit_cells(text, max);
                assert!(
                    UnicodeWidthStr::width(fitted.as_str()) <= max,
                    "{fitted:?} exceeds {max} cells"
                );
            }
        }
    }

    #[test]
    fn fit_cells_never_exceeds_budget_for_mixed_text() {
        let samples = [
            "abc漢字def",
            "🚀🚀x漢",
            "ééé",
            "plain ascii title that is long",
        ];
        for text in samples {
            for max in 0..=30 {
                let fitted = fit_cells(text, max);
                assert!(
                    UnicodeWidthStr::width(fitted.as_str()) <= max,
                    "{fitted:?} exceeds {max} cells"
                );
                if UnicodeWidthStr::width(text) <= max {
                    assert_eq!(fitted, text);
                }
            }
        }
    }

    #[test]
    fn prompt_title_fits_64_cells() {
        let prompt = "漢".repeat(50);
        let title = prompt_title(&prompt).unwrap();
        assert!(title.ends_with('…'));
        assert!(UnicodeWidthStr::width(title.as_str()) <= 64);
    }
}
