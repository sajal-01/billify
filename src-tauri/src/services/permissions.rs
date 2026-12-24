// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Declared permission for every IPC command exposed by the app, plus the
//! role-to-permission matrix enforced by the command wrapper.

/// Coarse-grained capability checked before an IPC command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    Session,
    UsersManage,
    SettingsRead,
    SettingsWrite,
    BackupRead,
    BackupManage,
    AuditRead,
    AuditExport,
    ApprovalRead,
    ApprovalDecide,
    SalesRead,
    SalesWrite,
    SalesIssue,
    SalesCancel,
    PosUse,
    PurchasesRead,
    PurchasesWrite,
    PurchasesPost,
    PurchasesCancel,
    PartiesRead,
    PartiesWrite,
    CatalogRead,
    CatalogWrite,
    InventoryRead,
    InventoryWrite,
    ProductionRead,
    ProductionWrite,
    PaymentsRead,
    PaymentsWrite,
    BankingRead,
    BankingWrite,
    PricingRead,
    PricingWrite,
    RemindersRead,
    RemindersWrite,
    DocumentsWorkflow,
    ExportsDocument,
    ReportsRead,
    AccountingRead,
    AccountingWrite,
    WallyUse,
    WallySettings,
    SharingUse,
    SystemRead,
    SystemManage,
    ImportsData,
    AdminTools,
}

/// Explicit role of an authenticated user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Owner,
    Accountant,
    Cashier,
    StockKeeper,
}

/// Parse a persisted role string into a [`Role`].
pub fn parse_role(raw: &str) -> Option<Role> {
    match raw.trim() {
        "owner" => Some(Role::Owner),
        "accountant" => Some(Role::Accountant),
        "cashier" => Some(Role::Cashier),
        "stock_keeper" => Some(Role::StockKeeper),
        _ => None,
    }
}

/// Canonical persisted string for a [`Role`].
pub fn role_as_str(role: Role) -> &'static str {
    match role {
        Role::Owner => "owner",
        Role::Accountant => "accountant",
        Role::Cashier => "cashier",
        Role::StockKeeper => "stock_keeper",
    }
}

/// Whether `role` is granted `permission`.
pub fn role_allows(role: Role, permission: Permission) -> bool {
    use Permission::*;

    match role {
        Role::Owner => true,
        Role::Accountant => !matches!(
            permission,
            UsersManage
                | SettingsWrite
                | BackupManage
                | ApprovalDecide
                | WallySettings
                | SystemManage
                | AdminTools
        ),
        Role::Cashier => matches!(
            permission,
            Session
                | SalesRead
                | SalesWrite
                | SalesIssue
                | PosUse
                | PartiesRead
                | PartiesWrite
                | CatalogRead
                | InventoryRead
                | PricingRead
                | PaymentsRead
                | PaymentsWrite
                | RemindersRead
                | RemindersWrite
                | DocumentsWorkflow
                | SharingUse
                | SettingsRead
                | SystemRead
        ),
        Role::StockKeeper => matches!(
            permission,
            Session
                | CatalogRead
                | CatalogWrite
                | InventoryRead
                | InventoryWrite
                | ProductionRead
                | ProductionWrite
                | PurchasesRead
                | PurchasesWrite
                | PurchasesPost
                | PartiesRead
                | PricingRead
                | AccountingRead
                | ReportsRead
                | ImportsData
                | SettingsRead
                | SystemRead
        ),
    }
}

