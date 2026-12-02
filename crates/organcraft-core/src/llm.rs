//! LLM providers for the chat dock: local (Ollama, LM Studio) and cloud (OpenAI-compatible,
//! Anthropic, Gemini), with real tool calling in each family's own format.
//!
//! Rules (fleet LLM provider standard): no model is ever picked for the user; an empty model
//! refuses at send. Local discovery waits at most 2 s. API keys live in the OS credential store
//! (Windows Credential Manager), or come from an environment variable; they are never shown,
//! logged or written to the settings file. Request building and response parsing are pure
//! functions so each family is tested against recorded JSON without a network.

use crate::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Family {
    Ollama,
    OpenAi,
    Anthropic,
    Gemini,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Provider {
    pub id: &'static str,
    pub label: &'static str,
    pub family: Family,
    pub base_url: &'static str,
    /// Environment variable that may hold the key. None: no key needed.
    pub key_env: Option<&'static str>,
    /// Runs on this computer: nothing leaves the machine.
    pub local: bool,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "ollama",
        label: "Ollama (local)",
        family: Family::Ollama,
        base_url: "http://127.0.0.1:11434",
        key_env: None,
        local: true,
    },
    Provider {
        id: "lmstudio",
        label: "LM Studio (local)",
        family: Family::OpenAi,
        base_url: "http://127.0.0.1:1234/v1",
        key_env: None,
        local: true,
    },
    Provider {
        id: "openai",
        label: "OpenAI",
        family: Family::OpenAi,
        base_url: "https://api.openai.com/v1",
        key_env: Some("OPENAI_API_KEY"),
        local: false,
    },
    Provider {
        id: "deepseek",
        label: "DeepSeek",
        family: Family::OpenAi,
        base_url: "https://api.deepseek.com/v1",
        key_env: Some("DEEPSEEK_API_KEY"),
        local: false,
    },
    Provider {
        id: "openrouter",
        label: "OpenRouter",
        family: Family::OpenAi,
        base_url: "https://openrouter.ai/api/v1",
        key_env: Some("OPENROUTER_API_KEY"),
        local: false,
    },
    Provider {
        id: "anthropic",
        label: "Anthropic",
        family: Family::Anthropic,
        base_url: "https://api.anthropic.com/v1",
        key_env: Some("ANTHROPIC_API_KEY"),
        local: false,
    },
    Provider {
        id: "gemini",
        label: "Google Gemini",
        family: Family::Gemini,
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        key_env: Some("GEMINI_API_KEY"),
        local: false,
    },
];

pub fn provider(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// What the user chose. Saved to `%LOCALAPPDATA%\organcraft\llm.json`, never with a key.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmSettings {
    pub provider: String,
    /// Empty until the user picks one. Sending with an empty model is refused.
    pub model: String,
    /// Overrides the provider's address (another port, a LAN machine, a proxy).
    #[serde(default)]
    pub base_url: String,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    /// The user accepted that cloud providers receive the chat and organ state.
    #[serde(default)]
    pub cloud_ok: bool,
    /// Chat voice, an id from `chat::PERSONAS`.
    #[serde(default = "default_persona")]
    pub persona: String,
    /// Read assistant replies aloud through speech-mcp.
    #[serde(default)]
    pub speak_replies: bool,
    /// speech-mcp address; empty for http://127.0.0.1:10909.
    #[serde(default)]
    pub speech_server: String,
    /// SpeechCraft address (tried first); empty for http://127.0.0.1:14132.
    #[serde(default)]
    pub speechcraft_server: String,
    /// speech-mcp provider: gemini (Gemini 3.8 Flash TTS), kokoro, windows...
    #[serde(default = "default_speech_provider")]
    pub speech_provider: String,
}

fn default_speech_provider() -> String {
    "gemini".into()
}

fn default_persona() -> String {
    "assistant".into()
}

fn default_temperature() -> f32 {
    0.4
}

impl Default for LlmSettings {
    fn default() -> Self {
        Self {
            provider: "ollama".into(),
            model: String::new(),
            base_url: String::new(),
            temperature: default_temperature(),
            cloud_ok: false,
            persona: default_persona(),
            speak_replies: false,
            speech_server: String::new(),
            speechcraft_server: String::new(),
            speech_provider: default_speech_provider(),
        }
    }
}

impl LlmSettings {
    pub fn path() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("organcraft")
            .join("llm.json")
    }

    pub fn load() -> Self {
        std::fs::read(Self::path())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), CoreError> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut s = serde_json::to_string_pretty(self)?;
        s.push('\n');
        std::fs::write(path, s)?;
        Ok(())
    }

    pub fn provider(&self) -> Result<&'static Provider, CoreError> {
        provider(&self.provider)
            .ok_or_else(|| CoreError::BadParams(format!("unknown provider '{}'", self.provider)))
    }

    pub fn base_url(&self) -> Result<String, CoreError> {
        let p = self.provider()?;
        let url = if self.base_url.trim().is_empty() {
            p.base_url
        } else {
            self.base_url.trim()
        };
        Ok(url.trim_end_matches('/').to_owned())
    }
}

// ---------------------------------------------------------------- keys

const KEYRING_SERVICE: &str = "organcraft-llm";

/// Where a provider's key would come from, without revealing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeySource {
    NotNeeded,
    CredentialStore,
    Environment,
    Missing,
}

fn stored_key(provider_id: &str) -> Option<String> {
    keyring::Entry::new(KEYRING_SERVICE, provider_id)
        .ok()?
        .get_password()
        .ok()
        .filter(|k| !k.trim().is_empty())
}

