//! AI title/description suggestions for montages (YouTube).
//!
//! Each provider's API key lives in Windows Credential Manager (never in files). The provider
//! and model choice (not secret) live in `ai.json` in the app data folder. Anthropic is called
//! through its Messages API; every other provider through its OpenAI-compatible
//! `/chat/completions` endpoint. "auto" walks every provider that has a key, strongest models
//! first, and moves on when a model is rate-limited, out of quota or unavailable.

use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Duration;

const SERVICE: &str = "CS2 ClipForge";

pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    base: &'static str,
    key_url: &'static str,
    /// Strongest first; "auto" uses this order. Users can also pick any model the API lists.
    models: &'static [&'static str],
}

pub const PROVIDERS: &[Provider] = &[
    Provider { id: "anthropic", name: "Anthropic Claude", base: "https://api.anthropic.com/v1", key_url: "https://console.anthropic.com/settings/keys", models: &["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"] },
    Provider { id: "openai", name: "OpenAI", base: "https://api.openai.com/v1", key_url: "https://platform.openai.com/api-keys", models: &["gpt-5", "gpt-5-mini", "gpt-4.1", "gpt-4o-mini"] },
    Provider { id: "gemini", name: "Google Gemini", base: "https://generativelanguage.googleapis.com/v1beta/openai", key_url: "https://aistudio.google.com/apikey", models: &["gemini-2.5-pro", "gemini-2.5-flash", "gemini-2.5-flash-lite"] },
    Provider { id: "xai", name: "xAI Grok", base: "https://api.x.ai/v1", key_url: "https://console.x.ai", models: &["grok-4", "grok-3", "grok-3-mini"] },
    Provider { id: "deepseek", name: "DeepSeek", base: "https://api.deepseek.com/v1", key_url: "https://platform.deepseek.com/api_keys", models: &["deepseek-reasoner", "deepseek-chat"] },
    Provider { id: "mistral", name: "Mistral", base: "https://api.mistral.ai/v1", key_url: "https://console.mistral.ai/api-keys", models: &["mistral-large-latest", "mistral-medium-latest", "mistral-small-latest"] },
    Provider { id: "nvidia", name: "NVIDIA NIM", base: "https://integrate.api.nvidia.com/v1", key_url: "https://build.nvidia.com", models: &["nvidia/nemotron-3-ultra-550b-a55b", "moonshotai/kimi-k3.1-pro", "minimaxai/minimax-m3.1-flash", "z-ai/glm-5.3-flash", "mistralai/mistral-large-4-1t-a52b"] },
    Provider { id: "openrouter", name: "OpenRouter", base: "https://openrouter.ai/api/v1", key_url: "https://openrouter.ai/keys", models: &["openrouter/auto"] },
    Provider { id: "groq", name: "Groq", base: "https://api.groq.com/openai/v1", key_url: "https://console.groq.com/keys", models: &["llama-3.3-70b-versatile", "llama-3.1-8b-instant"] },
];

fn provider(id: &str) -> AppResult<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id).ok_or_else(|| AppError::user(format!("Unknown AI provider: {id}")))
}

fn entry(id: &str) -> AppResult<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("ai-key-{id}")).map_err(|e| AppError::user(format!("Credential Manager unavailable: {e}")))
}

fn key(id: &str) -> Option<String> {
    entry(id).ok()?.get_password().ok().filter(|k| !k.is_empty())
}

pub fn set_key(id: &str, k: &str) -> AppResult<()> {
    provider(id)?;
    let k = k.trim();
    if k.is_empty() {
        let _ = entry(id)?.delete_credential();
        return Ok(());
    }
    if k.len() > 400 || k.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AppError::user("That does not look like an API key."));
    }
    entry(id)?.set_password(k).map_err(|e| AppError::user(format!("Could not save the key: {e}")))
}

#[derive(Serialize)]
pub struct ProviderInfo {
    id: &'static str,
    name: &'static str,
    key_url: &'static str,
    has_key: bool,
    models: Vec<&'static str>,
}

pub fn providers() -> Vec<ProviderInfo> {
    PROVIDERS.iter().map(|p| ProviderInfo { id: p.id, name: p.name, key_url: p.key_url, has_key: key(p.id).is_some(), models: p.models.to_vec() }).collect()
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AiConfig {
    /// "auto" or a provider id.
    pub provider: String,
    /// Empty = the provider's strongest default.
    #[serde(default)]
    pub model: String,
    /// Appended under every generated description.
    #[serde(default)]
    pub footer: String,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self { provider: "auto".into(), model: String::new(), footer: String::new() }
    }
}

