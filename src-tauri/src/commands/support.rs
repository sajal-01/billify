use std::{sync::Arc, time::Duration};

use serde::Deserialize;
#[cfg(not(gintee_release))]
use serde::Serialize;
use specta::Type;
#[cfg(not(gintee_release))]
use tauri::AppHandle;
use tauri::State;

use crate::services::{AppError, automation::Automation};

#[cfg(not(gintee_release))]
const INDEX: &str = include_str!(concat!(env!("OUT_DIR"), "/support-index.tsv"));
#[cfg(not(gintee_release))]
const REPOSITORY_DOCS: &str = "https://github.com/sajal-01/billify/blob/main/documentation/";
const SUPPORT_RECIPIENT_ENV: &str = "APP_TECH_SUPPORT_EMAIL";

#[cfg(not(gintee_release))]
#[derive(Serialize, Type)]
pub struct SupportArticle {
    title: String,
    url: String,
    before: String,
    matched: String,
    after: String,
}

#[cfg(not(gintee_release))]
fn docs_base_url() -> Option<String> {
    if let Some(base) = setting("GINTEE_DOCS_BASE_URL")
        && let Ok(url) = url::Url::parse(&base)
        && url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
    {
        return Some(base.trim_end_matches('/').to_owned());
    }
    None
}

#[cfg(not(gintee_release))]
fn article_url(file: &str, base: Option<&str>) -> String {
    match base {
        Some(base) => format!("{base}/{}.html", file.trim_end_matches(".md")),
        None => format!("{REPOSITORY_DOCS}{file}"),
    }
}

#[cfg(not(gintee_release))]
fn excerpt(line: &str, needle: &str) -> Option<(String, String, String)> {
    let start = line
        .as_bytes()
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle.as_bytes()))?;
    let end = start + needle.len();
    let budget = 98usize.saturating_sub(needle.chars().count());
    let available_before = line[..start].chars().count();
    let available_after = line[end..].chars().count();
    let keep_before =
        available_before.min((budget / 2).max(budget.saturating_sub(available_after)));
    let keep_after = available_after.min(budget - keep_before);
    let left = line[..start]
        .char_indices()
        .rev()
        .nth(keep_before.saturating_sub(1))
        .filter(|_| keep_before > 0)
        .map_or(start, |(offset, _)| offset);
    let right = end
        + line[end..]
            .char_indices()
            .nth(keep_after)
            .map_or(line.len() - end, |(offset, _)| offset);
    Some((
        format!("{}{}", if left > 0 { "…" } else { "" }, &line[left..start]),
        line[start..end].to_owned(),
        format!(
            "{}{}",
            &line[end..right],
            if right < line.len() { "…" } else { "" }
        ),
    ))
}

#[cfg(not(gintee_release))]
#[tauri::command]
#[specta::specta]
pub async fn search_support_docs(query: String) -> Vec<SupportArticle> {
    let needle = query.trim();
    if needle.chars().count() < 2 || needle.chars().count() > 80 {
        return Vec::new();
    }
    let base = docs_base_url();
    let mut file = "";
    let mut title = "";
    let mut found = false;
    let mut results = Vec::new();
    for line in INDEX.lines() {
        if let Some((new_file, new_title)) = line
            .strip_prefix('\t')
            .and_then(|line| line.split_once('\t'))
        {
            file = new_file;
            title = new_title;
            found = false;
        }
        if !found && let Some((before, matched, after)) = excerpt(line, needle) {
            results.push(SupportArticle {
                title: title.into(),
                url: article_url(file, base.as_deref()),
                before,
                matched,
                after,
            });
            found = true;
            if results.len() == 12 {
                break;
            }
        }
    }
    results
}

#[cfg(not(gintee_release))]
#[tauri::command]
#[specta::specta]
pub async fn open_support_doc(app: AppHandle, url: String) -> Result<(), AppError> {
    let base = docs_base_url();
    if !INDEX
        .lines()
        .filter_map(|line| line.strip_prefix('\t')?.split_once('\t'))
        .any(|(file, _)| article_url(file, base.as_deref()) == url)
    {
        return Err(error(
            "INVALID_DOC",
            "This documentation link is unavailable.",
        ));
    }
    #[cfg(desktop)]
    {
        let _ = app;
        tauri::async_runtime::spawn_blocking(move || super::open_via_os_handler(&url))
            .await
            .map_err(|_| AppError::internal("support_browser"))?
            .map_err(|_| AppError::internal("support_browser"))
    }
    #[cfg(target_os = "android")]
    return super::update::open_android_browser(&app, &url);
    #[cfg(not(any(desktop, target_os = "android")))]
    {
        let _ = app;
        Err(error(
            "BROWSER_UNAVAILABLE",
            "Open this link in your browser.",
        ))
    }
}