pub fn key_source(p: &Provider) -> KeySource {
    let Some(env) = p.key_env else {
        return KeySource::NotNeeded;
    };
    if stored_key(p.id).is_some() {
        KeySource::CredentialStore
    } else if std::env::var(env).is_ok_and(|v| !v.trim().is_empty()) {
        KeySource::Environment
    } else {
        KeySource::Missing
    }
}

fn api_key(p: &Provider) -> Result<Option<String>, CoreError> {
    let Some(env) = p.key_env else {
        return Ok(None);
    };
    stored_key(p.id)
        .or_else(|| std::env::var(env).ok().filter(|v| !v.trim().is_empty()))
        .map(Some)
        .ok_or_else(|| {
            CoreError::BadParams(format!(
                "{} needs an API key: set one in LLM settings or the {env} variable",
                p.label
            ))
        })
}

/// Store a key in the OS credential store. An empty key deletes the stored one.
pub fn set_key(provider_id: &str, key: &str) -> Result<(), CoreError> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, provider_id)
        .map_err(|e| CoreError::Control(format!("credential store: {e}")))?;
    let r = if key.trim().is_empty() {
        match entry.delete_credential() {
            Err(keyring::Error::NoEntry) => Ok(()),
            other => other,
        }
    } else {
        entry.set_password(key.trim())
    };
    r.map_err(|e| CoreError::Control(format!("credential store: {e}")))
}

