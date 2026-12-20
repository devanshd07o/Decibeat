//! Only model identifiers can come from the local registry or discovery responses.
//! Provider endpoints and credential destinations are fixed here.
use crate::{
    providers::{network_error, provider_error},
    settings, vault,
};
use reqwest::{multipart, Client, RequestBuilder};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Gemini,
    Groq,
    OpenAI,
    Xai,
    Anthropic,
    OpenRouter,
    Cerebras,
    Mistral,
}

use Provider::*;
pub const ALL: [Provider; 8] = [
    Gemini, Groq, OpenAI, Xai, Anthropic, OpenRouter, Cerebras, Mistral,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Writer {
    pub provider: Provider,
    pub model: String,
    #[serde(default)]
    pub use_provider_audio: bool,
}

impl Provider {
    pub fn credentials(self) -> (&'static str, &'static str) {
        match self {
            Gemini => ("Decibeat/GeminiApiKeys", "GEMINI_API_KEY"),
            Groq => ("Decibeat/GroqApiKeys", "GROQ_API_KEY"),
            OpenAI => ("Decibeat/OpenAIApiKeys", "OPENAI_API_KEY"),
            Xai => ("Decibeat/XaiApiKeys", "XAI_API_KEY"),
            Anthropic => ("Decibeat/AnthropicApiKeys", "ANTHROPIC_API_KEY"),
            OpenRouter => ("Decibeat/OpenRouterApiKeys", "OPENROUTER_API_KEY"),
            Cerebras => ("Decibeat/CerebrasApiKeys", "CEREBRAS_API_KEY"),
            Mistral => ("Decibeat/MistralApiKeys", "MISTRAL_API_KEY"),
        }
    }
    fn base(self) -> &'static str {
        match self {
            Gemini => "https://generativelanguage.googleapis.com/v1beta",
            Groq => "https://api.groq.com/openai/v1",
            OpenAI => "https://api.openai.com/v1",
            Xai => "https://api.grok.com/v1",
            Anthropic => "https://api.anthropic.com/v1",
            OpenRouter => "https://openrouter.ai/api/v1",
            Cerebras => "https://api.cerebras.ai/v1",
            Mistral => "https://api.mistral.ai/v1",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Gemini => "Gemini",
            Groq => "Groq",
            OpenAI => "OpenAI",
            Xai => "Grok",
            Anthropic => "Claude",
            OpenRouter => "OpenRouter",
            Cerebras => "Cerebras",
            Mistral => "Mistral",
        }
    }
    pub fn keys(self) -> Result<Vec<String>, String> {
        let (target, env) = self.credentials();
        let (keys, _) = vault::load_keys_with_source(target, env)?;
        if keys.is_empty() {
            return Err(format!("Add a {} key in Preferences.", self.name()));
        }
        Ok(keys)
    }
    fn auth(self, request: RequestBuilder, key: &str) -> RequestBuilder {
        match self {
            Gemini => request.header("x-goog-api-key", key),
            Anthropic => request
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01"),
            _ => request.bearer_auth(key),
        }
    }
    fn compatible(self, id: &str) -> bool {
        if id.is_empty()
            || id.len() > 160
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_./:".contains(&c))
            || id.contains("..")
            || (self == Gemini && id.contains(['/', ':']))
        {
            return false;
        }
        let id = id.to_ascii_lowercase();
        if [
            "embed",
            "moderation",
            "safeguard",
            "whisper",
            "transcribe",
            "image",
            "tts",
            "audio",
            "realtime",
            "video",
            "rerank",
            "guard-",
            "-vision-only",
            "gemini-4-argon",
            "gemini-1.",
            "gemini-2.",
            "gpt-4o",
            "claude-3-",
            "-live-",
            "robotics",
            "computer-use",
            "-stt",
            "-ocr",
            "-search",
            "-instruct-legacy",
        ]
        .iter()
        .any(|s| id.contains(s))
        {
            return false;
        }
        match self {
            Gemini => id.starts_with("gemini-"),
            Xai => id.starts_with("grok-"),
            OpenAI => {
                id.starts_with("gpt-")
                    || id.starts_with("chatgpt-")
                    || id.starts_with("o3")
                    || id.starts_with("o4")
            }
            Anthropic => id.starts_with("claude-"),
            _ => true,
        }
    }
    async fn send(self, req: RequestBuilder, key: &str) -> Result<Value, String> {
        let res = self
            .auth(req, key)
            .send()
            .await
            .map_err(|e| network_error(self.name(), &e))?;
        if !res.status().is_success() {
            return Err(provider_error(self.name(), res.status().as_u16()));
        }
        res.json()
            .await
            .map_err(|_| format!("Couldn't read the reply from {}.", self.name()))
    }
}

