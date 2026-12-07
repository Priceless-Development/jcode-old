use super::*;
use crate::config::NamedProviderConfig;
use std::collections::BTreeMap;

/// Builds a profile map without touching the global config.
fn profiles(entries: &[(&str, &[(&str, u64)])]) -> BTreeMap<String, NamedProviderConfig> {
    entries
        .iter()
        .map(|(name, ttls)| {
            let profile = NamedProviderConfig {
                cache_ttl_secs: ttls
                    .iter()
                    .map(|(pattern, secs)| ((*pattern).to_string(), *secs))
                    .collect(),
                ..NamedProviderConfig::default()
            };
            ((*name).to_string(), profile)
        })
        .collect()
}

fn lookup(
    provider: &str,
    model: Option<&str>,
    map: &BTreeMap<String, NamedProviderConfig>,
) -> Option<u64> {
    cache_ttl_for_provider_model_with_profiles(provider, model, map)
}

#[test]
fn prefix_pattern_matches_model_family() {
    let map = profiles(&[("omni", &[("claude-*", 3600)])]);
    assert_eq!(lookup("omni", Some("claude-opus-5.5"), &map), Some(3600));
}

#[test]
fn exact_pattern_matches_only_that_model() {
    let map = profiles(&[("omni", &[("gpt-6.2-sol", 600)])]);
    assert_eq!(lookup("omni", Some("gpt-6.2-sol"), &map), Some(600));
    assert_eq!(lookup("omni", Some("gpt-6.2-sol-mini"), &map), None);
}

#[test]
fn longest_match_wins_over_shorter_prefix() {
    let map = profiles(&[("omni", &[("claude-*", 3600), ("claude-haiku-*", 300)])]);
    assert_eq!(lookup("omni", Some("claude-haiku-5.5"), &map), Some(300));
    assert_eq!(lookup("omni", Some("claude-opus-5.5"), &map), Some(3600));
}

#[test]
fn exact_pattern_beats_prefix_pattern_it_is_contained_in() {
    let map = profiles(&[("omni", &[("claude-*", 3600), ("claude-opus-5.5", 10)])]);
    assert_eq!(lookup("omni", Some("claude-opus-5.5"), &map), Some(10));
}

#[test]
fn no_matching_entry_returns_none() {
    let map = profiles(&[("omni", &[("claude-*", 3600)])]);
    assert_eq!(lookup("omni", Some("gpt-6.2-sol"), &map), None);
}

#[test]
fn missing_model_returns_none() {
    let map = profiles(&[("omni", &[("claude-*", 3600)])]);
    assert_eq!(lookup("omni", None, &map), None);
}

#[test]
fn unknown_profile_returns_none() {
    let map = profiles(&[("omni", &[("claude-*", 3600)])]);
    assert_eq!(lookup("other", Some("claude-opus-5.5"), &map), None);
}

#[test]
fn profile_name_is_trimmed_like_other_lookups() {
    let map = profiles(&[("omni", &[("claude-*", 3600)])]);
    assert_eq!(lookup(" omni ", Some("claude-opus-5.5"), &map), Some(3600));
}

#[test]
fn invalid_entries_are_ignored_and_valid_entries_still_apply() {
    let map = profiles(&[(
        "omni",
        &[
            ("", 300),
            ("*claude", 300),
            ("claude*x", 300),
            ("claude-*", 0),
            ("claude-opus-*", 600),
        ],
    )]);
    // Empty pattern, non-final `*`, and zero value never match.
    assert_eq!(lookup("omni", Some(""), &map), None);
    assert_eq!(lookup("omni", Some("claude"), &map), None);
    assert_eq!(lookup("omni", Some("claudex"), &map), None);
    assert_eq!(lookup("omni", Some("claude-sonnet-5"), &map), None);
    // The valid entry still applies.
    assert_eq!(lookup("omni", Some("claude-opus-5.5"), &map), Some(600));
}

#[test]
fn validation_reports_reason_for_each_invalid_kind() {
    assert!(validate_cache_ttl_entry("", 300).is_err());
    assert!(validate_cache_ttl_entry("claude-*", 0).is_err());
    assert!(validate_cache_ttl_entry("*claude", 300).is_err());
    assert!(validate_cache_ttl_entry("a**", 300).is_err());
    assert!(validate_cache_ttl_entry("claude-*", 3600).is_ok());
    assert!(validate_cache_ttl_entry("gpt-6.2-sol", 600).is_ok());
    assert!(validate_cache_ttl_entry("*", 60).is_ok());
}

#[test]
fn built_in_providers_ignore_profiles_with_the_same_name() {
    let empty = BTreeMap::new();
    let shadowing = profiles(&[
        ("anthropic", &[("*", 1)]),
        ("claude", &[("*", 1)]),
        ("openrouter", &[("*", 1)]),
        ("gemini", &[("*", 1)]),
        ("jcode subscription", &[("*", 1)]),
        ("copilot", &[("*", 1)]),
        ("cursor", &[("*", 1)]),
        ("antigravity", &[("*", 1)]),
        ("openai", &[("*", 1)]),
    ]);
    for provider in [
        "anthropic",
        "claude",
        "openrouter",
        "gemini",
        "jcode subscription",
        "copilot",
        "cursor",
        "antigravity",
        "openai",
    ] {
        for model in [Some("claude-opus-5.5"), Some("gpt-6.2-sol"), None] {
            assert_eq!(
                lookup(provider, model, &shadowing),
                lookup(provider, model, &empty),
                "built-in provider {provider} must not be affected by a profile"
            );
        }
    }
}

#[test]
fn built_in_fixed_values_are_unchanged() {
    let empty = BTreeMap::new();
    assert_eq!(lookup("openrouter", Some("x"), &empty), Some(300));
    assert_eq!(lookup("gemini", Some("x"), &empty), Some(300));
    assert_eq!(lookup("jcode subscription", Some("x"), &empty), Some(300));
    assert_eq!(lookup("copilot", Some("x"), &empty), None);
    assert_eq!(lookup("cursor", Some("x"), &empty), None);
    assert_eq!(lookup("antigravity", Some("x"), &empty), None);
}

#[test]
fn configured_hit_is_not_marked_as_estimate() {
    // `cache_ttl_is_estimate` takes no config, so a configured profile name
    // keeps the non-estimate status it has today.
    assert!(!cache_ttl_is_estimate("omni"));
    assert!(cache_ttl_is_estimate("openrouter"));
}
