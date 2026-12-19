//! Cloud STT + Ultra-Fast Refinement pipeline.
//! Supports:
//!   - Optional 2-stage ultra-fast pipeline when Groq key is configured:
//!     Stage 1: Direct audio STT (user-configured Groq STT model if set, else Gemini verbatim STT)
//!     Stage 2: Groq Cloud LPU refinement (openai/gpt-oss-20b ~1000 t/s, fallback openai/gpt-oss-120b)
//!   - Automatic single-call Gemini STT + Refinement fallback (gemini-3.5-flash-lite -> gemini-3.1-flash-lite)
//!
//! Model IDs strictly match C:\Users\devan\.gemini\ai_models_registry.json (plus live-verified Flash-Lite speed defaults).

use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use reqwest::multipart;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::settings::LanguageMode;

const GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com/v1beta/models";
const GROQ_CHAT_URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const GROQ_TRANSCRIBE_URL: &str = "https://api.groq.com/openai/v1/audio/transcriptions";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptionResult {
    pub raw_text: String,
    pub refined_text: String,
    pub model_used: String,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub provider: String,
    pub model: String,
    pub latency_ms: u64,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Deserialize)]
struct GeminiResponse {
    candidates: Option<Vec<GeminiCandidate>>,
}

#[derive(Debug, Deserialize)]
struct GeminiCandidate {
    content: Option<GeminiContent>,
}

#[derive(Debug, Deserialize)]
struct GeminiContent {
    parts: Option<Vec<GeminiPart>>,
}

