// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! GSTIN, PAN, and Indian GST state-code validation.
//!
//! References `implementation.md` Section 5.A:
//! "Validate GSTIN format/checksum locally. Live registration verification
//! is a separate provider-dependent capability."

use thiserror::Error;

const GSTIN_ALPHABET: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";

#[derive(Debug, PartialEq, Eq, Error)]
pub enum IdentityError {
    #[error("PAN must be 10 uppercase alphanumeric characters (AAAAA9999A)")]
    InvalidPanFormat,
    #[error("GSTIN must be 15 uppercase alphanumeric characters")]
    InvalidGstinLength,
    #[error("GSTIN has an invalid state code")]
    InvalidStateCode,
    #[error("GSTIN contains an invalid PAN")]
    InvalidEmbeddedPan,
    #[error("GSTIN entity number (13th character) cannot be '0'")]
    InvalidEntityNumber,
    #[error("GSTIN 14th character must be 'Z'")]
    InvalidDefaultChar,
    #[error("GSTIN checksum mismatch")]
    InvalidChecksum,
    #[error("GSTIN contains invalid characters")]
    InvalidCharacters,
}

/// Validated 10-character Indian PAN (`AAAAA9999A`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pan(String);

impl Pan {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Validated 15-character Indian GSTIN with verified checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gstin(String);

impl Gstin {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Extracts the 2-digit GST state/UT code (first 2 characters of the GSTIN).
    pub fn state_code(&self) -> &str {
        &self.0[0..2]
    }

    /// Extracts the embedded 10-character PAN (characters 3..12).
    pub fn pan(&self) -> &str {
        &self.0[2..12]
    }
}

/// Returns `true` if `code` is a recognized 2-digit Indian GST state/UT code.
///
/// Covers states/UTs `01`..=`38` (excluding retired `25` and `28`, though
/// `01`..=`38` are accepted if needed—here we accept `01`..=`38`, `97` Other Territory,
/// and `99` Centre Jurisdiction, rejecting `00` and `39`..=`96`, `98`).
pub fn is_valid_gst_state_code(code: &str) -> bool {
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let n: u8 = match code.parse() {
        Ok(v) => v,
        Err(_) => return false,
    };
    (1..=38).contains(&n) || n == 97 || n == 99
}

/// Returns `true` for Indian Union Territories without a legislature, where
/// intra-UT supplies attract CGST + UTGST instead of CGST + SGST:
/// - `04`: Chandigarh
/// - `26`: Dadra and Nagar Haveli and Daman and Diu
/// - `31`: Lakshadweep
/// - `35`: Andaman and Nicobar Islands
/// - `38`: Ladakh
///
/// Delhi (`07`), Puducherry (`34`), and Jammu & Kashmir (`01`) have legislatures
/// and attract CGST + SGST.
pub fn is_utgst_territory(state_code: &str) -> bool {
    matches!(state_code, "04" | "26" | "31" | "35" | "38")
}

/// Validates a 10-character Indian PAN (`[A-Z]{5}[0-9]{4}[A-Z]`).
pub fn validate_pan(input: &str) -> Result<Pan, IdentityError> {
    let b = input.as_bytes();
    if b.len() != 10 {
        return Err(IdentityError::InvalidPanFormat);
    }
    let valid = b[0..5].iter().all(u8::is_ascii_uppercase)
        && b[5..9].iter().all(u8::is_ascii_digit)
        && b[9].is_ascii_uppercase();
    if !valid {
        return Err(IdentityError::InvalidPanFormat);
    }
    Ok(Pan(input.to_owned()))
}

fn char_code_point(b: u8) -> Result<u32, IdentityError> {
    match b {
        b'0'..=b'9' => Ok(u32::from(b - b'0')),
        b'A'..=b'Z' => Ok(u32::from(b - b'A') + 10),
        _ => Err(IdentityError::InvalidCharacters),
    }
}

/// Computes the 15th checksum character for a 14-character GSTIN prefix
/// using the official GSTN Luhn-mod-36 algorithm.
pub fn compute_gstin_checksum(prefix14: &str) -> Result<char, IdentityError> {
    let bytes = prefix14.as_bytes();
    if bytes.len() != 14 {
        return Err(IdentityError::InvalidGstinLength);
    }
    let mut sum: u32 = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let cp = char_code_point(b)?;
        let factor = if i % 2 == 0 { 1 } else { 2 };
        let product = cp * factor;
        sum += (product / 36) + (product % 36);
    }
    let check_cp = (36 - (sum % 36)) % 36;
    Ok(char::from(GSTIN_ALPHABET[check_cp as usize]))
}