pub type Catalog = BTreeMap<Provider, Vec<String>>;

pub fn catalog() -> Catalog {
    // The packaged snapshot contains only IDs, so a standalone build also works offline.
    let mut models: Catalog =
        serde_json::from_str(include_str!("model_defaults.json")).unwrap_or_default();
    let gemini_list = models.entry(Gemini).or_default();
    for id in settings::ALLOWED_GEMINI_MODELS {
        if !gemini_list.iter().any(|s| s == id) {
            gemini_list.push((*id).to_string());
        }
    }
    let registry = dirs::home_dir()
        .and_then(|dir| std::fs::read_to_string(dir.join(".gemini/ai_models_registry.json")).ok())
        .and_then(|text| serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok());
    if let Some(items) = registry.as_ref().and_then(|r| r["providers"].as_array()) {
        for item in items {
            if let Ok(provider) = serde_json::from_value::<Provider>(item["id"].clone()) {
                let list = models.entry(provider).or_default();
                for model in item["models"].as_array().into_iter().flatten() {
                    if let Some(id) = model["id"].as_str().filter(|id| provider.compatible(id)) {
                        if !list.iter().any(|s| s == id) {
                            list.push(id.to_string());
                        }
                    }
                }
            }
        }
    }
    models
}

fn model_ids(provider: Provider, page: &Value) -> Vec<String> {
    let entries = if provider == Gemini {
        &page["models"]
    } else {
        &page["data"]
    };
    entries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            if entry["active"] == false || entry["capabilities"]["completion_chat"] == false {
                return None;
            }
            if provider == Gemini
                && !entry["supportedGenerationMethods"]
                    .as_array()?
                    .iter()
                    .any(|m| m == "generateContent")
            {
                return None;
            }
            if provider == OpenRouter
                && ["input_modalities", "output_modalities"].iter().any(|k| {
                    entry["architecture"][*k]
                        .as_array()
                        .is_some_and(|v| !v.iter().any(|m| m == "text"))
                })
            {
                return None;
            }
            let id = if provider == Gemini {
                entry["name"].as_str()?.strip_prefix("models/")?
            } else {
                entry["id"].as_str()?
            };
            provider.compatible(id).then(|| id.to_string())
        })
        .collect()
}

#[tauri::command]
pub async fn refresh_models(
    state: tauri::State<'_, crate::controller::AppState>,
    provider: Provider,
) -> Result<Vec<String>, String> {
    list_models(&state.http_client, provider).await
}

async fn list_models(client: &Client, provider: Provider) -> Result<Vec<String>, String> {
    let mut last = String::new();
    for key in provider.keys()? {
        match discover(client, provider, &key).await {
            Ok(ids) => return Ok(ids),
            Err(err) => last = err,
        }
    }
    Err(last)
}

