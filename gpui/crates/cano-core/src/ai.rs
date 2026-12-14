//! AI commit messages — the mirror of `src/main/opencode.ts` (OpenCode Go + OpenRouter) and `getChangesContext()` in
//! `src/main/git/changes.ts`. See `src/main/AGENTS.md` → "AI commit messages" for the rules this keeps (families, effort fallback,
//! budgets, session header, cancellation).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::git::runner::git;

const BASE_URL: &str = "https://opencode.ai/zen/go/v1";
const OPENROUTER_BASE_URL: &str = "https://openrouter.ai/api/v1";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GoModel {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub free: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub model_id: String,
    #[serde(default)]
    pub models: Vec<GoModel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiConfig {
    pub provider: String,
    pub opencode_go: ProviderConfig,
    pub openrouter: ProviderConfig,
    pub commit_instructions: String,
}

#[derive(Debug, Serialize)]
pub struct AiTestResult {
    pub ok: bool,
    pub message: String,
}

fn config_file(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("opencode.json")
}

fn clean_provider(p: &str) -> String {
    match p {
        "openrouter" | "none" => p.to_string(),
        _ => "opencode-go".to_string(),
    }
}

/// One provider block, field by field like Electron's `clean`: a wrong-typed token/modelId becomes empty and bad `models` entries
/// are dropped one at a time, so a single malformed entry never wipes the token and model id.
fn provider_cfg(v: Option<&Value>) -> ProviderConfig {
    let Some(obj) = v.and_then(Value::as_object) else {
        return ProviderConfig::default();
    };
    let text = |key: &str| {
        obj.get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let models = obj
        .get("models")
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|m| {
                    Some(GoModel {
                        id: m.get("id")?.as_str()?.to_string(),
                        name: m.get("name")?.as_str()?.to_string(),
                        free: m.get("free").and_then(Value::as_bool),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    ProviderConfig {
        token: text("token"),
        model_id: text("modelId"),
        models,
    }
}

/// Reads `opencode.json`, accepting the legacy flat `{ token, modelId }` shape as the OpenCode Go config.
pub fn get_config(data_dir: &Path) -> AiConfig {
    let raw: Value = std::fs::read_to_string(config_file(data_dir))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let legacy = raw.get("token").is_some_and(Value::is_string)
        || raw.get("modelId").is_some_and(Value::is_string);
    AiConfig {
        provider: clean_provider(raw.get("provider").and_then(Value::as_str).unwrap_or("")),
        opencode_go: provider_cfg(raw.get("opencodeGo").or(legacy.then_some(&raw))),
        openrouter: provider_cfg(raw.get("openrouter")),
        commit_instructions: raw
            .get("commitInstructions")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
    }
}

pub fn save_config(data_dir: &Path, mut cfg: AiConfig) -> Result<(), String> {
    cfg.provider = clean_provider(&cfg.provider);
    cfg.commit_instructions = cfg.commit_instructions.chars().take(2000).collect();
    let file = config_file(data_dir);
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Family {
    Chat,
    Messages,
    Responses,
}

fn family_of(model_id: &str) -> Family {
    let bare = model_id
        .rsplit('/')
        .next()
        .unwrap_or(model_id)
        .to_ascii_lowercase();
    if bare.starts_with("minimax") || bare.starts_with("qwen") {
        Family::Messages
    } else if bare.starts_with("grok") || bare.starts_with("gpt-") || bare.starts_with("muse") {
        Family::Responses
    } else {
        Family::Chat
    }
}

const EFFORTS: [&str; 3] = ["minimal", "low", "none"];

fn build_body(
    family: Family,
    openrouter: bool,
    model: &str,
    system: &str,
    user: &str,
    max_tokens: u32,
    effort: &str,
) -> Value {
    if family == Family::Responses {
        let mut body = json!({ "model": model, "input": user, "max_output_tokens": max_tokens });
        if effort != "none" {
            body["reasoning"] = json!({ "effort": effort });
        }
        if !system.is_empty() {
            body["instructions"] = json!(system);
        }
        return body;
    }
    let mut messages = Vec::new();
    if !system.is_empty() {
        messages.push(json!({ "role": "system", "content": system }));
    }
    messages.push(json!({ "role": "user", "content": user }));
    let mut body = json!({ "model": model, "max_tokens": max_tokens, "messages": messages });
    // The Anthropic-style `messages` family has no effort knob; thinking is opt-in and deliberately omitted.
    if family == Family::Chat && effort != "none" {
        if openrouter {
            body["reasoning"] = json!({ "effort": effort });
        } else {
            body["reasoning_effort"] = json!(effort);
        }
    }
    body
}

fn error_detail(text: &str, status: u16) -> String {
    let message = serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|j| j["error"]["message"].as_str().map(String::from))
        .unwrap_or_default();
    let fallback = match status {
        401 => "Invalid API token (401 Unauthorized)".to_string(),
        403 => "Access denied (403) — check your OpenCode subscription".to_string(),
        404 => {
            "Model not found (404) — check the model-id matches the OpenCode Go catalog".to_string()
        }
        429 => "Usage limit reached (429) — wait a bit or check your OpenCode Go usage".to_string(),
        _ => format!("Request failed (HTTP {status})"),
    };
    (if message.is_empty() {
        fallback
    } else {
        message
    })
    .chars()
    .take(300)
    .collect()
}

fn texts(parts: &Value) -> String {
    parts
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| p["text"].as_str())
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn extract_content(family: Family, json: &Value) -> String {
    match family {
        Family::Chat => {
            let raw = &json["choices"][0]["message"]["content"];
            raw.as_str().map(String::from).unwrap_or_else(|| texts(raw))
        }
        Family::Messages => texts(&json["content"]),
        Family::Responses => {
            if let Some(text) = json["output_text"].as_str() {
                return text.to_string();
            }
            let items = json["output"].as_array().cloned().unwrap_or_default();
            // Prefer the assistant message item: a reasoning summary must never become the commit message.
            let message = items
                .iter()
                .find(|i| i["type"] == "message" && i["content"].is_array())
                .or_else(|| items.iter().find(|i| i["content"].is_array()));
            message.map(|m| texts(&m["content"])).unwrap_or_default()
        }
    }
}

fn is_length_cutoff(family: Family, json: &Value) -> bool {
    match family {
        Family::Chat => json["choices"][0]["finish_reason"] == "length",
        Family::Messages => json["stop_reason"] == "max_tokens",
        Family::Responses => {
            json["status"] == "incomplete"
                && json["incomplete_details"]["reason"] == "max_output_tokens"
        }
    }
}

/// Per-call session id for OpenCode Go routing/caching (uniqueness, not secrecy, is what matters).
fn session_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mix = nanos
        ^ (u128::from(std::process::id()) << 64)
        ^ u128::from(COUNTER.fetch_add(1, Ordering::Relaxed)).rotate_left(96);
    let h = format!("{mix:032x}");
    format!(
        "{}-{}-4{}-a{}-{}",
        &h[0..8],
        &h[8..12],
        &h[13..16],
        &h[17..20],
        &h[20..32]
    )
}

/// In-flight generations by cancel key (pinned repo path or `default`).
#[derive(Default)]
pub struct AiCalls(Mutex<HashMap<String, oneshot::Sender<()>>>);

impl AiCalls {
    pub fn cancel(&self, key: &str) -> bool {
        match self.0.lock().unwrap_or_else(|p| p.into_inner()).remove(key) {
            Some(tx) => tx.send(()).is_ok(),
            None => false,
        }
    }
}

struct CallOpts<'a> {
    max_tokens: u32,
    timeout: Duration,
    allow_empty: bool,
    cancel: Option<(&'a AiCalls, String)>,
    version: String,
}

fn post(
    url: &str,
    headers: Vec<(String, String)>,
    body: String,
    timeout: Duration,
) -> Result<(u16, String), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut req = agent.post(url);
    for (k, v) in &headers {
        req = req.header(k, v);
    }
    match req.send(body) {
        Ok(mut res) => Ok((
            res.status().as_u16(),
            res.body_mut().read_to_string().unwrap_or_default(),
        )),
        Err(ureq::Error::Timeout(_)) => Err("Request timed out".into()),
        Err(e) => Err(e.to_string()),
    }
}

async fn call_model(
    provider: &str,
    token: &str,
    model: &str,
    system: &str,
    user: &str,
    opts: CallOpts<'_>,
) -> Result<String, String> {
    let openrouter = provider == "openrouter";
    let family = if openrouter {
        Family::Chat
    } else {
        family_of(model)
    };
    let endpoint = if openrouter {
        format!("{OPENROUTER_BASE_URL}/chat/completions")
    } else {
        match family {
            Family::Messages => format!("{BASE_URL}/messages"),
            Family::Responses => format!("{BASE_URL}/responses"),
            Family::Chat => format!("{BASE_URL}/chat/completions"),
        }
    };
    log::debug!(target: "ai", "{provider} {model} → {family:?} {endpoint} (budget {})", opts.max_tokens);
    let mut cancel_rx = opts.cancel.as_ref().map(|(calls, key)| {
        let (tx, rx) = oneshot::channel();
        calls
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(key.clone(), tx);
        rx
    });
    let session = session_id();
    let mut budget = opts.max_tokens;
    let mut budget_doubled = false;
    let mut i = 0;
    let result = loop {
        if i >= EFFORTS.len() {
            break Err(
                "Model request failed after exhausting reasoning-effort fallbacks".to_string(),
            );
        }
        let effort = EFFORTS[i];
        let mut headers = vec![
            ("content-type".to_string(), "application/json".to_string()),
            ("authorization".to_string(), format!("Bearer {token}")),
        ];
        if openrouter {
            headers.push((
                "HTTP-Referer".into(),
                "https://github.com/jutipong/git-cano".into(),
            ));
            headers.push(("X-Title".into(), "git-cano".into()));
        } else {
            headers.push(("user-agent".into(), format!("git-cano/{}", opts.version)));
            headers.push(("x-opencode-session".into(), session.clone()));
        }
        let body = build_body(family, openrouter, model, system, user, budget, effort).to_string();
        let (url, timeout) = (endpoint.clone(), opts.timeout);
        let request = tokio::task::spawn_blocking(move || post(&url, headers, body, timeout));
        let response = match cancel_rx.as_mut() {
            Some(rx) => tokio::select! {
                r = request => r.map_err(|e| e.to_string()).and_then(|r| r),
                _ = rx => break Err("Generation cancelled".into()),
            },
            None => request.await.map_err(|e| e.to_string()).and_then(|r| r),
        };
        let (status, text) = match response {
            Ok(r) => r,
            Err(e) => break Err(e),
        };
        let ok = (200..300).contains(&status);
        let lower = text.to_lowercase();
        if !ok
            && status == 400
            && (lower.contains("effort") || lower.contains("reasoning"))
            && i < EFFORTS.len() - 1
        {
            i += 1;
            continue;
        }
        if !ok {
            break Err(error_detail(&text, status));
        }
        let Ok(json) = serde_json::from_str::<Value>(&text) else {
            break Err("Invalid response from the model API".into());
        };
        let content = extract_content(family, &json).trim().to_string();
        if content.is_empty() && !opts.allow_empty {
            if is_length_cutoff(family, &json) {
                if i < EFFORTS.len() - 1 {
                    i += 1;
                    continue;
                }
                if !budget_doubled && budget < 2048 {
                    budget_doubled = true;
                    budget = (budget * 2).min(2048);
                    continue;
                }
                break Err(format!(
                    "Model ran out of output tokens before replying (finish_reason=length) — tried up to {budget} tokens; try a non-thinking model"
                ));
            }
            log::warn!(target: "ai", "empty response from {model}: {}", text.chars().take(200).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "));
            break Err(
                "Model returned an empty response — try again or switch to a non-thinking model"
                    .into(),
            );
        }
        break Ok(content);
    };
    if let Some((calls, key)) = &opts.cancel {
        calls
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(key);
    }
    result
}

pub async fn test_connection(
    version: &str,
    provider: &str,
    token: &str,
    model: &str,
) -> AiTestResult {
    let (token, model) = (token.trim(), model.trim());
    if token.is_empty() || model.is_empty() {
        return AiTestResult {
            ok: false,
            message: "Enter both a token and a model-id first".into(),
        };
    }
    let opts = CallOpts {
        max_tokens: 128,
        timeout: Duration::from_secs(30),
        allow_empty: false,
        cancel: None,
        version: version.to_string(),
    };
    match call_model(provider, token, model, "", "ping", opts).await {
        Ok(_) => AiTestResult {
            ok: true,
            message: "Connected — token & model are valid".into(),
        },
        Err(message) => AiTestResult { ok: false, message },
    }
}

const COMMIT_SYSTEM_PROMPT: &str = "You are a git commit message generator. Output ONE Conventional Commits message for the given diff. Answer with the commit message ONLY — no preamble, no explanation.

Format: <type>(<optional scope>): <description>

Type priority: fix > feat > test > style > docs > build > ops > chore > perf > refactor.

Style rules:
- Default: ONE line only. Add a short body ONLY if the diff clearly contains 2+ unrelated concerns (max 3 bullet lines, no paragraphs).
- Subject: imperative mood, lowercase start, no trailing period, ≤72 chars (ideal 50). Keep it terse.
- Plain, simple wording a teammate skims in 2 seconds. No jargon, no file lists, no issue IDs, no wordiness.
- Breaking change → \"!\" before the colon (e.g. \"feat!: ...\").
- Describe only what the diff actually shows; never invent changes.
- No markdown fences, no quotes. Respond in English.
- Output the message directly without showing your reasoning.";

/// Cuts on a line boundary at `max` bytes (char-safe), appending `marker`.
fn cut_lines(text: &str, max: usize, marker: &str) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let cut = text[..end].rfind('\n').filter(|&c| c > 0).unwrap_or(end);
    format!("{}\n{marker}", &text[..cut])
}

fn clean_model_message(text: &str) -> String {
    let mut s = text.trim();
    if let Some(rest) = s.strip_prefix("```") {
        s = rest
            .trim_start_matches(|c: char| c.is_alphanumeric())
            .trim_start();
    }
    let s = s.strip_suffix("```").unwrap_or(s).trim();
    let unquoted = ['`', '\'', '"']
        .iter()
        .find_map(|q| s.strip_prefix(*q).and_then(|r| r.strip_suffix(*q)))
        .map(str::trim)
        .unwrap_or(s);
    unquoted.chars().take(2500).collect()
}

/// `getChangesContext()`: staged scope → staged files + `diff --cached`; all → status + staged/unstaged diffs + untracked previews.
pub async fn changes_context(repo: &str, scope: &str) -> String {
    const SECTION_MAX: usize = 20_000;
    let section = |t: &str| cut_lines(t, SECTION_MAX, "… (truncated)");
    let dir = Path::new(repo);
    let all_lines: Vec<String> = git(dir, &["status", "--porcelain"])
        .await
        .map(|t| {
            t.lines()
                .map(|l| l.trim_end().to_string())
                .filter(|l| !l.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let staged_files: Vec<&String> = all_lines
        .iter()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('?'))
        .collect();
    let mut parts = Vec::new();
    if scope == "staged" && !staged_files.is_empty() {
        parts.push(section(&format!(
            "Changed files (staged for commit):\n{}",
            staged_files
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        )));
        if let Ok(staged) = git(dir, &["diff", "--cached", "--no-color", "--no-ext-diff"]).await
            && !staged.trim().is_empty()
        {
            parts.push(section(&staged));
        }
        return parts.join("\n");
    }
    if !all_lines.is_empty() {
        parts.push(section(&format!(
            "Changed files:\n{}",
            all_lines.join("\n")
        )));
    }
    for args in [
        &["diff", "--cached", "--no-color", "--no-ext-diff"][..],
        &["diff", "--no-color", "--no-ext-diff"][..],
    ] {
        if let Ok(text) = git(dir, args).await
            && !text.trim().is_empty()
        {
            parts.push(section(&text));
        }
    }
    if let Ok(untracked) = git(dir, &["ls-files", "--others", "--exclude-standard"]).await {
        let block: Vec<String> = untracked
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(10)
            .map(|file| {
                let abs = dir.join(file);
                match std::fs::metadata(&abs) {
                    Ok(m) if m.len() > 256 * 1024 => {
                        format!("--- {file} (new, large file — content omitted) ---")
                    }
                    Ok(_) => match std::fs::read(&abs) {
                        Ok(buf) if buf[..buf.len().min(8000)].contains(&0) => {
                            format!("--- {file} (new, binary file — content omitted) ---")
                        }
                        Ok(buf) => format!(
                            "--- {file} (new) ---\n{}",
                            String::from_utf8_lossy(&buf)
                                .chars()
                                .take(2000)
                                .collect::<String>()
                        ),
                        Err(_) => format!("--- {file} (new) ---"),
                    },
                    Err(_) => format!("--- {file} (new) ---"),
                }
            })
            .collect();
        if !block.is_empty() {
            parts.push(block.join("\n"));
        }
    }
    parts.join("\n")
}

pub async fn generate_commit_message(
    data_dir: &Path,
    version: &str,
    calls: &AiCalls,
    scope: &str,
    repo: &str,
    cancel_key: String,
) -> Result<String, String> {
    let cfg = get_config(data_dir);
    if cfg.provider == "none" {
        return Err("AI is disabled — select a provider in Settings first".into());
    }
    let selected = if cfg.provider == "openrouter" {
        &cfg.openrouter
    } else {
        &cfg.opencode_go
    };
    let (token, model) = (selected.token.trim(), selected.model_id.trim());
    if token.is_empty() || model.is_empty() {
        let what = if cfg.provider == "openrouter" {
            "OpenRouter API key"
        } else {
            "OpenCode token"
        };
        return Err(format!(
            "No AI configured — set your {what} and model-id in Settings first"
        ));
    }
    let changes = changes_context(repo, scope).await;
    if changes.trim().is_empty() {
        return Err("No uncommitted changes to summarize".into());
    }
    let extra: String = cfg.commit_instructions.trim().chars().take(2000).collect();
    let system = if extra.is_empty() {
        COMMIT_SYSTEM_PROMPT.to_string()
    } else {
        format!(
            "{COMMIT_SYSTEM_PROMPT}\n\nAdditional user instructions (follow them unless they conflict with the format above):\n{extra}"
        )
    };
    let prompt = format!(
        "Write a single commit message for these uncommitted changes:\n\n{}",
        cut_lines(&changes, 16_000, "… (diff truncated)")
    );
    let opts = CallOpts {
        max_tokens: 512,
        timeout: Duration::from_secs(30),
        allow_empty: false,
        cancel: Some((calls, cancel_key)),
        version: version.to_string(),
    };
    Ok(clean_model_message(
        &call_model(&cfg.provider, token, model, &system, &prompt, opts).await?,
    ))
}

fn is_free_zen_id(id: &str) -> bool {
    id.ends_with("-free") || id == "big-pickle"
}

fn get_json(url: &str, token: Option<&str>, timeout: Duration) -> Result<(u16, String), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut req = agent.get(url);
    if let Some(t) = token {
        req = req.header("authorization", &format!("Bearer {t}"));
    }
    let mut res = req.call().map_err(|e| e.to_string())?;
    Ok((
        res.status().as_u16(),
        res.body_mut().read_to_string().unwrap_or_default(),
    ))
}

pub async fn list_models(
    data_dir: &Path,
    provider: &str,
    token: &str,
) -> Result<Vec<GoModel>, String> {
    let last_known = |p: &str| {
        let cfg = get_config(data_dir);
        if p == "openrouter" {
            cfg.openrouter.models
        } else {
            cfg.opencode_go.models
        }
    };
    if provider == "openrouter" {
        let token = token.trim().to_string();
        if token.is_empty() {
            return Err("Enter an OpenRouter API key first".into());
        }
        let (status, text) = tokio::task::spawn_blocking(move || {
            get_json(
                &format!("{OPENROUTER_BASE_URL}/models"),
                Some(&token),
                Duration::from_secs(30),
            )
        })
        .await
        .map_err(|e| e.to_string())??;
        if !(200..300).contains(&status) {
            return Err(error_detail(&text, status));
        }
        let Some(data) = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|j| j["data"].as_array().cloned())
        else {
            return Ok(last_known("openrouter"));
        };
        return Ok(data
            .iter()
            .filter_map(|m| {
                let id = m["id"].as_str()?.to_string();
                let free = id.ends_with(":free")
                    || (m["pricing"]["prompt"] == "0" && m["pricing"]["completion"] == "0");
                Some(GoModel {
                    name: m["name"].as_str().unwrap_or(&id).to_string(),
                    id,
                    free: free.then_some(true),
                })
            })
            .collect());
    }
    let fetched = tokio::task::spawn_blocking(|| {
        get_json(&format!("{BASE_URL}/models"), None, Duration::from_secs(10))
    })
    .await;
    let ids: Vec<String> = match fetched {
        Ok(Ok((status, text))) if (200..300).contains(&status) => {
            serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|j| {
                    j["data"].as_array().map(|a| {
                        a.iter()
                            .filter_map(|m| m["id"].as_str().map(String::from))
                            .collect()
                    })
                })
                .unwrap_or_default()
        }
        _ => Vec::new(),
    };
    if ids.is_empty() {
        return Ok(last_known("opencode-go"));
    }
    Ok(ids
        .into_iter()
        .map(|id| GoModel {
            name: id.clone(),
            free: is_free_zen_id(&id).then_some(true),
            id,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_config_filters_bad_models_individually() {
        let cfg = provider_cfg(Some(&json!({
            "token": "t",
            "modelId": 5,
            "models": [{ "id": "a", "name": "A", "free": true }, { "id": 1, "name": "B" }, "x", null, { "id": "c" }, { "id": "d", "name": "D" }]
        })));
        assert_eq!((cfg.token.as_str(), cfg.model_id.as_str()), ("t", ""));
        let ids: Vec<_> = cfg.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["a", "d"]);
        assert_eq!(cfg.models[0].free, Some(true));
        assert!(provider_cfg(Some(&json!("nope"))).models.is_empty());
    }

    #[test]
    fn families_by_bare_model_id() {
        assert_eq!(family_of("minimax-m2"), Family::Messages);
        assert_eq!(family_of("qwen3-coder"), Family::Messages);
        assert_eq!(family_of("openai/gpt-5"), Family::Responses);
        assert_eq!(family_of("grok-4"), Family::Responses);
        assert_eq!(family_of("kimi-k2"), Family::Chat);
    }

    #[test]
    fn request_bodies_per_family_and_effort() {
        let chat = build_body(Family::Chat, false, "m", "sys", "u", 512, "minimal");
        assert_eq!(chat["reasoning_effort"], "minimal");
        assert_eq!(chat["messages"][0]["role"], "system");
        let or = build_body(Family::Chat, true, "m", "", "u", 512, "low");
        assert_eq!(or["reasoning"]["effort"], "low");
        assert_eq!(or["messages"].as_array().unwrap().len(), 1);
        let msgs = build_body(Family::Messages, false, "m", "", "u", 512, "minimal");
        assert!(msgs.get("reasoning_effort").is_none() && msgs.get("reasoning").is_none());
        let resp = build_body(Family::Responses, false, "m", "sys", "u", 512, "none");
        assert_eq!(resp["instructions"], "sys");
        assert!(resp.get("reasoning").is_none());
    }

    #[test]
    fn content_extraction_prefers_the_message_item() {
        let responses = json!({ "output": [
            { "type": "reasoning", "content": [{ "text": "thinking..." }] },
            { "type": "message", "content": [{ "text": "feat: x" }] }
        ]});
        assert_eq!(extract_content(Family::Responses, &responses), "feat: x");
        assert_eq!(
            extract_content(
                Family::Chat,
                &json!({ "choices": [{ "message": { "content": "fix: y" } }] })
            ),
            "fix: y"
        );
        assert_eq!(
            extract_content(
                Family::Messages,
                &json!({ "content": [{ "text": "a" }, { "text": "b" }] })
            ),
            "ab"
        );
        assert!(is_length_cutoff(
            Family::Chat,
            &json!({ "choices": [{ "finish_reason": "length" }] })
        ));
    }

    #[test]
    fn error_details_and_message_cleanup() {
        assert_eq!(
            error_detail("{\"error\":{\"message\":\"bad model\"}}", 400),
            "bad model"
        );
        assert_eq!(
            error_detail("", 401),
            "Invalid API token (401 Unauthorized)"
        );
        assert_eq!(
            clean_model_message("```text\nfeat: add x\n```"),
            "feat: add x"
        );
        assert_eq!(clean_model_message("\"fix: quoted\""), "fix: quoted");
        assert_eq!(cut_lines("a\nb\nc", 3, "…"), "a\n…");
        let id = session_id();
        assert_eq!(id.len(), 36);
        assert_ne!(id, session_id());
    }
}