// ---------------------------------------------------------------- messages

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum Msg {
    User {
        text: String,
    },
    Assistant {
        text: String,
        tool_calls: Vec<ToolCall>,
    },
    Tool {
        call_id: String,
        name: String,
        content: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolDef {
    pub name: String,
    pub description: String,
    pub schema: Value,
}

/// One reply from the model: text, tool calls, or both.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Turn {
    pub text: String,
    pub tool_calls: Vec<ToolCall>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

/// Context size asked of Ollama for chat (fleet standard).
pub const OLLAMA_NUM_CTX: u32 = 16_384;

/// Path (after the base URL) and JSON body of one chat request.
pub fn build_request(
    family: Family,
    model: &str,
    temperature: f32,
    system: &str,
    msgs: &[Msg],
    tools: &[ToolDef],
) -> (String, Value) {
    match family {
        Family::Ollama | Family::OpenAi => {
            let mut out = vec![json!({ "role": "system", "content": system })];
            for m in msgs {
                out.push(match m {
                    Msg::User { text } => json!({ "role": "user", "content": text }),
                    Msg::Assistant { text, tool_calls } => {
                        let calls: Vec<Value> = tool_calls
                            .iter()
                            .map(|c| {
                                if family == Family::Ollama {
                                    json!({ "function": { "name": c.name, "arguments": c.args } })
                                } else {
                                    json!({ "id": c.id, "type": "function", "function": { "name": c.name, "arguments": c.args.to_string() } })
                                }
                            })
                            .collect();
                        if calls.is_empty() {
                            json!({ "role": "assistant", "content": text })
                        } else {
                            json!({ "role": "assistant", "content": text, "tool_calls": calls })
                        }
                    }
                    Msg::Tool { call_id, name, content } => {
                        if family == Family::Ollama {
                            json!({ "role": "tool", "content": content, "tool_name": name })
                        } else {
                            json!({ "role": "tool", "tool_call_id": call_id, "content": content })
                        }
                    }
                });
            }
            let tool_list: Vec<Value> = tools
                .iter()
                .map(|t| json!({ "type": "function", "function": { "name": t.name, "description": t.description, "parameters": t.schema } }))
                .collect();
            if family == Family::Ollama {
                let mut body = json!({
                    "model": model, "messages": out, "stream": false, "think": false,
                    "options": { "num_ctx": OLLAMA_NUM_CTX, "temperature": temperature },
                });
                if !tool_list.is_empty() {
                    body["tools"] = json!(tool_list);
                }
                ("/api/chat".into(), body)
            } else {
                // No `options` here: OpenAI-compatible servers reject unknown fields.
                let mut body = json!({ "model": model, "messages": out, "temperature": temperature, "stream": false });
                if !tool_list.is_empty() {
                    body["tools"] = json!(tool_list);
                }
                ("/chat/completions".into(), body)
            }
        }
        Family::Anthropic => {
            let mut out: Vec<Value> = Vec::new();
            for m in msgs {
                match m {
                    Msg::User { text } => out.push(
                        json!({ "role": "user", "content": [{ "type": "text", "text": text }] }),
                    ),
                    Msg::Assistant { text, tool_calls } => {
                        let mut blocks = Vec::new();
                        if !text.is_empty() {
                            blocks.push(json!({ "type": "text", "text": text }));
                        }
                        for c in tool_calls {
                            blocks.push(json!({ "type": "tool_use", "id": c.id, "name": c.name, "input": c.args }));
                        }
                        out.push(json!({ "role": "assistant", "content": blocks }));
                    }
                    Msg::Tool {
                        call_id, content, ..
                    } => {
                        let block = json!({ "type": "tool_result", "tool_use_id": call_id, "content": content });
                        // Results of one assistant turn go together in one user message.
                        let joined = out.last_mut().filter(|last| {
                            last["role"] == "user"
                                && last["content"]
                                    .as_array()
                                    .is_some_and(|a| a.iter().all(|b| b["type"] == "tool_result"))
                        });
                        match joined.and_then(|last| last["content"].as_array_mut()) {
                            Some(arr) => arr.push(block),
                            None => out.push(json!({ "role": "user", "content": [block] })),
                        }
                    }
                }
            }
            let mut body = json!({ "model": model, "max_tokens": 2048, "temperature": temperature, "system": system, "messages": out });
            if !tools.is_empty() {
                body["tools"] = json!(tools
                    .iter()
                    .map(|t| json!({ "name": t.name, "description": t.description, "input_schema": t.schema }))
                    .collect::<Vec<_>>());
            }
            ("/messages".into(), body)
        }
        Family::Gemini => {
            let mut contents: Vec<Value> = Vec::new();
            for m in msgs {
                match m {
                    Msg::User { text } => {
                        contents.push(json!({ "role": "user", "parts": [{ "text": text }] }))
                    }
                    Msg::Assistant { text, tool_calls } => {
                        let mut parts = Vec::new();
                        if !text.is_empty() {
                            parts.push(json!({ "text": text }));
                        }
                        for c in tool_calls {
                            parts.push(
                                json!({ "functionCall": { "name": c.name, "args": c.args } }),
                            );
                        }
                        contents.push(json!({ "role": "model", "parts": parts }));
                    }
                    Msg::Tool { name, content, .. } => {
                        let response = serde_json::from_str::<Value>(content)
                            .ok()
                            .filter(Value::is_object)
                            .unwrap_or_else(|| json!({ "content": content }));
                        let part =
                            json!({ "functionResponse": { "name": name, "response": response } });
                        let joined = contents.last_mut().filter(|last| {
                            last["role"] == "user"
                                && last["parts"].as_array().is_some_and(|a| {
                                    a.iter().all(|p| p.get("functionResponse").is_some())
                                })
                        });
                        match joined.and_then(|last| last["parts"].as_array_mut()) {
                            Some(arr) => arr.push(part),
                            None => contents.push(json!({ "role": "user", "parts": [part] })),
                        }
                    }
                }
            }
            let mut body = json!({
                "systemInstruction": { "parts": [{ "text": system }] },
                "contents": contents,
                "generationConfig": { "temperature": temperature },
            });
            if !tools.is_empty() {
                body["tools"] = json!([{ "functionDeclarations": tools.iter().map(|t| {
                    let has_params = t.schema["properties"].as_object().is_some_and(|p| !p.is_empty());
                    if has_params {
                        json!({ "name": t.name, "description": t.description, "parameters": t.schema })
                    } else {
                        json!({ "name": t.name, "description": t.description })
                    }
                }).collect::<Vec<_>>() }]);
            }
            (format!("/models/{model}:generateContent"), body)
        }
    }
}

fn args_value(v: &Value) -> Value {
    match v {
        // OpenAI sends arguments as a JSON string.
        Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
        Value::Null => json!({}),
        other => other.clone(),
    }
}

fn api_error(v: &Value) -> Option<String> {
    let e = v.get("error")?;
    Some(
        e.get("message")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| e.to_string()),
    )
}

/// Read one model reply. `seq` numbers tool calls that come without an id (Ollama, Gemini).
pub fn parse_response(family: Family, v: &Value, seq: &mut u64) -> Result<Turn, CoreError> {
    if let Some(e) = api_error(v) {
        return Err(CoreError::Control(format!("the model server said: {e}")));
    }
    let mut next_id = || {
        *seq += 1;
        format!("call_{seq}")
    };
    let mut turn = Turn::default();
    match family {
        Family::Ollama => {
            let m = &v["message"];
            turn.text = m["content"].as_str().unwrap_or("").to_owned();
            for c in m["tool_calls"].as_array().into_iter().flatten() {
                turn.tool_calls.push(ToolCall {
                    id: c["id"].as_str().map_or_else(&mut next_id, str::to_owned),
                    name: c["function"]["name"].as_str().unwrap_or("").to_owned(),
                    args: args_value(&c["function"]["arguments"]),
                });
            }
            turn.input_tokens = v["prompt_eval_count"].as_u64();
            turn.output_tokens = v["eval_count"].as_u64();
        }
        Family::OpenAi => {
            let m = &v["choices"][0]["message"];
            if m.is_null() {
                return Err(CoreError::Control("the reply had no message".into()));
            }
            turn.text = m["content"].as_str().unwrap_or("").to_owned();
            for c in m["tool_calls"].as_array().into_iter().flatten() {
                turn.tool_calls.push(ToolCall {
                    id: c["id"].as_str().map_or_else(&mut next_id, str::to_owned),
                    name: c["function"]["name"].as_str().unwrap_or("").to_owned(),
                    args: args_value(&c["function"]["arguments"]),
                });
            }
            turn.input_tokens = v["usage"]["prompt_tokens"].as_u64();
            turn.output_tokens = v["usage"]["completion_tokens"].as_u64();
        }
        Family::Anthropic => {
            let mut texts = Vec::new();
            for b in v["content"].as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") => texts.push(b["text"].as_str().unwrap_or("").to_owned()),
                    Some("tool_use") => turn.tool_calls.push(ToolCall {
                        id: b["id"].as_str().map_or_else(&mut next_id, str::to_owned),
                        name: b["name"].as_str().unwrap_or("").to_owned(),
                        args: args_value(&b["input"]),
                    }),
                    _ => {}
                }
            }
            turn.text = texts.join("\n");
            turn.input_tokens = v["usage"]["input_tokens"].as_u64();
            turn.output_tokens = v["usage"]["output_tokens"].as_u64();
        }
        Family::Gemini => {
            let mut texts = Vec::new();
            for p in v["candidates"][0]["content"]["parts"]
                .as_array()
                .into_iter()
                .flatten()
            {
                if let Some(t) = p["text"].as_str() {
                    texts.push(t.to_owned());
                }
                if let Some(fc) = p.get("functionCall") {
                    turn.tool_calls.push(ToolCall {
                        id: next_id(),
                        name: fc["name"].as_str().unwrap_or("").to_owned(),
                        args: args_value(&fc["args"]),
                    });
                }
            }
            turn.text = texts.join("\n");
            turn.input_tokens = v["usageMetadata"]["promptTokenCount"].as_u64();
            turn.output_tokens = v["usageMetadata"]["candidatesTokenCount"].as_u64();
        }
    }
    if turn.text.trim().is_empty() && turn.tool_calls.is_empty() {
        return Err(CoreError::Control(
            "the model returned an empty reply; send again or try a larger model (small models sometimes stall after tool results)".into(),
        ));
    }
    Ok(turn)
}