async fn discover(client: &Client, provider: Provider, key: &str) -> Result<Vec<String>, String> {
    let mut ids = Vec::new();
    let mut cursor = String::new();
    for _ in 0..20 {
        let mut url = reqwest::Url::parse(&format!("{}/models", provider.base()))
            .map_err(|_| "Invalid provider configuration.")?;
        if provider == Gemini {
            url.query_pairs_mut().append_pair("pageSize", "1000");
        }
        if provider == Anthropic {
            url.query_pairs_mut().append_pair("limit", "100");
        }
        if !cursor.is_empty() {
            url.query_pairs_mut().append_pair(
                if provider == Gemini {
                    "pageToken"
                } else {
                    "after_id"
                },
                &cursor,
            );
        }
        let page = provider.send(client.get(url), key).await?;
        ids.extend(model_ids(provider, &page));
        let next = match provider {
            Gemini => page["nextPageToken"].as_str(),
            Anthropic if page["has_more"] == true => page["last_id"].as_str(),
            _ => None,
        };
        match next {
            Some(value) if !value.is_empty() && value != cursor => cursor = value.to_owned(),
            _ => break,
        }
    }
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        return Err("No compatible writing models found for this key.".into());
    }
    Ok(ids)
}
impl Writer {
    pub fn validate(&self) -> Result<(), String> {
        if !self.provider.compatible(&self.model)
            || (self.use_provider_audio && !matches!(self.provider, OpenAI | Xai))
        {
            return Err("Choose a compatible model in Preferences.".into());
        }
        Ok(())
    }
    fn request(&self, system: &str, input: &str) -> (String, Value) {
        let model = &self.model;
        match self.provider {
            OpenAI => (
                "responses".into(),
                json!({"model":model,"store":false,"instructions":system,"input":input}),
            ),
            Xai => (
                "responses".into(),
                json!({"model":model,"store":false,"input":[{"role":"system","content":system},{"role":"user","content":input}]}),
            ),
            Anthropic => (
                "messages".into(),
                json!({"model":model,"max_tokens":8192,"system":system,"messages":[{"role":"user","content":input}]}),
            ),
            Gemini => (
                format!("models/{model}:generateContent"),
                json!({"system_instruction":{"parts":[{"text":system}]},"contents":[{"role":"user","parts":[{"text":input}]}]}),
            ),
            _ => (
                "chat/completions".into(),
                json!({"model":model,"messages":[{"role":"system","content":system},{"role":"user","content":input}]}),
            ),
        }
    }

    pub async fn write(
        &self,
        client: &Client,
        system: &str,
        input: &str,
    ) -> Result<String, String> {
        self.validate()?;
        let p = self.provider;
        let (path, body) = self.request(system, input);
        let mut last = String::new();
        for key in p.keys()? {
            let req = client.post(format!("{}/{path}", p.base())).json(&body);
            match p
                .send(req, &key)
                .await
                .and_then(|data| visible_text(p, &data))
            {
                Ok(text) => return Ok(text),
                Err(err) => last = err,
            }
        }
        Err(last)
    }

    pub async fn transcribe(&self, client: &Client, wav: &[u8]) -> Result<String, String> {
        self.validate()?;
        if !self.use_provider_audio {
            return Err("Recording access is off for this service.".into());
        }
        let p = self.provider;
        let mut last = String::new();
        for key in p.keys()? {
            let mut form = multipart::Form::new();
            let endpoint = match p {
                OpenAI => {
                    if wav.len() > 25_000_000 {
                        return Err("Use a shorter recording for OpenAI.".into());
                    }
                    form = form.text("model", "gpt-transcribe");
                    "audio/transcriptions"
                }
                Xai => {
                    form = form.text("filler_words", "true");
                    "stt"
                }
                _ => return Err("Choose a speech service in Preferences.".into()),
            };
            let file = multipart::Part::bytes(wav.to_vec())
                .file_name("dictation.wav")
                .mime_str("audio/wav")
                .map_err(|_| "Couldn't prepare the recording.")?;
            let req = client
                .post(format!("{}/{endpoint}", p.base()))
                .multipart(form.part("file", file));
            match p.send(req, &key).await {
                Ok(res) => {
                    return res["text"]
                        .as_str()
                        .map(|s| s.trim().to_string())
                        .ok_or_else(|| "The service didn't return a transcript.".into())
                }
                Err(err) => last = err,
            }
        }
        Err(last)
    }
}

