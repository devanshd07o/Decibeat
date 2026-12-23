//! OS-backed secure API key storage (Windows Credential Manager) with env fallback.
//! Supports separate Gemini and Groq key pools. Keys are never written to JSON or logged.

use crate::models::{Provider, ALL};
use serde::Serialize;

const GEMINI_TARGET: &str = "Decibeat/GeminiApiKeys";
const GEMINI_ENV: &str = "GEMINI_API_KEY";
const GROQ_TARGET: &str = "Decibeat/GroqApiKeys";
const GROQ_ENV: &str = "GROQ_API_KEY";

pub fn parse_api_keys(raw: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for part in raw.split([',', '\n', '\r', ';']) {
        let trimmed = part.trim();
        if !trimmed.is_empty() && !keys.iter().any(|existing: &String| existing == trimmed) {
            keys.push(trimmed.to_string());
        }
    }
    keys
}

#[cfg(windows)]
mod platform {
    use std::ptr;

    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn save_secret(target_name: &str, raw: &str) -> Result<(), String> {
        if raw.trim().is_empty() {
            return clear_secret(target_name);
        }
        let target = to_wide(target_name);
        let secret_bytes = raw.as_bytes();
        if secret_bytes.len() > 2400 {
            return Err("API key payload exceeds Windows Credential Manager limit".to_string());
        }

        let cred = CREDENTIALW {
            Flags: Default::default(),
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_ptr() as *mut u16),
            Comment: PWSTR::null(),
            LastWritten: Default::default(),
            CredentialBlobSize: u32::try_from(secret_bytes.len())
                .map_err(|_| "Credential blob too large".to_string())?,
            CredentialBlob: secret_bytes.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: ptr::null_mut(),
            TargetAlias: PWSTR::null(),
            UserName: PWSTR::null(),
        };

        unsafe { CredWriteW(&cred, 0) }
            .map_err(|err| format!("Failed to store key in Windows Credential Manager: {err}"))?;
        Ok(())
    }

    pub fn load_secret(target_name: &str) -> Result<Option<String>, String> {
        let target = to_wide(target_name);
        let mut cred_ptr: *mut CREDENTIALW = ptr::null_mut();

        let result = unsafe {
            CredReadW(
                PCWSTR(target.as_ptr()),
                CRED_TYPE_GENERIC,
                Some(0),
                &mut cred_ptr,
            )
        };
        if let Err(err) = result {
            if err.code() == ERROR_NOT_FOUND.to_hresult() {
                return Ok(None);
            }
            return Err(format!(
                "Failed to read key from Windows Credential Manager: {err}"
            ));
        }
        if cred_ptr.is_null() {
            return Ok(None);
        }

        let out = unsafe {
            let cred = &*cred_ptr;
            let bytes = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                &[]
            } else {
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize)
            };
            let parsed = std::str::from_utf8(bytes)
                .map(|s| s.to_string())
                .map_err(|err| format!("Stored credential is not valid UTF-8: {err}"));
            CredFree(cred_ptr as *const std::ffi::c_void);
            parsed?
        };

        if out.trim().is_empty() {
            Ok(None)
        } else {
            Ok(Some(out))
        }
    }

    pub fn clear_secret(target_name: &str) -> Result<(), String> {
        let target = to_wide(target_name);
        let res = unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, Some(0)) };
        if let Err(err) = res {
            if err.code() != ERROR_NOT_FOUND.to_hresult() {
                return Err(format!("Failed to delete stored key: {err}"));
            }
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn save_secret(_target_name: &str, _raw: &str) -> Result<(), String> {
        Err("OS credential vault is currently implemented on Windows only".to_string())
    }

    pub fn load_secret(_target_name: &str) -> Result<Option<String>, String> {
        Ok(None)
    }

    pub fn clear_secret(_target_name: &str) -> Result<(), String> {
        Ok(())
    }
}

