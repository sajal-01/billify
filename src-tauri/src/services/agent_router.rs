// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Tool routing for a small local model (AGENT-MEGA Stage 2).
//!
//! Do not hand the model 100 tools at once. A cheap deterministic classifier
//! (keywords plus the active screen) picks one or two domains per turn, and
//! only those tools are offered. A small core set is always included: search,
//! get record, ask the user, show a record.

/// The tool names always offered, whatever the domain.
pub const CORE_TOOLS: &[&str] = &["records.search", "records.get", "ask.user", "show.record"];

/// One domain grouping of tool names and the keywords that route to it.
pub struct Domain {
    pub name: &'static str,
    pub keywords: &'static [&'static str],
    pub tools: &'static [&'static str],
}

pub const DOMAINS: &[Domain] = &[
    Domain {
        name: "sales",
        keywords: &[
            "invoice",
            "bill",
            "quotation",
            "quote",
            "proforma",
            "challan",
            "sales order",
            "sale",
            "sell",
            "credit note",
            "debit note",
            "gst invoice",
            "tax invoice",
            "draft",
            "issue",
            "cancel",
            "चालान",
            "बिल",
            "इनवॉइस",
        ],
        tools: &[
            "sales.document.list",
            "sales.document.get",
            "sales.invoice.list",
            "sales.invoice.get",
            "sales.invoice.issue",
            "sales.invoice.cancel",
            "sales.preview.calculate",
            "sales.draft.validate",
            "sales.draft.create",
            "sales.draft.update",
            "sales.order.list",
            "sales.document.workflow",
            "documents.convert",
            "documents.types.list",
            "documents.schema.get",
        ],
    },
    Domain {
        name: "purchases",
        keywords: &[
            "purchase",
            "vendor",
            "supplier",
            "vendor bill",
            "purchase order",
            "po",
            "purchase return",
            "bill from",
            "post the vendor",
            "खरीद",
            "विक्रेता",
        ],
        tools: &[
            "purchases.bill.list",
            "purchases.bill.get",
            "purchases.draft.validate",
            "purchases.draft.create",
            "purchases.draft.update",
            "purchases.order.list",
            "purchases.bill.post",
            "purchases.bill.cancel",
        ],
    },
    Domain {
        name: "payments",
        keywords: &[
            "payment",
            "receipt",
            "paid",
            "pay",
            "cash received",
            "advance",
            "ageing",
            "outstanding",
            "overdue",
            "owes",
            "due",
            "reverse payment",
            "refund",
            "पैसे",
            "भुगतान",
            "बकाया",
        ],
        tools: &[
            "payments.list",
            "payments.get",
            "payments.ageing",
            "payments.prepare",
            "payments.reverse.prepare",
            "payments.cheque.prepare",
            "payments.ledger",
        ],
    },
    Domain {
        name: "parties",
        keywords: &[
            "party",
            "parties",
            "customer",
            "client",
            "ledger",
            "balance",
            "contact",
            "sharma",
            "gstin",
            "credit limit",
        ],
        tools: &[
            "parties.list",
            "parties.get",
            "parties.ledger",
            "parties.create",
            "parties.update",
            "pricing.credit_check",
        ],
    },
    Domain {
        name: "items",
        keywords: &[
            "item",
            "product",
            "catalog",
            "catalogue",
            "price",
            "hsn",
            "sac",
            "sku",
            "barcode",
            "unit",
            "rate",
            "आइटम",
            "वस्तु",
        ],
        tools: &[
            "items.list",
            "items.get",
            "items.create",
            "items.update",
            "pricing.resolve",
        ],
    },
    Domain {
        name: "stock",
        keywords: &[
            "stock",
            "godown",
            "warehouse",
            "inventory",
            "low stock",
            "reorder",
            "batch",
            "serial",
            "expiry",
            "expiring",
            "adjustment",
            "transfer",
            "damage",
            "shortage",
            "stock on hand",
            "स्टॉक",
            "गोदाम",
        ],
        tools: &[
            "inventory.stock.summary",
            "inventory.stock",
            "inventory.by_godown",
            "inventory.low_stock",
            "inventory.ledger",
            "inventory.batches",
            "inventory.serials",
            "inventory.expiring",
            "inventory.adjust.prepare",
            "inventory.transfer.prepare",
            "inventory.transfer.list",
            "inventory.transfer.get",
        ],
    },
    Domain {
        name: "production",
        keywords: &[
            "production",
            "manufacture",
            "manufacturing",
            "bom",
            "assemble",
            "kit",
        ],
        tools: &[
            "production.list",
            "production.get",
            "production.feasibility",
            "production.draft.create",
            "production.draft.update",
            "production.start.prepare",
            "production.complete.prepare",
        ],
    },
    Domain {
        name: "reports",
        keywords: &[
            "report",
            "summary",
            "sales report",
            "profit",
            "loss",
            "profitability",
            "top seller",
            "slow seller",
            "receivables",
            "payables",
            "dashboard",
            "turnover",
            "how are sales",
            "रिपोर्ट",
        ],
        tools: &[
            "reports.dashboard",
            "dashboard.get",
            "reports.sales",
            "reports.purchases",
            "reports.gst_summary",
            "reports.receivables",
            "reports.payables",
            "reports.stock",
            "reports.profit",
        ],
    },
    Domain {
        name: "gst",
        keywords: &[
            "gst",
            "gstr",
            "gstr1",
            "gstr3b",
            "gstr2b",
            "itc",
            "e-invoice",
            "einvoice",
            "irn",
            "e-way",
            "eway",
            "tax return",
            "filing",
            "जीएसटी",
        ],
        tools: &[
            "gst.gstr1_preflight",
            "gst.gstr3b_summary",
            "gst.gstr2b_reconciliation",
            "gst.itc_summary",
            "gst.export.prepare",
        ],
    },
    Domain {
        name: "banking",
        keywords: &[
            "bank",
            "reconciliation",
            "statement",
            "cheque",
            "pdc",
            "upi",
            "neft",
        ],
        tools: &[
            "banking.accounts",
            "banking.reconciliation",
            "banking.drafts",
            "banking.pdc",
        ],
    },
    Domain {
        name: "reminders",
        keywords: &["remind", "reminder", "follow up", "followup", "notify"],
        tools: &["reminders.list", "reminders.mark_reminded"],
    },
    Domain {
        name: "settings-read",
        keywords: &[
            "business",
            "company",
            "gstin of business",
            "my gstin",
            "settings",
            "tax rates",
            "warehouses",
            "financial year",
            "series",
            "units",
            "measure",
            "settings",
        ],
        tools: &[
            "settings.business",
            "settings.tax_rates",
            "settings.units",
            "settings.warehouses",
        ],
    },
];

