use crate::config::{AiConfig, AppConfig};
#[cfg(not(target_arch = "wasm32"))]
use crate::config::AiProvider;
#[cfg(not(target_arch = "wasm32"))]
use crate::data::search_research_passages;
#[cfg(not(target_arch = "wasm32"))]
use crate::wiki::{discover_book, fetch_article, search_wiki};
use serde::{Deserialize, Serialize};
#[cfg(not(target_arch = "wasm32"))]
use serde_json::{json, Value};
use std::sync::mpsc::{self, Receiver};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug)]
pub enum AiReply {
    Success(String),
    Error(String),
}

#[cfg(not(target_arch = "wasm32"))]
pub fn list_local_models(cfg: &AiConfig) -> Result<Vec<String>, String> {
    let base = cfg.base_url.trim_end_matches('/');
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(4))
        .build();
    match cfg.provider {
        AiProvider::Ollama => {
            let v: Value = agent
                .get(&format!("{}/api/tags", base))
                .call()
                .map_err(|e| format!("Ollama unreachable at {}: {}", base, e))?
                .into_json()
                .map_err(|e| format!("Invalid Ollama JSON: {}", e))?;
            let names = v["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["name"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            Ok(names)
        }
        AiProvider::LocalOpenAi | AiProvider::OpenAi | AiProvider::Custom => {
            let url = if base.ends_with("/v1") {
                format!("{}/models", base)
            } else {
                format!("{}/v1/models", base)
            };
            let mut req = agent.get(&url);
            if !cfg.api_key.trim().is_empty() {
                req = req.set("Authorization", &format!("Bearer {}", cfg.api_key.trim()));
            }
            let v: Value = req
                .call()
                .map_err(|e| format!("Models endpoint error: {}", e))?
                .into_json()
                .map_err(|e| format!("Invalid models JSON: {}", e))?;
            let names = v["data"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["id"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            Ok(names)
        }
        AiProvider::Gemini => Ok(vec![
            "gemini-2.5-flash".into(),
            "gemini-2.5-pro".into(),
            "gemini-2.0-flash".into(),
        ]),
        AiProvider::Anthropic => Ok(vec![
            "claude-3-5-haiku-latest".into(),
            "claude-sonnet-4-20250514".into(),
        ]),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ask_ai_async(
    app_cfg: AppConfig,
    history: Vec<ChatMessage>,
    user_prompt: String,
) -> Receiver<AiReply> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = run_ai_request(&app_cfg, &history, &user_prompt);
        let msg = match res {
            Ok(text) => AiReply::Success(text),
            Err(err) => AiReply::Error(err),
        };
        let _ = tx.send(msg);
    });
    rx
}

#[cfg(not(target_arch = "wasm32"))]
fn gather_local_context(cfg: &AppConfig, query: &str) -> String {
    let mut ctx = String::new();
    let passages = search_research_passages(cfg, query, 3);
    if !passages.is_empty() {
        ctx.push_str("Local Research Notes:\n");
        for p in passages {
            let body: String = p.body.chars().take(400).collect();
            ctx.push_str(&format!("- {}: {}\n", p.title, body));
        }
    }
    if !cfg.wiki_url.trim().is_empty() {
        if let Ok(book) = discover_book(&cfg.wiki_url) {
            if let Ok(hits) = search_wiki(&cfg.wiki_url, &book, query) {
                if let Some(first) = hits.first() {
                    if let Ok(art) = fetch_article(&cfg.wiki_url, &book, &first.path, &first.title) {
                        let snippet: String = art.text.chars().take(900).collect();
                        if !snippet.is_empty() {
                            ctx.push_str(&format!("\nOffline Wiki ({}):\n{}\n", art.title, snippet));
                        }
                    }
                }
            }
        }
    }
    ctx
}

#[cfg(not(target_arch = "wasm32"))]
fn run_ai_request(
    app_cfg: &AppConfig,
    history: &[ChatMessage],
    user_prompt: &str,
) -> Result<String, String> {
    let ai = &app_cfg.ai;
    if ai.provider.needs_api_key() && ai.api_key.trim().is_empty() {
        return Err(format!(
            "{} requires an API key. Add it in AI & Voice settings or switch to Local AI (Ollama).",
            ai.provider.label()
        ));
    }

    let extra_ctx = if ai.ground_with_wiki {
        gather_local_context(app_cfg, user_prompt)
    } else {
        String::new()
    };

    let sys = if extra_ctx.is_empty() {
        ai.system_prompt.clone()
    } else {
        format!(
            "{}\n\nUse the following local offline context if relevant:\n{}",
            ai.system_prompt, extra_ctx
        )
    };

    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(90))
        .build();
    let base = ai.base_url.trim_end_matches('/');

    match ai.provider {
        AiProvider::Ollama => {
            let mut msgs = vec![json!({"role": "system", "content": sys})];
            for m in history.iter().rev().take(8).rev() {
                msgs.push(json!({"role": m.role, "content": m.content}));
            }
            msgs.push(json!({"role": "user", "content": user_prompt}));

            let v: Value = agent
                .post(&format!("{}/api/chat", base))
                .send_json(json!({
                    "model": ai.model,
                    "messages": msgs,
                    "stream": false
                }))
                .map_err(|e| format!("Ollama error: {}", e))?
                .into_json()
                .map_err(|e| format!("Ollama JSON error: {}", e))?;

            v["message"]["content"]
                .as_str()
                .map(|s| s.trim().to_string())
                .ok_or_else(|| format!("Unexpected Ollama response: {}", v))
        }
        AiProvider::LocalOpenAi | AiProvider::OpenAi | AiProvider::Custom => {
            let url = if base.ends_with("/v1") {
                format!("{}/chat/completions", base)
            } else {
                format!("{}/v1/chat/completions", base)
            };
            let mut msgs = vec![json!({"role": "system", "content": sys})];
            for m in history.iter().rev().take(8).rev() {
                msgs.push(json!({"role": m.role, "content": m.content}));
            }
            msgs.push(json!({"role": "user", "content": user_prompt}));

            let mut req = agent.post(&url);
            if !ai.api_key.trim().is_empty() {
                req = req.set("Authorization", &format!("Bearer {}", ai.api_key.trim()));
            }
            let v: Value = req
                .send_json(json!({
                    "model": ai.model,
                    "messages": msgs
                }))
                .map_err(|e| format!("API request failed: {}", e))?
                .into_json()
                .map_err(|e| format!("API JSON parse error: {}", e))?;

            v["choices"][0]["message"]["content"]
                .as_str()
                .map(|s| s.trim().to_string())
                .ok_or_else(|| format!("Unexpected API response: {}", v))
        }
        AiProvider::Gemini => {
            let url = format!(
                "{}/models/{}:generateContent?key={}",
                base,
                ai.model.trim(),
                ai.api_key.trim()
            );
            let mut contents = Vec::new();
            for m in history.iter().rev().take(8).rev() {
                let role = if m.role == "assistant" { "model" } else { "user" };
                contents.push(json!({"role": role, "parts": [{"text": m.content}]}));
            }
            contents.push(json!({"role": "user", "parts": [{"text": user_prompt}]}));

            let v: Value = agent
                .post(&url)
                .send_json(json!({
                    "systemInstruction": {"parts": [{"text": sys}]},
                    "contents": contents
                }))
                .map_err(|e| format!("Gemini API error: {}", e))?
                .into_json()
                .map_err(|e| format!("Gemini JSON error: {}", e))?;

            v["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .map(|s| s.trim().to_string())
                .ok_or_else(|| format!("Unexpected Gemini response: {}", v))
        }
        AiProvider::Anthropic => {
            let mut msgs = Vec::new();
            for m in history.iter().rev().take(8).rev() {
                msgs.push(json!({"role": m.role, "content": m.content}));
            }
            msgs.push(json!({"role": "user", "content": user_prompt}));

            let v: Value = agent
                .post(&format!("{}/messages", base))
                .set("x-api-key", ai.api_key.trim())
                .set("anthropic-version", "2023-06-01")
                .send_json(json!({
                    "model": ai.model,
                    "max_tokens": 1024,
                    "system": sys,
                    "messages": msgs
                }))
                .map_err(|e| format!("Anthropic API error: {}", e))?
                .into_json()
                .map_err(|e| format!("Anthropic JSON error: {}", e))?;

            v["content"][0]["text"]
                .as_str()
                .map(|s| s.trim().to_string())
                .ok_or_else(|| format!("Unexpected Anthropic response: {}", v))
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub fn list_local_models(_cfg: &AiConfig) -> Result<Vec<String>, String> {
    Ok(vec![
        "qwen2.5:0.5b (demo)".to_string(),
        "llama3.2:3b (demo)".to_string(),
    ])
}

#[cfg(target_arch = "wasm32")]
pub fn ask_ai_async(
    app_cfg: AppConfig,
    _history: Vec<ChatMessage>,
    user_prompt: String,
) -> Receiver<AiReply> {
    let (tx, rx) = mpsc::channel();
    let msg = format!(
        "[Browser Preview · Simulated {}]\n\nIn the native Linux/macOS binary, your prompt (\"{}\") runs against local Ollama (`{}`), local llama.cpp/LM Studio, or your own OpenAI/Gemini/Claude API key with optional Offline Wiki & Research grounding.",
        app_cfg.ai.provider.label(),
        user_prompt.trim(),
        app_cfg.ai.base_url
    );
    let _ = tx.send(AiReply::Success(msg));
    rx
}
