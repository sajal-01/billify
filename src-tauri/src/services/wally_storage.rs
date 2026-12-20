// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Separate stores; none is attached to the ledger connection or included in its snapshot.

use super::{AppError, wally_extract};
use crate::db::Database;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub const MAX_INVOICE_BYTES: usize = 5 * 1024 * 1024;
const REVIEW_TTL: i64 = 24 * 3600;
const DICTATION_TTL: i64 = 24 * 3600;
const DICTATION_FILE: &str = "dictation.sqlite";

const MEMORY_SCHEMA: &str = "
CREATE TABLE preferences (
    business_id TEXT NOT NULL, user_id TEXT NOT NULL,
    reply_style TEXT CHECK(reply_style IN ('concise', 'detailed')),
    reuse_chat_context INTEGER CHECK(reuse_chat_context IN (0, 1)),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY(business_id,user_id)
) STRICT;";

const CONTEXT_SCHEMA: &str = "
CREATE TABLE sessions (
    business_id TEXT NOT NULL, user_id TEXT NOT NULL, conversation_id TEXT NOT NULL,
    summary TEXT NOT NULL DEFAULT '' CHECK(length(summary) <= 480),
    latest_intent TEXT NOT NULL DEFAULT '' CHECK(length(latest_intent) <= 240),
    tools_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(tools_json)),
    record_refs_json TEXT NOT NULL DEFAULT '[]' CHECK(json_valid(record_refs_json)),
    updated_at INTEGER NOT NULL,
    UNIQUE(business_id,user_id,conversation_id)
) STRICT;
CREATE INDEX sessions_recent ON sessions(business_id,user_id,updated_at DESC);
CREATE VIRTUAL TABLE session_search USING fts5(latest_intent, summary, content='sessions', content_rowid='rowid', tokenize='unicode61');
CREATE TRIGGER sessions_insert AFTER INSERT ON sessions BEGIN
    INSERT INTO session_search(rowid, latest_intent, summary) VALUES(new.rowid,new.latest_intent,new.summary);
END;
CREATE TRIGGER sessions_delete AFTER DELETE ON sessions BEGIN
    INSERT INTO session_search(session_search,rowid,latest_intent,summary) VALUES('delete',old.rowid,old.latest_intent,old.summary);
END;
CREATE TRIGGER sessions_update AFTER UPDATE ON sessions BEGIN
    INSERT INTO session_search(session_search,rowid,latest_intent,summary) VALUES('delete',old.rowid,old.latest_intent,old.summary);
    INSERT INTO session_search(rowid,latest_intent,summary) VALUES(new.rowid,new.latest_intent,new.summary);
END;
CREATE TABLE workflow_usage (
    business_id TEXT NOT NULL, user_id TEXT NOT NULL, toolchain TEXT NOT NULL CHECK(json_valid(toolchain)),
    uses INTEGER NOT NULL CHECK(uses > 0), last_used INTEGER NOT NULL,
    PRIMARY KEY(business_id,user_id,toolchain)
) STRICT;";

const DOCUMENT_SCHEMA: &str = "
CREATE TABLE invoice_reviews (
    id TEXT PRIMARY KEY NOT NULL,
    business_id TEXT NOT NULL, user_id TEXT NOT NULL, conversation_id TEXT NOT NULL,
    file_name TEXT NOT NULL CHECK(length(file_name) <= 180),
    review_json TEXT NOT NULL CHECK(json_valid(review_json)),
    created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL CHECK(expires_at > created_at)
) STRICT;
CREATE INDEX invoice_reviews_owner ON invoice_reviews(business_id,user_id,conversation_id);
CREATE INDEX invoice_reviews_expiry ON invoice_reviews(expires_at);";

const DICTATION_SCHEMA: &str = "
CREATE TABLE dictation_snapshots (
    business_id TEXT NOT NULL, user_id TEXT NOT NULL, id TEXT NOT NULL,
    transcript TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL CHECK(duration_seconds BETWEEN 0 AND 4294967295),
    language TEXT NOT NULL CHECK(language IN ('en-IN', 'hi-IN')),
    expires_at INTEGER NOT NULL,
    PRIMARY KEY(business_id,user_id)
) STRICT;";

#[derive(Clone)]
pub struct WallyStorage {
    persistent: PathBuf,
    disposable: PathBuf,
}

#[derive(Clone)]
pub struct StoreScope {
    business: String,
    user: String,
}

#[derive(Debug, Default, Serialize, Deserialize, Type, PartialEq, Eq)]
pub struct WallyPreferences {
    pub reply_style: Option<String>,
    pub reuse_chat_context: Option<bool>,
}

#[derive(Deserialize, Type)]
#[serde(deny_unknown_fields)]
pub struct WallyDictationInput {
    pub id: String,
    pub transcript: String,
    pub duration_seconds: u32,
    pub language: WallyDictationLanguage,
}