/// Model ids from a discovery reply.
pub fn parse_models(family: Family, v: &Value) -> Vec<String> {
    let mut out: Vec<String> = match family {
        Family::Ollama => v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str().map(str::to_owned))
            .collect(),
        Family::OpenAi | Family::Anthropic => v["data"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["id"].as_str().map(str::to_owned))
            .collect(),
        Family::Gemini => v["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| {
                m["supportedGenerationMethods"]
                    .as_array()
                    .is_none_or(|a| a.iter().any(|x| x == "generateContent"))
            })
            .filter_map(|m| {
                m["name"]
                    .as_str()
                    .map(|n| n.trim_start_matches("models/").to_owned())
            })
            .collect(),
    };
    out.sort();
    out.dedup();
    out
}

// ---------------------------------------------------------------- network

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

fn chat_agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| agent(Duration::from_secs(180)))
}

fn with_auth<B>(
    req: ureq::RequestBuilder<B>,
    p: &Provider,
    key: Option<&str>,
) -> ureq::RequestBuilder<B> {
    let req = req.header("User-Agent", crate::net::USER_AGENT);
    match (p.family, key) {
        (Family::Anthropic, Some(k)) => req
            .header("x-api-key", k)
            .header("anthropic-version", "2023-06-01"),
        (Family::Gemini, Some(k)) => req.header("x-goog-api-key", k),
        (_, Some(k)) => req.header("Authorization", format!("Bearer {k}")),
        (_, None) => req,
    }
}

fn read_json(mut resp: ureq::http::Response<ureq::Body>, what: &str) -> Result<Value, CoreError> {
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| CoreError::Control(format!("{what}: {e}")))?;
    let v: Value = serde_json::from_str(&text).unwrap_or_else(
        |_| json!({ "error": { "message": text.chars().take(300).collect::<String>() } }),
    );
    if status >= 400 {
        let msg = api_error(&v).unwrap_or_else(|| format!("HTTP {status}"));
        return Err(CoreError::Control(format!("{what}: HTTP {status}: {msg}")));
    }
    Ok(v)
}

/// Models the provider offers. Local providers answer within 2 s or count as not running.
pub fn list_models(settings: &LlmSettings) -> Result<Vec<String>, CoreError> {
    let p = settings.provider()?;
    let base = settings.base_url()?;
    let key = api_key(p)?;
    let (url, timeout) = match p.family {
        Family::Ollama => (format!("{base}/api/tags"), Duration::from_secs(2)),
        _ => (
            format!("{base}/models"),
            if p.local {
                Duration::from_secs(2)
            } else {
                Duration::from_secs(15)
            },
        ),
    };
    let resp = with_auth(agent(timeout).get(&url), p, key.as_deref())
        .call()
        .map_err(|e| CoreError::Control(format!("{} is not reachable at {base}: {e}", p.label)))?;
    let v = read_json(resp, &format!("{} model list", p.label))?;
    Ok(parse_models(p.family, &v))
}

/// Models Ollama has loaded in memory right now (`/api/ps`).
pub fn ollama_loaded(settings: &LlmSettings) -> Vec<String> {
    let Ok(base) = settings.base_url() else {
        return Vec::new();
    };
    agent(Duration::from_secs(2))
        .get(&format!("{base}/api/ps"))
        .call()
        .ok()
        .and_then(|r| read_json(r, "ollama ps").ok())
        .map(|v| parse_models(Family::Ollama, &v))
        .unwrap_or_default()
}

/// Send one chat request and read the reply. Refuses without a model.
pub fn send(
    settings: &LlmSettings,
    system: &str,
    msgs: &[Msg],
    tools: &[ToolDef],
    seq: &mut u64,
) -> Result<Turn, CoreError> {
    if settings.model.trim().is_empty() {
        return Err(CoreError::BadParams(
            "no model is selected; pick one in LLM settings".into(),
        ));
    }
    let p = settings.provider()?;
    if !p.local && !settings.cloud_ok {
        return Err(CoreError::BadParams(format!(
            "{} is a cloud service: confirm in LLM settings that the chat and the organ state may be sent there",
            p.label
        )));
    }
    let key = api_key(p)?;
    let (path, body) = build_request(
        p.family,
        settings.model.trim(),
        settings.temperature,
        system,
        msgs,
        tools,
    );
    let url = format!("{}{path}", settings.base_url()?);
    let resp = with_auth(chat_agent().post(&url), p, key.as_deref())
        .send_json(&body)
        .map_err(|e| CoreError::Control(format!("{} is not reachable: {e}", p.label)))?;
    let v = read_json(resp, p.label)?;
    parse_response(p.family, &v, seq)
}