/// Effective IPC command name to required permission.
///
/// Command names are the Rust function names exposed through
/// `tauri_specta::collect_commands!` (the final `::` segment for module
/// qualified entries such as `commands::wally::wally_status`).
pub const COMMAND_PERMISSIONS: &[(&str, Permission)] = &[
    // Session / auth (admitted before a role exists).
    ("get_auth_session", Permission::Session),
    ("auth_login", Permission::Session),
    ("auth_prepare_recovery", Permission::Session),
    ("auth_save_recovery", Permission::Session),
    ("auth_verify_recovery", Permission::Session),
    ("auth_reset_with_recovery", Permission::Session),
    ("auth_logout", Permission::Session),
    ("local_workspaces", Permission::Session),
    ("open_local_workspace", Permission::Session),
    // System.
    ("app_info", Permission::SystemRead),
    ("db_health", Permission::SystemRead),
    ("system_stats", Permission::SystemRead),
    ("get_setup_status", Permission::SystemRead),
    ("list_states", Permission::CatalogRead),
    ("complete_setup", Permission::SystemManage),
    // R01: editions, notifications and OTA updates.
    ("edition_get", Permission::SettingsRead),
    #[cfg(any(billify_dev, test))]
    ("edition_set", Permission::SettingsWrite),
    ("notifications_list", Permission::SettingsRead),
    ("notifications_push", Permission::SettingsRead),
    ("notifications_mark_read", Permission::SettingsRead),
    ("notifications_mark_all_read", Permission::SettingsRead),
    ("notifications_dismiss", Permission::SettingsRead),
    ("notifications_clear", Permission::SettingsRead),
    ("notification_settings_get", Permission::SettingsRead),
    ("notification_settings_set", Permission::SettingsWrite),
    ("automation_status", Permission::SystemRead),
    #[cfg(not(gintee_release))]
    ("search_support_docs", Permission::SystemRead),
    #[cfg(not(gintee_release))]
    ("open_support_doc", Permission::SystemRead),
    ("send_support_ticket", Permission::SystemRead),
    ("automation_set_online", Permission::SystemManage),
    ("automation_save_job", Permission::SystemManage),
    ("automation_delete_job", Permission::SystemManage),
    ("automation_activity", Permission::SystemManage),
    ("update_download", Permission::SystemManage),
    ("update_check", Permission::SystemManage),
    ("update_auto_check", Permission::SystemManage),
    ("update_status", Permission::SystemRead),
    ("update_install", Permission::SystemManage),
    ("update_cancel_auto_install", Permission::SystemManage),
    ("update_set_work_guard", Permission::SystemRead),
    #[cfg(any(billify_dev, test))]
    ("update_set_endpoint_override", Permission::SystemManage),
    #[cfg(any(billify_dev, test))]
    ("update_get_endpoint_override", Permission::SystemManage),
    // Settings and templates.
    ("get_business_settings", Permission::SettingsRead),
    ("update_business_profile", Permission::SettingsWrite),
    ("upload_business_logo", Permission::SettingsWrite),
    ("remove_business_logo", Permission::SettingsWrite),
    ("upload_business_signature", Permission::SettingsWrite),
    ("remove_business_signature", Permission::SettingsWrite),
    ("validate_and_encode_image", Permission::SettingsWrite),
    ("update_document_series_prefixes", Permission::SettingsWrite),
    ("get_invoice_template_preference", Permission::SettingsRead),
    ("set_invoice_template_preference", Permission::SettingsWrite),
    ("get_template_design_settings", Permission::SettingsRead),
    ("save_template_design_settings", Permission::SettingsWrite),
    ("get_document_layout", Permission::SettingsRead),
    ("get_layout_default", Permission::SettingsRead),
    ("set_layout_default", Permission::SettingsWrite),
    ("get_document_template_config", Permission::SettingsRead),
    ("save_document_template_config", Permission::SettingsWrite),
    // Parties.
    ("check_party_duplicates", Permission::PartiesRead),
    ("create_party", Permission::PartiesWrite),
    ("update_party", Permission::PartiesWrite),
    ("deactivate_party", Permission::PartiesWrite),
    ("restore_party", Permission::PartiesWrite),
    ("get_party", Permission::PartiesRead),
    ("list_parties", Permission::PartiesRead),
    ("preview_parties_csv_import", Permission::ImportsData),
    ("commit_parties_csv_import", Permission::ImportsData),
    ("export_parties_csv", Permission::ExportsDocument),
    ("create_prospect", Permission::PartiesWrite),
    // Catalog.
    ("list_units", Permission::CatalogRead),
    ("create_unit", Permission::CatalogWrite),
    ("toggle_unit_active", Permission::CatalogWrite),
    ("list_tax_rates", Permission::CatalogRead),
    ("search_hsn_sac", Permission::CatalogRead),
    ("search_hsn_options", Permission::CatalogRead),
    ("create_hsn_sac", Permission::CatalogWrite),
    ("find_item_by_barcode", Permission::CatalogRead),
    ("bulk_update_items", Permission::CatalogWrite),
    ("set_hsn_rate", Permission::CatalogWrite),
    ("list_hsn_rate_history", Permission::CatalogRead),
    ("create_item", Permission::CatalogWrite),
    ("update_item", Permission::CatalogWrite),
    ("deactivate_item", Permission::CatalogWrite),
    ("restore_item", Permission::CatalogWrite),
    ("get_item", Permission::CatalogRead),
    ("list_items", Permission::CatalogRead),
    ("preview_items_csv_import", Permission::ImportsData),
    ("commit_items_csv_import", Permission::ImportsData),
    ("export_items_csv", Permission::ExportsDocument),
    ("create_variant_matrix", Permission::CatalogWrite),
    ("list_item_variants", Permission::CatalogRead),
    ("set_item_variant_parent", Permission::CatalogWrite),
    ("get_variant_rollup", Permission::CatalogRead),
    ("update_item_tracking_flags", Permission::CatalogWrite),
    // Sales.
    ("calc_invoice_preview", Permission::SalesRead),
    ("create_sales_draft", Permission::SalesWrite),
    ("update_sales_draft", Permission::SalesWrite),
    ("issue_sales_invoice", Permission::SalesIssue),
    ("cancel_sales_invoice", Permission::SalesCancel),
    ("duplicate_sales_invoice_as_draft", Permission::SalesWrite),
    ("duplicate_sales_document_as_type", Permission::SalesWrite),
    ("get_sales_invoice", Permission::SalesRead),
    ("import_einvoice_response", Permission::SalesWrite),
    ("get_einvoice_registration", Permission::SalesRead),
    ("list_pending_irn_invoices", Permission::SalesRead),
    (
        "record_portal_einvoice_cancellation",
        Permission::SalesCancel,
    ),
    ("get_last_sale_rates", Permission::SalesRead),
    ("list_sales_invoices", Permission::SalesRead),
    ("export_sales_invoice_pdf", Permission::ExportsDocument),
    ("export_gst_portal_json", Permission::ExportsDocument),
    // Projects, work orders and construction.
    ("list_projects", Permission::SalesRead),
    ("create_project", Permission::SalesWrite),
    ("update_project", Permission::SalesWrite),
    ("list_work_orders", Permission::SalesRead),
    ("create_work_order", Permission::SalesWrite),
    ("update_work_order", Permission::SalesWrite),
    ("save_construction_details", Permission::SalesWrite),
    ("get_construction_details", Permission::SalesRead),
    ("get_construction_context", Permission::SalesRead),
    ("calc_construction_deductions", Permission::SalesRead),
    // Document workflow.
    ("get_document_workflow", Permission::DocumentsWorkflow),
    ("transition_document", Permission::DocumentsWorkflow),
    ("convert_document", Permission::DocumentsWorkflow),
    ("list_document_links", Permission::DocumentsWorkflow),
    ("get_commercial_details", Permission::DocumentsWorkflow),
    ("save_commercial_details", Permission::DocumentsWorkflow),
    ("get_purchase_order_tracking", Permission::DocumentsWorkflow),
    ("link_advance_receipt", Permission::DocumentsWorkflow),
    ("revise_quotation", Permission::DocumentsWorkflow),
    ("mark_challan_delivered", Permission::DocumentsWorkflow),
    ("list_pending_returns", Permission::DocumentsWorkflow),
    ("list_open_purchase_orders", Permission::DocumentsWorkflow),
    // Payments.
    ("record_payment", Permission::PaymentsWrite),
    ("edit_payment_allocations", Permission::PaymentsWrite),
    ("update_cheque_status", Permission::PaymentsWrite),
    ("reverse_payment", Permission::PaymentsWrite),
    ("get_payment", Permission::PaymentsRead),
    ("list_payments", Permission::PaymentsRead),
    ("list_party_open_invoices", Permission::PaymentsRead),
    ("get_outstanding_ageing", Permission::ReportsRead),
    ("get_party_ledger", Permission::AccountingRead),
    ("export_party_ledger_pdf", Permission::ExportsDocument),
    ("list_party_open_purchase_bills", Permission::PaymentsRead),
    ("update_credit_actions", Permission::PartiesWrite),
    // Purchases.
    ("create_purchase_draft", Permission::PurchasesWrite),
    ("update_purchase_draft", Permission::PurchasesWrite),
    ("post_purchase_bill", Permission::PurchasesPost),
    ("cancel_purchase_bill", Permission::PurchasesCancel),
    ("get_purchase_bill", Permission::PurchasesRead),
    ("list_purchase_bills", Permission::PurchasesRead),
    ("generate_rcm_self_invoice", Permission::PurchasesWrite),
    ("get_rcm_self_invoice", Permission::PurchasesRead),
    ("find_rcm_self_invoice_for_bill", Permission::PurchasesRead),
    ("export_rcm_self_invoice_json", Permission::ExportsDocument),
    ("last_po_rates", Permission::PurchasesRead),
    ("duplicate_purchase_as_doc_type", Permission::PurchasesWrite),
    ("export_purchase_pdf", Permission::ExportsDocument),
    ("check_vendor_invoice_duplicate", Permission::PurchasesRead),
    // Inventory.
    ("list_warehouses", Permission::InventoryRead),
    ("list_all_warehouses", Permission::InventoryRead),
    ("create_warehouse", Permission::InventoryWrite),
    ("update_warehouse", Permission::InventoryWrite),
    ("set_warehouse_active", Permission::InventoryWrite),
    ("get_stock_summary", Permission::InventoryRead),
    ("get_low_stock_items", Permission::InventoryRead),
    ("get_item_stock_ledger", Permission::InventoryRead),
    ("create_stock_adjustment", Permission::InventoryWrite),
    ("set_opening_stock", Permission::InventoryWrite),
    ("get_negative_stock_policy", Permission::InventoryRead),
    ("set_negative_stock_policy", Permission::InventoryWrite),
    ("create_item_batch", Permission::InventoryWrite),
    ("list_item_batches", Permission::InventoryRead),
    ("get_expiring_batches", Permission::InventoryRead),
    ("get_batch_pick_suggestions", Permission::InventoryRead),
    ("list_item_serials", Permission::InventoryRead),
    ("set_serial_warranty", Permission::InventoryWrite),
    ("assign_item_stock_to_batch", Permission::InventoryWrite),
    ("assign_item_stock_to_serials", Permission::InventoryWrite),
    ("get_stock_ageing", Permission::InventoryRead),
    ("get_slow_moving_stock", Permission::InventoryRead),
    ("get_reorder_report", Permission::InventoryRead),
    ("create_stock_transfer", Permission::InventoryWrite),
    ("get_stock_transfer", Permission::InventoryRead),
    ("list_stock_transfers", Permission::InventoryRead),
    ("cancel_stock_transfer", Permission::InventoryWrite),
    // Pricing.
    ("create_price_list", Permission::PricingWrite),
    ("list_price_lists", Permission::PricingRead),
    ("set_price_list_active", Permission::PricingWrite),
    ("list_price_list_slabs", Permission::PricingRead),
    ("set_price_list_slabs", Permission::PricingWrite),
    ("assign_party_price_list", Permission::PricingWrite),
    ("set_party_item_price", Permission::PricingWrite),
    ("create_scheme", Permission::PricingWrite),
    ("list_schemes", Permission::PricingRead),
    ("set_scheme_active", Permission::PricingWrite),
    ("resolve_prices", Permission::PricingRead),
    ("get_party_item_history", Permission::PricingRead),
    ("get_credit_check", Permission::PricingRead),
    // POS.
    ("pos_checkout", Permission::PosUse),
    ("pos_hold_cart", Permission::PosUse),
    ("pos_list_held_carts", Permission::PosUse),
    ("pos_delete_held_cart", Permission::PosUse),
    ("pos_upi_qr", Permission::PosUse),
    // Sharing / exported files.
    ("open_share_url", Permission::SharingUse),
    ("reveal_exported_file", Permission::SharingUse),
    // Reminders.
    ("list_payment_reminders", Permission::RemindersRead),
    ("set_party_reminder_opt_out", Permission::RemindersWrite),
    ("mark_party_reminded", Permission::RemindersWrite),
    ("get_party_reminder_settings", Permission::RemindersRead),
    ("get_due_bill_notifications", Permission::RemindersRead),
    ("get_due_soon_setting", Permission::RemindersRead),
    ("set_due_soon_setting", Permission::RemindersWrite),
    // Banking.
    ("list_bank_accounts", Permission::BankingRead),
    ("create_bank_account", Permission::BankingWrite),
    ("set_bank_account_active", Permission::BankingWrite),
    ("get_bank_charge_account_setting", Permission::BankingRead),
    ("set_bank_charge_account_setting", Permission::BankingWrite),
    ("preview_bank_statement_import", Permission::BankingWrite),
    ("save_bank_statement_mapping", Permission::BankingWrite),
    ("commit_bank_statement_import", Permission::BankingWrite),
    ("list_bank_statement_lines", Permission::BankingRead),
    ("list_bank_match_proposals", Permission::BankingRead),
    ("confirm_bank_match", Permission::BankingWrite),
    ("unmatch_bank_line", Permission::BankingWrite),
    ("create_bank_draft", Permission::BankingWrite),
    ("list_bank_drafts", Permission::BankingRead),
    ("post_bank_draft", Permission::BankingWrite),
    ("discard_bank_draft", Permission::BankingWrite),
    ("get_bank_reconciliation_statement", Permission::BankingRead),
    ("list_pdc_register", Permission::BankingRead),
    ("get_pdc_reminders", Permission::BankingRead),
    // Manufacturing / production.
    ("create_bom", Permission::ProductionWrite),
    ("update_bom", Permission::ProductionWrite),
    ("set_bom_active", Permission::ProductionWrite),
    ("get_bom", Permission::ProductionRead),
    ("list_boms", Permission::ProductionRead),
    ("check_production_feasibility", Permission::ProductionRead),
    ("create_production_order_draft", Permission::ProductionWrite),
    ("update_production_order_draft", Permission::ProductionWrite),
    ("start_production_order", Permission::ProductionWrite),
    ("complete_production_order", Permission::ProductionWrite),
    ("cancel_production_order", Permission::ProductionWrite),
    ("get_production_order", Permission::ProductionRead),
    ("list_production_orders", Permission::ProductionRead),
    // Accounting and reports.
    ("list_accounts", Permission::AccountingRead),
    ("create_account", Permission::AccountingWrite),
    ("set_account_active", Permission::AccountingWrite),
    ("backfill_journals", Permission::AccountingWrite),
    ("get_trial_balance", Permission::AccountingRead),
    ("get_account_ledger", Permission::AccountingRead),
    ("get_day_book", Permission::AccountingRead),
    ("get_profit_and_loss", Permission::AccountingRead),
    ("get_balance_sheet", Permission::AccountingRead),
    ("get_accounting_reconciliation", Permission::AccountingRead),
    ("get_operational_report", Permission::ReportsRead),
    ("export_operational_report", Permission::ExportsDocument),
    ("get_dashboard", Permission::ReportsRead),
    // Backup / data.
    ("get_backup_status", Permission::BackupRead),
    ("get_backup_activity", Permission::BackupRead),
    ("set_backup_settings", Permission::BackupManage),
    ("create_manual_backup", Permission::BackupManage),
    ("restore_backup", Permission::BackupManage),
    ("export_all_data", Permission::BackupManage),
    // Wally assistant.
    ("wally_status", Permission::WallyUse),
    ("wally_settings_get", Permission::WallyUse),
    ("wally_settings_set", Permission::WallySettings),
    ("wally_conversation_create", Permission::WallyUse),
    ("wally_conversation_list", Permission::WallyUse),
    ("wally_conversation_page", Permission::WallyUse),
    ("wally_archived_conversations", Permission::WallyUse),
    ("wally_conversation_archive", Permission::WallyUse),
    ("wally_conversation_get", Permission::WallyUse),
    ("wally_conversation_delete", Permission::WallyUse),
    ("wally_conversation_rename", Permission::WallyUse),
    ("wally_recent_activity", Permission::WallyUse),
    ("wally_chat_send", Permission::WallyUse),
    ("wally_invoice_extract", Permission::PurchasesWrite),
    ("wally_invoice_review", Permission::PurchasesWrite),
    ("wally_invoice_discard", Permission::PurchasesWrite),
    ("wally_dictation_save", Permission::WallyUse),
    ("wally_dictation_discard", Permission::WallyUse),
    ("wally_microphone_settings", Permission::WallyUse),
    ("wally_preferences_get", Permission::WallyUse),
    ("wally_preferences_set", Permission::WallyUse),
    ("wally_chat_cancel", Permission::WallyUse),
    ("wally_chat_poll", Permission::WallyUse),
    ("wally_chat_close", Permission::WallyUse),
    ("wally_model_download", Permission::WallyUse),
    ("wally_model_download_cancel", Permission::WallyUse),
    ("wally_model_remove", Permission::WallyUse),
    ("wally_model_terms_accept", Permission::WallyUse),
    ("wally_model_requirement", Permission::WallyUse),
    #[cfg(any(billify_dev, test))]
    ("wally_set_developer_mode", Permission::WallySettings),
    ("wally_conversation_mode_get", Permission::WallyUse),
    ("wally_conversation_mode_set", Permission::WallyUse),
    ("agent_action_list", Permission::WallyUse),
    ("agent_policy_get", Permission::WallyUse),
    ("agent_policy_set", Permission::WallySettings),
    ("agent_pin_list", Permission::WallyUse),
    ("agent_pin_set", Permission::WallySettings),
    ("agent_approval_list", Permission::WallyUse),
    ("agent_approval_approve", Permission::WallyUse),
    ("agent_approval_reject", Permission::WallyUse),
    ("agent_run_create", Permission::WallyUse),
    ("agent_run_list", Permission::WallyUse),
    ("agent_run_get", Permission::WallyUse),
    ("agent_run_next", Permission::WallyUse),
    ("agent_run_cancel", Permission::WallyUse),
    ("agent_run_resume", Permission::WallyUse),
    ("agent_activity_list", Permission::WallyUse),
    // B11: users, roles, approvals and audit.
    ("list_users", Permission::UsersManage),
    ("create_user", Permission::UsersManage),
    ("update_user_role", Permission::UsersManage),
    ("set_user_active", Permission::UsersManage),
    ("reset_user_password", Permission::UsersManage),
    ("get_approval_rules", Permission::ApprovalRead),
    ("set_approval_rule", Permission::ApprovalDecide),
    ("list_approval_requests", Permission::ApprovalRead),
    ("approve_approval_request", Permission::ApprovalDecide),
    ("reject_approval_request", Permission::ApprovalDecide),
    ("list_audit_log", Permission::AuditRead),
    ("export_audit_log", Permission::AuditExport),
    // B12a: GSTR-2B reconciliation and offline IMS.
    ("preview_received_invoice_import", Permission::ImportsData),
    ("save_received_invoice_mapping", Permission::ImportsData),
    ("commit_received_invoice_import", Permission::ImportsData),
    ("list_received_invoices", Permission::ReportsRead),
    ("get_gstr2b_reconciliation", Permission::ReportsRead),
    ("get_gstr2b_tolerance_settings", Permission::ReportsRead),
    ("set_gstr2b_tolerance_settings", Permission::ImportsData),
    ("set_ims_decision", Permission::ImportsData),
    ("get_itc_summary", Permission::ReportsRead),
    ("list_supplier_followups", Permission::ReportsRead),
    ("build_supplier_followup_message", Permission::ReportsRead),
    ("get_ims_export_status", Permission::ReportsRead),
    ("get_gstr2b_report", Permission::ReportsRead),
    ("confirm_gstr2b_possible_match", Permission::ImportsData),
    ("preview_ims_json_import", Permission::ImportsData),
    ("commit_ims_json_import", Permission::ImportsData),
    ("build_ims_decision_export", Permission::ReportsRead),
    ("export_ims_decisions", Permission::ImportsData),
    ("export_gstr2b_report", Permission::ReportsRead),
    ("export_purchase_register_template", Permission::ReportsRead),
    // B13: GSTR-1 pre-filing checks and GSTR-3B preparation.
    ("get_gstr1_preflight", Permission::ReportsRead),
    ("get_gstr1_export_status", Permission::ReportsRead),
    ("request_gstr1_export", Permission::ReportsRead),
    ("get_gstr1_prepared_sections", Permission::ReportsRead),
    ("get_gstr3b_summary", Permission::ReportsRead),
    ("get_gstr3b_tables", Permission::ReportsRead),
    ("export_gstr3b_csv", Permission::ReportsRead),
    ("export_gstr1_section_csvs", Permission::ReportsRead),
    // B14: orders, salesman, cost centres, expenses, recurring invoices.
    ("list_pending_sales_orders", Permission::SalesRead),
    ("list_salesmen", Permission::SalesRead),
    ("create_salesman", Permission::SalesWrite),
    ("update_salesman", Permission::SalesWrite),
    ("set_salesman_active", Permission::SalesWrite),
    ("get_salesman_commission_report", Permission::ReportsRead),
    ("list_cost_centres", Permission::SalesRead),
    ("create_cost_centre", Permission::SalesWrite),
    ("set_cost_centre_active", Permission::SalesWrite),
    ("get_cost_centre_summary", Permission::ReportsRead),
    ("preview_expense_voucher", Permission::AccountingRead),
    ("create_expense_voucher_draft", Permission::AccountingWrite),
    ("update_expense_voucher_draft", Permission::AccountingWrite),
    ("post_expense_voucher", Permission::AccountingWrite),
    ("cancel_expense_voucher", Permission::AccountingWrite),
    ("get_expense_voucher", Permission::AccountingRead),
    ("list_expense_vouchers", Permission::AccountingRead),
    ("list_recurring_invoices", Permission::SalesRead),
    ("create_recurring_invoice", Permission::SalesWrite),
    ("set_recurring_invoice_active", Permission::SalesWrite),
    ("generate_due_recurring_invoices", Permission::SalesWrite),
    // B15: profitability, top/slow sellers, payment modes and MSME ageing.
    ("get_profitability_report", Permission::ReportsRead),
    ("get_top_slow_sellers", Permission::ReportsRead),
    ("get_cash_credit_sales_summary", Permission::ReportsRead),
    ("get_payment_mode_summary", Permission::ReportsRead),
    ("get_msme_payables_ageing", Permission::ReportsRead),
    ("get_msme_settings", Permission::ReportsRead),
    ("set_msme_settings", Permission::ImportsData),
    ("export_profitability_report", Permission::ReportsRead),
    ("export_top_slow_sellers", Permission::ReportsRead),
    ("export_cash_credit_summary", Permission::ReportsRead),
    ("export_payment_mode_summary", Permission::ReportsRead),
    ("export_msme_payables_report", Permission::ReportsRead),
    // G01: GSTIN validation, provider lookup and imported party offers.
    ("open_external_url", Permission::SharingUse),
    ("validate_gstin_detailed", Permission::PartiesRead),
    ("get_gstin_provider_settings", Permission::SettingsRead),
    ("set_gstin_provider_settings", Permission::SettingsWrite),
    ("lookup_gstin_with_provider", Permission::PartiesWrite),
    ("apply_gstin_provider_result", Permission::PartiesWrite),
    ("record_party_gstin_status", Permission::PartiesWrite),
    ("get_party_gstin_warning", Permission::PartiesRead),
    (
        "preview_received_invoice_party_candidates",
        Permission::PartiesRead,
    ),
    (
        "preview_irn_response_party_candidates",
        Permission::PartiesRead,
    ),
    ("apply_imported_party_candidate", Permission::PartiesWrite),
];

