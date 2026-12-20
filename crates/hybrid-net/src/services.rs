//! Mojang's services public keys (`YggdrasilServicesKeyInfo`): the keys that sign players'
//! chat profile keys, fetched once at startup like Vanilla.

use hybrid_platform::http;
use std::time::Duration;

/// Where Vanilla's authlib fetches the services key set.
pub const PUBLIC_KEYS_URL: &str = "https://api.minecraftservices.com/publickeys";

/// Fetches the profile key signers (`playerCertificateKeys`) as X.509 DER.
pub fn fetch_profile_keys(timeout: Duration) -> Result<Vec<Vec<u8>>, String> {
    let client = http::Client::new(&http::Config {
        timeout: Some(timeout),
        ..http::Config::default()
    });
    let body = client
        .get(PUBLIC_KEYS_URL)
        .call()
        .and_then(|r| r.read_to_string(10 << 20))
        .map_err(|e| e.to_string())?;
    parse_profile_keys(&body)
}

/// Where Vanilla's authlib looks up a profile by name.
pub const PROFILE_LOOKUP_URL: &str =
    "https://api.minecraftservices.com/minecraft/profile/lookup/name/";

/// Whether a name can be an account's (what the account service looks up).
pub(crate) fn account_name(n: &str) -> bool {
    (1..=16).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The UUID and name of the account service's answer to a lookup by name.
pub(crate) fn parse_lookup(body: &str) -> Option<(u128, String)> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let id = hybrid_protocol::types::Uuid::parse(json.get("id")?.as_str()?)?;
    let found = json.get("name")?.as_str()?;
    account_name(found).then(|| (id.0, found.to_owned()))
}

/// `ProfileRepository.findProfileByName`: the UUID and the name as the account spells it;
/// `None` when no account has the name or the service does not answer within `timeout`.
pub fn lookup_profile(name: &str, timeout: Duration) -> Option<(u128, String)> {
    if !account_name(name) {
        return None;
    }
    let client = http::Client::new(&http::Config {
        timeout: Some(timeout),
        any_status: true,
        ..http::Config::default()
    });
    let response = client
        .get(format!("{PROFILE_LOOKUP_URL}{name}"))
        .call()
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    let body = response.read_to_string(16 * 1024).ok()?;
    parse_lookup(&body)
}

/// Parses the key set JSON.
pub fn parse_profile_keys(body: &str) -> Result<Vec<Vec<u8>>, String> {
    let json: serde_json::Value = serde_json::from_str(body).map_err(|e| e.to_string())?;
    let keys = json
        .get("playerCertificateKeys")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing playerCertificateKeys")?;
    Ok(keys
        .iter()
        .filter_map(|k| k.get("publicKey").and_then(serde_json::Value::as_str))
        .filter_map(base64_decode)
        .collect())
}

/// Standard Base64 with optional padding; `None` on invalid input.
fn base64_decode(text: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::with_capacity(text.len());
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' {
            break;
        }
        let v = ALPHABET.iter().position(|&a| a == c)?;
        acc = acc.wrapping_shl(6) | u32::try_from(v).ok()?;
        bits = bits.wrapping_add(6);
        if bits >= 8 {
            bits = bits.wrapping_sub(8);
            out.push(acc.wrapping_shr(bits).to_le_bytes().first().copied()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_base64() {
        assert_eq!(base64_decode("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(base64_decode("aGVsbG8hIQ"), Some(b"hello!!".to_vec()));
        assert_eq!(base64_decode("a$"), None);
    }

    #[test]
    fn parses_key_set() {
        let keys = parse_profile_keys(
            r#"{"profilePropertyKeys":[{"publicKey":"AAAA"}],"playerCertificateKeys":[{"publicKey":"aGVsbG8="},{"publicKey":"AQID"}]}"#,
        );
        assert_eq!(keys, Ok(vec![b"hello".to_vec(), vec![1, 2, 3]]));
    }
}
