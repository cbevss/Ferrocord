//! Passkeys and security keys through Windows' own WebAuthn prompt.
//!
//! Discord hands us WebAuthn "request options" (a JSON string). We pass them
//! to `webauthn.dll`, which shows the standard Windows dialog (Windows Hello,
//! a phone, or a USB/NFC security key). The signed result goes back to
//! Discord in the same JSON shape a browser's `PublicKeyCredential.toJSON()`
//! produces. Ferrocord never sees the private key, only the signature.

use anyhow::{Result, anyhow};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use serde_json::{Value, json};

/// The website the passkey belongs to.
const ORIGIN: &str = "https://discord.com";

pub fn b64url(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

/// Decode base64url (with or without padding), falling back to plain base64.
pub fn unb64(s: &str) -> Result<Vec<u8>> {
    let t = s.trim_end_matches('=');
    URL_SAFE_NO_PAD
        .decode(t)
        .or_else(|_| URL_SAFE.decode(s))
        .or_else(|_| STANDARD.decode(s))
        .map_err(|e| anyhow!("Bad base64 from Discord: {e}"))
}

/// What we need out of Discord's request options.
#[derive(Debug, PartialEq)]
pub struct Request {
    pub challenge: Vec<u8>,
    pub rp_id: String,
    pub timeout_ms: u32,
    pub allow: Vec<Vec<u8>>,
    pub user_verification: String,
}

pub fn parse_options(options_json: &str) -> Result<Request> {
    let v: Value = serde_json::from_str(options_json).map_err(|e| anyhow!("Discord sent passkey options I couldn't read: {e}"))?;
    let pk = if v.get("publicKey").is_some() { &v["publicKey"] } else { &v };
    let challenge = unb64(pk["challenge"].as_str().ok_or_else(|| anyhow!("Passkey challenge missing"))?)?;
    let allow = pk["allowCredentials"]
        .as_array()
        .map(|a| a.iter().filter_map(|c| c["id"].as_str()).filter_map(|id| unb64(id).ok()).collect())
        .unwrap_or_default();
    Ok(Request {
        challenge,
        rp_id: pk["rpId"].as_str().unwrap_or("discord.com").to_owned(),
        timeout_ms: pk["timeout"].as_u64().unwrap_or(60_000).clamp(10_000, 300_000) as u32,
        allow,
        user_verification: pk["userVerification"].as_str().unwrap_or("preferred").to_owned(),
    })
}

/// The `clientDataJSON` a browser on discord.com would produce.
pub fn client_data_json(challenge: &[u8]) -> String {
    format!(r#"{{"type":"webauthn.get","challenge":"{}","origin":"{ORIGIN}","crossOrigin":false}}"#, b64url(challenge))
}

/// Raw pieces of a signed assertion.
pub struct Signed {
    pub credential_id: Vec<u8>,
    pub authenticator_data: Vec<u8>,
    pub signature: Vec<u8>,
    pub user_handle: Vec<u8>,
    pub platform: Option<bool>,
}

/// Build the JSON string Discord expects (the `PublicKeyCredential.toJSON()` shape).
pub fn credential_json(s: &Signed, client_data: &str) -> String {
    let id = b64url(&s.credential_id);
    json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "authenticatorAttachment": s.platform.map(|p| if p { "platform" } else { "cross-platform" }),
        "response": {
            "clientDataJSON": b64url(client_data.as_bytes()),
            "authenticatorData": b64url(&s.authenticator_data),
            "signature": b64url(&s.signature),
            "userHandle": if s.user_handle.is_empty() { Value::Null } else { Value::String(b64url(&s.user_handle)) },
        },
        "clientExtensionResults": {},
    })
    .to_string()
}

/// The window the Windows prompt should sit on top of. Call on the UI thread.
pub fn foreground_window() -> isize {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() as isize
    }
    #[cfg(not(windows))]
    0
}

/// Show the Windows passkey prompt and return the credential JSON for Discord.
/// Blocks until the user finishes or cancels, so call it off the UI thread.
pub fn sign(options_json: &str, hwnd: isize) -> Result<String> {
    let req = parse_options(options_json)?;
    let client_data = client_data_json(&req.challenge);
    let signed = platform::get_assertion(&req, &client_data, hwnd)?;
    Ok(credential_json(&signed, &client_data))
}

