// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Offline sharing helpers (B09).
//!
//! Billify never sends messages or uploads files. It saves a PDF locally and
//! opens the user's own WhatsApp or email client through the OS handler; the
//! user attaches the file and presses send. Every URL is built here in Rust
//! from a validated phone/email and a length-capped, percent-encoded message,
//! so the frontend can never pass an arbitrary scheme or host.

use crate::services::AppError;

/// Maximum message length, in Unicode scalar values, before URL encoding.
const MAX_MESSAGE_CHARS: usize = 2000;
const MAX_SUBJECT_CHARS: usize = 200;

fn field_err(field: &str, message: impl Into<String>) -> AppError {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert(field.to_owned(), message.into());
    AppError {
        code: "VALIDATION_ERROR".into(),
        message: "Some fields need attention.".into(),
        fields: Some(fields),
    }
}

fn capped(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

/// Percent-encodes everything except RFC 3986 unreserved characters, so the
/// message is safe inside a query string without a third-party crate.
pub fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            _ => {
                out.push('%');
                out.push_str(&format!("{byte:02X}"));
            }
        }
    }
    out
}

/// Normalises a phone number to the digits-only form `wa.me` expects.
///
/// Mirrors the frontend rule in `src/lib/phone.ts`: an explicit `+` keeps the
/// country code, ten bare digits default to India (+91), and a number that
/// already begins with `91` and has twelve digits is kept. Anything else is
/// rejected rather than guessed.
pub fn normalize_whatsapp_phone(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let has_plus = trimmed.starts_with('+');
    let body = if has_plus { &trimmed[1..] } else { trimmed };
    if !body
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '-' | '(' | ')' | '.'))
    {
        return None;
    }
    let digits: String = body.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 15 {
        return None;
    }
    if has_plus {
        return (10..=15).contains(&digits.len()).then_some(digits);
    }
    match digits.len() {
        10 => Some(format!("91{digits}")),
        12 if digits.starts_with("91") => Some(digits),
        _ => None,
    }
}

/// A deliberately small email check: one `@`, a dot in the domain, and no
/// whitespace or control characters. The OS mail client does the final check.
pub fn is_plausible_email(raw: &str) -> bool {
    let email = raw.trim();
    if email.is_empty() || email.len() > 254 {
        return false;
    }
    if email
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>'))
    {
        return false;
    }
    let mut parts = email.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && !domain.starts_with('.')
        && !domain.ends_with('.')
        && !domain.contains(':')
        && !domain.contains('/')
        && !email.contains('?')
        && !email.contains('#')
}

/// Builds `https://wa.me/<digits>?text=<encoded message>`.
pub fn build_whatsapp_url(phone: &str, message: &str) -> Result<String, AppError> {
    let digits = normalize_whatsapp_phone(phone)
        .ok_or_else(|| field_err("phone", "Enter a valid phone number for WhatsApp."))?;
    if message.trim().is_empty() {
        return Err(field_err("message", "Enter a message to share."));
    }
    let text = percent_encode(&capped(message, MAX_MESSAGE_CHARS));
    Ok(format!("https://wa.me/{digits}?text={text}"))
}

/// Builds `mailto:<email>?subject=...&body=...`.
pub fn build_mailto_url(email: &str, subject: &str, body: &str) -> Result<String, AppError> {
    if !is_plausible_email(email) {
        return Err(field_err("email", "Enter a valid email address."));
    }
    if body.trim().is_empty() {
        return Err(field_err("message", "Enter a message to share."));
    }
    let subject = percent_encode(&capped(subject.trim(), MAX_SUBJECT_CHARS));
    let body = percent_encode(&capped(body, MAX_MESSAGE_CHARS));
    let addr = email.trim();
    if subject.is_empty() {
        Ok(format!("mailto:{addr}?body={body}"))
    } else {
        Ok(format!("mailto:{addr}?subject={subject}&body={body}"))
    }
}

/// The GST portal taxpayer search page opened by the G01 "Verify on GST
/// portal" action (the GSTIN is copied to the clipboard separately).
pub const GST_PORTAL_SEARCH_URL: &str = "https://services.gst.gov.in/services/searchtp";

/// Final allowlist gate for any URL the OS handler will open. Only an exact
/// `wa.me` host over HTTPS with a digits-only leading path, a `mailto:`
/// address, or the exact GST portal search page URL is accepted. Lookalike
/// hosts and every other scheme are refused.
pub fn validate_external_url(url: &str) -> Result<(), AppError> {
    if url.is_empty() || url.len() > 4096 {
        return Err(field_err("url", "The share link is not valid."));
    }
    if url
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"'))
    {
        return Err(field_err("url", "The share link is not valid."));
    }
    if let Some(rest) = url.strip_prefix("https://wa.me/") {
        // The path must start with a 10-15 digit number, and no userinfo,
        // port, backslash or extra host can appear before it.
        let digits_len = rest.chars().take_while(char::is_ascii_digit).count();
        return if (10..=15).contains(&digits_len) {
            Ok(())
        } else {
            Err(field_err("url", "The share link is not valid."))
        };
    }
    if let Some(rest) = url.strip_prefix("mailto:") {
        let address = rest.split('?').next().unwrap_or("");
        return if is_plausible_email(address) {
            Ok(())
        } else {
            Err(field_err("url", "The share link is not valid."))
        };
    }
    if url == GST_PORTAL_SEARCH_URL {
        return Ok(());
    }
    if crate::services::update::is_allowed_release_url(url) {
        return Ok(());
    }
    Err(field_err("url", "The share link is not valid."))
}

