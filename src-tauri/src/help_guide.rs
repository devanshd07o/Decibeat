//! Bundled versioned help guide used by Ask Decibeat (Groq Q&A).
//! Sends only the typed question and relevant static guide snippets — never
//! transcripts, logs, clipboard, account profile details, or API keys.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

const HELP_GUIDE_JSON: &str = include_str!("../../src/lib/helpGuide.json");
const MAX_SNIPPETS: usize = 3;
pub const MAX_QUESTION_CHARS: usize = 500;

#[derive(Debug, Deserialize)]
struct HelpGuideFile {
    version: String,
    topics: Vec<HelpTopicEntry>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HelpTopicEntry {
    #[cfg_attr(not(test), allow(dead_code))]
    pub id: String,
    pub title: String,
    pub summary: String,
    pub keywords: Vec<String>,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HelpChatReply {
    pub answer: String,
    pub model_used: String,
    pub guide_version: String,
    pub cited_topics: Vec<String>,
}

fn guide() -> &'static HelpGuideFile {
    static GUIDE: OnceLock<HelpGuideFile> = OnceLock::new();
    GUIDE.get_or_init(|| {
        serde_json::from_str(HELP_GUIDE_JSON).expect("Bundled helpGuide.json must be valid JSON")
    })
}

pub fn version() -> &'static str {
    &guide().version
}

pub fn sanitize_question(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Type a question first.".to_string());
    }
    if trimmed.chars().count() > MAX_QUESTION_CHARS {
        return Err(format!(
            "Keep your question under {MAX_QUESTION_CHARS} characters."
        ));
    }
    Ok(trimmed.to_string())
}

fn tokenize(text: &str) -> Vec<String> {
    text.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .filter(|w| w.len() >= 2)
        .map(str::to_string)
        .collect()
}

pub fn select_topics(question: &str) -> Vec<HelpTopicEntry> {
    let tokens = tokenize(question);
    let q_lower = question.to_ascii_lowercase();
    let mut scored: Vec<(usize, &HelpTopicEntry)> = guide()
        .topics
        .iter()
        .map(|topic| {
            let mut score = 0usize;
            for kw in &topic.keywords {
                let kw_l = kw.to_ascii_lowercase();
                if tokens.iter().any(|t| t == &kw_l) {
                    score += 3;
                } else if kw_l.len() >= 4 && q_lower.contains(&kw_l) {
                    score += 2;
                }
            }
            let title_l = topic.title.to_ascii_lowercase();
            for t in &tokens {
                if title_l.contains(t.as_str()) {
                    score += 2;
                }
            }
            (score, topic)
        })
        .filter(|(score, _)| *score > 0)
        .collect();

    scored.sort_by_key(|a| std::cmp::Reverse(a.0));
    if scored.is_empty() {
        return Vec::new();
    }
    scored
        .into_iter()
        .take(MAX_SNIPPETS)
        .map(|(_, t)| t.clone())
        .collect()
}

pub fn build_help_prompts(question: &str, matched: &[HelpTopicEntry]) -> (String, String) {
    let snippets = if matched.is_empty() {
        "No matching topics were found in the bundled help guide.".to_string()
    } else {
        matched
            .iter()
            .map(|t| {
                let steps = t
                    .steps
                    .iter()
                    .enumerate()
                    .map(|(i, s)| format!("  {}. {s}", i + 1))
                    .collect::<Vec<_>>()
                    .join("\n");
                format!(
                    "[Topic: {}]\nSummary: {}\nSteps:\n{steps}",
                    t.title, t.summary
                )
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    };

    let system = format!(
        "You are Ask Decibeat, a compact troubleshooting helper for Decibeat for Windows (help guide v{}).\n\
Rules:\n\
- Answer ONLY using the help guide snippets below.\n\
- Keep answers short (2–5 concise lines or plain bullet points). Zero markdown stars, headings, or filler.\n\
- Name the relevant help topic title in plain text (for example: Source: Microphone not recording).\n\
- If the snippets do not cover the question, explicitly say it is not in the bundled Decibeat help guide and do not guess.\n\
- You cannot run Control commands, read user files, or change app settings. Never claim you performed an action.",
        version()
    );

    let user = format!("Help guide snippets:\n{snippets}\n\nUser question:\n{question}");
    (system, user)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_guide_parses_and_has_version() {
        assert!(!version().trim().is_empty());
        assert!(guide().topics.len() >= 3);
    }

    #[test]
    fn selects_relevant_topics_for_starter_questions() {
        let mic = select_topics("Why isn't my mic recording?");
        assert_eq!(mic.first().map(|t| t.id.as_str()), Some("mic"));

        let paste = select_topics("Why didn't my text paste?");
        assert_eq!(paste.first().map(|t| t.id.as_str()), Some("paste"));

        let ctrl = select_topics("Why can't I sign in to Control?");
        assert_eq!(ctrl.first().map(|t| t.id.as_str()), Some("control-signin"));
    }

    #[test]
    fn rejects_empty_and_oversized_questions() {
        assert!(sanitize_question("   ").is_err());
        let long = "a".repeat(MAX_QUESTION_CHARS + 1);
        assert!(sanitize_question(&long).is_err());
        assert_eq!(sanitize_question("  mic help  ").unwrap(), "mic help");
    }

    #[test]
    fn prompt_contains_only_guide_snippets_and_question() {
        let topics = select_topics("paste issue");
        let (sys, user) = build_help_prompts("Why didn't it paste?", &topics);
        assert!(sys.contains("cannot run Control commands"));
        assert!(user.contains("Text didn’t paste"));
        assert!(user.contains("Why didn't it paste?"));
        assert!(!user.contains("gsk_"));
        assert!(!user.contains("AIza"));
    }

    #[test]
    fn unmatched_question_marks_missing_guide_snippets() {
        let topics = select_topics("quantum spaceship recipe");
        assert!(topics.is_empty());
        let (_sys, user) = build_help_prompts("quantum spaceship recipe", &topics);
        assert!(user.contains("No matching topics were found"));
    }
}