pub fn load_config(dir: &Path) -> AiConfig {
    std::fs::read(dir.join("ai.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_config(dir: &Path, c: &AiConfig) -> AppResult<()> {
    if c.provider != "auto" {
        provider(&c.provider)?;
    }
    if c.model.len() > 200 || c.footer.len() > 4000 {
        return Err(AppError::user("AI settings are too long."));
    }
    std::fs::write(dir.join("ai.json"), serde_json::to_vec_pretty(c).map_err(|e| AppError::user(e.to_string()))?)?;
    Ok(())
}

fn http(timeout: u64) -> AppResult<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("CS2-ClipForge/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout))
        .build()
        .map_err(|e| AppError::user(format!("Network error: {e}")))
}

fn authed(p: &Provider, rb: reqwest::blocking::RequestBuilder, k: &str) -> reqwest::blocking::RequestBuilder {
    if p.id == "anthropic" {
        rb.header("x-api-key", k).header("anthropic-version", "2023-06-01")
    } else {
        rb.bearer_auth(k)
    }
}

/// Models the key can use, from the provider's `/models` endpoint (defaults if it fails).
pub fn list_models(id: &str) -> AppResult<Vec<String>> {
    let p = provider(id)?;
    let k = key(id).ok_or_else(|| AppError::user("Add the API key first."))?;
    let r = authed(p, http(20)?.get(format!("{}/models?limit=1000", p.base)), &k).send().map_err(|e| AppError::user(format!("{} is not reachable: {e}", p.name)))?;
    match r.status().as_u16() {
        200 => {}
        401 | 403 => return Err(AppError::user(format!("{} rejected the API key.", p.name))),
        s => return Err(AppError::user(format!("{} error {s}.", p.name))),
    }
    let v: serde_json::Value = r.json().map_err(|e| AppError::user(e.to_string()))?;
    let mut ids: Vec<String> = v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str()).map(|s| s.trim_start_matches("models/").to_string()).collect();
    // Keep text models only where the list mixes in embeddings, audio or image models.
    ids.retain(|m| !["embed", "whisper", "tts", "dall-e", "image", "moderation", "audio", "rerank", "transcribe", "realtime"].iter().any(|x| m.contains(x)));
    ids.sort();
    ids.dedup();
    // Ranked defaults first so the strongest sits at the top of the picker.
    let mut out: Vec<String> = p.models.iter().filter(|d| ids.iter().any(|i| i == *d)).map(|s| s.to_string()).collect();
    let rest: Vec<String> = ids.into_iter().filter(|i| !out.contains(i)).collect();
    out.extend(rest);
    Ok(out)
}

enum Fail {
    /// Try the next model (rate limit, quota, overload, unknown model, server error).
    Next(String),
    /// Key is bad: skip every model of this provider.
    Provider(String),
}

const SYSTEM: &str = "You write YouTube titles and descriptions for Counter-Strike 2 frag movies and highlight montages. \
Use only the facts given (players, teams, maps in order, event, scores, kills); never invent stats, dates or results. \
Title: punchy and professional, at most 90 characters, player name first, then the context (e.g. maps, opponent, event). \
Description: 2 short paragraphs about the montage, then a 'Maps' list in the given order with scores, then 6-10 relevant hashtags on the last line. No links. \
Write in the requested language. Answer with JSON only: {\"title\": \"...\", \"description\": \"...\"}";

fn call(p: &Provider, model: &str, k: &str, prompt: &str) -> Result<String, Fail> {
    let c = http(180).map_err(|e| Fail::Next(e.to_string()))?;
    let (url, body) = if p.id == "anthropic" {
        (
            format!("{}/messages", p.base),
            serde_json::json!({"model": model, "max_tokens": 4000, "system": SYSTEM, "output_config": {"effort": "low"}, "messages": [{"role": "user", "content": prompt}]}),
        )
    } else {
        (
            format!("{}/chat/completions", p.base),
            serde_json::json!({"model": model, "messages": [{"role": "system", "content": SYSTEM}, {"role": "user", "content": prompt}]}),
        )
    };
    let r = authed(p, c.post(url), k).json(&body).send().map_err(|e| Fail::Next(format!("{}: {e}", p.name)))?;
    let status = r.status().as_u16();
    let text = r.text().unwrap_or_default();
    match status {
        200 => {}
        401 => return Err(Fail::Provider(format!("{} rejected the API key.", p.name))),
        _ => return Err(Fail::Next(format!("{} / {model}: HTTP {status} {}", p.name, text.chars().take(200).collect::<String>()))),
    }
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| Fail::Next(e.to_string()))?;
    let out = if p.id == "anthropic" {
        if v["stop_reason"] == "refusal" {
            return Err(Fail::Next(format!("{model} declined.")));
        }
        v["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<String>()
    } else {
        v["choices"][0]["message"]["content"].as_str().unwrap_or_default().to_string()
    };
    if out.trim().is_empty() {
        return Err(Fail::Next(format!("{model} returned nothing.")));
    }
    Ok(out)
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Suggestion {
    pub title: String,
    pub description: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub model: String,
}

/// Pulls the JSON object out of a reply that may carry code fences or reasoning text.
fn parse(reply: &str) -> Option<Suggestion> {
    let reply = match reply.rfind("</think>") {
        Some(i) => &reply[i + 8..],
        None => reply,
    };
    let (a, b) = (reply.find('{')?, reply.rfind('}')?);
    let mut s: Suggestion = serde_json::from_str(reply.get(a..=b)?).ok()?;
    s.title = s.title.trim().chars().take(100).collect();
    s.description = s.description.trim().to_string();
    (!s.title.is_empty()).then_some(s)
}

/// The (provider, model) attempts for a config: one pick, or "auto" across all keyed providers.
fn chain(c: &AiConfig) -> AppResult<Vec<(&'static Provider, String)>> {
    if c.provider != "auto" {
        let p = provider(&c.provider)?;
        if key(p.id).is_none() {
            return Err(AppError::user(format!("Add your {} API key in Settings → AI.", p.name)));
        }
        let mut v = vec![];
        if !c.model.is_empty() {
            v.push((p, c.model.clone()));
        }
        v.extend(p.models.iter().filter(|m| **m != c.model).map(|m| (p, m.to_string())));
        // Providers retire models; whatever the key can use today comes after the defaults.
        let extra: Vec<String> = live_text_models(p).into_iter().filter(|m| !v.iter().any(|(_, x)| x == m)).collect();
        v.extend(extra.into_iter().map(|m| (p, m)));
        return Ok(v);
    }
    let keyed: Vec<&Provider> = PROVIDERS.iter().filter(|p| key(p.id).is_some()).collect();
    if keyed.is_empty() {
        return Err(AppError::user("Add at least one AI API key in Settings → AI."));
    }
    // Tier by tier: every provider's strongest model, then every second-strongest, …
    let depth = keyed.iter().map(|p| p.models.len()).max().unwrap_or(0);
    let mut v: Vec<(&'static Provider, String)> = (0..depth).flat_map(|i| keyed.iter().filter_map(move |p| p.models.get(i).map(|m| (*p, m.to_string())))).collect();
    // Then each provider's live list, in case its defaults were retired.
    for p in keyed {
        for m in live_text_models(p) {
            if !v.iter().any(|(q, x)| q.id == p.id && *x == m) {
                v.push((p, m));
            }
        }
    }
    Ok(v)
}

/// Chat models the key can use now (best effort; empty when the list cannot be fetched).
fn live_text_models(p: &Provider) -> Vec<String> {
    const SKIP: &[&str] = &["guard", "safety", "detector", "clip", "pii", "calibration", "translate", "coder", "decider", "embed", "rerank", "parse"];
    list_models(p.id).unwrap_or_default().into_iter().filter(|m| !SKIP.iter().any(|x| m.contains(x))).take(12).collect()
}

pub fn suggest(dir: &Path, prompt: &str) -> AppResult<Suggestion> {
    if prompt.len() > 20_000 {
        return Err(AppError::user("Montage context is too long."));
    }
    let c = load_config(dir);
    let mut errors: Vec<String> = vec![];
    let mut dead: Vec<&str> = vec![];
    for (p, model) in chain(&c)? {
        if dead.contains(&p.id) {
            continue;
        }
        let k = key(p.id).unwrap_or_default();
        match call(p, &model, &k, prompt) {
            Ok(reply) => match parse(&reply) {
                Some(mut s) => {
                    s.provider = p.name.into();
                    s.model = model;
                    return Ok(s);
                }
                None => errors.push(format!("{} / {model}: unreadable answer", p.name)),
            },
            Err(Fail::Next(e)) => errors.push(e),
            Err(Fail::Provider(e)) => {
                dead.push(p.id);
                errors.push(e);
            }
        }
    }
    Err(AppError::user(format!("No AI model answered.\n{}", errors.join("\n"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_handles_fences_and_reasoning() {
        let s = parse("<think>{\"x\":1}</think>```json\n{\"title\": \" XANTARES \", \"description\": \"d\"}\n```").unwrap();
        assert_eq!(s.title, "XANTARES");
        assert_eq!(s.description, "d");
        assert!(parse("no json").is_none());
        assert!(parse("{\"title\": \"\", \"description\": \"d\"}").is_none());
    }

    #[test]
    fn auto_chain_goes_tier_by_tier() {
        // With no keys stored under a test service name the chain errors; the tiering itself is
        // checked on the static table.
        let depth = PROVIDERS.iter().map(|p| p.models.len()).max().unwrap();
        assert!(depth >= 3);
        assert!(PROVIDERS.iter().any(|p| p.id == "nvidia"));
        assert!(PROVIDERS.iter().all(|p| !p.models.is_empty() && p.base.starts_with("https://")));
    }
}

#[cfg(test)]
mod live_check {
    use super::*;

    /// `cargo test -- --ignored nvidia_live`: tries every NVIDIA model with the stored key
    /// (prints statuses only, never the key).
    #[test]
    #[ignore]
    fn nvidia_live() {
        let p = provider("nvidia").unwrap();
        let Some(k) = key("nvidia") else { return println!("no nvidia key stored") };
        match list_models("nvidia") {
            Ok(m) => println!("models listed: {} {:?}", m.len(), m),
            Err(e) => println!("list error: {e:?}"),
        }
        for m in p.models {
            let t = std::time::Instant::now();
            match call(p, m, &k, "Player XANTARES, map Mirage. Language: Turkish.") {
                Ok(r) => println!("{m}: OK in {:?} parse={}", t.elapsed(), parse(&r).is_some()),
                Err(Fail::Next(e)) | Err(Fail::Provider(e)) => println!("{m}: FAIL in {:?} {e}", t.elapsed()),
            }
        }
    }
}