#[derive(Deserialize, Type)]
pub struct SupportTicket {
    email: String,
    subject: String,
    description: String,
    request_id: String,
}

fn error(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

fn setting(name: &str) -> Option<String> {
    let value = std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty());
    #[cfg(billify_dev)]
    return value.or_else(|| {
        let file =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../.env.local")).ok()?;
        file.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == name)
            .map(|(_, value)| value.trim().trim_matches('\x22').to_owned())
            .filter(|value| !value.is_empty())
    });
    #[cfg(not(billify_dev))]
    value
}

fn valid_email(value: &str) -> bool {
    value.len() <= 254
        && value.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty()
                && name.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || b".!#$%&'*+-/=?^_`{|}~".contains(&byte)
                })
                && host.contains('.')
                && host.split('.').all(|part| {
                    !part.is_empty()
                        && !part.starts_with('-')
                        && !part.ends_with('-')
                        && part
                            .bytes()
                            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
                })
        })
}

#[tauri::command]
#[specta::specta]
pub async fn send_support_ticket(
    automation: State<'_, Arc<Automation>>,
    input: SupportTicket,
) -> Result<(), AppError> {
    let email = input.email.trim();
    let subject = input.subject.trim();
    let description = input.description.trim();
    if !valid_email(email)
        || !(3..=250).contains(&subject.chars().count())
        || subject.chars().any(char::is_control)
        || !(10..=8000).contains(&description.chars().count())
        || uuid::Uuid::parse_str(&input.request_id).is_err()
    {
        return Err(error(
            "INVALID_TICKET",
            "Enter a valid reply email, subject and description.",
        ));
    }
    let offline = || {
        error(
            "SUPPORT_OFFLINE",
            "Check your connection and turn on internet access using the header toggle.",
        )
    };
    automation.require_online().map_err(|_| offline())?;
    if super::automation::check_connectivity(&automation)
        .await?
        .connectivity
        == "unreachable"
    {
        return Err(offline());
    }
    let key = setting("MAIL_SERVER_API_KEY")
        .ok_or_else(|| error("SUPPORT_CONFIG", "Support email is not configured."))?;
    let from = setting("MAIL_SERVER_SENDER_EMAIL")
        .filter(|email| valid_email(email))
        .ok_or_else(|| error("SUPPORT_CONFIG", "Support email is not configured."))?;
    let recipient = setting(SUPPORT_RECIPIENT_ENV)
        .filter(|email| valid_email(email))
        .ok_or_else(|| error("SUPPORT_CONFIG", "The support recipient is not configured."))?;
    let payload = serde_json::json!({
        "from": from,
        "to": [recipient],
        "reply_to": email,
        "subject": format!("[Gintee Support] {subject}"),
        "text": description
    });
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| AppError::internal("support_client"))?;
    let response = automation
        .online_request(
            client
                .post("https://api.resend.com/emails")
                .bearer_auth(key)
                .header("Idempotency-Key", &input.request_id)
                .header("Content-Type", "application/json")
                .body(payload.to_string())
                .send(),
        )
        .await
        .map_err(|_| offline())?
        .map_err(|err| {
            if err.is_connect() {
                offline()
            } else {
                error(
                    "SUPPORT_UNCONFIRMED",
                    "Delivery could not be confirmed. Retry with the same details.",
                )
            }
        })?;
    if !response.status().is_success() {
        return Err(error(
            "SUPPORT_REJECTED",
            "Support email could not be sent. Try again later.",
        ));
    }
    Ok(())
}

#[cfg(all(test, not(gintee_release)))]
mod tests {
    use super::excerpt;
    #[test]
    fn excerpts_highlight_a_case_insensitive_phrase_inside_unicode_text() {
        let line = format!("{} BACKUP FILE {}", "₹".repeat(90), "é".repeat(90));
        let (before, matched, after) = excerpt(&line, "backup file").unwrap();
        assert_eq!(matched, "BACKUP FILE");
        assert_eq!(format!("{before}{matched}{after}").chars().count(), 100);
        assert!(excerpt(&line, "backup  file").is_none());
    }
}