fn save_keys(target: &str, raw: &str) -> Result<usize, String> {
    let parsed = parse_api_keys(raw);
    platform::save_secret(target, &parsed.join("\n"))?;
    Ok(parsed.len())
}

pub(crate) fn load_keys_with_source(
    target: &str,
    env_name: &str,
) -> Result<(Vec<String>, &'static str), String> {
    if let Some(raw) = platform::load_secret(target)? {
        let keys = parse_api_keys(&raw);
        if !keys.is_empty() {
            return Ok((keys, "vault"));
        }
    }
    if let Ok(env_val) = std::env::var(env_name) {
        let keys = parse_api_keys(&env_val);
        if !keys.is_empty() {
            return Ok((keys, "env"));
        }
    }
    Ok((Vec::new(), "none"))
}

pub(crate) fn desktop_credential(id: &str) -> Result<Option<String>, String> {
    platform::load_secret(&format!("Decibeat/GoogleOAuth/Desktop/{id}"))
}

#[cfg(all(windows, any(test, feature = "local-setup")))]
pub(crate) fn provision_desktop(id: &str, value: &str) -> Result<(), &'static str> {
    if let Some(existing) = desktop_credential(id).map_err(|_| "Vault unavailable")? {
        return if existing == value {
            Ok(())
        } else {
            Err("A different credential already exists. Nothing was changed.")
        };
    }
    platform::save_secret(&format!("Decibeat/GoogleOAuth/Desktop/{id}"), value)
        .map_err(|_| "Cannot provision")?;
    match desktop_credential(id) {
        Ok(Some(saved)) if saved == value => Ok(()),
        _ => Err("Could not verify the saved credential"),
    }
}

pub fn save_provider(provider: Provider, raw: &str) -> Result<usize, String> {
    save_keys(provider.credentials().0, raw)
}

pub fn clear_provider(provider: Provider) -> Result<(), String> {
    platform::clear_secret(provider.credentials().0)
}

pub fn load_gemini_keys_with_source() -> Result<(Vec<String>, &'static str), String> {
    load_keys_with_source(GEMINI_TARGET, GEMINI_ENV)
}

pub fn load_groq_keys_with_source() -> Result<(Vec<String>, &'static str), String> {
    load_keys_with_source(GROQ_TARGET, GROQ_ENV)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyStatus {
    pub configured: bool,
    pub key_count: usize,
    pub environment_fallback: bool,
    pub source: String,
}

pub type VaultStatus = std::collections::BTreeMap<Provider, KeyStatus>;

fn build_key_status(target: &str, env_name: &str) -> KeyStatus {
    match load_keys_with_source(target, env_name) {
        Ok((keys, source)) => KeyStatus {
            configured: !keys.is_empty(),
            key_count: keys.len(),
            environment_fallback: source == "vault"
                && std::env::var(env_name).is_ok_and(|s| !parse_api_keys(&s).is_empty()),
            source: source.to_string(),
        },
        Err(err) => {
            eprintln!("[decibeat] {err}");
            KeyStatus {
                configured: false,
                key_count: 0,
                environment_fallback: false,
                source: "unavailable".to_string(),
            }
        }
    }
}

pub fn status() -> VaultStatus {
    ALL.into_iter()
        .map(|p| {
            let (target, env) = p.credentials();
            (p, build_key_status(target, env))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_dedupes_key_pool() {
        let keys = parse_api_keys(" key1 , key2\nkey1;\r\n key3 ");
        assert_eq!(keys, vec!["key1", "key2", "key3"]);
    }

    #[test]
    fn vault_status_exposes_only_connection_metadata() {
        let value = serde_json::to_value(KeyStatus {
            configured: true,
            key_count: 2,
            environment_fallback: true,
            source: "vault".into(),
        })
        .unwrap();
        assert_eq!(
            value,
            serde_json::json!({"configured":true,"keyCount":2,"environmentFallback":true,"source":"vault"})
        );
    }
}