#[cfg(windows)]
mod platform {
    use super::{Request, Signed};
    use anyhow::{Result, anyhow};
    use windows_sys::Win32::Networking::WindowsWebServices::*;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe fn bytes(p: *const u8, n: u32) -> Vec<u8> {
        if p.is_null() || n == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(p, n as usize).to_vec() } }
    }

    pub fn get_assertion(req: &Request, client_data: &str, hwnd: isize) -> Result<Signed> {
        let rp = wide(&req.rp_id);
        let mut cd = client_data.as_bytes().to_vec();
        let client = WEBAUTHN_CLIENT_DATA {
            dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
            cbClientDataJSON: cd.len() as u32,
            pbClientDataJSON: cd.as_mut_ptr(),
            pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
        };
        let mut ids = req.allow.clone();
        let mut creds: Vec<WEBAUTHN_CREDENTIAL> = ids
            .iter_mut()
            .map(|id| WEBAUTHN_CREDENTIAL {
                dwVersion: WEBAUTHN_CREDENTIAL_CURRENT_VERSION,
                cbId: id.len() as u32,
                pbId: id.as_mut_ptr(),
                pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
            })
            .collect();
        let uv = match req.user_verification.as_str() {
            "required" => WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
            "discouraged" => WEBAUTHN_USER_VERIFICATION_REQUIREMENT_DISCOURAGED,
            _ => WEBAUTHN_USER_VERIFICATION_REQUIREMENT_PREFERRED,
        };
        // SAFETY: plain C struct; every pointer field is either set below or left null.
        let mut opts: WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS = unsafe { std::mem::zeroed() };
        opts.dwVersion = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS_VERSION_4;
        opts.dwTimeoutMilliseconds = req.timeout_ms;
        opts.CredentialList = WEBAUTHN_CREDENTIALS {
            cCredentials: creds.len() as u32,
            pCredentials: if creds.is_empty() { std::ptr::null_mut() } else { creds.as_mut_ptr() },
        };
        opts.dwAuthenticatorAttachment = WEBAUTHN_AUTHENTICATOR_ATTACHMENT_ANY;
        opts.dwUserVerificationRequirement = uv;

        let mut out: *mut WEBAUTHN_ASSERTION = std::ptr::null_mut();
        // SAFETY: all inputs outlive the call (rp, cd, ids, creds are locals).
        let hr = unsafe { WebAuthNAuthenticatorGetAssertion(hwnd as _, rp.as_ptr(), &client, &opts, &mut out) };
        if hr < 0 || out.is_null() {
            return Err(anyhow!(describe(hr)));
        }
        // SAFETY: `out` is a valid assertion until WebAuthNFreeAssertion.
        let signed = unsafe {
            let a = &*out;
            let s = Signed {
                credential_id: bytes(a.Credential.pbId, a.Credential.cbId),
                authenticator_data: bytes(a.pbAuthenticatorData, a.cbAuthenticatorData),
                signature: bytes(a.pbSignature, a.cbSignature),
                user_handle: bytes(a.pbUserId, a.cbUserId),
                // dwUsedTransport exists from assertion version 3 on.
                platform: (a.dwVersion >= WEBAUTHN_ASSERTION_VERSION_3).then(|| a.dwUsedTransport & WEBAUTHN_CTAP_TRANSPORT_INTERNAL != 0),
            };
            WebAuthNFreeAssertion(out);
            s
        };
        drop((cd, ids, creds));
        Ok(signed)
    }

    fn describe(hr: i32) -> String {
        const CANCELLED: i32 = 0x8009_0036_u32 as i32; // NTE_USER_CANCELLED
        const NOT_FOUND: i32 = 0x8009_0011_u32 as i32; // NTE_NOT_FOUND
        const TIMEOUT: i32 = 0x8007_05B4_u32 as i32; // ERROR_TIMEOUT
        match hr {
            CANCELLED => "Passkey sign-in was cancelled.".into(),
            NOT_FOUND => "No passkey for Discord was found on this device or key.".into(),
            TIMEOUT => "The passkey prompt timed out.".into(),
            _ => {
                // SAFETY: returns a static wide string owned by webauthn.dll.
                let name = unsafe {
                    let p = WebAuthNGetErrorName(hr);
                    if p.is_null() {
                        String::new()
                    } else {
                        let mut n = 0;
                        while *p.add(n) != 0 {
                            n += 1;
                        }
                        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
                    }
                };
                format!("Windows couldn't use the passkey ({name}, 0x{:08X}).", hr as u32)
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{Request, Signed};
    pub fn get_assertion(_: &Request, _: &str, _: isize) -> anyhow::Result<Signed> {
        Err(anyhow::anyhow!("Passkeys are only supported on Windows in this build."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_discord_options() {
        let opts = r#"{"publicKey":{"challenge":"AAEC_w","timeout":60000,"rpId":"discord.com","allowCredentials":[{"type":"public-key","id":"qrs"}],"userVerification":"required"}}"#;
        let r = parse_options(opts).unwrap();
        assert_eq!(r.challenge, vec![0, 1, 2, 255]);
        assert_eq!(r.rp_id, "discord.com");
        assert_eq!(r.allow, vec![vec![0xaa, 0xbb]]);
        assert_eq!(r.user_verification, "required");
    }

    #[test]
    fn client_data_matches_browser_shape() {
        let cd = client_data_json(&[0, 1, 2, 255]);
        let v: Value = serde_json::from_str(&cd).unwrap();
        assert_eq!(v["type"], "webauthn.get");
        assert_eq!(v["challenge"], "AAEC_w");
        assert_eq!(v["origin"], "https://discord.com");
    }

    #[test]
    fn credential_json_shape() {
        let s = Signed { credential_id: vec![1, 2], authenticator_data: vec![3], signature: vec![4], user_handle: vec![], platform: Some(true) };
        let v: Value = serde_json::from_str(&credential_json(&s, "{}")).unwrap();
        assert_eq!(v["id"], "AQI");
        assert_eq!(v["rawId"], "AQI");
        assert_eq!(v["type"], "public-key");
        assert_eq!(v["authenticatorAttachment"], "platform");
        assert_eq!(v["response"]["clientDataJSON"], "e30");
        assert!(v["response"]["userHandle"].is_null());
    }
}