/// Required permission for an IPC command, or `None` if unregistered.
pub fn permission_for(command: &str) -> Option<Permission> {
    COMMAND_PERMISSIONS
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, permission)| *permission)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// B11 commands that the main agent registers alongside this module.
    const NEW_B11_COMMANDS: &[&str] = &[
        "list_users",
        "create_user",
        "update_user_role",
        "set_user_active",
        "reset_user_password",
        "get_approval_rules",
        "set_approval_rule",
        "list_approval_requests",
        "approve_approval_request",
        "reject_approval_request",
        "list_audit_log",
        "export_audit_log",
    ];

    /// Every permission variant, used to check the owner role covers all.
    const ALL_PERMISSIONS: &[Permission] = &[
        Permission::Session,
        Permission::UsersManage,
        Permission::SettingsRead,
        Permission::SettingsWrite,
        Permission::BackupRead,
        Permission::BackupManage,
        Permission::AuditRead,
        Permission::AuditExport,
        Permission::ApprovalRead,
        Permission::ApprovalDecide,
        Permission::SalesRead,
        Permission::SalesWrite,
        Permission::SalesIssue,
        Permission::SalesCancel,
        Permission::PosUse,
        Permission::PurchasesRead,
        Permission::PurchasesWrite,
        Permission::PurchasesPost,
        Permission::PurchasesCancel,
        Permission::PartiesRead,
        Permission::PartiesWrite,
        Permission::CatalogRead,
        Permission::CatalogWrite,
        Permission::InventoryRead,
        Permission::InventoryWrite,
        Permission::ProductionRead,
        Permission::ProductionWrite,
        Permission::PaymentsRead,
        Permission::PaymentsWrite,
        Permission::BankingRead,
        Permission::BankingWrite,
        Permission::PricingRead,
        Permission::PricingWrite,
        Permission::RemindersRead,
        Permission::RemindersWrite,
        Permission::DocumentsWorkflow,
        Permission::ExportsDocument,
        Permission::ReportsRead,
        Permission::AccountingRead,
        Permission::AccountingWrite,
        Permission::WallyUse,
        Permission::WallySettings,
        Permission::SharingUse,
        Permission::SystemRead,
        Permission::SystemManage,
        Permission::ImportsData,
        Permission::AdminTools,
    ];

    /// Extract effective command names from the `collect_commands![...]`
    /// block in `lib.rs` without pulling in a regex crate.
    fn registered_commands() -> Vec<String> {
        // The command list is assembled by the `with_dev_commands!` macro:
        // developer-only entries live in its cfg(billify_dev) branch, common entries
        // in the macro call inside `bindings()`.
        let source = include_str!("../lib.rs");
        let macro_start = source
            .find("macro_rules! with_dev_commands")
            .expect("command registration macro missing from lib.rs");
        let macro_end = source
            .find("fn bindings(")
            .expect("bindings function missing from lib.rs");
        let call_start = source
            .find("with_dev_commands![")
            .expect("command macro call missing from lib.rs");
        let call_end = source[call_start..]
            .find("];")
            .map(|offset| call_start + offset)
            .expect("command macro call is not terminated");
        let mut commands = Vec::new();
        let needle = "commands::";
        for block in [
            &source[macro_start..macro_end],
            &source[call_start..call_end],
        ] {
            let mut cursor = 0;
            while let Some(relative) = block[cursor..].find(needle) {
                let mut index = cursor + relative + needle.len();
                let mut last_segment = String::new();
                while index < block.len() {
                    let ch = block.as_bytes()[index];
                    if ch.is_ascii_alphanumeric() || ch == b'_' {
                        last_segment.push(ch as char);
                        index += 1;
                    } else if block.as_bytes()[index..].starts_with(b"::") {
                        last_segment.clear();
                        index += 2;
                    } else {
                        break;
                    }
                }
                if !last_segment.is_empty() {
                    commands.push(last_segment);
                }
                cursor = index;
            }
        }
        assert!(
            !commands.is_empty(),
            "failed to parse any commands from lib.rs"
        );
        commands
    }

    #[test]
    fn every_role_parses_and_round_trips() {
        let roles = [
            Role::Owner,
            Role::Accountant,
            Role::Cashier,
            Role::StockKeeper,
        ];
        for role in roles {
            let raw = role_as_str(role);
            assert_eq!(parse_role(raw), Some(role), "round trip failed for {raw}");
        }
        assert_eq!(parse_role("unknown"), None);
        assert_eq!(parse_role(""), None);
    }

    #[test]
    fn command_table_has_no_duplicates() {
        let mut seen = HashSet::new();
        for (name, _) in COMMAND_PERMISSIONS {
            assert!(
                seen.insert(*name),
                "duplicate command permission entry: {name}"
            );
        }
    }

    #[test]
    fn table_covers_every_registered_command() {
        let registered = registered_commands();
        assert!(
            !registered.is_empty(),
            "failed to parse any commands from lib.rs"
        );

        let registered_set: HashSet<String> = registered.into_iter().collect();
        let new_b11: HashSet<&str> = NEW_B11_COMMANDS.iter().copied().collect();

        for name in &registered_set {
            assert!(
                permission_for(name).is_some(),
                "registered command has no declared permission: {name}"
            );
        }

        for (name, _) in COMMAND_PERMISSIONS {
            assert!(
                registered_set.contains(*name) || new_b11.contains(*name),
                "permission table contains an unregistered command: {name}"
            );
        }
    }

    #[test]
    fn role_matrix_matches_contract() {
        for permission in ALL_PERMISSIONS {
            assert!(
                role_allows(Role::Owner, *permission),
                "owner should allow {permission:?}"
            );
        }

        for permission in [
            Permission::UsersManage,
            Permission::SettingsWrite,
            Permission::BackupManage,
            Permission::ApprovalDecide,
            Permission::WallySettings,
            Permission::AdminTools,
        ] {
            assert!(
                !role_allows(Role::Accountant, permission),
                "accountant should be denied {permission:?}"
            );
        }

        for permission in [
            Permission::SalesCancel,
            Permission::BackupManage,
            Permission::PurchasesWrite,
            Permission::UsersManage,
        ] {
            assert!(
                !role_allows(Role::Cashier, permission),
                "cashier should be denied {permission:?}"
            );
        }
        assert!(role_allows(Role::Cashier, Permission::SalesIssue));
        assert!(role_allows(Role::Cashier, Permission::PosUse));

        assert!(role_allows(Role::StockKeeper, Permission::InventoryWrite));
        assert!(role_allows(Role::StockKeeper, Permission::PurchasesPost));
        for permission in [
            Permission::SalesRead,
            Permission::PaymentsWrite,
            Permission::PosUse,
            Permission::UsersManage,
        ] {
            assert!(
                !role_allows(Role::StockKeeper, permission),
                "stock_keeper should be denied {permission:?}"
            );
        }
    }
}
