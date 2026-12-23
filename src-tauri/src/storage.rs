//! Persisted local workspace data stored atomically at %AppData%\Decibeat\workspace.json:
//! - Dictation history (soft-delete / recover supported, capped at 500 entries)
//! - Voice snippets (deterministic trigger phrase -> expansion before paste)
//! - App context style profiles (automatic tone/format matching by active window title)
//! - Real derived usage stats (zero fabricated metrics)

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const MAX_HISTORY_ITEMS: usize = 500;
const MAX_CONTROL_LOG: usize = 50;
const MAX_SNIPPETS: usize = 100;
const MAX_STYLES: usize = 24;
const MAX_NOTES: usize = 250;
const MAX_CUSTOM_APPS: usize = 100;
pub const NOTE_RETENTION_MS: u64 = 30 * 24 * 60 * 60 * 1_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    #[serde(default)]
    pub mode: Option<crate::settings::VoiceMode>,
    pub id: u64,
    pub timestamp_ms: u64,
    pub duration_ms: u64,
    pub latency_ms: u64,
    pub model_used: String,
    pub language_label: String,
    pub target_app: String,
    #[serde(default)]
    pub style_name: String,
    pub raw_text: String,
    pub refined_text: String,
    pub pasted: bool,
    #[serde(default)]
    pub dismissed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnippetRule {
    pub id: u64,
    pub trigger: String,
    pub expansion: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppStyleProfile {
    pub id: u64,
    pub name: String,
    /// Comma-separated case-insensitive substrings matched against foreground window title.
    pub app_keywords: String,
    pub instruction: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageStats {
    pub total_words: u64,
    pub total_sessions: u64,
    pub avg_latency_ms: u64,
    pub estimated_minutes_saved: u64,
    pub streak_days: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PersonalProfile {
    pub share_with_ai: bool,
    pub full_name: String,
    pub role: String,
    pub company: String,
    pub email: String,
    pub phone: String,
    pub website: String,
    pub linkedin: String,
    pub github: String,
    pub extra_note: String,
}

impl PersonalProfile {
    pub fn sanitize(mut self) -> Self {
        let cap = |s: String, max: usize| s.trim().chars().take(max).collect::<String>();
        self.full_name = cap(self.full_name, 100);
        self.role = cap(self.role, 100);
        self.company = cap(self.company, 100);
        self.email = cap(self.email, 140);
        self.phone = cap(self.phone, 40);
        self.website = cap(self.website, 200);
        self.linkedin = cap(self.linkedin, 200);
        self.github = cap(self.github, 200);
        self.extra_note = cap(self.extra_note, 400);
        self
    }

    /// Authorization for profile autofill is per request, not a broad task-category match.
    /// An explicit user-selected template can request a field, but a spoken exclusion wins.
    pub(crate) fn access_for(&self, instruction: &str, template: Option<&str>) -> ProfileAccess {
        let raw = policy_words(instruction);
        let tpl = policy_words(template.unwrap_or_default());
        let mut access = ProfileAccess::default();
        for (idx, field) in PROFILE_FIELDS.iter().enumerate() {
            let denied = denies_field(&raw, field.1) || denies_field(&tpl, field.1);
            access.denied[idx] = denied;
            access.allowed[idx] = self.share_with_ai
                && !denied
                && (has_any_phrase(&raw, field.2) || has_any_phrase(&tpl, field.2));
        }
        // Generic sign-off is not consent to share contact details. "My signature" requests
        // a familiar name-only sign-off; contact fields still require a separate request.
        if has_any_phrase(&raw, SIGNATURE_REQUESTS) || has_any_phrase(&tpl, SIGNATURE_REQUESTS) {
            access.allowed[0] = self.share_with_ai
                && !access.denied[0]
                && !has_any_phrase(&raw, SIGNATURE_DENIALS)
                && !has_any_phrase(&tpl, SIGNATURE_DENIALS);
        }
        // "My contact details" is explicit for email and phone (not social accounts or notes).
        if has_any_phrase(&raw, CONTACT_REQUESTS) || has_any_phrase(&tpl, CONTACT_REQUESTS) {
            for idx in [3, 4] {
                access.allowed[idx] |= self.share_with_ai && !access.denied[idx];
            }
        }
        if has_any_phrase(&raw, PROFILE_DENIALS) || has_any_phrase(&tpl, PROFILE_DENIALS) {
            access.allowed.fill(false);
            access.denied.fill(true);
        }
        // "Only my name" or "my email only" is an explicit narrow override of a
        // wider selected template or prior turn; it never grants other fields.
        let only_field = |idx: usize| {
            PROFILE_FIELDS[idx].2.iter().any(|phrase| {
                has_any_phrase(
                    &raw,
                    &[&format!("only {phrase}"), &format!("{phrase} only")],
                )
            }) || (idx == 0 && has_any_phrase(&raw, &["only my signature", "my signature only"]))
        };
        if (0..PROFILE_FIELDS.len()).any(only_field) {
            for idx in 0..PROFILE_FIELDS.len() {
                if !only_field(idx) {
                    access.allowed[idx] = false;
                    access.denied[idx] = true;
                }
            }
        }
        // Removing a signature overrides a template's implicit autofill, but does not
        // forbid a separately and explicitly requested field in the body of the draft.
        if has_any_phrase(&raw, SIGNATURE_DENIALS) {
            for (idx, field) in PROFILE_FIELDS.iter().enumerate() {
                let expressly_requested = has_any_phrase(&raw, field.2)
                    || ([3, 4].contains(&idx) && has_any_phrase(&raw, CONTACT_REQUESTS));
                access.allowed[idx] &= expressly_requested;
                // Don't re-enable an old signature by merging an earlier turn.
                access.denied[idx] |= !expressly_requested;
            }
        }
        access
    }

    pub fn minimal_context_for(&self, instruction: &str) -> Option<String> {
        self.access_for(instruction, None).context(self)
    }

    pub(crate) fn profile_values(&self) -> [&str; 9] {
        [
            &self.full_name,
            &self.role,
            &self.company,
            &self.email,
            &self.phone,
            &self.website,
            &self.linkedin,
            &self.github,
            &self.extra_note,
        ]
    }
}

/// Labels, explicit field aliases for exclusion, and explicit possessive requests.
/// Names and contact strings remain on-device unless their own field is requested.
const PROFILE_FIELDS: [(&str, &[&str], &[&str]); 9] = [
    (
        "Name",
        &["name", "naam", "नाम"],
        &[
            "my name",
            "my full name",
            "saved name",
            "profile name",
            "mera naam",
            "mera name",
            "apna naam",
            "मेरा नाम",
            "मेरे नाम",
            "अपना नाम",
        ],
    ),
    (
        "Role",
        &["role", "job title", "designation", "पद"],
        &[
            "my role",
            "my job title",
            "my designation",
            "saved role",
            "profile role",
            "mera role",
            "meri designation",
            "apna role",
            "मेरा पद",
            "मेरी भूमिका",
        ],
    ),
    (
        "Company",
        &[
            "company",
            "organization",
            "organisation",
            "college",
            "workplace",
            "कंपनी",
            "कॉलेज",
        ],
        &[
            "my company",
            "my organization",
            "my organisation",
            "my college",
            "my workplace",
            "saved company",
            "profile company",
            "meri company",
            "mera college",
            "apni company",
            "मेरी कंपनी",
            "मेरा कॉलेज",
        ],
    ),
    (
        "Email",
        &["email", "e mail", "mail address", "mail id", "ईमेल"],
        &[
            "my email address",
            "my e mail address",
            "my email id",
            "my mail address",
            "my mail id",
            "include my email",
            "add my email",
            "insert my email",
            "mention my email",
            "use my email",
            "from my email",
            "saved email",
            "profile email",
            "mera email address",
            "meri email address",
            "mera email id",
            "mera mail id",
            "mera email add",
            "meri email add",
            "add mera email",
            "email id apna",
            "मेरी ईमेल जोड़ो",
            "मेरा ईमेल जोड़ो",
            "मेरा ईमेल पता",
        ],
    ),
    (
        "Phone",
        &[
            "phone",
            "mobile",
            "telephone",
            "contact number",
            "फोन",
            "फ़ोन",
            "नंबर",
        ],
        &[
            "my phone number",
            "my mobile number",
            "my telephone number",
            "my contact number",
            "include my phone",
            "add my phone",
            "insert my phone",
            "mention my phone",
            "use my phone number",
            "saved phone",
            "profile phone",
            "mera phone number",
            "mera mobile number",
            "mera number",
            "apna number",
            "मेरा फोन नंबर",
            "मेरा फ़ोन नंबर",
            "मेरा नंबर",
        ],
    ),
    (
        "Website",
        &["website", "portfolio url", "वेबसाइट"],
        &[
            "my website",
            "my portfolio url",
            "saved website",
            "profile website",
            "meri website",
            "apni website",
            "मेरी वेबसाइट",
        ],
    ),
    (
        "LinkedIn",
        &["linkedin", "linked in"],
        &[
            "my linkedin",
            "my linked in",
            "saved linkedin",
            "profile linkedin",
            "mera linkedin",
            "meri linkedin",
            "apna linkedin",
            "मेरा linkedin",
            "मेरा लिंक्डइन",
        ],
    ),
    (
        "GitHub",
        &["github", "git hub"],
        &[
            "my github",
            "my git hub",
            "saved github",
            "profile github",
            "mera github",
            "meri github",
            "apna github",
            "मेरा github",
            "मेरा गिटहब",
        ],
    ),
    (
        "Note",
        &["profile note", "saved profile note"],
        &[
            "my profile note",
            "my saved profile note",
            "my saved bio note",
            "mera profile note",
            "मेरा प्रोफाइल नोट",
        ],
    ),
];

const SIGNATURE_REQUESTS: &[&str] = &[
    "my signature",
    "my saved signature",
    "saved signature",
    "my sign off",
    "meri signature",
    "mera signature",
    "apna signature",
    "मेरी signature",
    "मेरे हस्ताक्षर",
];
const SIGNATURE_DENIALS: &[&str] = &[
    "no signature",
    "without signature",
    "without my signature",
    "dont include my signature",
    "dont add my signature",
    "do not include my signature",
    "do not add my signature",
    "signature mat",
    "signature nahi",
    "बिना हस्ताक्षर",
    "signature मत",
];
const CONTACT_REQUESTS: &[&str] = &[
    "my contact details",
    "my contact information",
    "saved contact details",
    "mera contact detail",
    "mere contact details",
    "meri contact details",
    "apne contact details",
    "मेरे संपर्क विवरण",
];
const PROFILE_DENIALS: &[&str] = &[
    "no personal details",
    "no personal information",
    "no personal data",
    "without personal details",
    "without my details",
    "without my personal details",
    "dont use my profile",
    "do not use my profile",
    "dont include personal details",
    "do not include personal details",
    "personal details mat",
    "personal details nahi",
    "बिना व्यक्तिगत जानकारी",
    "personal details मत",
];

pub(crate) fn policy_words(text: &str) -> String {
    let lower = text.to_lowercase();
    lower
        .chars()
        .filter_map(|c| {
            if matches!(c, '\'' | '’') {
                None
            } else if c.is_alphanumeric() || ('\u{0900}'..='\u{0963}').contains(&c) {
                Some(c)
            } else {
                Some(' ')
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn has_any_phrase(words: &str, phrases: &[&str]) -> bool {
    let hay = format!(" {words} ");
    phrases.iter().any(|p| hay.contains(&format!(" {p} ")))
}

fn denies_field(words: &str, aliases: &[&str]) -> bool {
    let hay = format!(" {words} ");
    let negative_prefixes = [
        "no",
        "without",
        "omit",
        "remove",
        "avoid",
        "dont include",
        "dont add",
        "dont share",
        "dont use",
        "dont mention",
        "dont give",
        "dont insert",
        "dont reveal",
        "dont send",
        "do not include",
        "do not add",
        "do not share",
        "do not use",
        "do not mention",
        "do not give",
        "do not insert",
        "do not reveal",
        "do not send",
        "never include",
        "never share",
        "never add",
    ];
    let coordinated_denial = negative_prefixes.iter().any(|prefix| {
        hay.match_indices(&format!(" {prefix} ")).any(|(index, _)| {
            // Support coordinated omissions like "don't include my email or phone".
            // Stop a negative clause at an explicit positive transition.
            let tail = &hay[index + prefix.len() + 2..];
            let end = [
                " but ",
                " instead ",
                " however ",
                " and include ",
                " and add ",
                " and use ",
            ]
            .iter()
            .filter_map(|separator| tail.find(separator))
            .min()
            .unwrap_or(tail.len());
            let clause = tail[..end]
                .split_whitespace()
                .take(12)
                .collect::<Vec<_>>()
                .join(" ");
            has_any_phrase(&clause, aliases)
        })
    });
    coordinated_denial
        || aliases.iter().any(|alias| {
            ["mat", "nahi", "मत", "नहीं"]
                .iter()
                .any(|suffix| hay.contains(&format!(" {alias} {suffix} ")))
        })
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ProfileAccess {
    allowed: [bool; 9],
    denied: [bool; 9],
}

impl ProfileAccess {
    pub(crate) fn has_denial(&self) -> bool {
        self.denied.iter().any(|denied| *denied)
    }

    pub(crate) fn context(&self, profile: &PersonalProfile) -> Option<String> {
        let values = profile.profile_values();
        let lines: Vec<String> = PROFILE_FIELDS
            .iter()
            .enumerate()
            .filter_map(|(idx, field)| {
                let value = values[idx].trim();
                (self.allowed[idx] && !value.is_empty()).then(|| format!("- {}: {value}", field.0))
            })
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// Merge a prior expressly authorized turn only for a confirmed follow-up.
    /// Current exclusions must always win.
    pub(crate) fn with_prior(mut self, previous: Self) -> Self {
        for idx in 0..self.allowed.len() {
            self.allowed[idx] |= previous.allowed[idx] && !self.denied[idx];
        }
        self
    }

    pub(crate) fn unauthorized_value(
        &self,
        profile: &PersonalProfile,
        text: &str,
        source: &str,
    ) -> bool {
        profile
            .profile_values()
            .iter()
            .enumerate()
            .any(|(idx, value)| {
                if self.allowed[idx]
                    || value.trim().is_empty()
                    || !profile_value_present(idx, text, value)
                {
                    return false;
                }
                // A value spoken verbatim or present in an explicit selected template is ordinary
                // source data, not implicit profile autofill. A direct omission still wins.
                let provided = profile_value_present(idx, source, value)
                    || ((idx == 1 || idx == 2)
                        && has_any_phrase(&policy_words(source), &[&policy_words(value)]));
                self.denied[idx] || !provided
            })
    }
}

fn profile_value_present(idx: usize, text: &str, value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return false;
    }
    if idx == 4 {
        // Match phone numbers across common punctuation formats, while requiring a
        // sufficiently specific identifier and never joining digits across words.
        let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 7 {
            return false;
        }
        let mut run = String::new();
        for c in text.chars().chain(std::iter::once('\n')) {
            if c.is_ascii_digit() {
                run.push(c);
            } else if !matches!(c, ' ' | '\t' | '+' | '-' | '(' | ')' | '.') {
                if run.contains(&digits)
                    || (digits.len() > 10 && run.len() == 10 && digits.ends_with(&run))
                {
                    return true;
                }
                run.clear();
            }
        }
        return false;
    }
    let needle = policy_words(value);
    // Avoid rejecting unrelated short/generic words like "IT" or "A". For names,
    // roles and affiliations require complete normalized word/phrase matches.
    if needle.chars().count() < 3 {
        return false;
    }
    if idx == 1 || idx == 2 {
        // Generic jobs and organizations are legitimate subjects in other requests.
        // Match them only as a signature line, labeled field, or a first-person claim.
        return text.lines().any(|line| {
            let words = policy_words(line);
            words == needle
                || words == format!("role {needle}")
                || words == format!("job title {needle}")
                || words == format!("company {needle}")
                || words == format!("organization {needle}")
                || has_any_phrase(
                    &words,
                    &[
                        &format!("i am a {needle}"),
                        &format!("i am an {needle}"),
                        &format!("i work at {needle}"),
                        &format!("i work for {needle}"),
                        &format!("my company is {needle}"),
                        &format!("my role is {needle}"),
                    ],
                )
        });
    }
    let words = policy_words(text);
    if (5..=7).contains(&idx) {
        let reduced = value
            .trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .trim_end_matches('/');
        return has_any_phrase(&words, &[&needle, &policy_words(reduced)]);
    }
    has_any_phrase(&words, &[&needle])
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UsageLedger {
    pub total_words: u64,
    pub total_sessions: u64,
    pub total_latency_ms: u64,
    /// Words recorded per local epoch day (`pets::local_day`), kept independently of history.
    pub daily_words: BTreeMap<i32, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlAuditEntry {
    pub timestamp_ms: u64,
    pub summary: String,
    pub executed_steps: usize,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResearchNote {
    pub id: u64,
    pub timestamp_ms: u64,
    pub title: String,
    pub prompt: String,
    pub body: String,
    #[serde(default)]
    pub raw_body: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub model_used: String,
}

impl ResearchNote {
    pub fn toggle_pin(&mut self, now_ms: u64) {
        self.pinned = !self.pinned;
        // An old pinned note must survive the next prune when unpinned.
        if !self.pinned {
            self.timestamp_ms = now_ms;
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomApp {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub alias: String,
    pub target: String,
    #[serde(default)]
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WorkspaceData {
    pub pets: crate::pets::Progress,
    pub next_id: u64,
    pub history: VecDeque<HistoryEntry>,
    pub snippets: Vec<SnippetRule>,
    pub styles: Vec<AppStyleProfile>,
    pub profile: PersonalProfile,
    pub ledger: UsageLedger,
    pub control_log: VecDeque<ControlAuditEntry>,
    pub notes: VecDeque<ResearchNote>,
    pub custom_apps: Vec<CustomApp>,
}

impl Default for WorkspaceData {
    fn default() -> Self {
        Self {
            pets: Default::default(),
            next_id: 10,
            history: VecDeque::with_capacity(64),
            snippets: Vec::new(),
            styles: default_styles(),
            profile: PersonalProfile::default(),
            ledger: UsageLedger::default(),
            control_log: VecDeque::with_capacity(16),
            notes: VecDeque::with_capacity(32),
            custom_apps: Vec::new(),
        }
    }
}

impl WorkspaceData {
    /// One-time migration seeding persistent word/session counters from existing history
    /// so clearing dictations never zeroes stats or breaks XP/Pet tracking.
    pub fn seed_ledger_if_empty(&mut self) {
        if self.ledger.total_sessions > 0 || !self.ledger.daily_words.is_empty() {
            return;
        }
        for entry in self.history.iter().filter(|h| !h.dismissed) {
            let words = entry.refined_text.split_whitespace().count() as u64;
            let day = crate::pets::local_day(entry.timestamp_ms);
            self.ledger.total_sessions = self.ledger.total_sessions.saturating_add(1);
            self.ledger.total_words = self.ledger.total_words.saturating_add(words);
            self.ledger.total_latency_ms = self
                .ledger
                .total_latency_ms
                .saturating_add(entry.latency_ms);
            *self.ledger.daily_words.entry(day).or_insert(0) += words;
        }
    }

    pub fn record_ledger(&mut self, timestamp_ms: u64, words: u64, latency_ms: u64) {
        let day = crate::pets::local_day(timestamp_ms);
        self.ledger.total_sessions = self.ledger.total_sessions.saturating_add(1);
        self.ledger.total_words = self.ledger.total_words.saturating_add(words);
        self.ledger.total_latency_ms = self.ledger.total_latency_ms.saturating_add(latency_ms);
        *self.ledger.daily_words.entry(day).or_insert(0) += words;
        let cutoff = day - 60;
        self.ledger.daily_words.retain(|&d, _| d >= cutoff);
    }

    pub fn record_control_audit(
        &mut self,
        timestamp_ms: u64,
        summary: &str,
        executed_steps: usize,
        ok: bool,
    ) {
        if self.control_log.len() >= MAX_CONTROL_LOG {
            self.control_log.pop_back();
        }
        self.control_log.push_front(ControlAuditEntry {
            timestamp_ms,
            summary: summary.chars().take(120).collect(),
            executed_steps,
            ok,
        });
    }

    /// Rolling 30-day archive prune: preserves pinned notes indefinitely.
    pub fn prune_expired_notes(&mut self, now_ms: u64) {
        let cutoff = now_ms.saturating_sub(NOTE_RETENTION_MS);
        self.notes.retain(|n| n.pinned || n.timestamp_ms >= cutoff);
        if self.notes.len() > MAX_NOTES {
            self.notes
                .make_contiguous()
                .sort_by_key(|n| std::cmp::Reverse(n.timestamp_ms));
            let mut idx = self.notes.len();
            while self.notes.len() > MAX_NOTES && idx > 0 {
                idx -= 1;
                if !self.notes[idx].pinned {
                    self.notes.remove(idx);
                }
            }
        }
    }
}

pub fn default_styles() -> Vec<AppStyleProfile> {
    vec![
        AppStyleProfile {
            id: 1,
            name: "Messaging".to_string(),
            app_keywords: "whatsapp, telegram, slack, discord, teams, messages".to_string(),
            instruction: "Keep tone natural, concise, and conversational. Avoid stiff formal greetings or sign-offs.".to_string(),
            enabled: true,
        },
        AppStyleProfile {
            id: 2,
            name: "Email & Docs".to_string(),
            app_keywords: "gmail, outlook, mail, word, notion, docs, google docs".to_string(),
            instruction: "Format with clean sentences, clear paragraphs, polite professional tone, and proper capitalization.".to_string(),
            enabled: true,
        },
        AppStyleProfile {
            id: 3,
            name: "Code & Terminal".to_string(),
            app_keywords: "visual studio code, cursor, powershell, terminal, cmd, intellij, clion, pycharm, webstorm".to_string(),
            instruction: "Keep phrasing crisp and technical. Preserve API names, flags, code identifiers, paths, and symbols verbatim.".to_string(),
            enabled: true,
        },
    ]
}

fn workspace_file_path() -> Result<PathBuf, String> {
    let base = dirs::config_dir().ok_or_else(|| {
        "Unable to resolve OS config directory for Decibeat workspace".to_string()
    })?;
    Ok(base.join("Decibeat").join("workspace.json"))
}

pub fn load_workspace() -> WorkspaceData {
    let Ok(path) = workspace_file_path() else {
        return WorkspaceData::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return WorkspaceData::default();
    };
    let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    match serde_json::from_str::<WorkspaceData>(clean) {
        Ok(mut data) => {
            if data.styles.is_empty() {
                data.styles = default_styles();
            }
            if data.history.len() > MAX_HISTORY_ITEMS {
                data.history.truncate(MAX_HISTORY_ITEMS);
            }
            data.snippets.truncate(MAX_SNIPPETS);
            data.styles.truncate(MAX_STYLES);
            data.custom_apps.truncate(MAX_CUSTOM_APPS);
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
                .unwrap_or(0);
            data.prune_expired_notes(now_ms);
            let max_seen_id = data
                .history
                .iter()
                .map(|h| h.id)
                .chain(data.snippets.iter().map(|s| s.id))
                .chain(data.styles.iter().map(|st| st.id))
                .chain(data.notes.iter().map(|n| n.id))
                .chain(data.custom_apps.iter().map(|a| a.id))
                .max()
                .unwrap_or(0);
            if data.next_id <= max_seen_id {
                data.next_id = max_seen_id + 1;
            }
            data
        }
        Err(err) => {
            eprintln!(
                "[decibeat] Corrupt workspace file ignored ({}): {err}",
                path.display()
            );
            WorkspaceData::default()
        }
    }
}

pub fn save_workspace(data: &WorkspaceData) -> Result<(), String> {
    let path = workspace_file_path()?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("Failed to create workspace directory: {err}"))?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|err| format!("Failed to serialize workspace: {err}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|err| format!("Failed to write temp workspace: {err}"))?;
    fs::rename(&tmp, &path).map_err(|err| format!("Failed to finalize workspace file: {err}"))?;
    Ok(())
}

/// Checks if the entire utterance is a saved slash command (e.g. "/linkedin" or "slash linkedin")
/// so Rust can expand it instantly offline with zero AI API calls.
pub fn try_exact_local_slash(raw: &str, snippets: &[SnippetRule]) -> Option<String> {
    let cleaned = raw
        .trim()
        .trim_end_matches(['.', '!', '?', ','])
        .trim()
        .to_lowercase();
    if cleaned.is_empty() {
        return None;
    }
    let normalized = if let Some(rest) = cleaned.strip_prefix("slash ") {
        format!("/{}", rest.trim())
    } else {
        cleaned.clone()
    };
    if !normalized.starts_with('/') {
        return None;
    }
    let token = normalized.trim_start_matches('/').trim();
    if token.is_empty()
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    for rule in snippets {
        let trig = rule.trigger.trim().to_lowercase();
        if trig == normalized && !rule.expansion.is_empty() {
            return Some(rule.expansion.clone());
        }
    }
    Some(format!("[{}]", token.to_ascii_uppercase()))
}

/// Expands saved `/command` triggers deterministically and optionally converts unknown standalone
/// `/command` tokens into clean `[COMMAND]` placeholders without touching URLs, paths, or ratios.
pub fn resolve_slash_commands(text: &str, snippets: &[SnippetRule]) -> String {
    resolve_slash_inner(text, snippets, true)
}

/// Expands only saved `/command` triggers inside AI-generated output so code, comments, and paths
/// never get rewritten into `[PLACEHOLDER]` tokens.
pub fn resolve_known_slash_commands(text: &str, snippets: &[SnippetRule]) -> String {
    resolve_slash_inner(text, snippets, false)
}

fn resolve_slash_inner(
    text: &str,
    snippets: &[SnippetRule],
    unknown_to_placeholder: bool,
) -> String {
    let slash_rules: Vec<(String, &str)> = snippets
        .iter()
        .filter_map(|r| {
            let trig = r.trigger.trim();
            if trig.starts_with('/') && trig.len() > 1 && !r.expansion.is_empty() {
                Some((trig[1..].to_ascii_lowercase(), r.expansion.as_str()))
            } else {
                None
            }
        })
        .collect();

    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' {
            let prev_ok = i == 0
                || chars[i - 1].is_whitespace()
                || matches!(chars[i - 1], '(' | '[' | '{' | '"' | '\'' | ',');
            if prev_ok {
                let start = i + 1;
                if start < chars.len() && chars[start].is_ascii_alphabetic() {
                    let mut end = start + 1;
                    while end < chars.len()
                        && (chars[end].is_ascii_alphanumeric()
                            || chars[end] == '_'
                            || chars[end] == '-')
                    {
                        end += 1;
                    }
                    let len = end - start;
                    let after_ok = end == chars.len()
                        || chars[end].is_whitespace()
                        || matches!(
                            chars[end],
                            '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '"' | '\''
                        );
                    if (2..=32).contains(&len) && after_ok {
                        let cmd: String = chars[start..end].iter().collect();
                        let lower = cmd.to_ascii_lowercase();
                        if let Some((_, expansion)) =
                            slash_rules.iter().find(|(name, _)| *name == lower)
                        {
                            out.push_str(expansion);
                            i = end;
                            continue;
                        } else if unknown_to_placeholder {
                            out.push('[');
                            out.push_str(&cmd.to_ascii_uppercase());
                            out.push(']');
                            i = end;
                            continue;
                        }
                    }
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Applies deterministic voice snippet replacements before pasting.
/// Exact case-insensitive match replaces the entire output; otherwise all whole-phrase matches run,
/// followed by deterministic `/command` resolution.
pub fn apply_snippets(text: &str, snippets: &[SnippetRule]) -> String {
    if let Some(local) = try_exact_local_slash(text, snippets) {
        return local;
    }
    let mut out = text.to_string();
    let trimmed_clean = out
        .trim()
        .trim_end_matches(['.', '!', '?', ','])
        .to_lowercase();
    for rule in snippets {
        let trig = rule.trigger.trim();
        if trig.is_empty() || trig.starts_with('/') || rule.expansion.is_empty() {
            continue;
        }
        if trimmed_clean == trig.to_lowercase() {
            return rule.expansion.clone();
        }
        out = replace_whole_phrase_ci(&out, trig, &rule.expansion);
    }
    resolve_slash_commands(&out, snippets)
}

fn replace_whole_phrase_ci(text: &str, trigger: &str, expansion: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let trig_lower: Vec<char> = trigger.chars().flat_map(char::to_lowercase).collect();
    if trig_lower.is_empty() {
        return text.to_string();
    }
    let check_start = trigger.chars().next().is_some_and(char::is_alphanumeric);
    let check_end = trigger.chars().last().is_some_and(char::is_alphanumeric);

    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let boundary_start = !check_start || i == 0 || !chars[i - 1].is_alphanumeric();
        if boundary_start {
            let mut j = i;
            let mut t = 0;
            let mut matched = true;
            while t < trig_lower.len() {
                if j >= chars.len() {
                    matched = false;
                    break;
                }
                for lc in chars[j].to_lowercase() {
                    if trig_lower.get(t) != Some(&lc) {
                        matched = false;
                        break;
                    }
                    t += 1;
                }
                if !matched {
                    break;
                }
                j += 1;
            }
            let boundary_end = !check_end || j == chars.len() || !chars[j].is_alphanumeric();
            if matched && t == trig_lower.len() && boundary_end {
                out.push_str(expansion);
                i = j;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Matches the active foreground window title against enabled style profiles.
pub fn match_style_for_window<'a>(
    window_title: &str,
    styles: &'a [AppStyleProfile],
) -> Option<&'a AppStyleProfile> {
    if window_title.trim().is_empty() {
        return None;
    }
    let lower_title = window_title.to_ascii_lowercase();
    for profile in styles {
        if !profile.enabled {
            continue;
        }
        let matched = profile
            .app_keywords
            .split(',')
            .map(|k| k.trim().to_ascii_lowercase())
            .filter(|k| !k.is_empty())
            .any(|k| lower_title.contains(&k));
        if matched {
            return Some(profile);
        }
    }
    None
}

pub fn compute_workspace_stats(data: &WorkspaceData) -> UsageStats {
    let total_sessions = data.ledger.total_sessions;
    let total_words = data.ledger.total_words;
    let avg_latency_ms = data
        .ledger
        .total_latency_ms
        .checked_div(total_sessions)
        .unwrap_or(0);
    let estimated_minutes_saved = total_words / 40;

    let mut active_days: HashSet<i32> = data
        .pets
        .days
        .iter()
        .copied()
        .chain(data.ledger.daily_words.keys().copied())
        .chain(
            data.history
                .iter()
                .filter(|h| !h.dismissed)
                .map(|h| crate::pets::local_day(h.timestamp_ms)),
        )
        .collect();
    if active_days.is_empty() {
        return UsageStats {
            total_words,
            total_sessions,
            avg_latency_ms,
            estimated_minutes_saved,
            streak_days: 0,
        };
    }
    let today_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0);
    let today = crate::pets::local_day(today_ms);
    let mut streak = 0u64;
    let mut cursor = if active_days.remove(&today) {
        Some(today - 1)
    } else if active_days.remove(&(today - 1)) {
        Some(today - 2)
    } else {
        None
    };
    if cursor.is_some() {
        streak = 1;
    }
    while let Some(d) = cursor {
        if active_days.contains(&d) {
            streak += 1;
            cursor = d.checked_sub(1);
        } else {
            break;
        }
    }

    UsageStats {
        total_words,
        total_sessions,
        avg_latency_ms,
        estimated_minutes_saved,
        streak_days: streak,
    }
}

pub fn compute_stats(history: &VecDeque<HistoryEntry>) -> UsageStats {
    let active: Vec<&HistoryEntry> = history.iter().filter(|h| !h.dismissed).collect();
    let total_sessions = active.len() as u64;
    let total_words: u64 = active
        .iter()
        .map(|h| h.refined_text.split_whitespace().count() as u64)
        .sum();
    let avg_latency_ms = active
        .iter()
        .map(|h| h.latency_ms)
        .sum::<u64>()
        .checked_div(total_sessions)
        .unwrap_or(0);
    // Conservative typing baseline (40 WPM) vs speaking
    let estimated_minutes_saved = total_words / 40;

    // Distinct active local-timezone days streak ending today or yesterday
    let active_days: HashSet<i32> = active
        .iter()
        .map(|h| crate::pets::local_day(h.timestamp_ms))
        .collect();
    let today_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(0))
        .unwrap_or(0);
    let today = crate::pets::local_day(today_ms);

    let mut streak = 0u64;
    let mut cursor = if active_days.contains(&today) {
        Some(today)
    } else if active_days.contains(&(today - 1)) {
        Some(today - 1)
    } else {
        None
    };
    while let Some(d) = cursor {
        if active_days.contains(&d) {
            streak += 1;
            cursor = d.checked_sub(1);
        } else {
            break;
        }
    }

    UsageStats {
        total_words,
        total_sessions,
        avg_latency_ms,
        estimated_minutes_saved,
        streak_days: streak,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_exact_and_inline_snippets() {
        let rules = vec![SnippetRule {
            id: 1,
            trigger: "mera email".to_string(),
            expansion: "dev@decibeat.app".to_string(),
        }];
        assert_eq!(apply_snippets("Mera email.", &rules), "dev@decibeat.app");
        assert_eq!(
            apply_snippets("Send it to mera email please", &rules),
            "Send it to dev@decibeat.app please"
        );
        assert_eq!(
            apply_snippets("mera email and Mera Email!", &rules),
            "dev@decibeat.app and dev@decibeat.app!"
        );
        let short_rules = vec![SnippetRule {
            id: 2,
            trigger: "hi".to_string(),
            expansion: "hello".to_string(),
        }];
        assert_eq!(
            apply_snippets("This is hi, not hi!", &short_rules),
            "This is hello, not hello!"
        );
        let self_ref = vec![SnippetRule {
            id: 3,
            trigger: "sig".to_string(),
            expansion: "sig-v2".to_string(),
        }];
        assert_eq!(apply_snippets("add sig now", &self_ref), "add sig-v2 now");
        assert_eq!(
            apply_snippets("नमस्ते mera email भेज दो", &rules),
            "नमस्ते dev@decibeat.app भेज दो"
        );
    }

    #[test]
    fn ledger_preserves_word_and_streak_stats_after_clearing_history() {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut ws = WorkspaceData::default();
        ws.pets.earn(now, false);
        ws.record_ledger(now, 42, 1200);
        ws.history.push_front(HistoryEntry {
            mode: None,
            id: 1,
            timestamp_ms: now,
            duration_ms: 4000,
            latency_ms: 1200,
            model_used: "test".to_string(),
            language_label: "EN".to_string(),
            target_app: "App".to_string(),
            style_name: String::new(),
            raw_text: "hello world".to_string(),
            refined_text: "hello world".to_string(),
            pasted: true,
            dismissed: false,
        });
        ws.history.clear();
        let stats = compute_workspace_stats(&ws);
        assert_eq!(stats.total_words, 42);
        assert_eq!(stats.total_sessions, 1);
        assert_eq!(stats.avg_latency_ms, 1200);
        assert_eq!(stats.streak_days, 1);
        assert_eq!(ws.pets.xp, 20);
        assert!(!ws.ledger.daily_words.is_empty());
    }

    #[test]
    fn matches_app_style_profile_case_insensitively() {
        let styles = default_styles();
        assert_eq!(
            match_style_for_window("WhatsApp - Rohan", &styles).map(|s| s.name.as_str()),
            Some("Messaging")
        );
        assert_eq!(
            match_style_for_window("lib.rs - Visual Studio Code", &styles).map(|s| s.name.as_str()),
            Some("Code & Terminal")
        );
        assert_eq!(
            match_style_for_window("Random App", &styles).map(|s| s.name.as_str()),
            None
        );
    }

    #[test]
    fn computes_real_usage_stats_ignoring_dismissed() {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        let mut h = VecDeque::new();
        h.push_back(HistoryEntry {
            mode: None,
            id: 1,
            timestamp_ms: now_ms,
            duration_ms: 4000,
            latency_ms: 1000,
            model_used: "m".to_string(),
            language_label: "Hi-En".to_string(),
            target_app: "App".to_string(),
            style_name: String::new(),
            raw_text: "one two three four".to_string(),
            refined_text: "one two three four".to_string(),
            pasted: true,
            dismissed: false,
        });
        h.push_back(HistoryEntry {
            mode: None,
            id: 2,
            timestamp_ms: now_ms,
            duration_ms: 2000,
            latency_ms: 9999,
            model_used: "m".to_string(),
            language_label: "EN".to_string(),
            target_app: "App".to_string(),
            style_name: String::new(),
            raw_text: "ignored".to_string(),
            refined_text: "ignored dismissed text".to_string(),
            pasted: false,
            dismissed: true,
        });
        let s = compute_stats(&h);
        assert_eq!(s.total_sessions, 1);
        assert_eq!(s.total_words, 4);
        assert_eq!(s.avg_latency_ms, 1000);
        assert_eq!(s.streak_days, 1);
    }

    #[test]
    fn resolves_local_slash_commands_and_preserves_urls_and_paths() {
        let rules = vec![SnippetRule {
            id: 1,
            trigger: "/linkedin".to_string(),
            expansion: "https://linkedin.com/in/dev".to_string(),
        }];
        assert_eq!(
            try_exact_local_slash("/linkedin", &rules).as_deref(),
            Some("https://linkedin.com/in/dev")
        );
        assert_eq!(
            try_exact_local_slash("Slash LinkedIn.", &rules).as_deref(),
            Some("https://linkedin.com/in/dev")
        );
        assert_eq!(
            try_exact_local_slash("/portfolio", &rules).as_deref(),
            Some("[PORTFOLIO]")
        );
        assert_eq!(try_exact_local_slash("write an email", &rules), None);
        assert_eq!(
            resolve_slash_commands(
                "Profile: /linkedin and /portfolio — see https://github.com/a/b, C:/src/lib.rs, 24/7.",
                &rules
            ),
            "Profile: https://linkedin.com/in/dev and [PORTFOLIO] — see https://github.com/a/b, C:/src/lib.rs, 24/7."
        );
    }

    #[test]
    fn personal_profile_is_strictly_opt_in_and_minimal() {
        let mut profile = PersonalProfile {
            share_with_ai: false,
            full_name: "Synthetic Person".to_string(),
            role: "Test engineer".to_string(),
            company: "Example Studio".to_string(),
            linkedin: "https://linkedin.com/in/synthetic".to_string(),
            email: "sample@example.invalid".to_string(),
            phone: "+91 90000 00000".to_string(),
            ..Default::default()
        };
        assert_eq!(profile.minimal_context_for("Add my email"), None);
        profile.share_with_ai = true;
        assert_eq!(profile.minimal_context_for("Write an email draft"), None);
        assert_eq!(
            profile.minimal_context_for("Write my email to my professor"),
            None
        );
        assert_eq!(
            profile.minimal_context_for("Write an email to my professor"),
            None
        );
        assert_eq!(
            profile.minimal_context_for("Write a checklist for my phone"),
            None
        );
        assert_eq!(
            profile.minimal_context_for("Write the code for fibonacci"),
            None
        );
        assert_eq!(
            profile
                .access_for(
                    "Draft an email",
                    Some("Include subject, greeting and sign-off")
                )
                .context(&profile),
            None
        );
        let email_ctx = profile
            .minimal_context_for("Write a draft and include my email")
            .unwrap();
        assert_eq!(email_ctx, "- Email: sample@example.invalid");
        assert_eq!(
            profile.minimal_context_for("Add my signature").as_deref(),
            Some("- Name: Synthetic Person")
        );
        assert_eq!(
            profile
                .minimal_context_for("Write in Hindi and add mera phone number")
                .as_deref(),
            Some("- Phone: +91 90000 00000")
        );
        assert!(profile
            .access_for("Do not include my email", Some("Include my email"))
            .context(&profile)
            .is_none());
        assert!(profile
            .access_for("No personal details", Some("Include my signature"))
            .context(&profile)
            .is_none());
    }

    #[test]
    fn profile_guard_keeps_spoken_literals_and_blocks_unauthorized_known_values() {
        let profile = PersonalProfile {
            share_with_ai: true,
            full_name: "Synthetic Person".into(),
            company: "Example Studio".into(),
            email: "sample@example.invalid".into(),
            phone: "+91 90000 00000".into(),
            website: "https://example.invalid/site".into(),
            ..Default::default()
        };
        let request = "Write an email";
        let access = profile.access_for(request, None);
        for disallowed in [
            "Synthetic Person",
            "SAMPLE@EXAMPLE.INVALID",
            "(90000) 00000",
            "example.invalid/site",
            "Example Studio",
        ] {
            assert!(
                access.unauthorized_value(&profile, disallowed, request),
                "{disallowed}"
            );
        }
        assert!(!access.unauthorized_value(&profile, "Thanks, [Your Name]", request));
        let explicit = "Include the phone number +91 90000 00000.";
        assert!(!access.unauthorized_value(&profile, "(90000) 00000", explicit));
        let denied = "Do not include my phone +91 90000 00000";
        assert!(profile.access_for(denied, None).unauthorized_value(
            &profile,
            "9000000000",
            denied
        ));
        let off = PersonalProfile {
            share_with_ai: false,
            ..profile.clone()
        };
        let literal = "Write a reply from sample@example.invalid";
        assert!(!off.access_for(literal, None).unauthorized_value(
            &off,
            "sample@example.invalid",
            literal
        ));
        assert!(off.access_for("Write an email", None).unauthorized_value(
            &off,
            "sample@example.invalid",
            "Write an email"
        ));
        assert_eq!(
            profile
                .access_for("Include only my name", Some("Include my email"))
                .context(&profile)
                .as_deref(),
            Some("- Name: Synthetic Person")
        );
        assert_eq!(
            profile.minimal_context_for("मेरा फ़ोन नंबर जोड़ो").as_deref(),
            Some("- Phone: +91 90000 00000")
        );
        assert!(profile
            .access_for(
                "Do not include my email or phone",
                Some("Include my contact details")
            )
            .context(&profile)
            .is_none());
        assert!(profile
            .access_for(
                "Don't include my email or phone",
                Some("Include my contact details")
            )
            .has_denial());
        let earlier = profile.access_for("Add my signature", None);
        let now = profile
            .access_for("Make it shorter without my signature", None)
            .with_prior(earlier);
        assert!(now.context(&profile).is_none());
        assert!(now.unauthorized_value(&profile, "Synthetic Person", request));
    }

    #[test]
    fn legacy_workspace_round_trip_preserves_history_notes_and_saved_phrases() {
        // Older files omit the newer metadata fields. Keep the fixture in memory.
        let legacy = r#"{
          "history":[{"id":11,"timestampMs":100,"durationMs":900,"latencyMs":10,
          "modelUsed":"fixture","languageLabel":"English","targetApp":"Notepad",
          "rawText":"sample","refinedText":"Sample.","pasted":true}],
          "notes":[{"id":12,"timestampMs":100,"title":"Example","body":"कीप","prompt":"","pinned":true}],
          "snippets":[{"id":13,"trigger":"/hello","expansion":"Hello team"}]
        }"#;
        let mut workspace: WorkspaceData = serde_json::from_str(legacy).unwrap();
        workspace.prune_expired_notes(NOTE_RETENTION_MS * 2);
        let saved = serde_json::to_vec(&workspace).unwrap();
        let restored: WorkspaceData = serde_json::from_slice(&saved).unwrap();
        assert_eq!(restored.history[0].refined_text, "Sample.");
        assert!(restored.history[0].pasted);
        assert_eq!(restored.notes[0].body, "कीप");
        assert_eq!(restored.snippets[0].expansion, "Hello team");
    }

    #[test]
    fn prunes_unpinned_notes_older_than_30_days_only() {
        let mut ws = WorkspaceData::default();
        let now_ms = NOTE_RETENTION_MS + 10_000;
        ws.notes.push_front(ResearchNote {
            id: 1,
            timestamp_ms: 1_000,
            title: "Old unpinned".to_string(),
            prompt: String::new(),
            body: "drop me".to_string(),
            raw_body: String::new(),
            tags: Vec::new(),
            pinned: false,
            model_used: "local".to_string(),
        });
        ws.notes.push_front(ResearchNote {
            id: 2,
            timestamp_ms: 1_000,
            title: "Old pinned".to_string(),
            prompt: String::new(),
            body: "keep me".to_string(),
            raw_body: String::new(),
            tags: Vec::new(),
            pinned: true,
            model_used: "local".to_string(),
        });
        ws.notes.push_front(ResearchNote {
            id: 3,
            timestamp_ms: now_ms - 1_000,
            title: "Fresh note".to_string(),
            prompt: String::new(),
            body: "keep fresh".to_string(),
            raw_body: String::new(),
            tags: Vec::new(),
            pinned: false,
            model_used: "local".to_string(),
        });
        ws.prune_expired_notes(now_ms);
        let ids: Vec<u64> = ws.notes.iter().map(|n| n.id).collect();
        assert_eq!(ids, vec![3, 2]);
        ws.notes[1].toggle_pin(now_ms);
        ws.prune_expired_notes(now_ms + NOTE_RETENTION_MS - 1);
        assert_eq!(ws.notes.len(), 1);
        assert_eq!(ws.notes[0].id, 2);
        ws.prune_expired_notes(now_ms + NOTE_RETENTION_MS + 1);
        assert!(ws.notes.is_empty());
    }
}