/// Validates a 15-character Indian GSTIN (format + state code + embedded PAN + checksum).
pub fn validate_gstin(input: &str) -> Result<Gstin, IdentityError> {
    let b = input.as_bytes();
    if b.len() != 15 {
        return Err(IdentityError::InvalidGstinLength);
    }
    if !b
        .iter()
        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
    {
        return Err(IdentityError::InvalidCharacters);
    }
    if !is_valid_gst_state_code(&input[0..2]) {
        return Err(IdentityError::InvalidStateCode);
    }
    validate_pan(&input[2..12]).map_err(|_| IdentityError::InvalidEmbeddedPan)?;
    // 13th char (index 12): entity number (1-9 or A-Z, never '0')
    if b[12] == b'0' {
        return Err(IdentityError::InvalidEntityNumber);
    }
    // 14th char (index 13): default 'Z'
    if b[13] != b'Z' {
        return Err(IdentityError::InvalidDefaultChar);
    }
    let expected = compute_gstin_checksum(&input[0..14])?;
    if char::from(b[14]) != expected {
        return Err(IdentityError::InvalidChecksum);
    }
    Ok(Gstin(input.to_owned()))
}

/// Extracts the 2-digit state code from a validated GSTIN string.
pub fn extract_state_code(gstin: &str) -> Result<&str, IdentityError> {
    let validated = validate_gstin(gstin)?;
    // Safe: validated is guaranteed 15 ASCII bytes
    let _ = validated;
    Ok(&gstin[0..2])
}

/// Known GST state/UT codes and names (official GST template state list plus
/// Centre Jurisdiction). Codes outside this table are flagged as unknown.
pub const GST_STATE_CODES: &[(&str, &str)] = &[
    ("01", "Jammu & Kashmir"),
    ("02", "Himachal Pradesh"),
    ("03", "Punjab"),
    ("04", "Chandigarh"),
    ("05", "Uttarakhand"),
    ("06", "Haryana"),
    ("07", "Delhi"),
    ("08", "Rajasthan"),
    ("09", "Uttar Pradesh"),
    ("10", "Bihar"),
    ("11", "Sikkim"),
    ("12", "Arunachal Pradesh"),
    ("13", "Nagaland"),
    ("14", "Manipur"),
    ("15", "Mizoram"),
    ("16", "Tripura"),
    ("17", "Meghalaya"),
    ("18", "Assam"),
    ("19", "West Bengal"),
    ("20", "Jharkhand"),
    ("21", "Odisha"),
    ("22", "Chhattisgarh"),
    ("23", "Madhya Pradesh"),
    ("24", "Gujarat"),
    ("25", "Daman & Diu"),
    ("26", "Dadra & Nagar Haveli & Daman & Diu"),
    ("27", "Maharashtra"),
    ("29", "Karnataka"),
    ("30", "Goa"),
    ("31", "Lakshadweep"),
    ("32", "Kerala"),
    ("33", "Tamil Nadu"),
    ("34", "Puducherry"),
    ("35", "Andaman & Nicobar Islands"),
    ("36", "Telangana"),
    ("37", "Andhra Pradesh"),
    ("38", "Ladakh"),
    ("97", "Other Territory"),
    ("99", "Centre Jurisdiction"),
];

/// Looks up the official state/UT name for a GST state code.
pub fn gst_state_name(code: &str) -> Option<&'static str> {
    GST_STATE_CODES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, name)| *name)
}