/// Domains implied by the screen the user is looking at.
pub fn domain_for_screen(screen: &str) -> Option<&'static str> {
    match screen.trim().to_ascii_lowercase().as_str() {
        "sales" | "invoices" | "quotations" | "challans" => Some("sales"),
        "purchases" | "vendor_bills" => Some("purchases"),
        "payments" | "receipts" => Some("payments"),
        "parties" | "customers" => Some("parties"),
        "items" | "catalog" | "catalogue" => Some("items"),
        "stock" | "inventory" | "warehouses" => Some("stock"),
        "production" => Some("production"),
        "reports" | "dashboard" => Some("reports"),
        "gst" | "gstr" => Some("gst"),
        "banking" => Some("banking"),
        "reminders" => Some("reminders"),
        "settings" => Some("settings-read"),
        _ => None,
    }
}

/// Pick one or two domains for a turn.
///
/// Deterministic: keyword score per domain plus the active screen. Ties keep
/// the earlier domain. When nothing matches, the fallback is the active screen
/// domain if any, otherwise `sales`, `parties` and `items` (the common starting
/// points for a billing question).
pub fn route(query: &str, active_screen: Option<&str>) -> Vec<&'static str> {
    let lower = query.to_ascii_lowercase();
    let mut scored: Vec<(&'static str, usize)> = Vec::new();
    for domain in DOMAINS {
        let score = domain
            .keywords
            .iter()
            .filter(|keyword| lower.contains(**keyword))
            .map(|keyword| keyword.len())
            .sum::<usize>();
        if score > 0 {
            scored.push((domain.name, score));
        }
    }
    // The active screen is a tie-breaker / weak hint.
    if let Some(screen_domain) = active_screen.and_then(domain_for_screen) {
        if let Some(entry) = scored.iter_mut().find(|(name, _)| *name == screen_domain) {
            entry.1 += 1;
        } else if scored.is_empty() {
            scored.push((screen_domain, 1));
        }
    }
    scored.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    let mut domains: Vec<&'static str> = scored.into_iter().map(|(name, _)| name).collect();
    domains.truncate(2);
    if domains.is_empty() {
        return vec!["sales", "parties"];
    }
    domains
}