// ---------------------------------------------------------------- streaming

/// The streaming form of [`build_request`]: same body, asking for a stream.
pub fn build_stream_request(
    family: Family,
    model: &str,
    temperature: f32,
    system: &str,
    msgs: &[Msg],
    tools: &[ToolDef],
) -> (String, Value) {
    let (path, mut body) = build_request(family, model, temperature, system, msgs, tools);
    match family {
        Family::Gemini => (
            format!("/models/{model}:streamGenerateContent?alt=sse"),
            body,
        ),
        _ => {
            body["stream"] = json!(true);
            (path, body)
        }
    }
}

#[derive(Debug, Default)]
struct PartialCall {
    id: Option<String>,
    name: String,
    /// Arguments as JSON text, collected from fragments (OpenAI, Anthropic).
    args_text: String,
    /// Arguments that came whole (Ollama, Gemini).
    args_value: Option<Value>,
}

/// Collects a streamed reply line by line. Each family's stream is a sequence of JSON objects:
/// Ollama one per line, the others as Server-Sent Events (`data: {...}`).
#[derive(Debug, Default)]
pub struct StreamAcc {
    text: String,
    calls: Vec<PartialCall>,
    /// Anthropic numbers content blocks; this maps a block index to a call.
    block_to_call: Vec<(u64, usize)>,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    error: Option<String>,
}

impl StreamAcc {
    /// Feed one line of the response. Returns new text for the reader, if any.
    pub fn feed(&mut self, family: Family, line: &str) -> Option<String> {
        let line = line.trim();
        let payload = if family == Family::Ollama {
            line
        } else {
            line.strip_prefix("data:")?.trim()
        };
        if payload.is_empty() || payload == "[DONE]" {
            return None;
        }
        let v: Value = serde_json::from_str(payload).ok()?;
        if let Some(e) = api_error(&v) {
            self.error = Some(e);
            return None;
        }
        let before = self.text.len();
        match family {
            Family::Ollama => {
                if let Some(t) = v["message"]["content"].as_str() {
                    self.text.push_str(t);
                }
                for c in v["message"]["tool_calls"].as_array().into_iter().flatten() {
                    self.calls.push(PartialCall {
                        id: c["id"].as_str().map(str::to_owned),
                        name: c["function"]["name"].as_str().unwrap_or("").to_owned(),
                        args_text: String::new(),
                        args_value: Some(args_value(&c["function"]["arguments"])),
                    });
                }
                if v["done"] == true {
                    self.input_tokens = v["prompt_eval_count"].as_u64();
                    self.output_tokens = v["eval_count"].as_u64();
                }
            }
            Family::OpenAi => {
                let d = &v["choices"][0]["delta"];
                if let Some(t) = d["content"].as_str() {
                    self.text.push_str(t);
                }
                for c in d["tool_calls"].as_array().into_iter().flatten() {
                    let i = usize::try_from(c["index"].as_u64().unwrap_or(0)).unwrap_or(0);
                    while self.calls.len() <= i {
                        self.calls.push(PartialCall::default());
                    }
                    let slot = &mut self.calls[i];
                    if let Some(id) = c["id"].as_str() {
                        slot.id = Some(id.to_owned());
                    }
                    if let Some(n) = c["function"]["name"].as_str() {
                        slot.name.push_str(n);
                    }
                    if let Some(a) = c["function"]["arguments"].as_str() {
                        slot.args_text.push_str(a);
                    }
                }
                if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
                    self.input_tokens = u["prompt_tokens"].as_u64();
                    self.output_tokens = u["completion_tokens"].as_u64();
                }
            }
            Family::Anthropic => match v["type"].as_str() {
                Some("message_start") => {
                    self.input_tokens = v["message"]["usage"]["input_tokens"].as_u64();
                }
                Some("content_block_start") if v["content_block"]["type"] == "tool_use" => {
                    let b = &v["content_block"];
                    self.calls.push(PartialCall {
                        id: b["id"].as_str().map(str::to_owned),
                        name: b["name"].as_str().unwrap_or("").to_owned(),
                        ..PartialCall::default()
                    });
                    self.block_to_call
                        .push((v["index"].as_u64().unwrap_or(0), self.calls.len() - 1));
                }
                Some("content_block_delta") => {
                    let d = &v["delta"];
                    match d["type"].as_str() {
                        Some("text_delta") => self.text.push_str(d["text"].as_str().unwrap_or("")),
                        Some("input_json_delta") => {
                            let idx = v["index"].as_u64().unwrap_or(0);
                            if let Some((_, c)) = self.block_to_call.iter().find(|(b, _)| *b == idx)
                            {
                                self.calls[*c]
                                    .args_text
                                    .push_str(d["partial_json"].as_str().unwrap_or(""));
                            }
                        }
                        _ => {}
                    }
                }
                Some("message_delta") => {
                    if let Some(n) = v["usage"]["output_tokens"].as_u64() {
                        self.output_tokens = Some(n);
                    }
                }
                _ => {}
            },
            Family::Gemini => {
                for p in v["candidates"][0]["content"]["parts"]
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    if let Some(t) = p["text"].as_str() {
                        self.text.push_str(t);
                    }
                    if let Some(fc) = p.get("functionCall") {
                        self.calls.push(PartialCall {
                            name: fc["name"].as_str().unwrap_or("").to_owned(),
                            args_value: Some(args_value(&fc["args"])),
                            ..PartialCall::default()
                        });
                    }
                }
                if let Some(u) = v.get("usageMetadata") {
                    self.input_tokens = u["promptTokenCount"].as_u64().or(self.input_tokens);
                    self.output_tokens = u["candidatesTokenCount"].as_u64().or(self.output_tokens);
                }
            }
        }
        (self.text.len() > before).then(|| self.text[before..].to_owned())
    }

    /// The whole reply. Tool calls without an id get `call_<n>` from `seq`.
    pub fn finish(self, seq: &mut u64) -> Result<Turn, CoreError> {
        if let Some(e) = self.error {
            return Err(CoreError::Control(format!("the model server said: {e}")));
        }
        let tool_calls: Vec<ToolCall> = self
            .calls
            .into_iter()
            .filter(|c| !c.name.is_empty())
            .map(|c| ToolCall {
                id: c.id.unwrap_or_else(|| {
                    *seq += 1;
                    format!("call_{seq}")
                }),
                name: c.name,
                args: c.args_value.unwrap_or_else(|| {
                    if c.args_text.trim().is_empty() {
                        json!({})
                    } else {
                        serde_json::from_str(&c.args_text).unwrap_or_else(|_| json!({}))
                    }
                }),
            })
            .collect();
        if self.text.trim().is_empty() && tool_calls.is_empty() {
            return Err(CoreError::Control(
                "the model returned an empty reply; send again or try a larger model (small models sometimes stall after tool results)".into(),
            ));
        }
        Ok(Turn {
            text: self.text,
            tool_calls,
            input_tokens: self.input_tokens,
            output_tokens: self.output_tokens,
        })
    }
}