fn visible_text(provider: Provider, data: &Value) -> Result<String, String> {
    let content = match provider {
        OpenAI | Xai if data["status"] == "completed" => data["output"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|item| item["type"] == "message")
            .flat_map(|msg| msg["content"].as_array().into_iter().flatten())
            .filter(|part| part["type"] == "output_text")
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        Anthropic if data["stop_reason"] == "end_turn" => data["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|block| block["type"] == "text")
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        Gemini if data["candidates"][0]["finishReason"] == "STOP" => data["candidates"][0]
            ["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|part| part["thought"] != true)
            .filter_map(|part| part["text"].as_str())
            .collect::<String>(),
        _ if data["choices"][0]["finish_reason"] == "stop" => data["choices"][0]["message"]
            ["content"]
            .as_str()
            .unwrap_or_default()
            .into(),
        _ => String::new(),
    };
    if content.trim().is_empty() {
        return Err(format!(
            "{} didn't finish its reply. Try another model.",
            provider.name()
        ));
    }
    Ok(content.trim().to_string())
}

#[tauri::command]
pub async fn test_writer(
    state: tauri::State<'_, crate::controller::AppState>,
    writer: Writer,
) -> Result<(), String> {
    writer
        .write(
            &state.http_client,
            "Reply with just the word OK.",
            "Connection test",
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    #[ignore = "uses configured Gemini and Groq keys for live discovery and one short test per service"]
    async fn live_model_connections() {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(25))
            .build()
            .unwrap();
        for (provider, model) in [
            (Gemini, "gemini-3.5-flash-lite"),
            (Groq, "openai/gpt-oss-20b"),
        ] {
            let ids = list_models(&client, provider).await.unwrap();
            println!("{} returned {} writing models", provider.name(), ids.len());
            assert!(ids.iter().any(|id| id == model));
            let writer = Writer {
                provider,
                model: model.into(),
                use_provider_audio: false,
            };
            writer
                .write(&client, "Reply with just the word OK.", "Connection test")
                .await
                .unwrap();
        }
    }

    #[test]
    fn providers_have_usable_defaults_and_distinct_vaults() {
        let defaults: Catalog = serde_json::from_str(include_str!("model_defaults.json")).unwrap();
        let mut targets = std::collections::HashSet::new();
        for p in ALL {
            assert!(targets.insert(p.credentials().0));
            assert!(!defaults[&p].is_empty());
            assert!(defaults[&p].iter().all(|id| p.compatible(id)));
        }
    }
    #[test]
    fn discovery_filters_invalid_models_and_unsafe_paths() {
        let list = json!({"models":[
           {"name":"models/gemini-3.5-flash-lite","supportedGenerationMethods":["generateContent"]},
           {"name":"models/gemini-3.8-flash-tts","supportedGenerationMethods":["generateContent"]},
           {"name":"models/gemini-test","supportedGenerationMethods":["embedContent"]}
        ]});
        assert_eq!(model_ids(Gemini, &list), vec!["gemini-3.5-flash-lite"]);
        assert!(!Gemini.compatible("gemini-../bad"));
        assert!(!OpenAI.compatible("gpt-foo?key"));
        assert!(!Groq.compatible("whisper-large-v3"));
    }
    #[test]
    fn extracts_only_completed_visible_text() {
        for p in ALL {
            let response = match p {
                OpenAI | Xai => {
                    json!({"status":"completed","output":[{"type":"reasoning"},{"type":"message","content":[{"type":"output_text","text":"ok"}]}]})
                }
                Gemini => {
                    json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"thought":true,"text":"internal"},{"text":"ok"}]}}]})
                }
                Anthropic => {
                    json!({"stop_reason":"end_turn","content":[{"type":"text","text":"ok"}]})
                }
                _ => json!({"choices":[{"finish_reason":"stop","message":{"content":"ok"}}]}),
            };
            assert_eq!(visible_text(p, &response).unwrap(), "ok");
            assert!(visible_text(p, &json!({})).is_err());
        }
    }
}
