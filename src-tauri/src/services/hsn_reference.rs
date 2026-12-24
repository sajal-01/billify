// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::catalog::{HsnSacDto, hsn_min_digits};
use crate::{db::Database, services::AppError};
use rusqlite::{Connection, MAIN_DB, params};
use serde::Serialize;
use specta::Type;
use std::{collections::BTreeMap, sync::OnceLock};

const IMAGE: &[u8] = include_bytes!("../../hsn-reference.sqlite3");
const SAMPLE_LIMIT: usize = 32;
const RESULT_LIMIT: usize = 10;
const SCORE_FLOOR: f64 = 0.5;

#[derive(Debug, Serialize, Type)]
pub struct HsnOptionDto {
    pub code: String,
    pub description: String,
    pub hsn: Option<HsnSacDto>,
    pub old_rate: Option<String>,
    pub new_rate: Option<String>,
    pub rate_bps: Vec<u32>,
    pub score: f64,
}

struct Reference {
    description: String,
    words: Vec<String>,
    old_rate: String,
    new_rate: String,
    rate_bps: Vec<u32>,
}

type ReferenceIndex = BTreeMap<String, Reference>;
static REFERENCE: OnceLock<Result<ReferenceIndex, String>> = OnceLock::new();

fn load_reference() -> Result<ReferenceIndex, Box<dyn std::error::Error>> {
    let mut conn = Connection::open_in_memory()?;
    conn.deserialize_read_exact(MAIN_DB, IMAGE, IMAGE.len(), true)?;
    let mut stmt =
        conn.prepare("SELECT code, description, old_rate, new_rate, rate_list FROM hsn_reference")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut index = BTreeMap::new();
    for row in rows {
        let (code, description, old_rate, new_rate, rates) = row?;
        index.insert(
            code,
            Reference {
                words: tokenize(&description).collect(),
                description,
                old_rate,
                new_rate,
                rate_bps: serde_json::from_str(&rates)?,
            },
        );
    }
    Ok(index)
}

fn tokenize(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|ch: char| !ch.is_ascii_alphanumeric())
        .filter(|word| {
            !word.is_empty()
                && !matches!(
                    word.to_ascii_lowercase().as_str(),
                    "and" | "or" | "the" | "of" | "for" | "with"
                )
        })
        .map(str::to_ascii_lowercase)
}

// Only compare nearby lengths; bound memory and work for text pasted into the picker.
fn typo_score(query: &str, word: &str) -> f64 {
    let (m, n) = (query.len(), word.len());
    if !(4..=40).contains(&m) || n > 40 || m.abs_diff(n) > 2 {
        return 0.0;
    }
    let mut row = [0_u8; 41];
    for (i, cell) in row.iter_mut().take(n + 1).enumerate() {
        *cell = i as u8;
    }
    for (i, a) in query.bytes().enumerate() {
        let mut diagonal = row[0];
        row[0] = (i + 1) as u8;
        for (j, b) in word.bytes().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1).min(row[j] + 1).min(diagonal + u8::from(a != b));
            diagonal = above;
        }
    }
    let distance = row[n];
    if distance <= if m >= 8 { 2 } else { 1 } {
        0.92 * (1.0 - f64::from(distance) / m.max(n) as f64)
    } else {
        0.0
    }
}

fn text_score(query: &[String], words: &[String]) -> f64 {
    if query.is_empty() || words.is_empty() {
        return 0.0;
    }
    if query == words {
        return 1.0;
    }
    if query.len() > 1 && words.windows(query.len()).any(|window| window == query) {
        return 0.98;
    }
    let mut sum = 0.0;
    let mut matches = 0;
    for token in query {
        let best = if words.iter().any(|word| word == token) {
            0.94
        } else if words.iter().any(|word| word.starts_with(token)) {
            if token.len() >= 2 {
                0.75 + 0.02 * token.len().min(8) as f64
            } else {
                0.58
            }
        } else if token.len() >= 3 && words.iter().any(|word| word.contains(token)) {
            0.69
        } else {
            words
                .iter()
                .map(|word| typo_score(token, word))
                .fold(0.0, f64::max)
        };
        sum += best;
        matches += usize::from(best > 0.0);
    }
    if matches * 2 <= query.len() {
        return 0.0;
    }
    sum / query.len() as f64
}

fn code_score(query: &str, code: &str) -> f64 {
    if query == code {
        1.0
    } else if query == code.trim_start_matches('0') {
        0.98
    } else if code.starts_with(query) || code.trim_start_matches('0').starts_with(query) {
        0.9
    } else if code.contains(query) {
        0.65
    } else {
        0.0
    }
}