/// Route with an optional model-suggested domain as the fallback when the
/// deterministic keyword classifier finds nothing. The model can only narrow
/// or suggest; the deterministic route always wins when it matched.
pub fn route_with_fallback(
    query: &str,
    active_screen: Option<&str>,
    model_suggestion: Option<&str>,
) -> Vec<&'static str> {
    let lower = query.to_ascii_lowercase();
    let matched = DOMAINS.iter().any(|domain| {
        domain
            .keywords
            .iter()
            .any(|keyword| lower.contains(*keyword))
    });
    if !matched
        && let Some(suggestion) = model_suggestion
        && let Some(domain) = DOMAINS.iter().find(|domain| domain.name == suggestion)
    {
        return vec![domain.name];
    }
    route(query, active_screen)
}

/// The tool names for a set of domains plus the core set, deduplicated.
pub fn tools_for_domains(domains: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = CORE_TOOLS.iter().map(|name| (*name).to_string()).collect();
    for domain_name in domains {
        let Some(domain) = DOMAINS.iter().find(|domain| domain.name == *domain_name) else {
            continue;
        };
        for tool in domain.tools {
            if !out.iter().any(|existing| existing == tool) {
                out.push((*tool).to_string());
            }
        }
    }
    out
}

/// Every tool name in the full catalogue (for tests and parity checks).
pub fn all_tool_names() -> Vec<String> {
    let all: Vec<&str> = DOMAINS.iter().map(|domain| domain.name).collect();
    tools_for_domains(&all)
}

/// Rough token cost of a tool list: characters divided by four.
pub fn estimated_tool_tokens(tools: &[(String, String, String)]) -> usize {
    tools
        .iter()
        .map(|(name, description, schema)| name.len() + description.len() + schema.len())
        .sum::<usize>()
        / 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routing_picks_relevant_domains() {
        assert_eq!(route("show me invoices this month", None)[0], "sales");
        assert_eq!(route("what do I owe vendors", None)[0], "purchases");
        assert_eq!(route("who owes me money", None)[0], "payments");
        assert_eq!(route("low stock items", None)[0], "stock");
        assert!(route("make a GST invoice for Sharma", None).contains(&"sales"));
        assert_eq!(route("gstr1 preflight", None)[0], "gst");
        assert_eq!(route("production order status", None)[0], "production");
        assert_eq!(route("bank reconciliation", None)[0], "banking");
    }

    #[test]
    fn routing_returns_at_most_two_domains_and_includes_core_tools() {
        for query in [
            "create an invoice for Sharma and record a payment and check stock",
            "hello",
            "show gst summary",
        ] {
            let domains = route(query, None);
            assert!(!domains.is_empty());
            assert!(domains.len() <= 2, "{query}: {domains:?}");
            let tools = tools_for_domains(&domains);
            for core in CORE_TOOLS {
                assert!(tools.iter().any(|tool| tool == core), "missing core {core}");
            }
        }
    }

    #[test]
    fn active_screen_hints_when_keywords_are_absent() {
        let domains = route("what happened yesterday", Some("stock"));
        assert_eq!(domains, vec!["stock"]);
        let domains = route("show invoices", Some("stock"));
        assert_eq!(domains[0], "sales");
    }

    #[test]
    fn every_domain_tool_is_used_once_and_core_has_four_tools() {
        assert_eq!(CORE_TOOLS.len(), 4);
        let mut seen = std::collections::HashSet::new();
        for tool in CORE_TOOLS
            .iter()
            .chain(DOMAINS.iter().flat_map(|d| d.tools.iter()))
        {
            assert!(seen.insert(*tool), "duplicate tool {tool}");
        }
    }

    #[test]
    fn model_fallback_only_helps_when_keywords_are_absent() {
        assert_eq!(
            route_with_fallback("something unusual", None, Some("banking")),
            vec!["banking"]
        );
        // A deterministic match is never overridden by the model suggestion.
        assert_eq!(
            route_with_fallback("low stock items", None, Some("banking"))[0],
            "stock"
        );
        // An unknown model suggestion is ignored.
        assert!(!route_with_fallback("hello", None, Some("nonsense")).is_empty());
    }

    #[test]
    fn routing_keeps_the_tool_list_small() {
        let all = all_tool_names();
        let routed = tools_for_domains(&route("create an invoice for 10 pens", Some("sales")));
        assert!(
            routed.len() < all.len(),
            "routing did not reduce the tool list ({} vs {})",
            routed.len(),
            all.len()
        );
        assert!(
            routed.len() <= 20,
            "routed tool list is too large: {}",
            routed.len()
        );
    }
}