/// Like [`send`], but streams: `on_text` receives the reply's text as it arrives.
pub fn send_stream(
    settings: &LlmSettings,
    system: &str,
    msgs: &[Msg],
    tools: &[ToolDef],
    seq: &mut u64,
    on_text: &mut dyn FnMut(&str),
) -> Result<Turn, CoreError> {
    use std::io::BufRead;
    if settings.model.trim().is_empty() {
        return Err(CoreError::BadParams(
            "no model is selected; pick one in LLM settings".into(),
        ));
    }
    let p = settings.provider()?;
    if !p.local && !settings.cloud_ok {
        return Err(CoreError::BadParams(format!(
            "{} is a cloud service: confirm in LLM settings that the chat and the organ state may be sent there",
            p.label
        )));
    }
    let key = api_key(p)?;
    let (path, body) = build_stream_request(
        p.family,
        settings.model.trim(),
        settings.temperature,
        system,
        msgs,
        tools,
    );
    let url = format!("{}{path}", settings.base_url()?);
    let resp = with_auth(chat_agent().post(&url), p, key.as_deref())
        .send_json(&body)
        .map_err(|e| CoreError::Control(format!("{} is not reachable: {e}", p.label)))?;
    if resp.status().as_u16() >= 400 {
        read_json(resp, p.label)?;
        return Err(CoreError::Control(format!(
            "{} refused the request",
            p.label
        )));
    }
    let mut acc = StreamAcc::default();
    // ORGANCRAFT_LLM_DEBUG=1 echoes the raw stream to stderr (never the request, so no key).
    let debug = std::env::var_os("ORGANCRAFT_LLM_DEBUG").is_some();
    let reader = std::io::BufReader::new(resp.into_body().into_reader());
    for line in reader.lines() {
        let line =
            line.map_err(|e| CoreError::Control(format!("{}: the stream broke: {e}", p.label)))?;
        if debug {
            eprintln!("[llm stream] {line}");
        }
        if let Some(t) = acc.feed(p.family, &line) {
            on_text(&t);
        }
    }
    acc.finish(seq)
}