pub fn search(
    db: &Database,
    query: &str,
    item_type: Option<&str>,
) -> Result<Vec<HsnOptionDto>, AppError> {
    let query = query.trim();
    if query.is_empty() || query.len() > 160 {
        return Ok(Vec::new());
    }
    let (minimum, local) = {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        let minimum = hsn_min_digits(&conn)?;
        let mut stmt = conn.prepare_cached(
            "SELECT h.id, h.code, h.description, h.type, h.default_rate_id, t.rate_bps, t.cess_bps
             FROM hsn_sac_master h LEFT JOIN tax_rates t ON t.id = h.default_rate_id
             WHERE h.is_active = 1 AND length(h.code) >= ?1 AND (?2 IS NULL OR h.type = ?2)",
        ).map_err(|_| AppError::internal("hsn_options_local"))?;
        let rows = stmt
            .query_map(params![minimum, item_type], |row| {
                Ok(HsnSacDto {
                    id: row.get(0)?,
                    code: row.get(1)?,
                    description: row.get(2)?,
                    item_type: row.get(3)?,
                    default_rate_id: row.get(4)?,
                    default_rate_bps: row.get(5)?,
                    default_cess_bps: row.get(6)?,
                    is_active: true,
                })
            })
            .map_err(|_| AppError::internal("hsn_options_local"))?;
        let local = rows
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| AppError::internal("hsn_options_local"))?;
        (minimum as usize, local)
    };
    let reference = if item_type != Some("services") {
        Some(
            REFERENCE
                .get_or_init(|| load_reference().map_err(|err| err.to_string()))
                .as_ref()
                .map_err(|_| AppError::internal("hsn_reference_load"))?,
        )
    } else {
        None
    };
    let numeric = query.bytes().all(|byte| byte.is_ascii_digit());
    let tokens: Vec<_> = tokenize(query).take(12).collect();
    let score = |code: &str, words: &[String]| {
        if numeric {
            code_score(query, code)
        } else {
            text_score(&tokens, words)
        }
    };
    let mut matches = BTreeMap::new();
    if let Some(reference) = reference {
        for (code, row) in reference.iter().filter(|(code, _)| code.len() >= minimum) {
            let rank = score(code, &row.words);
            if rank > SCORE_FLOOR {
                matches.insert(code.clone(), (rank, Some(row), None));
            }
        }
    }
    for row in local {
        let rank = if numeric {
            code_score(query, &row.code)
        } else {
            text_score(&tokens, &tokenize(&row.description).collect::<Vec<_>>())
        };
        if rank > SCORE_FLOOR || matches.contains_key(&row.code) {
            let matched_ref = reference
                .and_then(|index| index.get(&row.code))
                .filter(|_| row.item_type == "goods");
            let entry = matches
                .entry(row.code.clone())
                .or_insert((rank, matched_ref, None));
            entry.0 = entry.0.max(rank);
            entry.2 = Some(row);
        }
    }
    let mut ranked: Vec<_> = matches.into_iter().collect();
    ranked.sort_unstable_by(|a, b| b.1.0.total_cmp(&a.1.0).then_with(|| a.0.cmp(&b.0)));
    ranked.truncate(SAMPLE_LIMIT);
    if ranked.is_empty() {
        return Ok(Vec::new());
    }
    let mean = ranked.iter().map(|(_, (score, _, _))| score).sum::<f64>() / ranked.len() as f64;
    Ok(ranked
        .into_iter()
        .filter(|(_, (score, _, _))| *score + 1e-12 >= mean)
        .take(RESULT_LIMIT)
        .map(|(code, (score, reference, hsn))| HsnOptionDto {
            code,
            description: reference
                .map(|row| row.description.clone())
                .or_else(|| hsn.as_ref().map(|row| row.description.clone()))
                .unwrap_or_default(),
            old_rate: reference.map(|row| row.old_rate.clone()),
            new_rate: reference.map(|row| row.new_rate.clone()),
            rate_bps: reference
                .map(|row| row.rate_bps.clone())
                .unwrap_or_default(),
            hsn,
            score,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_json_reference_has_complete_headings_and_preserves_rates() {
        let reference = load_reference().unwrap();
        assert!(reference.len() >= 1233);
        let horses = &reference["0101"];
        assert_eq!(horses.rate_bps, [0, 500, 1200]);
        assert_eq!(horses.old_rate, "0% or 12%");
        assert!(reference["5310"].rate_bps.is_empty());
    }

    #[test]
    fn searches_codes_names_and_typos_with_a_bounded_result_set() {
        let directory = tempfile::tempdir().unwrap();
        let db = crate::db::open(&directory.path().join("user.sqlite3")).unwrap();
        assert!(search(&db, "   ", None).unwrap().is_empty());
        for query in ["0101", "101", "live horses", "horsez"] {
            let results = search(&db, query, Some("goods")).unwrap();
            assert!(results.len() <= RESULT_LIMIT);
            assert!(
                results
                    .iter()
                    .any(|row| row.code == "0101" && row.score > SCORE_FLOOR),
                "{query}: {results:?}"
            );
        }
        assert!(search(&db, "0101", Some("services")).unwrap().is_empty());
        let prefix = search(&db, "1", Some("goods")).unwrap();
        assert_eq!(prefix.len(), RESULT_LIMIT);
        assert!(prefix.iter().all(|row| row.score > SCORE_FLOOR));
        let sac = search(&db, "9954", Some("services")).unwrap();
        assert_eq!(sac[0].hsn.as_ref().unwrap().id, "sac-9954");
        let rates = super::super::catalog::list_tax_rates(&db).unwrap();
        let whole_reference = load_reference().unwrap();
        assert!(
            whole_reference
                .values()
                .flat_map(|row| &row.rate_bps)
                .all(|bps| {
                    rates
                        .iter()
                        .any(|rate| rate.rate_bps == *bps && rate.cess_bps == 0)
                })
        );
    }
}