#[derive(Deserialize, Type)]
pub enum WallyDictationLanguage {
    #[serde(rename = "en-IN")]
    EnIn,
    #[serde(rename = "hi-IN")]
    HiIn,
}

#[derive(Debug, Serialize, Type)]
pub struct InvoiceReviewRef {
    pub id: String,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct InvoiceReview {
    pub id: String,
    pub conversation_id: String,
    pub file_name: String,
    pub expires_at: u32,
    pub supplier_name: Option<String>,
    pub supplier_gstin: Option<String>,
    pub invoice_number: Option<String>,
    pub invoice_date: Option<String>,
    pub vendor_id: Option<String>,
    pub lines: Vec<InvoiceReviewLine>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Type)]
pub struct InvoiceReviewLine {
    pub item_name: String,
    pub item_id: Option<String>,
    pub quantity: String,
    pub unit_price: Option<String>,
}

#[derive(Debug, Serialize)]
struct ContextHit {
    conversation_id: String,
    summary: String,
    tools: serde_json::Value,
    record_refs: serde_json::Value,
}

pub struct TurnContext {
    pub reply_style: Option<String>,
    pub retrieved: String,
    pub preferred_tools: Vec<String>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn invalid(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

fn dictation_id(id: &str) -> Result<String, AppError> {
    uuid::Uuid::parse_str(id)
        .map(|id| id.to_string())
        .map_err(|_| invalid("INVALID_INPUT", "Use a valid dictation session UUID."))
}

fn purge_dictation_rows(conn: &Connection, time: i64) -> Result<(), AppError> {
    conn.execute(
        "DELETE FROM dictation_snapshots WHERE expires_at <= ?1",
        [time],
    )
    .map_err(db_error)?;
    Ok(())
}

fn db_error(_: rusqlite::Error) -> AppError {
    AppError::internal("wally_local_store")
}

fn open(dir: &Path, file: &str, schema: &str, disposable: bool) -> Result<Connection, AppError> {
    std::fs::create_dir_all(dir).map_err(|_| AppError::internal("wally_store_dir"))?;
    let mut conn = Connection::open_with_flags(
        dir.join(file),
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )
    .map_err(db_error)?;
    conn.busy_timeout(Duration::from_secs(3))
        .map_err(db_error)?;
    if disposable {
        // Avoid a disk journal and temp spill for disposable data.
        conn.execute_batch(
            "PRAGMA journal_mode=MEMORY; PRAGMA temp_store=MEMORY; PRAGMA secure_delete=ON;",
        )
        .map_err(db_error)?;
    } else {
        conn.execute_batch("PRAGMA secure_delete=ON;")
            .map_err(db_error)?;
    }
    let version: u32 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(db_error)?;
    if version != 1 {
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        match tx
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .map_err(db_error)?
        {
            0 => {
                tx.execute_batch(schema).map_err(db_error)?;
                tx.pragma_update(None, "user_version", 1)
                    .map_err(db_error)?;
            }
            1 => {}
            _ => {
                return Err(invalid(
                    "WALLY_STORE_VERSION",
                    "This Wally data store needs a newer version of Billify.",
                ));
            }
        }
        tx.commit().map_err(db_error)?;
    }
    Ok(conn)
}

impl StoreScope {
    pub(crate) fn signed_in(db: &Database, auth: &super::auth::Auth) -> Result<Self, AppError> {
        let user = auth
            .session()?
            .user
            .ok_or_else(super::auth::authentication_required)?
            .id;
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let business = conn
            .query_row("SELECT id FROM business_profile LIMIT 1", [], |row| {
                row.get(0)
            })
            .optional()
            .map_err(db_error)?
            .ok_or_else(|| {
                invalid(
                    "WALLY_SETUP",
                    "Complete business setup before using this Wally feature.",
                )
            })?;
        Ok(Self { business, user })
    }
}

impl WallyStorage {
    pub fn new(app_data: &Path, app_cache: &Path) -> Self {
        Self {
            persistent: app_data.join("wally-context"),
            disposable: app_cache.join("wally-documents"),
        }
    }
    fn memory(&self) -> Result<Connection, AppError> {
        open(&self.persistent, "preferences.sqlite", MEMORY_SCHEMA, false)
    }
    fn context(&self) -> Result<Connection, AppError> {
        open(&self.persistent, "retrieval.sqlite", CONTEXT_SCHEMA, false)
    }
    fn documents(&self) -> Result<Connection, AppError> {
        open(&self.disposable, "reviews.sqlite", DOCUMENT_SCHEMA, true)
    }

    fn dictation(&self) -> Result<Connection, AppError> {
        open(&self.disposable, DICTATION_FILE, DICTATION_SCHEMA, true)
    }

    pub fn save_dictation(
        &self,
        scope: &StoreScope,
        input: WallyDictationInput,
    ) -> Result<(), AppError> {
        let id = dictation_id(&input.id)?;
        let language = match input.language {
            WallyDictationLanguage::EnIn => "en-IN",
            WallyDictationLanguage::HiIn => "hi-IN",
        };
        let mut conn = self.dictation()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let time = now();
        purge_dictation_rows(&tx, time)?;
        tx.execute(
            "DELETE FROM dictation_snapshots WHERE business_id=?1 AND user_id=?2",
            params![scope.business, scope.user],
        )
        .map_err(db_error)?;
        tx.execute(
            "INSERT INTO dictation_snapshots (business_id,user_id,id,transcript,duration_seconds,language,expires_at)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![scope.business, scope.user, id, input.transcript, input.duration_seconds, language, time + DICTATION_TTL],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)
    }

    pub fn discard_dictation(&self, scope: &StoreScope, id: &str) -> Result<(), AppError> {
        let id = dictation_id(id)?;
        self.dictation()?
            .execute(
                "DELETE FROM dictation_snapshots WHERE business_id=?1 AND user_id=?2 AND id=?3",
                params![scope.business, scope.user, id],
            )
            .map_err(db_error)?;
        Ok(())
    }

    pub fn purge_expired_dictation(&self) -> Result<(), AppError> {
        if !self
            .disposable
            .join(DICTATION_FILE)
            .try_exists()
            .map_err(|_| AppError::internal("wally_local_store"))?
        {
            return Ok(());
        }
        purge_dictation_rows(&self.dictation()?, now())
    }

    pub fn purge_expired(&self) -> Result<(), AppError> {
        self.documents()?
            .execute(
                "DELETE FROM invoice_reviews WHERE expires_at <= ?1",
                [now()],
            )
            .map_err(db_error)?;
        Ok(())
    }

    pub fn preferences(&self, scope: &StoreScope) -> Result<WallyPreferences, AppError> {
        Ok(self.memory()?.query_row(
            "SELECT reply_style,reuse_chat_context FROM preferences WHERE business_id=?1 AND user_id=?2",
            params![scope.business, scope.user], |r| Ok(WallyPreferences { reply_style: r.get(0)?, reuse_chat_context: r.get(1)? }),
        ).optional().map_err(db_error)?.unwrap_or_default())
    }

    pub fn set_preferences(
        &self,
        scope: &StoreScope,
        input: WallyPreferences,
    ) -> Result<WallyPreferences, AppError> {
        if input
            .reply_style
            .as_deref()
            .is_some_and(|style| !matches!(style, "concise" | "detailed"))
        {
            return Err(invalid(
                "INVALID_INPUT",
                "Choose concise, detailed, or the default reply style.",
            ));
        }
        let conn = self.memory()?;
        if input.reply_style.is_none() && input.reuse_chat_context.is_none() {
            conn.execute(
                "DELETE FROM preferences WHERE business_id=?1 AND user_id=?2",
                params![scope.business, scope.user],
            )
            .map_err(db_error)?;
        } else {
            conn.execute("INSERT INTO preferences VALUES(?1,?2,?3,?4,?5) ON CONFLICT(business_id,user_id) DO UPDATE SET reply_style=excluded.reply_style,reuse_chat_context=excluded.reuse_chat_context,updated_at=excluded.updated_at",
                params![scope.business, scope.user, input.reply_style, input.reuse_chat_context, now()]).map_err(db_error)?;
        }
        if input.reuse_chat_context == Some(false) {
            let mut context = self.context()?;
            let tx = context.transaction().map_err(db_error)?;
            tx.execute("UPDATE sessions SET summary='',latest_intent='',tools_json='[]',record_refs_json='[]' WHERE business_id=?1 AND user_id=?2", params![scope.business,scope.user]).map_err(db_error)?;
            tx.execute(
                "DELETE FROM workflow_usage WHERE business_id=?1 AND user_id=?2",
                params![scope.business, scope.user],
            )
            .map_err(db_error)?;
            tx.commit().map_err(db_error)?;
        }
        Ok(input)
    }

    pub fn index_session(&self, scope: &StoreScope, id: &str) -> Result<(), AppError> {
        self.context()?.execute("INSERT OR IGNORE INTO sessions(business_id,user_id,conversation_id,updated_at) VALUES(?1,?2,?3,?4)",
            params![scope.business, scope.user, id, now()]).map_err(db_error)?;
        Ok(())
    }

    pub fn remember_turn(
        &self,
        scope: &StoreScope,
        id: &str,
        prompt: &str,
        tools: &[String],
        parts: &[agent_core::Part],
    ) -> Result<(), AppError> {
        if self.preferences(scope)?.reuse_chat_context == Some(false) {
            return self.index_session(scope, id);
        }
        let intent = compact(prompt, 240);
        let names = tools
            .iter()
            .take(12)
            .map(String::as_str)
            .collect::<Vec<_>>();
        let refs = parts
            .iter()
            .filter_map(|part| match part {
                agent_core::Part::DocumentRef {
                    doc_type,
                    id,
                    version,
                    ..
                } => Some(serde_json::json!({"type":doc_type,"id":id,"version":version})),
                _ => None,
            })
            .take(6)
            .collect::<Vec<_>>();
        let mut summary = if names.is_empty() {
            format!("Latest request: {intent}")
        } else {
            compact(
                &format!(
                    "Latest request: {intent}. Successful tool sequence: {}",
                    names.join(", ")
                ),
                480,
            )
        };
        let tools = serde_json::json!(names).to_string();
        let mut conn = self.context()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let previous: Option<String> = tx.query_row("SELECT latest_intent FROM sessions WHERE business_id=?1 AND user_id=?2 AND conversation_id=?3", params![scope.business, scope.user, id], |r| r.get(0)).optional().map_err(db_error)?;
        if let Some(previous) = previous.filter(|old| !old.is_empty() && old != &intent) {
            summary = compact(&format!("{summary} Previous request: {previous}"), 480);
        }
        tx.execute("INSERT INTO sessions(business_id,user_id,conversation_id,summary,latest_intent,tools_json,record_refs_json,updated_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(business_id,user_id,conversation_id) DO UPDATE SET summary=excluded.summary,latest_intent=excluded.latest_intent,tools_json=excluded.tools_json,record_refs_json=excluded.record_refs_json,updated_at=excluded.updated_at",
            params![scope.business, scope.user, id, summary, intent, tools, serde_json::json!(refs).to_string(), now()]).map_err(db_error)?;
        if !names.is_empty() {
            tx.execute("INSERT INTO workflow_usage VALUES(?1,?2,?3,1,?4) ON CONFLICT(business_id,user_id,toolchain) DO UPDATE SET uses=uses+1,last_used=excluded.last_used",
                params![scope.business, scope.user, tools, now()]).map_err(db_error)?;
            tx.execute("DELETE FROM workflow_usage WHERE business_id=?1 AND user_id=?2 AND toolchain NOT IN (SELECT toolchain FROM workflow_usage WHERE business_id=?1 AND user_id=?2 ORDER BY last_used DESC,toolchain LIMIT 64)", params![scope.business, scope.user]).map_err(db_error)?;
        }
        tx.commit().map_err(db_error)
    }

    pub fn turn_context(
        &self,
        db: &Database,
        scope: &StoreScope,
        current_id: &str,
        prompt: &str,
    ) -> Result<TurnContext, AppError> {
        let preferences = self.preferences(scope)?;
        let mut result = TurnContext {
            reply_style: preferences.reply_style,
            retrieved: String::new(),
            preferred_tools: Vec::new(),
        };
        if preferences.reuse_chat_context == Some(false) {
            return Ok(result);
        }
        let tokens = search_terms(prompt);
        let wants_history = ["earlier", "previous chat", "last chat", "पिछली"]
            .iter()
            .any(|word| prompt.to_lowercase().contains(word));
        let conn = self.context()?;
        let mut matches = Vec::new();
        let extract = |row: &rusqlite::Row<'_>| {
            let tools: String = row.get(2)?;
            let refs: String = row.get(3)?;
            Ok(ContextHit {
                conversation_id: row.get(0)?,
                summary: row.get(1)?,
                tools: serde_json::from_str(&tools).unwrap_or_default(),
                record_refs: serde_json::from_str(&refs).unwrap_or_default(),
            })
        };
        let requested_id = prompt
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
            .find_map(|token| uuid::Uuid::parse_str(token).ok())
            .map(|id| id.to_string());
        if let Some(id) = requested_id.as_ref() {
            if let Some(hit) = conn.query_row("SELECT conversation_id,summary,tools_json,record_refs_json FROM sessions WHERE business_id=?1 AND user_id=?2 AND conversation_id=?3 AND conversation_id<>?4 AND summary<>''",
                params![scope.business, scope.user, id, current_id], extract).optional().map_err(db_error)? { matches.push(hit); }
        }
        if requested_id.is_none() && matches.is_empty() && !tokens.is_empty() {
            let mut stmt = conn.prepare("SELECT s.conversation_id,s.summary,s.tools_json,s.record_refs_json FROM session_search
              JOIN sessions s ON s.rowid=session_search.rowid WHERE session_search MATCH ?1 AND s.business_id=?2 AND s.user_id=?3 AND s.conversation_id<>?4
              ORDER BY bm25(session_search),s.updated_at DESC,s.conversation_id LIMIT 8").map_err(db_error)?;
            matches = stmt
                .query_map(
                    params![tokens, scope.business, scope.user, current_id],
                    extract,
                )
                .map_err(db_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db_error)?;
        }
        if requested_id.is_none() && matches.is_empty() && wants_history {
            let mut stmt = conn.prepare("SELECT conversation_id,summary,tools_json,record_refs_json FROM sessions WHERE business_id=?1 AND user_id=?2 AND conversation_id<>?3 AND summary<>'' ORDER BY updated_at DESC,conversation_id LIMIT 8").map_err(db_error)?;
            matches = stmt
                .query_map(params![scope.business, scope.user, current_id], extract)
                .map_err(db_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(db_error)?;
        }
        let ledger =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let mut live = Vec::new();
        for hit in matches {
            let visible: bool = ledger.query_row("SELECT EXISTS(SELECT 1 FROM wally_conversations WHERE id=?1 AND archived_at IS NULL)", [&hit.conversation_id], |r| r.get(0)).map_err(db_error)?;
            if visible {
                live.push(hit);
            }
            if live.len() >= 3 {
                break;
            }
        }
        drop(ledger);
        if !live.is_empty() {
            // Promote a frequent sequence only if it matched the current search.
            // The router may reorder existing tools, never add any permission.
            let mut highest = 1;
            for hit in &live {
                let count: Option<i64> = conn.query_row("SELECT uses FROM workflow_usage WHERE business_id=?1 AND user_id=?2 AND toolchain=?3", params![scope.business, scope.user, hit.tools.to_string()], |r| r.get(0)).optional().map_err(db_error)?;
                if let Some(count) = count.filter(|count| *count > 1) {
                    if count > highest {
                        highest = count;
                        result.preferred_tools =
                            serde_json::from_value(hit.tools.clone()).unwrap_or_default();
                    }
                }
            }
            result.retrieved = serde_json::to_string(&live)
                .map_err(|_| AppError::internal("wally_context_encode"))?;
        }
        Ok(result)
    }

    pub fn forget_conversation(&self, id: &str) -> Result<(), AppError> {
        self.documents()?
            .execute("DELETE FROM invoice_reviews WHERE conversation_id=?1", [id])
            .map_err(db_error)?;
        self.context()?
            .execute("DELETE FROM sessions WHERE conversation_id=?1", [id])
            .map_err(db_error)?;
        Ok(())
    }

    pub fn extract_invoice(
        &self,
        db: &Database,
        scope: &StoreScope,
        conversation_id: &str,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<InvoiceReview, AppError> {
        let file_name = file_name.rsplit(['/', '\\']).next().unwrap_or_default();
        if file_name.is_empty()
            || file_name.chars().count() > 180
            || file_name.chars().any(char::is_control)
            || bytes.len() > MAX_INVOICE_BYTES
        {
            return Err(invalid(
                "INVALID_INPUT",
                "Use an invoice file with a valid name and a size of at most 5 MiB.",
            ));
        }
        ensure_conversation(db, conversation_id)?;
        let extracted = wally_extract::extract(file_name, bytes)?;
        let mut review = {
            let conn =
                db.0.lock()
                    .map_err(|_| AppError::internal("database_lock"))?;
            let vendor_id = match (&extracted.supplier_gstin, &extracted.supplier_name) {
                (Some(gstin), _) => unique(
                    &conn,
                    "SELECT id FROM parties WHERE is_active=1 AND party_type IN ('vendor','both') AND gstin=?1 COLLATE NOCASE LIMIT 2",
                    gstin,
                )?,
                (None, Some(name)) => unique(
                    &conn,
                    "SELECT id FROM parties WHERE is_active=1 AND party_type IN ('vendor','both') AND name=?1 COLLATE NOCASE LIMIT 2",
                    name,
                )?,
                _ => None,
            };
            let lines = extracted.lines.into_iter().map(|line| {
                let item_id = unique(&conn, "SELECT id FROM items WHERE is_active=1 AND (name=?1 COLLATE NOCASE OR sku=?1 COLLATE NOCASE) LIMIT 2", &line.item_name)?;
                Ok(InvoiceReviewLine { item_name: line.item_name, item_id, quantity: line.quantity, unit_price: line.unit_price })
            }).collect::<Result<Vec<_>, AppError>>()?;
            InvoiceReview {
                id: agent_core::new_id(),
                conversation_id: conversation_id.into(),
                file_name: file_name.into(),
                expires_at: 0,
                supplier_name: extracted.supplier_name,
                supplier_gstin: extracted.supplier_gstin,
                invoice_number: extracted.invoice_number,
                invoice_date: extracted.invoice_date,
                vendor_id,
                lines,
                warnings: extracted.warnings,
            }
        };
        if review.vendor_id.is_none() {
            review.warnings.push(
                "No unique active supplier matched. Select the supplier in the editor.".into(),
            );
        }
        if review.lines.iter().any(|line| line.item_id.is_none()) {
            review.warnings.push(
                "Some lines have no unique item match. Select the catalog items in the editor."
                    .into(),
            );
        }
        let time = now();
        review.expires_at = u32::try_from(time + REVIEW_TTL)
            .map_err(|_| AppError::internal("wally_review_time"))?;
        let mut conn = self.documents()?;
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        tx.execute("DELETE FROM invoice_reviews WHERE expires_at <= ?1", [time])
            .map_err(db_error)?;
        tx.execute("DELETE FROM invoice_reviews WHERE business_id=?1 AND user_id=?2 AND conversation_id=?3", params![scope.business, scope.user, conversation_id]).map_err(db_error)?;
        tx.execute(
            "INSERT INTO invoice_reviews VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![
                review.id,
                scope.business,
                scope.user,
                conversation_id,
                file_name,
                serde_json::to_string(&review)
                    .map_err(|_| AppError::internal("wally_review_encode"))?,
                time,
                review.expires_at
            ],
        )
        .map_err(db_error)?;
        tx.execute("DELETE FROM invoice_reviews WHERE business_id=?1 AND user_id=?2 AND id NOT IN (SELECT id FROM invoice_reviews WHERE business_id=?1 AND user_id=?2 ORDER BY created_at DESC,id DESC LIMIT 20)", params![scope.business, scope.user]).map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(review)
    }

    pub fn invoice_review(
        &self,
        db: &Database,
        scope: &StoreScope,
        id: &str,
    ) -> Result<InvoiceReview, AppError> {
        self.purge_expired()?;
        let raw: String = self.documents()?.query_row("SELECT review_json FROM invoice_reviews WHERE id=?1 AND business_id=?2 AND user_id=?3 AND expires_at>?4",
            params![id, scope.business, scope.user, now()], |r| r.get(0)).optional().map_err(db_error)?
            .ok_or_else(|| invalid("WALLY_REVIEW_UNAVAILABLE", "This attachment review expired or is not available. Attach the invoice again."))?;
        let review: InvoiceReview =
            serde_json::from_str(&raw).map_err(|_| AppError::internal("wally_review_decode"))?;
        ensure_conversation(db, &review.conversation_id)?;
        Ok(review)
    }

    pub fn discard_invoice(&self, scope: &StoreScope, id: &str) -> Result<(), AppError> {
        self.documents()?
            .execute(
                "DELETE FROM invoice_reviews WHERE id=?1 AND business_id=?2 AND user_id=?3",
                params![id, scope.business, scope.user],
            )
            .map_err(db_error)?;
        Ok(())
    }
}

fn ensure_conversation(db: &Database, id: &str) -> Result<(), AppError> {
    let conn =
        db.0.lock()
            .map_err(|_| AppError::internal("database_lock"))?;
    let live: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM wally_conversations WHERE id=?1 AND archived_at IS NULL)",
            [id],
            |r| r.get(0),
        )
        .map_err(db_error)?;
    if !live {
        return Err(invalid(
            "WALLY_REVIEW_UNAVAILABLE",
            "Open the active Wally conversation and attach the invoice again.",
        ));
    }
    Ok(())
}

fn unique(conn: &Connection, sql: &str, exact: &str) -> Result<Option<String>, AppError> {
    let mut stmt = conn.prepare(sql).map_err(db_error)?;
    let mut rows = stmt.query([exact]).map_err(db_error)?;
    let first = rows
        .next()
        .map_err(db_error)?
        .map(|row| row.get(0))
        .transpose()
        .map_err(db_error)?;
    if rows.next().map_err(db_error)?.is_some() {
        return Ok(None);
    }
    Ok(first)
}

fn compact(text: &str, limit: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .take(limit)
        .collect()
}

fn search_terms(text: &str) -> String {
    let mut terms = Vec::new();
    // Keep Indic combining marks inside a token; SQLite's tokenizer queries the
    // same index and all MATCH operators are supplied by us, not the prompt.
    for token in text.split(|c: char| c.is_ascii_punctuation() || c.is_whitespace()) {
        let word = compact(&token.to_lowercase(), 48).replace('"', "");
        if word.chars().count() >= 3
            && word.chars().any(char::is_alphanumeric)
            && !matches!(
                word.as_str(),
                "the" | "and" | "this" | "what" | "for" | "can" | "you" | "please" | "show"
            )
            && !terms.contains(&word)
        {
            terms.push(word);
            if terms.len() >= 10 {
                break;
            }
        }
    }
    terms
        .into_iter()
        .map(|word| format!("\"{word}\""))
        .collect::<Vec<_>>()
        .join(" OR ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::agent;

    fn fixture() -> (tempfile::TempDir, Database, WallyStorage, StoreScope) {
        let root = tempfile::tempdir().unwrap();
        let db = crate::db::open(&root.path().join("billing.sqlite")).unwrap();
        let store = WallyStorage::new(root.path(), &root.path().join("cache"));
        let scope = StoreScope {
            business: "fixture-business".into(),
            user: "fixture-user".into(),
        };
        (root, db, store, scope)
    }

    #[test]
    fn dictation_keeps_only_the_latest_snapshot_per_business_and_user() {
        let (root, db, stores, scope) = fixture();
        let previous = uuid::Uuid::new_v4().to_string();
        let latest = uuid::Uuid::new_v4().to_string();
        let save = |scope: &StoreScope, id: &str, transcript: &str, language| {
            stores
                .save_dictation(
                    scope,
                    WallyDictationInput {
                        id: id.into(),
                        transcript: transcript.into(),
                        duration_seconds: 12,
                        language,
                    },
                )
                .unwrap();
        };
        save(
            &scope,
            &previous,
            "private previous draft",
            WallyDictationLanguage::EnIn,
        );
        save(&scope, &latest, "नया मसौदा", WallyDictationLanguage::HiIn);
        stores.discard_dictation(&scope, &previous).unwrap();
        for (business, user) in [
            ("another-company", "fixture-user"),
            ("fixture-business", "different-user"),
        ] {
            let other = StoreScope {
                business: business.into(),
                user: user.into(),
            };
            stores.discard_dictation(&other, &latest).unwrap();
            save(&other, &latest, "other draft", WallyDictationLanguage::EnIn);
        }
        let conn = stores.dictation().unwrap();
        let stored: (String, String, u32, String) = conn.query_row(
            "SELECT id,transcript,duration_seconds,language FROM dictation_snapshots WHERE business_id=?1 AND user_id=?2",
            params![scope.business, scope.user],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        ).unwrap();
        assert_eq!(
            stored,
            (latest.clone(), "नया मसौदा".into(), 12, "hi-IN".into())
        );
        assert_eq!(
            conn.pragma_query_value(None, "secure_delete", |r| r.get::<_, u32>(0))
                .unwrap(),
            1
        );
        stores.discard_dictation(&scope, &latest).unwrap();
        stores.discard_dictation(&scope, &latest).unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM dictation_snapshots", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            2
        );
        let path = root
            .path()
            .join("cache/wally-documents")
            .join(DICTATION_FILE);
        let bytes = std::fs::read(path).unwrap();
        for removed in ["private previous draft", "नया मसौदा"] {
            assert!(
                !bytes
                    .windows(removed.len())
                    .any(|p| p == removed.as_bytes())
            );
        }
        assert!(!root.path().join("wally-context").exists());
        let ledger = db.0.lock().unwrap();
        assert_eq!(
            ledger
                .query_row("SELECT count(*) FROM wally_messages", [], |r| r
                    .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn dictation_validates_input_and_purges_at_expiry() {
        let (root, _db, stores, scope) = fixture();
        stores.purge_expired_dictation().unwrap();
        assert!(!root.path().join("cache").exists());
        let input = |id: &str| {
            serde_json::json!({
                "id": id, "transcript": "draft", "duration_seconds": 0, "language": "en-IN",
            })
        };
        let mut bad = input("not-a-uuid");
        assert!(
            stores
                .save_dictation(&scope, serde_json::from_value(bad.clone()).unwrap())
                .is_err()
        );
        assert!(stores.discard_dictation(&scope, "not-a-uuid").is_err());
        bad["language"] = "en-US".into();
        assert!(serde_json::from_value::<WallyDictationInput>(bad).is_err());
        let mut bad = input(&uuid::Uuid::new_v4().to_string());
        bad["audio"] = serde_json::json!([1, 2, 3]);
        assert!(serde_json::from_value::<WallyDictationInput>(bad).is_err());

        let before = now();
        stores
            .save_dictation(
                &scope,
                serde_json::from_value(input(&uuid::Uuid::new_v4().to_string())).unwrap(),
            )
            .unwrap();
        let conn = stores.dictation().unwrap();
        let expires: i64 = conn
            .query_row("SELECT expires_at FROM dictation_snapshots", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!((before + DICTATION_TTL..=now() + DICTATION_TTL).contains(&expires));
        stores.purge_expired_dictation().unwrap();
        conn.execute("UPDATE dictation_snapshots SET expires_at=?1", [now()])
            .unwrap();
        stores.purge_expired_dictation().unwrap();
        assert_eq!(
            conn.query_row("SELECT count(*) FROM dictation_snapshots", [], |r| r
                .get::<_, u32>(0))
                .unwrap(),
            0
        );
    }

    #[test]
    fn reviews_are_scoped_disposable_and_never_mutate_the_ledger() {
        let (root, db, stores, scope) = fixture();
        let id = agent::create_conversation(&db).unwrap().id;
        stores.index_session(&scope, &id).unwrap();
        let csv = b"Supplier,Invoice No,Invoice Date,Item,Quantity,Rate\nFixture Vendor,PRIVATE-REVIEW-1,2026-10-01,Catalog item,2,25.50\n";
        let review = stores
            .extract_invoice(&db, &scope, &id, "example.csv", csv)
            .unwrap();
        assert_eq!(review.invoice_number.as_deref(), Some("PRIVATE-REVIEW-1"));
        assert_eq!(review.lines[0].unit_price.as_deref(), Some("25.50"));
        assert!(review.vendor_id.is_none() && review.lines[0].item_id.is_none());
        assert!(stores.invoice_review(&db, &scope, &review.id).is_ok());
        for (business, user) in [
            ("another-company", "fixture-user"),
            ("fixture-business", "different-user"),
        ] {
            let other = StoreScope {
                business: business.into(),
                user: user.into(),
            };
            assert!(stores.invoice_review(&db, &other, &review.id).is_err());
            stores.discard_invoice(&other, &review.id).unwrap();
        }
        stores
            .documents()
            .unwrap()
            .execute(
                "UPDATE invoice_reviews SET created_at=1,expires_at=2 WHERE id=?1",
                [&review.id],
            )
            .unwrap();
        assert!(stores.invoice_review(&db, &scope, &review.id).is_err());
        assert_eq!(
            stores
                .documents()
                .unwrap()
                .query_row("SELECT count(*) FROM invoice_reviews", [], |r| r
                    .get::<_, u32>(0))
                .unwrap(),
            0
        );
        let ledger = db.0.lock().unwrap();
        for table in ["purchase_bills", "stock_movements", "wally_messages"] {
            assert_eq!(
                ledger
                    .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r
                        .get::<_, u32>(0))
                    .unwrap(),
                0
            );
        }
        assert!(
            root.path()
                .join("cache/wally-documents/reviews.sqlite")
                .is_file()
        );
        assert_eq!(
            stores.preferences(&scope).unwrap(),
            WallyPreferences::default()
        );
        assert!(
            !std::fs::read(root.path().join("wally-context/retrieval.sqlite"))
                .unwrap()
                .windows(b"PRIVATE-REVIEW-1".len())
                .any(|p| p == b"PRIVATE-REVIEW-1")
        );
    }

    #[test]
    fn retrieval_reuses_relevant_scoped_summaries_and_explicit_opt_out_clears_them() {
        let (_root, db, stores, scope) = fixture();
        let past = agent::create_conversation(&db).unwrap().id;
        let current = agent::create_conversation(&db).unwrap().id;
        stores.index_session(&scope, &past).unwrap();
        let tools = vec!["inventory.stock".into()];
        stores
            .remember_turn(&scope, &past, "Review Router X stock", &tools, &[])
            .unwrap();
        stores
            .remember_turn(&scope, &past, "Refresh Router inventory", &tools, &[])
            .unwrap();
        let related = stores
            .turn_context(&db, &scope, &current, "\"Router\" OR *")
            .unwrap();
        assert!(related.retrieved.contains(&past));
        assert!(
            related
                .retrieved
                .contains("Previous request: Review Router X stock")
        );
        assert_eq!(related.preferred_tools, tools);
        let by_id = stores
            .turn_context(&db, &scope, &current, &format!("Look up chat {past}"))
            .unwrap();
        assert!(by_id.retrieved.contains(&past));
        let other = StoreScope {
            business: scope.business.clone(),
            user: "other-user".into(),
        };
        assert!(
            stores
                .turn_context(&db, &other, &current, "Router")
                .unwrap()
                .retrieved
                .is_empty()
        );
        assert_eq!(
            stores.preferences(&scope).unwrap(),
            WallyPreferences::default()
        );
        stores
            .set_preferences(
                &scope,
                WallyPreferences {
                    reply_style: Some("concise".into()),
                    reuse_chat_context: Some(false),
                },
            )
            .unwrap();
        stores
            .remember_turn(
                &scope,
                &past,
                "Do not index this Router request",
                &tools,
                &[],
            )
            .unwrap();
        let summary: String = stores
            .context()
            .unwrap()
            .query_row(
                "SELECT summary FROM sessions WHERE conversation_id=?1",
                [&past],
                |r| r.get(0),
            )
            .unwrap();
        assert!(summary.is_empty());
        let opted_out = stores
            .turn_context(&db, &scope, &current, "Router")
            .unwrap();
        assert_eq!(opted_out.reply_style.as_deref(), Some("concise"));
        assert!(opted_out.retrieved.is_empty() && opted_out.preferred_tools.is_empty());
        stores.forget_conversation(&past).unwrap();
        assert_eq!(
            stores
                .context()
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM sessions WHERE conversation_id=?1",
                    [&past],
                    |r| r.get::<_, u32>(0)
                )
                .unwrap(),
            0
        );
    }
}