#[derive(Debug, Deserialize)]
struct GeminiPart {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GroqChatResponse {
    choices: Option<Vec<GroqChoice>>,
}

#[derive(Debug, Deserialize)]
struct GroqChoice {
    message: Option<GroqMessage>,
}

#[derive(Debug, Deserialize)]
struct GroqMessage {
    content: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GroqTranscribeResponse {
    text: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RefinementPayload {
    raw: Option<String>,
    refined: Option<String>,
}

pub fn build_shared_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(24))
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_keepalive(Duration::from_secs(45))
        .build()
        .unwrap_or_else(|err| {
            eprintln!("[decibeat] Falling back to default HTTP client: {err}");
            reqwest::Client::new()
        })
}

fn build_refinement_rules(
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> String {
    let dict_clause = if dictionary.is_empty() {
        String::new()
    } else {
        format!(
            "\nPersonal dictionary (preserve exact spelling when heard): {}.",
            dictionary.join(", ")
        )
    };
    let style_clause = match style_instruction {
        Some(s) if !s.trim().is_empty() => format!("\nActive app tone/style: {s}"),
        _ => String::new(),
    };

    format!(
        "Language rule: {}
Strict refinement rules (preserve exact intent — minor cleanup only):
- NEVER change the speaker's core meaning, facts, tone, or opinions.
- NEVER answer questions spoken by the user and NEVER invent new details.
- Remove mic-check repetitions and accidental stutters (e.g., \"Hello, hello, hello\", \"um\", \"uh\", \"ah\").
- Remove mid-sentence meta-cancellations and the aborted phrase (e.g., \"sorry, just cut it\", \"scratch that\", \"ye hata do\", \"ignore that\").
- Apply natural self-corrections and backtracking (keep only the final corrected phrase).
- When formatting numbered or bulleted lists, STRIP redundant spoken ordinal/list cues right after the number/bullet:
  * BAD: \"1. Pehla point ki GitHub push hua?\" -> GOOD: \"1. Kya GitHub push hua?\"
  * BAD: \"2. Dusra point kya sahi chal raha?\" -> GOOD: \"2. Kya sahi chal raha?\"
  * BAD: \"3. Teesra point improvements\" -> GOOD: \"3. Improvements\"
  * BAD: \"4. Chautha point mobile\" -> GOOD: \"4. Mobile\"
  * BAD: \"5. And paanchma point responsive?\" -> GOOD: \"5. Kya iska UI responsive hai?\"
  * Strip \"first point\", \"second point\", \"third point\", \"number one\", \"bullet point\", \"pehla point\", \"dusra point\", \"teesra point\", \"chautha point\", \"paanchwa point\", \"paanchma point\" when converted into list items.
- Add clean punctuation, capitalization, paragraphs, and preserve technical names, code terms, and URLs.
- If input is pure silence or filler with zero content, return empty text.{}{}",
        language_mode.as_instruction(),
        dict_clause,
        style_clause
    )
}

fn build_gemini_combined_prompt(
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> String {
    format!(
        "You are Decibeat's precision voice dictation refinement engine.
Transcribe the user's audio and output polished ready-to-paste text.
{}
Respond ONLY with valid JSON: {{\"raw\":\"verbatim transcription\",\"refined\":\"polished text\"}}.",
        build_refinement_rules(language_mode, dictionary, style_instruction)
    )
}

fn build_groq_refine_prompt(
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> String {
    format!(
        "You are Decibeat's precision dictation editor.
Clean up the raw speech transcript below according to these rules:
{}
Respond ONLY with the final polished text. No preamble, no quotes, no explanation.",
        build_refinement_rules(language_mode, dictionary, style_instruction)
    )
}

/// Deterministic safety net removing redundant spoken Hindi/English ordinal prefixes
/// immediately after numbered list markers (e.g., "1. Pehla point ki ..." -> "1. ...").
pub fn strip_redundant_list_markers(text: &str) -> String {
    const PREFIXES: &[&str] = &[
        "and pehla point ki ",
        "and pehla point ",
        "pehla point ki ",
        "pahla point ki ",
        "pehla point ",
        "pahla point ",
        "and dusra point ki ",
        "and doosra point ki ",
        "and dusra point ",
        "and doosra point ",
        "dusra point ki ",
        "doosra point ki ",
        "dusra point ",
        "doosra point ",
        "and teesra point ki ",
        "and tisra point ki ",
        "and teesra point ",
        "teesra point ki ",
        "tisra point ki ",
        "teesra point ",
        "tisra point ",
        "and chautha point ki ",
        "and chautha point ",
        "chautha point ki ",
        "chautha point ",
        "and paanchma point ki ",
        "and paanchwa point ki ",
        "and panchwa point ki ",
        "and paanchma point ",
        "and paanchwa point ",
        "and panchwa point ",
        "paanchma point ki ",
        "paanchwa point ki ",
        "panchwa point ki ",
        "paanchma point ",
        "paanchwa point ",
        "panchwa point ",
        "first point ",
        "second point ",
        "third point ",
        "fourth point ",
        "fifth point ",
        "bullet point ",
    ];

    let mut out_lines = Vec::new();
    for line in text.lines() {
        let trimmed_start = line.trim_start();
        let indent = &line[..line.len() - trimmed_start.len()];
        let mut cleaned_line = line.to_string();

        if let Some(dot_idx) = trimmed_start.find(". ") {
            let num_part = &trimmed_start[..dot_idx];
            if !num_part.is_empty() && num_part.bytes().all(|b| b.is_ascii_digit()) {
                let rest = &trimmed_start[dot_idx + 2..];
                let lower = rest.to_ascii_lowercase();
                for p in PREFIXES {
                    if lower.starts_with(p) {
                        let remainder = rest[p.len()..].trim_start();
                        let capitalized = capitalize_first(remainder);
                        cleaned_line = format!("{indent}{num_part}. {capitalized}");
                        break;
                    }
                }
            }
        }
        out_lines.push(cleaned_line);
    }
    out_lines.join("\n")
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn parse_refinement_json(raw_output: &str) -> (String, String) {
    let trimmed = raw_output.trim();
    let candidate = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim_end_matches("```").trim())
        .unwrap_or(trimmed);

    if let Ok(parsed) = serde_json::from_str::<RefinementPayload>(candidate) {
        let refined = parsed.refined.unwrap_or_default().trim().to_string();
        let raw = parsed
            .raw
            .unwrap_or_else(|| refined.clone())
            .trim()
            .to_string();
        return (raw, refined);
    }
    let plain = candidate.to_string();
    (plain.clone(), plain)
}

fn model_supports_thinking_zero(model: &str) -> bool {
    model.contains("3.6-flash") || model.contains("3.8-flash")
}

fn build_order(primary: &str, fallback: &str) -> Vec<String> {
    let mut order = vec![primary.to_string()];
    if !fallback.trim().is_empty() && fallback != primary {
        order.push(fallback.to_string());
    }
    order
}

async fn groq_transcribe_audio(
    client: &reqwest::Client,
    wav_bytes: &[u8],
    groq_keys: &[String],
    stt_model: &str,
) -> Result<String, String> {
    let mut last_err = String::from("No Groq STT attempt made.");
    for (idx, api_key) in groq_keys.iter().enumerate() {
        let part = multipart::Part::bytes(wav_bytes.to_vec())
            .file_name("dictation.wav")
            .mime_str("audio/wav")
            .map_err(|err| format!("Multipart error: {err}"))?;
        let form = multipart::Form::new()
            .text("model", stt_model.to_string())
            .part("file", part);

        let resp = match client
            .post(GROQ_TRANSCRIBE_URL)
            .bearer_auth(api_key)
            .multipart(form)
            .send()
            .await
        {
            Ok(r) => r,
            Err(err) => {
                last_err = format!("Groq STT network error (key #{}): {err}", idx + 1);
                continue;
            }
        };

        if resp.status().is_success() {
            let parsed: GroqTranscribeResponse = resp
                .json()
                .await
                .map_err(|err| format!("Invalid Groq STT JSON: {err}"))?;
            return Ok(parsed.text.unwrap_or_default().trim().to_string());
        }
        let code = resp.status().as_u16();
        let snip: String = resp
            .text()
            .await
            .unwrap_or_default()
            .chars()
            .take(160)
            .collect();
        last_err = format!("Groq STT {stt_model} HTTP {code}: {snip}");
        if code == 400 {
            break;
        }
    }
    Err(last_err)
}

#[allow(clippy::too_many_arguments)]
async fn groq_refine_text(
    client: &reqwest::Client,
    raw_text: &str,
    groq_keys: &[String],
    primary_model: &str,
    fallback_model: &str,
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> Result<(String, String), String> {
    let system_prompt = build_groq_refine_prompt(language_mode, dictionary, style_instruction);
    let models = build_order(primary_model, fallback_model);
    let mut last_err = String::from("No Groq refinement attempt made.");

    for model in &models {
        let body = json!({
            "model": model,
            "temperature": 0.05,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": raw_text }
            ]
        });

        for (idx, api_key) in groq_keys.iter().enumerate() {
            let resp = match client
                .post(GROQ_CHAT_URL)
                .bearer_auth(api_key)
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    last_err = format!("Groq {model} network error (key #{}): {err}", idx + 1);
                    continue;
                }
            };

            if resp.status().is_success() {
                let parsed: GroqChatResponse = resp
                    .json()
                    .await
                    .map_err(|err| format!("Invalid Groq JSON ({model}): {err}"))?;
                let content = parsed
                    .choices
                    .and_then(|mut c| c.pop())
                    .and_then(|c| c.message)
                    .and_then(|m| m.content)
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                if !content.is_empty() {
                    return Ok((content, model.clone()));
                }
                last_err = format!("Groq {model} returned empty content.");
                continue;
            }
            let code = resp.status().as_u16();
            let snip: String = resp
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(160)
                .collect();
            last_err = format!("Groq {model} key #{} HTTP {code}: {snip}", idx + 1);
            if code == 400 {
                break;
            }
        }
    }
    Err(last_err)
}

async fn gemini_raw_transcribe(
    client: &reqwest::Client,
    wav_bytes: &[u8],
    gemini_keys: &[String],
    primary_model: &str,
    fallback_model: &str,
) -> Result<(String, String), String> {
    let audio_b64 = BASE64.encode(wav_bytes);
    let models = build_order(primary_model, fallback_model);
    let mut last_err = String::from("No Gemini STT attempt made.");

    for model in &models {
        let mut gen_cfg = json!({ "temperature": 0.0 });
        if model_supports_thinking_zero(model) {
            gen_cfg["thinkingConfig"] = json!({ "thinkingBudget": 0 });
        }
        let body = json!({
            "contents": [{
                "role": "user",
                "parts": [
                    { "inline_data": { "mime_type": "audio/wav", "data": audio_b64 } },
                    { "text": "Transcribe verbatim in the spoken language/script. Output only the raw transcript, nothing else." }
                ]
            }],
            "generationConfig": gen_cfg
        });

        let url = format!("{GEMINI_API_BASE}/{model}:generateContent");
        for (idx, api_key) in gemini_keys.iter().enumerate() {
            let resp = match client
                .post(&url)
                .header("x-goog-api-key", api_key)
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    last_err = format!("Gemini {model} network error (key #{}): {err}", idx + 1);
                    continue;
                }
            };
            if resp.status().is_success() {
                let parsed: GeminiResponse = resp
                    .json()
                    .await
                    .map_err(|err| format!("Invalid Gemini JSON ({model}): {err}"))?;
                let text = extract_gemini_text(parsed);
                return Ok((text, model.clone()));
            }
            let code = resp.status().as_u16();
            let snip: String = resp
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(160)
                .collect();
            last_err = format!("Gemini {model} key #{} HTTP {code}: {snip}", idx + 1);
            if code == 400 {
                break;
            }
        }
    }
    Err(last_err)
}

#[allow(clippy::too_many_arguments)]
async fn gemini_combined(
    client: &reqwest::Client,
    wav_bytes: &[u8],
    gemini_keys: &[String],
    primary_model: &str,
    fallback_model: &str,
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> Result<(String, String, String), String> {
    let audio_b64 = BASE64.encode(wav_bytes);
    let system_prompt = build_gemini_combined_prompt(language_mode, dictionary, style_instruction);
    let models = build_order(primary_model, fallback_model);
    let mut last_err = String::from("No Gemini attempt made.");

    for model in &models {
        let mut gen_cfg = json!({
            "temperature": 0.05,
            "responseMimeType": "application/json"
        });
        if model_supports_thinking_zero(model) {
            gen_cfg["thinkingConfig"] = json!({ "thinkingBudget": 0 });
        }
        let body = json!({
            "system_instruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{
                "role": "user",
                "parts": [
                    { "inline_data": { "mime_type": "audio/wav", "data": audio_b64 } },
                    { "text": "Transcribe and refine according to the system rules." }
                ]
            }],
            "generationConfig": gen_cfg
        });

        let url = format!("{GEMINI_API_BASE}/{model}:generateContent");
        for (idx, api_key) in gemini_keys.iter().enumerate() {
            let resp = match client
                .post(&url)
                .header("x-goog-api-key", api_key)
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    last_err = format!("Gemini {model} network error (key #{}): {err}", idx + 1);
                    continue;
                }
            };
            if resp.status().is_success() {
                let parsed: GeminiResponse = resp
                    .json()
                    .await
                    .map_err(|err| format!("Invalid Gemini JSON ({model}): {err}"))?;
                let text = extract_gemini_text(parsed);
                let (raw, refined) = parse_refinement_json(&text);
                return Ok((raw, refined, model.clone()));
            }
            let code = resp.status().as_u16();
            let snip: String = resp
                .text()
                .await
                .unwrap_or_default()
                .chars()
                .take(160)
                .collect();
            last_err = format!("Gemini {model} key #{} HTTP {code}: {snip}", idx + 1);
            if code == 400 {
                break;
            }
        }
    }
    Err(last_err)
}

fn extract_gemini_text(parsed: GeminiResponse) -> String {
    parsed
        .candidates
        .and_then(|mut c| c.pop())
        .and_then(|c| c.content)
        .and_then(|c| c.parts)
        .map(|parts| {
            parts
                .into_iter()
                .filter_map(|p| p.text)
                .collect::<Vec<_>>()
                .join("")
        })
        .unwrap_or_default()
        .trim()
        .to_string()
}

#[allow(clippy::too_many_arguments)]
pub async fn transcribe_and_refine(
    client: &reqwest::Client,
    wav_bytes: &[u8],
    gemini_keys: &[String],
    groq_keys: &[String],
    groq_enabled: bool,
    gemini_primary: &str,
    gemini_fallback: &str,
    groq_primary: &str,
    groq_fallback: &str,
    groq_stt_model: &str,
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> Result<TranscriptionResult, String> {
    if wav_bytes.len() <= 44 {
        return Err("Recording is empty — please speak before stopping.".to_string());
    }

    let use_groq = groq_enabled && !groq_keys.is_empty();
    let has_groq_stt = use_groq && !groq_stt_model.trim().is_empty();

    if !has_groq_stt && gemini_keys.is_empty() {
        return Err(
            "Add a Gemini API key (or Groq key + STT model) in Settings before recording."
                .to_string(),
        );
    }

    let started = Instant::now();

    // Fast Path A: Groq STT (if user configured STT model) + Groq LPU refinement
    if has_groq_stt {
        if let Ok(raw) = groq_transcribe_audio(client, wav_bytes, groq_keys, groq_stt_model).await {
            if raw.is_empty() {
                return Ok(TranscriptionResult {
                    raw_text: String::new(),
                    refined_text: String::new(),
                    model_used: groq_stt_model.to_string(),
                    latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                });
            }
            if let Ok((refined, refine_model)) = groq_refine_text(
                client,
                &raw,
                groq_keys,
                groq_primary,
                groq_fallback,
                language_mode,
                dictionary,
                style_instruction,
            )
            .await
            {
                return Ok(TranscriptionResult {
                    raw_text: raw,
                    refined_text: strip_redundant_list_markers(&refined),
                    model_used: format!("{groq_stt_model} + {refine_model}"),
                    latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                });
            }
        }
    }

    // Fast Path B: Gemini verbatim STT + Groq LPU ultra-fast refinement (1000 t/s)
    if use_groq && !gemini_keys.is_empty() {
        match gemini_raw_transcribe(
            client,
            wav_bytes,
            gemini_keys,
            gemini_primary,
            gemini_fallback,
        )
        .await
        {
            Ok((raw, stt_model)) => {
                if raw.is_empty() {
                    return Ok(TranscriptionResult {
                        raw_text: String::new(),
                        refined_text: String::new(),
                        model_used: stt_model,
                        latency_ms: u64::try_from(started.elapsed().as_millis())
                            .unwrap_or(u64::MAX),
                    });
                }
                match groq_refine_text(
                    client,
                    &raw,
                    groq_keys,
                    groq_primary,
                    groq_fallback,
                    language_mode,
                    dictionary,
                    style_instruction,
                )
                .await
                {
                    Ok((refined, refine_model)) => {
                        return Ok(TranscriptionResult {
                            raw_text: raw,
                            refined_text: strip_redundant_list_markers(&refined),
                            model_used: format!("{stt_model} + {refine_model}"),
                            latency_ms: u64::try_from(started.elapsed().as_millis())
                                .unwrap_or(u64::MAX),
                        });
                    }
                    Err(err) => {
                        eprintln!(
                            "[decibeat] Groq refinement failed, falling back to Gemini: {err}"
                        );
                    }
                }
            }
            Err(err) => {
                eprintln!("[decibeat] Gemini raw STT failed, falling back to combined: {err}");
            }
        }
    }

    // Fallback Path C: Single-call Gemini STT + Refinement
    let (raw, refined, model) = gemini_combined(
        client,
        wav_bytes,
        gemini_keys,
        gemini_primary,
        gemini_fallback,
        language_mode,
        dictionary,
        style_instruction,
    )
    .await?;

    Ok(TranscriptionResult {
        raw_text: raw,
        refined_text: strip_redundant_list_markers(&refined),
        model_used: model,
        latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    })
}

pub async fn test_gemini_connection(
    client: &reqwest::Client,
    api_keys: &[String],
    source: &str,
    model: &str,
) -> ConnectionTestResult {
    if api_keys.is_empty() {
        return ConnectionTestResult {
            ok: false,
            provider: "gemini".to_string(),
            model: model.to_string(),
            latency_ms: 0,
            source: source.to_string(),
            message: "No Gemini API key configured.".to_string(),
        };
    }

    let url = format!("{GEMINI_API_BASE}/{model}:generateContent");
    let mut gen_cfg = json!({ "temperature": 0.1 });
    if model_supports_thinking_zero(model) {
        gen_cfg["thinkingConfig"] = json!({ "thinkingBudget": 0 });
    }
    let body = json!({
        "contents": [{ "parts": [{ "text": "Reply with ok" }] }],
        "generationConfig": gen_cfg
    });

    let started = Instant::now();
    match client
        .post(&url)
        .header("x-goog-api-key", &api_keys[0])
        .json(&body)
        .send()
        .await
    {
        Ok(resp) => {
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            if resp.status().is_success() {
                ConnectionTestResult {
                    ok: true,
                    provider: "gemini".to_string(),
                    model: model.to_string(),
                    latency_ms,
                    source: source.to_string(),
                    message: format!("Connected in {latency_ms} ms ({source})."),
                }
            } else {
                let code = resp.status().as_u16();
                let snip: String = resp
                    .text()
                    .await
                    .unwrap_or_default()
                    .chars()
                    .take(120)
                    .collect();
                ConnectionTestResult {
                    ok: false,
                    provider: "gemini".to_string(),
                    model: model.to_string(),
                    latency_ms,
                    source: source.to_string(),
                    message: format!("HTTP {code}: {snip}"),
                }
            }
        }
        Err(err) => ConnectionTestResult {
            ok: false,
            provider: "gemini".to_string(),
            model: model.to_string(),
            latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            source: source.to_string(),
            message: format!("Request failed: {err}"),
        },
    }
}

pub async fn test_groq_connection(
    client: &reqwest::Client,
    api_keys: &[String],
    source: &str,
    model: &str,
) -> ConnectionTestResult {
    if api_keys.is_empty() {
        return ConnectionTestResult {
            ok: false,
            provider: "groq".to_string(),
            model: model.to_string(),
            latency_ms: 0,
            source: source.to_string(),
            message: "No Groq API key configured.".to_string(),
        };
    }

    let body = json!({
        "model": model,
        "temperature": 0.0,
        "max_tokens": 8,
        "messages": [{ "role": "user", "content": "Reply with ok" }]
    });

    let started = Instant::now();
    match client
        .post(GROQ_CHAT_URL)
        .bearer_auth(&api_keys[0])
        .json(&body)
        .send()
        .await
    {
        Ok(resp) => {
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            if resp.status().is_success() {
                ConnectionTestResult {
                    ok: true,
                    provider: "groq".to_string(),
                    model: model.to_string(),
                    latency_ms,
                    source: source.to_string(),
                    message: format!("Connected in {latency_ms} ms ({source})."),
                }
            } else {
                let code = resp.status().as_u16();
                let snip: String = resp
                    .text()
                    .await
                    .unwrap_or_default()
                    .chars()
                    .take(120)
                    .collect();
                ConnectionTestResult {
                    ok: false,
                    provider: "groq".to_string(),
                    model: model.to_string(),
                    latency_ms,
                    source: source.to_string(),
                    message: format!("HTTP {code}: {snip}"),
                }
            }
        }
        Err(err) => ConnectionTestResult {
            ok: false,
            provider: "groq".to_string(),
            model: model.to_string(),
            latency_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            source: source.to_string(),
            message: format!("Request failed: {err}"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_clean_json_and_code_fenced_json() {
        let (r, f) = parse_refinement_json(r#"{"raw":"um hello world","refined":"Hello world."}"#);
        assert_eq!(r, "um hello world");
        assert_eq!(f, "Hello world.");

        let (r2, f2) = parse_refinement_json("```json\n{\"raw\":\"hi\",\"refined\":\"Hi.\"}\n```");
        assert_eq!(r2, "hi");
        assert_eq!(f2, "Hi.");
    }

    #[test]
    fn strips_redundant_hinglish_list_cues() {
        let input = "1. Pehla point ki GitHub push hua?\n2. Dusra point sahi hai.\n5. And paanchma point responsive hai?\nPlain line untouched.";
        let cleaned = strip_redundant_list_markers(input);
        assert_eq!(
            cleaned,
            "1. GitHub push hua?\n2. Sahi hai.\n5. Responsive hai?\nPlain line untouched."
        );
    }

    #[test]
    fn falls_back_safely_on_plain_text() {
        let (r, f) = parse_refinement_json("Plain refined output.");
        assert_eq!(r, "Plain refined output.");
        assert_eq!(f, "Plain refined output.");
    }
}