/// Validates that an exported PDF path may be revealed in the file manager.
pub fn validate_export_path(path: &str) -> Result<std::path::PathBuf, AppError> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.len() > 4096 || trimmed.chars().any(char::is_control) {
        return Err(field_err("path", "The file path is not valid."));
    }
    let candidate = std::path::PathBuf::from(trimmed);
    if !candidate.is_absolute() {
        return Err(field_err("path", "The file path is not valid."));
    }
    let is_pdf = candidate
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"));
    if !is_pdf {
        return Err(field_err("path", "Only saved PDF files can be shown."));
    }
    let canonical = candidate
        .canonicalize()
        .map_err(|_| field_err("path", "The saved file was not found."))?;
    if !canonical.is_file() {
        return Err(field_err("path", "The saved file was not found."));
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises_indian_and_international_phones() {
        assert_eq!(
            normalize_whatsapp_phone("9876543210").as_deref(),
            Some("919876543210")
        );
        assert_eq!(
            normalize_whatsapp_phone("+91 98765 43210").as_deref(),
            Some("919876543210")
        );
        assert_eq!(
            normalize_whatsapp_phone("919876543210").as_deref(),
            Some("919876543210")
        );
        assert_eq!(
            normalize_whatsapp_phone("+1 (202) 555-0123").as_deref(),
            Some("12025550123")
        );
        assert_eq!(normalize_whatsapp_phone("12345"), None);
        assert_eq!(normalize_whatsapp_phone("abc9876543210"), None);
        assert_eq!(normalize_whatsapp_phone(""), None);
    }

    #[test]
    fn builds_encoded_links() {
        let url = build_whatsapp_url("9876543210", "Invoice INV-1 & total ₹118").unwrap();
        assert!(url.starts_with("https://wa.me/919876543210?text="));
        assert!(url.contains("%20"));
        assert!(url.contains("%26"));
        assert!(url.contains("%E2%82%B9"));
        let mail = build_mailto_url("a@b.co", "Invoice INV-1", "Hello there").unwrap();
        assert_eq!(
            mail,
            "mailto:a@b.co?subject=Invoice%20INV-1&body=Hello%20there"
        );
    }

    #[test]
    fn caps_and_validates_message() {
        let long = "x".repeat(5000);
        let url = build_whatsapp_url("9876543210", &long).unwrap();
        assert!(url.len() < 2200, "message must be capped before encoding");
        assert!(build_whatsapp_url("9876543210", "   ").is_err());
        assert!(build_mailto_url("not-an-email", "s", "b").is_err());
    }

    #[test]
    fn rejects_dangerous_schemes_and_lookalike_hosts() {
        for bad in [
            "file:///C:/Windows/win.ini",
            "file://wa.me/919876543210",
            "javascript:alert(1)",
            "JAVASCRIPT:alert(1)",
            "http://wa.me/919876543210?text=hi",
            "https://wa.me.evil.com/919876543210",
            "https://wa.me@evil.com/919876543210",
            "https://evil.com/wa.me/919876543210",
            "https://wa.me:443/919876543210",
            "https://wa.me/\\@evil.com",
            "https://wa.me/short",
            "https://wa.me/919876543210 evil",
            "https://wa.me/https://evil.com",
            "mailto:a@b.co?body=x<script>",
            "mailto:not-an-email",
            "ftp://example.com/file",
            "http://services.gst.gov.in/services/searchtp",
            "https://services.gst.gov.in/services/searchtp?gstin=27AAPFU0939F1ZV",
            "https://services.gst.gov.in/services/searchtp/",
            "https://services.gst.gov.in/services/searchtp/../x",
            "https://services.gst.gov.in.evil.com/services/searchtp",
            "https://services.gst.gov.in@evil.com/services/searchtp",
            "https://evil.com/services.gst.gov.in/services/searchtp",
            " https://services.gst.gov.in/services/searchtp",
        ] {
            assert!(validate_external_url(bad).is_err(), "must reject {bad:?}");
        }
        assert!(validate_external_url("https://wa.me/919876543210?text=hello%20world").is_ok());
        assert!(validate_external_url("mailto:a@b.co?subject=Hi&body=There").is_ok());
        assert!(validate_external_url(GST_PORTAL_SEARCH_URL).is_ok());
    }

    #[test]
    fn allows_only_the_configured_release_host_for_update_fallback() {
        let good = format!(
            "{}v1.2.4/billify-1.2.4-android.apk",
            crate::services::update::RELEASE_HOST_PREFIX
        );
        assert!(validate_external_url(&good).is_ok());
        for bad in [
            "https://github.com/OTHER/billify-releases/releases/download/v1/app.apk",
            "https://evil.example/OWNER/billify-releases/releases/download/v1/app.apk",
            "https://github.com/OWNER/billify-releases/releases/download/v1/../app.apk",
            "https://github.com/OWNER/billify-releases/releases/download/v1/app.apk?x=1",
        ] {
            assert!(validate_external_url(bad).is_err(), "accepted {bad}");
        }
    }
}