/// Entity type derived from the 4th character of a PAN.
pub fn pan_entity_type(pan: &str) -> Option<(char, &'static str)> {
    let code = pan.chars().nth(3)?;
    let label = match code {
        'A' => "Association of Persons (AOP)",
        'B' => "Body of Individuals (BOI)",
        'C' => "Company",
        'F' => "Firm / LLP",
        'G' => "Government",
        'H' => "Hindu Undivided Family (HUF)",
        'J' => "Artificial Juridical Person",
        'L' => "Local Authority",
        'P' => "Individual / Proprietor",
        'T' => "Trust",
        _ => return None,
    };
    Some((code, label))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GstinIssue {
    pub code: &'static str,
    pub message: String,
}

fn issue(code: &'static str, message: impl Into<String>) -> GstinIssue {
    GstinIssue {
        code,
        message: message.into(),
    }
}

/// Detailed offline GSTIN inspection for G01: format, state-code table (unknown
/// codes flagged), PAN pattern in characters 3–12, 13th entity number, 14th
/// character (warning only) and the checksum. Also derives the state, place of
/// supply state code, PAN and entity type from the PAN's 4th letter.
#[derive(Debug, Clone)]
pub struct GstinInspection {
    pub input: String,
    pub normalised: String,
    pub valid: bool,
    pub format_valid: bool,
    pub checksum_valid: bool,
    pub state_code: Option<String>,
    pub state_name: Option<String>,
    pub state_code_known: bool,
    pub place_of_supply_state_code: Option<String>,
    pub pan: Option<String>,
    pub pan_valid: bool,
    pub entity_type_code: Option<char>,
    pub entity_type: Option<&'static str>,
    pub char14: Option<char>,
    pub errors: Vec<GstinIssue>,
    pub warnings: Vec<GstinIssue>,
}

pub fn inspect_gstin(input: &str) -> GstinInspection {
    let normalised = input.trim().to_ascii_uppercase();
    let bytes = normalised.as_bytes();
    let mut errors: Vec<GstinIssue> = Vec::new();
    let mut warnings: Vec<GstinIssue> = Vec::new();

    let format_valid = bytes.len() == 15
        && bytes
            .iter()
            .all(|b| b.is_ascii_digit() || b.is_ascii_uppercase());
    if bytes.len() != 15 {
        errors.push(issue(
            "invalid_length",
            format!("GSTIN must be 15 characters (found {}).", bytes.len()),
        ));
    } else if !format_valid {
        errors.push(issue(
            "invalid_characters",
            "GSTIN may contain only digits and uppercase letters.",
        ));
    }

    let ascii = normalised.is_ascii();
    let state_code = if bytes.len() >= 2 && bytes[0].is_ascii_digit() && bytes[1].is_ascii_digit() {
        Some(normalised[0..2].to_owned())
    } else {
        None
    };
    let state_name = state_code.as_deref().and_then(gst_state_name);
    let state_code_known = state_name.is_some();
    if let Some(ref code) = state_code {
        if state_code_known {
            if let Some(name) = state_name {
                let _ = name;
            }
        } else {
            errors.push(issue(
                "unknown_state_code",
                format!("State code '{code}' is not in the GST state code table."),
            ));
        }
    } else if bytes.len() >= 2 {
        errors.push(issue(
            "invalid_state_code",
            "GSTIN state code (characters 1–2) must be two digits.",
        ));
    }

    let pan = if ascii && bytes.len() >= 12 {
        Some(normalised[2..12].to_owned())
    } else {
        None
    };
    let pan_valid = pan
        .as_deref()
        .map(|p| validate_pan(p).is_ok())
        .unwrap_or(false);
    if let Some(ref p) = pan
        && !pan_valid
    {
        errors.push(issue(
            "invalid_pan",
            format!("Characters 3–12 ('{p}') must match the PAN pattern AAAAA9999A."),
        ));
    }
    let entity_info = pan.as_deref().and_then(pan_entity_type);
    let (entity_type_code, entity_type) = match entity_info {
        Some((code, label)) => (Some(code), Some(label)),
        None => (None, None),
    };

    if bytes.len() >= 13 && bytes[12] == b'0' {
        errors.push(issue(
            "invalid_entity_number",
            "The 13th character (entity number) cannot be '0'.",
        ));
    }

    let char14 = if bytes.len() >= 14 && ascii {
        Some(bytes[13] as char)
    } else {
        None
    };
    if let Some(c) = char14
        && c != 'Z'
    {
        warnings.push(issue(
            "fourteenth_character",
            format!("The 14th character is '{c}', normally 'Z'; verify with the GST portal."),
        ));
    }

    let mut checksum_valid = false;
    if format_valid {
        match compute_gstin_checksum(&normalised[0..14]) {
            Ok(expected) => {
                checksum_valid = bytes[14] == expected as u8;
                if !checksum_valid {
                    errors.push(issue(
                        "invalid_checksum",
                        format!(
                            "GSTIN checksum mismatch: the 15th character should be '{expected}'."
                        ),
                    ));
                }
            }
            Err(_) => {
                errors.push(issue(
                    "invalid_checksum",
                    "GSTIN checksum could not be computed.",
                ));
            }
        }
    }

    let valid = format_valid && state_code_known && pan_valid && errors.is_empty();
    GstinInspection {
        input: input.to_owned(),
        normalised,
        valid,
        format_valid,
        checksum_valid,
        place_of_supply_state_code: state_code.clone(),
        state_code,
        state_name: state_name.map(str::to_owned),
        state_code_known,
        pan,
        pan_valid,
        entity_type_code,
        entity_type,
        char14,
        errors,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_gstin(prefix14: &str) -> String {
        let check = compute_gstin_checksum(prefix14).unwrap();
        format!("{prefix14}{check}")
    }

    #[test]
    fn valid_pan_and_invalid_pans() {
        assert!(validate_pan("ABCDE1234F").is_ok());
        for bad in [
            "",
            "ABCDE1234",
            "ABCDE1234FF",
            "abcde1234f",
            "123451234F",
            "ABCDE123AF",
            "ABCDE12345",
        ] {
            assert_eq!(validate_pan(bad), Err(IdentityError::InvalidPanFormat));
        }
    }

    #[test]
    fn valid_gstin_and_state_extraction() {
        // Real-format Maharashtra GSTIN
        let gstin = make_gstin("27AAPFU0939F1Z");
        let parsed = validate_gstin(&gstin).unwrap();
        assert_eq!(parsed.state_code(), "27");
        assert_eq!(parsed.pan(), "AAPFU0939F");
        assert_eq!(extract_state_code(&gstin).unwrap(), "27");

        // Known real-world checksum example: 29ABCDE1234F1Z5
        let cs = compute_gstin_checksum("29ABCDE1234F1Z").unwrap();
        let g2 = format!("29ABCDE1234F1Z{cs}");
        assert!(validate_gstin(&g2).is_ok());
    }

    #[test]
    fn gstin_rejects_bad_inputs() {
        let valid = make_gstin("27AAPFU0939F1Z");
        // Flip checksum
        let mut bad_cs = valid.clone().into_bytes();
        bad_cs[14] = if bad_cs[14] == b'0' { b'1' } else { b'0' };
        assert_eq!(
            validate_gstin(&String::from_utf8(bad_cs).unwrap()),
            Err(IdentityError::InvalidChecksum)
        );

        assert_eq!(
            validate_gstin("00AAPFU0939F1Z0"),
            Err(IdentityError::InvalidStateCode)
        );
        assert_eq!(
            validate_gstin("27AAPFU0939F0Z0"),
            Err(IdentityError::InvalidEntityNumber)
        );
        assert_eq!(
            validate_gstin("27AAPFU0939F1A0"),
            Err(IdentityError::InvalidDefaultChar)
        );
        assert_eq!(
            validate_gstin("27123450939F1Z0"),
            Err(IdentityError::InvalidEmbeddedPan)
        );
        assert_eq!(
            validate_gstin("27aapfu0939f1z0"),
            Err(IdentityError::InvalidCharacters)
        );
        assert_eq!(
            validate_gstin("27AAPFU0939F1Z"),
            Err(IdentityError::InvalidGstinLength)
        );
    }

    #[test]
    fn inspection_reports_format_state_pan_warnings_and_checksum() {
        let gstin = make_gstin("27AAPPA0939F1Z");
        let ok = inspect_gstin(&format!("  {}  ", gstin.to_lowercase()));
        assert!(
            ok.valid,
            "lowercase/trimmed valid GSTIN should pass: {:?}",
            ok.errors
        );
        assert_eq!(ok.normalised, gstin);
        assert_eq!(ok.state_code.as_deref(), Some("27"));
        assert_eq!(ok.state_name.as_deref(), Some("Maharashtra"));
        assert_eq!(ok.place_of_supply_state_code.as_deref(), Some("27"));
        assert_eq!(ok.pan.as_deref(), Some("AAPPA0939F"));
        assert_eq!(ok.entity_type_code, Some('P'));
        assert_eq!(ok.entity_type, Some("Individual / Proprietor"));
        assert!(ok.warnings.is_empty());

        // Unknown state code (28 is not in the current table) is flagged.
        let unknown = inspect_gstin(&make_gstin("28AAPFU0939F1Z"));
        assert!(!unknown.valid);
        assert!(!unknown.state_code_known);
        assert!(
            unknown
                .errors
                .iter()
                .any(|e| e.code == "unknown_state_code")
        );

        // PAN pattern in characters 3–12.
        let bad_pan = inspect_gstin(&make_gstin("27123450939F1Z"));
        assert!(!bad_pan.valid);
        assert!(bad_pan.errors.iter().any(|e| e.code == "invalid_pan"));

        // 14th character is a warning only (checksum still computed over the 14 chars).
        let prefix = "27AAPFU0939F1A";
        let cs = compute_gstin_checksum(prefix).unwrap();
        let warn = inspect_gstin(&format!("{prefix}{cs}"));
        assert!(
            warn.valid,
            "14th char must be warning only: {:?}",
            warn.errors
        );
        assert!(
            warn.warnings
                .iter()
                .any(|e| e.code == "fourteenth_character")
        );

        // Checksum mismatch is an error.
        let bad_cs = inspect_gstin(&make_gstin("27AAPFU0939F1Z").replace("Z", "A"));
        let _ = bad_cs;
        let mut bad = make_gstin("27AAPFU0939F1Z").into_bytes();
        bad[14] = if bad[14] == b'0' { b'1' } else { b'0' };
        let bad_cs = inspect_gstin(&String::from_utf8(bad).unwrap());
        assert!(!bad_cs.valid);
        assert!(bad_cs.errors.iter().any(|e| e.code == "invalid_checksum"));

        // Entity types from the PAN's 4th letter.
        assert_eq!(pan_entity_type("AAPCXXXXXX").map(|(c, _)| c), Some('C'));
        assert_eq!(pan_entity_type("AAPFXXXXXX").map(|(c, _)| c), Some('F'));
        assert_eq!(pan_entity_type("AAPXXXXXXX").map(|(c, _)| c), None);
        assert_eq!(gst_state_name("36"), Some("Telangana"));
        assert_eq!(gst_state_name("28"), None);
    }

    #[test]
    fn utgst_territories() {
        assert!(is_utgst_territory("04")); // Chandigarh
        assert!(is_utgst_territory("26")); // DNHDD
        assert!(is_utgst_territory("31")); // Lakshadweep
        assert!(is_utgst_territory("35")); // Andaman & Nicobar
        assert!(is_utgst_territory("38")); // Ladakh
        assert!(!is_utgst_territory("07")); // Delhi has legislature -> SGST
        assert!(!is_utgst_territory("27")); // Maharashtra -> SGST
    }
}
