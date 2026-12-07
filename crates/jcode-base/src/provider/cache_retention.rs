use super::{anthropic, openai};
use crate::config::NamedProviderConfig;
use std::collections::BTreeMap;

/// Get the prompt cache TTL in seconds for a given provider name.
/// Returns None if the provider doesn't support prompt caching or TTL is unknown.
pub fn cache_ttl_for_provider(provider: &str) -> Option<u64> {
    cache_ttl_for_provider_model(provider, None)
}

/// Whether a reported cache lifetime is an estimate rather than a hard expiry.
/// OpenAI documents typical, maximum, or minimum lifetimes depending on model.
/// The generic OpenRouter/subscription/Gemini values are also only heuristics.
pub fn cache_ttl_is_estimate(provider: &str) -> bool {
    jcode_provider_core::AuthRoute::parse(provider)
        .is_some_and(|route| route.provider == jcode_provider_core::DualAuthProvider::OpenAI)
        || matches!(
            provider.trim().to_ascii_lowercase().as_str(),
            "openrouter" | "jcode subscription" | "gemini"
        )
}

/// Get the prompt cache TTL in seconds for a given provider/model pair.
///
/// This is a cache-retention estimate, not a guaranteed expiry or cache hit.
/// It depends on the auth route, model and configured request retention.
pub fn cache_ttl_for_provider_model(provider: &str, model: Option<&str>) -> Option<u64> {
    match cache_ttl_for_provider_model_builtin(provider, model) {
        BuiltIn::Known(ttl) => ttl,
        BuiltIn::Unknown => {
            cache_ttl_for_profile(&crate::config::config().providers, provider, model)
        }
    }
}

enum BuiltIn {
    Known(Option<u64>),
    Unknown,
}

fn cache_ttl_for_provider_model_builtin(provider: &str, model: Option<&str>) -> BuiltIn {
    if let Some(route) = jcode_provider_core::AuthRoute::parse(provider)
        && route.provider == jcode_provider_core::DualAuthProvider::OpenAI
    {
        // Codex OAuth omits API retention controls. A generic runtime name does
        // not identify the credential mode, so don't claim an API-only lifetime.
        return BuiltIn::Known(
            (route.mode == jcode_provider_core::AuthMode::ApiKey).then(|| {
                openai::prompt_cache_ttl_for_model(
                    model,
                    openai::prompt_cache_retention_from_env().as_deref(),
                )
            }),
        );
    }
    BuiltIn::Known(match provider.trim().to_ascii_lowercase().as_str() {
        "anthropic" | "claude" => Some(if anthropic::is_cache_ttl_1h() {
            60 * 60
        } else {
            300
        }),
        "openrouter" | "jcode subscription" | "gemini" => Some(300),
        "copilot" | "cursor" | "antigravity" => None,
        _ => return BuiltIn::Unknown,
    })
}

fn cache_ttl_for_profile(
    profiles: &BTreeMap<String, NamedProviderConfig>,
    provider: &str,
    model: Option<&str>,
) -> Option<u64> {
    let provider = provider.trim();
    let cfg = profiles
        .get(provider)
        .or_else(|| profiles.get(&provider.to_ascii_lowercase()))?;
    let model = model?.trim().to_ascii_lowercase();
    // Rank: exact beats any prefix; among prefixes the longer wins.
    let mut best: Option<((bool, usize), u64)> = None;
    for (key, &secs) in &cfg.cache_ttl_secs {
        if let Err(reason) = validate_cache_ttl_entry(key, secs) {
            warn_invalid_ttl_entry(provider, key, secs, reason);
            continue;
        }
        let pattern = key.trim().to_ascii_lowercase();
        let rank = match pattern.strip_suffix('*') {
            Some(prefix) if model.starts_with(prefix) => (false, prefix.len()),
            None if model == pattern => (true, pattern.len()),
            _ => continue,
        };
        if best.is_none_or(|(r, _)| rank > r) {
            best = Some((rank, secs));
        }
    }
    best.map(|(_, secs)| secs)
}

/// Resolve a configured TTL against an explicit profile map. Built-in
/// providers keep priority, so same-named profiles never shadow them.
#[cfg(test)]
fn cache_ttl_for_provider_model_with_profiles(
    provider: &str,
    model: Option<&str>,
    profiles: &BTreeMap<String, NamedProviderConfig>,
) -> Option<u64> {
    match cache_ttl_for_provider_model_builtin(provider, model) {
        BuiltIn::Known(ttl) => ttl,
        BuiltIn::Unknown => cache_ttl_for_profile(profiles, provider, model),
    }
}

/// A `cache_ttl_secs` entry is a non-empty model id or prefix with at most one
/// `*`, at the end, and a TTL above zero seconds.
fn validate_cache_ttl_entry(pattern: &str, secs: u64) -> Result<(), &'static str> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err("empty pattern");
    }
    if secs == 0 {
        return Err("ttl must be above zero seconds");
    }
    match pattern.find('*') {
        Some(i) if i != pattern.len() - 1 => Err("'*' is only allowed as the final character"),
        _ => Ok(()),
    }
}

fn warn_invalid_ttl_entry(provider: &str, key: &str, secs: u64, reason: &str) {
    static WARNED: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
        std::sync::Mutex::new(None);
    let id = format!("{provider}\0{key}\0{secs}");
    let first = WARNED
        .lock()
        .map(|mut guard| guard.get_or_insert_with(Default::default).insert(id))
        .unwrap_or(false);
    if first {
        crate::logging::warn(&format!(
            "Ignoring invalid cache_ttl_secs entry {key:?} = {secs} for provider profile {provider:?}: {reason}"
        ));
    }
}

#[cfg(test)]
#[path = "cache_retention_tests.rs"]
mod tests;