/// Status for the settings page and `llm.status`: no secrets, only where a key would come from.
pub fn status(settings: &LlmSettings) -> Value {
    json!({
        "settings": settings,
        "providers": PROVIDERS.iter().map(|p| json!({
            "id": p.id, "label": p.label, "family": p.family, "local": p.local,
            "base_url": p.base_url, "key_env": p.key_env, "key": key_source(p),
        })).collect::<Vec<_>>(),
        "ready": !settings.model.trim().is_empty()
            && settings.provider().is_ok_and(|p| (p.local || settings.cloud_ok) && key_source(p) != KeySource::Missing),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conversation() -> Vec<Msg> {
        vec![
            Msg::User {
                text: "Draw the plenum".into(),
            },
            Msg::Assistant {
                text: String::new(),
                tool_calls: vec![
                    ToolCall {
                        id: "c1".into(),
                        name: "registration_preview".into(),
                        args: json!({ "preset": "plenum" }),
                    },
                    ToolCall {
                        id: "c2".into(),
                        name: "organ_console".into(),
                        args: json!({}),
                    },
                ],
            },
            Msg::Tool {
                call_id: "c1".into(),
                name: "registration_preview".into(),
                content: "{\"stops\":[1,2]}".into(),
            },
            Msg::Tool {
                call_id: "c2".into(),
                name: "organ_console".into(),
                content: "plain text".into(),
            },
        ]
    }

    fn tools() -> Vec<ToolDef> {
        vec![
            ToolDef {
                name: "organ_console".into(),
                description: "console".into(),
                schema: json!({ "type": "object", "properties": {}, "required": [] }),
            },
            ToolDef {
                name: "registration_preview".into(),
                description: "preview".into(),
                schema: json!({ "type": "object", "properties": { "preset": { "type": "string" } }, "required": ["preset"] }),
            },
        ]
    }

    #[test]
    fn openai_sends_string_arguments_and_tool_call_ids_and_no_options() {
        let (path, b) = build_request(Family::OpenAi, "m", 0.2, "sys", &conversation(), &tools());
        assert_eq!(path, "/chat/completions");
        assert!(b.get("options").is_none());
        assert_eq!(b["messages"][0]["role"], "system");
        let call = &b["messages"][2]["tool_calls"][0];
        assert_eq!(call["id"], "c1");
        assert_eq!(call["function"]["arguments"], "{\"preset\":\"plenum\"}");
        assert_eq!(b["messages"][3]["role"], "tool");
        assert_eq!(b["messages"][3]["tool_call_id"], "c1");
        assert_eq!(
            b["tools"][1]["function"]["parameters"]["required"][0],
            "preset"
        );
    }

    #[test]
    fn ollama_asks_for_context_without_thinking_and_names_tool_results() {
        let (path, b) = build_request(
            Family::Ollama,
            "qwen3",
            0.2,
            "sys",
            &conversation(),
            &tools(),
        );
        assert_eq!(path, "/api/chat");
        assert_eq!(b["stream"], false);
        assert_eq!(b["think"], false);
        assert_eq!(b["options"]["num_ctx"], OLLAMA_NUM_CTX);
        assert_eq!(
            b["messages"][2]["tool_calls"][0]["function"]["arguments"]["preset"],
            "plenum"
        );
        assert_eq!(b["messages"][3]["tool_name"], "registration_preview");
    }

    #[test]
    fn anthropic_groups_tool_results_into_one_user_message() {
        let (path, b) = build_request(
            Family::Anthropic,
            "claude",
            0.2,
            "sys",
            &conversation(),
            &tools(),
        );
        assert_eq!(path, "/messages");
        assert_eq!(b["system"], "sys");
        let msgs = b["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["content"][0]["type"], "tool_use");
        assert_eq!(msgs[1]["content"][0]["input"]["preset"], "plenum");
        assert_eq!(msgs[2]["content"].as_array().unwrap().len(), 2);
        assert_eq!(msgs[2]["content"][1]["tool_use_id"], "c2");
        assert_eq!(b["tools"][0]["input_schema"]["type"], "object");
    }

    #[test]
    fn gemini_uses_function_parts_and_leaves_out_empty_parameters() {
        let (path, b) = build_request(
            Family::Gemini,
            "gemini-x",
            0.2,
            "sys",
            &conversation(),
            &tools(),
        );
        assert_eq!(path, "/models/gemini-x:generateContent");
        let c = b["contents"].as_array().unwrap();
        assert_eq!(c[1]["role"], "model");
        assert_eq!(
            c[1]["parts"][0]["functionCall"]["name"],
            "registration_preview"
        );
        assert_eq!(c[2]["parts"].as_array().unwrap().len(), 2);
        assert_eq!(
            c[2]["parts"][0]["functionResponse"]["response"]["stops"][0],
            1
        );
        assert_eq!(
            c[2]["parts"][1]["functionResponse"]["response"]["content"],
            "plain text"
        );
        let decls = b["tools"][0]["functionDeclarations"].as_array().unwrap();
        assert!(decls[0].get("parameters").is_none());
        assert!(decls[1].get("parameters").is_some());
    }

    #[test]
    fn recorded_replies_parse_in_every_family() {
        let mut seq = 0;
        let ollama = json!({ "message": { "role": "assistant", "content": "", "tool_calls": [{ "function": { "name": "demo_play", "arguments": { "id": "bach-toccata-565" } } }] }, "prompt_eval_count": 900, "eval_count": 20 });
        let t = parse_response(Family::Ollama, &ollama, &mut seq).unwrap();
        assert_eq!(t.tool_calls[0].id, "call_1");
        assert_eq!(t.tool_calls[0].args["id"], "bach-toccata-565");
        assert_eq!(t.input_tokens, Some(900));

        let openai = json!({ "choices": [{ "message": { "role": "assistant", "content": null, "tool_calls": [{ "id": "call_abc", "type": "function", "function": { "name": "stop_set", "arguments": "{\"index\":3,\"on\":true}" } }] } }], "usage": { "prompt_tokens": 10, "completion_tokens": 5 } });
        let t = parse_response(Family::OpenAi, &openai, &mut seq).unwrap();
        assert_eq!(t.tool_calls[0].id, "call_abc");
        assert_eq!(t.tool_calls[0].args["index"], 3);

        let anthropic = json!({ "content": [{ "type": "text", "text": "Drawing it." }, { "type": "tool_use", "id": "toolu_1", "name": "registration_apply", "input": { "preset": "plenum" } }], "usage": { "input_tokens": 50, "output_tokens": 9 } });
        let t = parse_response(Family::Anthropic, &anthropic, &mut seq).unwrap();
        assert_eq!(t.text, "Drawing it.");
        assert_eq!(t.tool_calls[0].name, "registration_apply");

        let gemini = json!({ "candidates": [{ "content": { "role": "model", "parts": [{ "text": "Here." }, { "functionCall": { "name": "player_status", "args": {} } }] } }], "usageMetadata": { "promptTokenCount": 7, "candidatesTokenCount": 3 } });
        let t = parse_response(Family::Gemini, &gemini, &mut seq).unwrap();
        assert_eq!(t.tool_calls[0].id, "call_2");
        assert_eq!(t.output_tokens, Some(3));

        let err = json!({ "error": { "message": "model not found" } });
        assert!(parse_response(Family::OpenAi, &err, &mut seq)
            .unwrap_err()
            .to_string()
            .contains("model not found"));
        let empty = json!({ "message": { "content": "  " } });
        assert!(parse_response(Family::Ollama, &empty, &mut seq).is_err());
    }

    fn run_stream(family: Family, lines: &[&str]) -> (Vec<String>, Turn) {
        let mut acc = StreamAcc::default();
        let deltas: Vec<String> = lines.iter().filter_map(|l| acc.feed(family, l)).collect();
        let mut seq = 0;
        (deltas, acc.finish(&mut seq).unwrap())
    }

    #[test]
    fn recorded_streams_assemble_text_and_tool_calls_in_every_family() {
        let (d, t) = run_stream(
            Family::Ollama,
            &[
                r#"{"message":{"role":"assistant","content":"Hoch"},"done":false}"#,
                r#"{"message":{"role":"assistant","content":"geehrte"},"done":false}"#,
                r#"{"message":{"role":"assistant","content":"","tool_calls":[{"function":{"name":"demo_list","arguments":{}}}]},"done":false}"#,
                r#"{"message":{"role":"assistant","content":""},"done":true,"prompt_eval_count":812,"eval_count":9}"#,
            ],
        );
        assert_eq!(d, vec!["Hoch", "geehrte"]);
        assert_eq!(t.text, "Hochgeehrte");
        assert_eq!(
            (t.tool_calls[0].id.as_str(), t.tool_calls[0].name.as_str()),
            ("call_1", "demo_list")
        );
        assert_eq!(t.input_tokens, Some(812));

        let (d, t) = run_stream(
            Family::OpenAi,
            &[
                r#"data: {"choices":[{"delta":{"role":"assistant","content":"I will "}}]}"#,
                "",
                r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_x","type":"function","function":{"name":"stop_set","arguments":""}}]}}]}"#,
                r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"index\":"}}]}}]}"#,
                r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"4,\"on\":true}"}}]}}]}"#,
                "data: [DONE]",
            ],
        );
        assert_eq!(d, vec!["I will "]);
        assert_eq!(t.tool_calls[0].id, "call_x");
        assert_eq!(t.tool_calls[0].args, json!({ "index": 4, "on": true }));

        let (d, t) = run_stream(
            Family::Anthropic,
            &[
                "event: message_start",
                r#"data: {"type":"message_start","message":{"usage":{"input_tokens":120}}}"#,
                r#"data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}"#,
                r#"data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Gern."}}"#,
                r#"data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"toolu_9","name":"registration_apply","input":{}}}"#,
                r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"preset\":"}}"#,
                r#"data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"\"plenum\"}"}}"#,
                r#"data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":33}}"#,
            ],
        );
        assert_eq!(d, vec!["Gern."]);
        assert_eq!(t.tool_calls[0].args["preset"], "plenum");
        assert_eq!((t.input_tokens, t.output_tokens), (Some(120), Some(33)));

        let (d, t) = run_stream(
            Family::Gemini,
            &[
                r#"data: {"candidates":[{"content":{"role":"model","parts":[{"text":"Voilà"}]}}]}"#,
                r#"data: {"candidates":[{"content":{"role":"model","parts":[{"functionCall":{"name":"player_stop","args":{}}}]}}],"usageMetadata":{"promptTokenCount":50,"candidatesTokenCount":4}}"#,
            ],
        );
        assert_eq!(d, vec!["Voilà"]);
        assert_eq!(t.tool_calls[0].name, "player_stop");

        let (path, body) = build_stream_request(Family::Gemini, "g", 0.1, "s", &[], &[]);
        assert!(path.ends_with(":streamGenerateContent?alt=sse"));
        assert!(body.get("stream").is_none());
        assert_eq!(
            build_stream_request(Family::Ollama, "m", 0.1, "s", &[], &[]).1["stream"],
            true
        );

        let mut acc = StreamAcc::default();
        acc.feed(
            Family::OpenAi,
            r#"data: {"error":{"message":"rate limited"}}"#,
        );
        let mut seq = 0;
        assert!(acc
            .finish(&mut seq)
            .unwrap_err()
            .to_string()
            .contains("rate limited"));
    }

    #[test]
    fn model_lists_parse_and_nothing_is_chosen_for_the_user() {
        assert_eq!(
            parse_models(
                Family::Ollama,
                &json!({ "models": [{ "name": "qwen3:27b" }, { "name": "gemma4:12b" }] })
            ),
            vec!["gemma4:12b", "qwen3:27b"]
        );
        assert_eq!(
            parse_models(
                Family::OpenAi,
                &json!({ "data": [{ "id": "b" }, { "id": "a" }] })
            ),
            vec!["a", "b"]
        );
        assert_eq!(
            parse_models(
                Family::Gemini,
                &json!({ "models": [
                { "name": "models/gemini-2.5-pro", "supportedGenerationMethods": ["generateContent"] },
                { "name": "models/embedding-001", "supportedGenerationMethods": ["embedContent"] }
            ] })
            ),
            vec!["gemini-2.5-pro"]
        );
        let s = LlmSettings::default();
        assert!(s.model.is_empty());
        let mut seq = 0;
        assert!(matches!(
            send(&s, "", &[], &[], &mut seq),
            Err(CoreError::BadParams(_))
        ));
        let cloud = LlmSettings {
            provider: "anthropic".into(),
            model: "x".into(),
            ..LlmSettings::default()
        };
        assert!(send(&cloud, "", &[], &[], &mut seq)
            .unwrap_err()
            .to_string()
            .contains("cloud"));
        assert!(!serde_json::to_string(&status(&s))
            .unwrap()
            .to_lowercase()
            .contains("sk-"));
    }
}
