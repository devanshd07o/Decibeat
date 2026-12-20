//! Speech recognition and text cleanup using Gemini and Groq.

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
        .redirect(reqwest::redirect::Policy::none())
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

// Avoid displaying or logging request URLs, provider response bodies or key fragments.
pub(crate) fn provider_error(name: &str, code: u16) -> String {
    match code {
        401 | 403 => format!("{name} denied access. Check your key and model permissions."),
        404 => format!("This {name} model is unavailable. Choose another in Preferences."),
        413 => format!("This recording is too long for {name}. Try a shorter one."),
        429 => format!("You've reached a {name} usage limit. Wait a bit and try again."),
        500..=599 => format!("{name} is temporarily unavailable. Try again in a moment."),
        _ => format!("{name} couldn't process the request. Check your key or try another model."),
    }
}

pub(crate) fn network_error(name: &str, error: &reqwest::Error) -> String {
    if error.is_timeout() {
        format!("{name} took too long. Try again or choose another model.")
    } else {
        format!("Couldn't reach {name}. Check your internet connection and try again.")
    }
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
    for api_key in groq_keys {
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
                last_err = network_error("Groq", &err);
                continue;
            }
        };

        if resp.status().is_success() {
            let parsed: GroqTranscribeResponse = resp
                .json()
                .await
                .map_err(|_| "Couldn't read the reply from Groq. Please try again.".to_string())?;
            return Ok(parsed.text.unwrap_or_default().trim().to_string());
        }
        let code = resp.status().as_u16();
        last_err = provider_error("Groq", code);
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

        for api_key in groq_keys {
            let resp = match client
                .post(GROQ_CHAT_URL)
                .bearer_auth(api_key)
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    last_err = network_error("Groq", &err);
                    continue;
                }
            };

            if resp.status().is_success() {
                let parsed: GroqChatResponse = resp.json().await.map_err(|_| {
                    "Couldn't read the reply from Groq. Please try again.".to_string()
                })?;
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
                last_err = "Groq didn't return any text. Try again.".to_string();
                continue;
            }
            let code = resp.status().as_u16();
            last_err = provider_error("Groq", code);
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
        let gen_cfg = json!({ "temperature": 0.0 });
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
        for api_key in gemini_keys {
            let resp = match client
                .post(&url)
                .header("x-goog-api-key", api_key)
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    last_err = network_error("Gemini", &err);
                    continue;
                }
            };
            if resp.status().is_success() {
                let parsed: GeminiResponse = resp.json().await.map_err(|_| {
                    "Couldn't read the reply from Gemini. Please try again.".to_string()
                })?;
                let text = extract_gemini_text(parsed);
                return Ok((text, model.clone()));
            }
            let code = resp.status().as_u16();
            last_err = provider_error("Gemini", code);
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
        let gen_cfg = json!({
            "temperature": 0.05,
            "responseMimeType": "application/json"
        });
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
        for api_key in gemini_keys {
            let resp = match client
                .post(&url)
                .header("x-goog-api-key", api_key)
                .json(&body)
                .send()
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    last_err = network_error("Gemini", &err);
                    continue;
                }
            };
            if resp.status().is_success() {
                let parsed: GeminiResponse = resp.json().await.map_err(|_| {
                    "Couldn't read the reply from Gemini. Please try again.".to_string()
                })?;
                let text = extract_gemini_text(parsed);
                let (raw, refined) = parse_refinement_json(&text);
                return Ok((raw, refined, model.clone()));
            }
            let code = resp.status().as_u16();
            last_err = provider_error("Gemini", code);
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
    writer: Option<&crate::models::Writer>,
    language_mode: &LanguageMode,
    dictionary: &[String],
    style_instruction: Option<&str>,
) -> Result<TranscriptionResult, String> {
    if wav_bytes.len() <= 44 {
        return Err("Recording is empty — please speak before stopping.".to_string());
    }

    let use_groq = groq_enabled && !groq_keys.is_empty();
    let has_groq_stt = use_groq && !groq_stt_model.trim().is_empty();

    if !has_groq_stt && gemini_keys.is_empty() && !writer.is_some_and(|w| w.use_provider_audio) {
        return Err("Connect Gemini or choose a Groq speech model in Preferences.".to_string());
    }

    let started = Instant::now();

    if let Some(writer) = writer {
        writer.validate()?;
        let (raw, speech) = if writer.use_provider_audio {
            (
                writer.transcribe(client, wav_bytes).await?,
                writer.provider.name().to_string(),
            )
        } else if has_groq_stt {
            (
                groq_transcribe_audio(client, wav_bytes, groq_keys, groq_stt_model).await?,
                groq_stt_model.to_string(),
            )
        } else {
            gemini_raw_transcribe(
                client,
                wav_bytes,
                gemini_keys,
                gemini_primary,
                gemini_fallback,
            )
            .await?
        };
        let refined = if raw.is_empty() {
            String::new()
        } else {
            let prompt = build_groq_refine_prompt(language_mode, dictionary, style_instruction);
            writer.write(client, &prompt, &raw).await?
        };
        return Ok(TranscriptionResult {
            raw_text: raw,
            refined_text: strip_redundant_list_markers(&refined),
            model_used: format!("{speech} + {} ({})", writer.model, writer.provider.name()),
            latency_ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
        });
    }

    // Preserve the actual Groq error when no Gemini backup is configured.
    if has_groq_stt {
        let direct = async {
            let raw = groq_transcribe_audio(client, wav_bytes, groq_keys, groq_stt_model).await?;
            let (refined, model_used) = if raw.is_empty() {
                (String::new(), groq_stt_model.to_string())
            } else {
                let (text, model) = groq_refine_text(
                    client,
                    &raw,
                    groq_keys,
                    groq_primary,
                    groq_fallback,
                    language_mode,
                    dictionary,
                    style_instruction,
                )
                .await?;
                (
                    strip_redundant_list_markers(&text),
                    format!("{groq_stt_model} + {model}"),
                )
            };
            Ok(TranscriptionResult {
                raw_text: raw,
                refined_text: refined,
                model_used,
                latency_ms: started.elapsed().as_millis().try_into().unwrap_or(u64::MAX),
            })
        }
        .await;
        if direct.is_ok() || gemini_keys.is_empty() {
            return direct;
        }
    }

    // Gemini transcription followed by Groq cleanup.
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

fn test_reply_ok(provider: &str, body: &serde_json::Value) -> bool {
    if provider == "groq" {
        let choice = &body["choices"][0];
        choice["finish_reason"] == "stop"
            && choice["message"]["content"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty())
    } else {
        let candidate = &body["candidates"][0];
        candidate["finishReason"] == "STOP"
            && candidate["content"]["parts"]
                .as_array()
                .is_some_and(|parts| {
                    parts.iter().any(|p| {
                        p["thought"] != true
                            && p["text"].as_str().is_some_and(|s| !s.trim().is_empty())
                    })
                })
    }
}

pub async fn test_connection(
    client: &reqwest::Client,
    api_keys: &[String],
    source: &str,
    model: &str,
    provider: &str,
) -> ConnectionTestResult {
    let started = Instant::now();
    let name = if provider == "groq" { "Groq" } else { "Gemini" };
    let mut result = ConnectionTestResult {
        ok: false,
        provider: provider.to_string(),
        model: model.to_string(),
        latency_ms: 0,
        source: source.to_string(),
        message: format!("Add a {name} key first."),
    };

    for key in api_keys {
        let request = if provider == "groq" {
            client.post(GROQ_CHAT_URL).bearer_auth(key).json(&json!({
                "model": model,
                "temperature": 0.0,
                // Reasoning and visible text share the completion budget.
                "max_tokens": 128,
                "messages": [{ "role": "user", "content": "Reply with ok" }]
            }))
        } else {
            client
                .post(format!("{GEMINI_API_BASE}/{model}:generateContent"))
                .header("x-goog-api-key", key)
                .json(&json!({
                    "contents": [{ "parts": [{ "text": "Reply with ok" }] }],
                    "generationConfig": { "temperature": 0.1 }
                }))
        };
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) => {
                result.message = network_error(name, &error);
                break;
            }
        };
        let code = response.status().as_u16();
        if !response.status().is_success() {
            result.message = provider_error(name, code);
            if matches!(code, 400 | 401 | 403 | 429) {
                continue;
            }
            break;
        }
        if response
            .json::<serde_json::Value>()
            .await
            .is_ok_and(|body| test_reply_ok(provider, &body))
        {
            result.ok = true;
            result.message = format!("{name} is working.");
        } else {
            result.message =
                format!("{name} didn't finish its reply. Try again or choose another model.");
        }
        break;
    }
    result.latency_ms = started.elapsed().as_millis().try_into().unwrap_or(u64::MAX);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_requires_a_completed_visible_reply() {
        let truncated = json!({"choices":[{"finish_reason":"length","message":{"content":""}}]});
        assert!(!test_reply_ok("groq", &truncated));
        assert!(!test_reply_ok("gemini", &json!({"candidates":[]})));
        assert!(test_reply_ok(
            "groq",
            &json!({"choices":[{"finish_reason":"stop","message":{"content":"ok"}}]})
        ));
        assert!(test_reply_ok(
            "gemini",
            &json!({"candidates":[{"finishReason":"STOP","content":{"parts":[{"text":"ok"}]}}]})
        ));
    }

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
