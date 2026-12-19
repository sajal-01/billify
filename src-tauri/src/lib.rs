// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

pub mod commands;
pub mod db;
pub mod integrations;
pub mod services;

pub use billing_core;

use std::sync::Arc;
use tauri::Manager;

/// Adds the developer-only commands to the Specta/Tauri command list only
/// when the `dev` channel cfg is active. The common token list is forwarded
/// unchanged so both lists stay identical apart from the dev entries.
macro_rules! with_dev_commands {
    ($($common:tt)*) => {{
        #[cfg(billify_dev)]
        {
            tauri_specta::collect_commands![
                $($common)*
                commands::edition::edition_set,
                commands::update::update_set_endpoint_override,
                commands::update::update_get_endpoint_override,
                commands::wally::wally_set_developer_mode
            ]
        }
        #[cfg(not(billify_dev))]
        {
            tauri_specta::collect_commands![
                $($common)*
            ]
        }
    }};
}

fn bindings() -> tauri_specta::Builder<tauri::Wry> {
    let all = with_dev_commands![
        commands::auth::get_auth_session,
        commands::auth::auth_login,
        commands::auth::auth_signup,
        commands::auth::auth_logout,
        commands::auth::list_users,
        commands::auth::create_user,
        commands::auth::update_user_role,
        commands::auth::set_user_active,
        commands::auth::reset_user_password,
        commands::app_info,
        commands::db_health,
        commands::system_stats,
        commands::calc_invoice_preview,
        commands::get_setup_status,
        commands::list_states,
        commands::complete_setup,
        commands::get_business_settings,
        commands::update_business_profile,
        commands::upload_business_logo,
        commands::remove_business_logo,
        commands::upload_business_signature,
        commands::remove_business_signature,
        commands::validate_and_encode_image,
        commands::update_document_series_prefixes,
        commands::get_invoice_template_preference,
        commands::set_invoice_template_preference,
        commands::get_template_design_settings,
        commands::save_template_design_settings,
        commands::get_document_layout,
        commands::get_layout_default,
        commands::set_layout_default,
        commands::get_document_template_config,
        commands::save_document_template_config,
        commands::check_party_duplicates,
        commands::create_party,
        commands::update_party,
        commands::deactivate_party,
        commands::restore_party,
        commands::get_party,
        commands::list_parties,
        commands::preview_parties_csv_import,
        commands::commit_parties_csv_import,
        commands::export_parties_csv,
        commands::list_units,
        commands::create_unit,
        commands::toggle_unit_active,
        commands::list_tax_rates,
        commands::search_hsn_sac,
        commands::create_hsn_sac,
        commands::find_item_by_barcode,
        commands::bulk_update_items,
        commands::set_hsn_rate,
        commands::list_hsn_rate_history,
        commands::create_item,
        commands::update_item,
        commands::deactivate_item,
        commands::restore_item,
        commands::get_item,
        commands::list_items,
        commands::preview_items_csv_import,
        commands::commit_items_csv_import,
        commands::export_items_csv,
        commands::create_sales_draft,
        commands::update_sales_draft,
        commands::issue_sales_invoice,
        commands::cancel_sales_invoice,
        commands::duplicate_sales_invoice_as_draft,
        commands::duplicate_sales_document_as_type,
        commands::get_sales_invoice,
        commands::import_einvoice_response,
        commands::get_einvoice_registration,
        commands::list_pending_irn_invoices,
        commands::record_portal_einvoice_cancellation,
        commands::get_last_sale_rates,
        commands::list_sales_invoices,
        commands::list_projects,
        commands::create_project,
        commands::update_project,
        commands::list_work_orders,
        commands::create_work_order,
        commands::update_work_order,
        commands::save_construction_details,
        commands::get_construction_details,
        commands::get_construction_context,
        commands::calc_construction_deductions,
        commands::get_document_workflow,
        commands::transition_document,
        commands::convert_document,
        commands::list_document_links,
        commands::get_commercial_details,
        commands::save_commercial_details,
        commands::get_purchase_order_tracking,
        commands::link_advance_receipt,
        commands::revise_quotation,
        commands::mark_challan_delivered,
        commands::list_pending_returns,
        commands::list_open_purchase_orders,
        commands::create_prospect,
        commands::export_sales_invoice_pdf,
        commands::export_gst_portal_json,
        commands::record_payment,
        commands::edit_payment_allocations,
        commands::update_cheque_status,
        commands::reverse_payment,
        commands::get_payment,
        commands::list_payments,
        commands::list_party_open_invoices,
        commands::get_outstanding_ageing,
        commands::get_party_ledger,
        commands::export_party_ledger_pdf,
        commands::list_party_open_purchase_bills,
        commands::create_purchase_draft,
        commands::update_purchase_draft,
        commands::post_purchase_bill,
        commands::cancel_purchase_bill,
        commands::get_purchase_bill,
        commands::list_purchase_bills,
        commands::generate_rcm_self_invoice,
        commands::get_rcm_self_invoice,
        commands::find_rcm_self_invoice_for_bill,
        commands::export_rcm_self_invoice_json,
        commands::last_po_rates,
        commands::duplicate_purchase_as_doc_type,
        commands::export_purchase_pdf,
        commands::check_vendor_invoice_duplicate,
        commands::list_warehouses,
        commands::list_all_warehouses,
        commands::create_warehouse,
        commands::update_warehouse,
        commands::set_warehouse_active,
        commands::get_stock_summary,
        commands::get_low_stock_items,
        commands::get_item_stock_ledger,
        commands::create_stock_adjustment,
        commands::set_opening_stock,
        commands::get_negative_stock_policy,
        commands::set_negative_stock_policy,
        commands::update_item_tracking_flags,
        commands::create_item_batch,
        commands::list_item_batches,
        commands::get_expiring_batches,
        commands::get_batch_pick_suggestions,
        commands::list_item_serials,
        commands::set_serial_warranty,
        commands::assign_item_stock_to_batch,
        commands::assign_item_stock_to_serials,
        commands::create_price_list,
        commands::list_price_lists,
        commands::set_price_list_active,
        commands::list_price_list_slabs,
        commands::set_price_list_slabs,
        commands::assign_party_price_list,
        commands::set_party_item_price,
        commands::create_scheme,
        commands::list_schemes,
        commands::set_scheme_active,
        commands::resolve_prices,
        commands::get_party_item_history,
        commands::get_credit_check,
        commands::update_credit_actions,
        commands::pos_checkout,
        commands::pos_hold_cart,
        commands::pos_list_held_carts,
        commands::pos_delete_held_cart,
        commands::pos_upi_qr,
        commands::open_share_url,
        commands::reveal_exported_file,
        commands::list_payment_reminders,
        commands::set_party_reminder_opt_out,
        commands::mark_party_reminded,
        commands::get_party_reminder_settings,
        commands::get_due_bill_notifications,
        commands::get_due_soon_setting,
        commands::set_due_soon_setting,
        commands::list_bank_accounts,
        commands::create_bank_account,
        commands::set_bank_account_active,
        commands::get_bank_charge_account_setting,
        commands::set_bank_charge_account_setting,
        commands::preview_bank_statement_import,
        commands::save_bank_statement_mapping,
        commands::commit_bank_statement_import,
        commands::list_bank_statement_lines,
        commands::list_bank_match_proposals,
        commands::confirm_bank_match,
        commands::unmatch_bank_line,
        commands::create_bank_draft,
        commands::list_bank_drafts,
        commands::post_bank_draft,
        commands::discard_bank_draft,
        commands::get_bank_reconciliation_statement,
        commands::list_pdc_register,
        commands::get_pdc_reminders,
        commands::create_variant_matrix,
        commands::list_item_variants,
        commands::set_item_variant_parent,
        commands::get_variant_rollup,
        commands::get_stock_ageing,
        commands::get_slow_moving_stock,
        commands::get_reorder_report,
        commands::create_stock_transfer,
        commands::get_stock_transfer,
        commands::list_stock_transfers,
        commands::cancel_stock_transfer,
        commands::create_bom,
        commands::update_bom,
        commands::set_bom_active,
        commands::get_bom,
        commands::list_boms,
        commands::check_production_feasibility,
        commands::create_production_order_draft,
        commands::update_production_order_draft,
        commands::start_production_order,
        commands::complete_production_order,
        commands::cancel_production_order,
        commands::get_production_order,
        commands::list_production_orders,
        commands::list_accounts,
        commands::create_account,
        commands::set_account_active,
        commands::backfill_journals,
        commands::get_trial_balance,
        commands::get_account_ledger,
        commands::get_day_book,
        commands::get_profit_and_loss,
        commands::get_balance_sheet,
        commands::get_accounting_reconciliation,
        commands::get_operational_report,
        commands::export_operational_report,
        commands::get_dashboard,
        commands::get_backup_status,
        commands::get_backup_activity,
        commands::set_backup_settings,
        commands::create_manual_backup,
        commands::restore_backup,
        commands::export_all_data,
        commands::get_approval_rules,
        commands::set_approval_rule,
        commands::list_approval_requests,
        commands::approve_approval_request,
        commands::reject_approval_request,
        commands::list_audit_log,
        commands::export_audit_log,
        commands::preview_received_invoice_import,
        commands::save_received_invoice_mapping,
        commands::commit_received_invoice_import,
        commands::list_received_invoices,
        commands::get_gstr2b_reconciliation,
        commands::get_gstr2b_tolerance_settings,
        commands::set_gstr2b_tolerance_settings,
        commands::set_ims_decision,
        commands::get_itc_summary,
        commands::list_supplier_followups,
        commands::build_supplier_followup_message,
        commands::get_ims_export_status,
        commands::get_gstr2b_report,
        commands::confirm_gstr2b_possible_match,
        commands::preview_ims_json_import,
        commands::commit_ims_json_import,
        commands::build_ims_decision_export,
        commands::export_ims_decisions,
        commands::export_gstr2b_report,
        commands::export_purchase_register_template,
        commands::get_gstr1_preflight,
        commands::get_gstr1_export_status,
        commands::request_gstr1_export,
        commands::get_gstr1_prepared_sections,
        commands::get_gstr3b_summary,
        commands::get_gstr3b_tables,
        commands::export_gstr3b_csv,
        commands::export_gstr1_section_csvs,
        commands::list_pending_sales_orders,
        commands::list_salesmen,
        commands::create_salesman,
        commands::update_salesman,
        commands::set_salesman_active,
        commands::get_salesman_commission_report,
        commands::list_cost_centres,
        commands::create_cost_centre,
        commands::set_cost_centre_active,
        commands::get_cost_centre_summary,
        commands::preview_expense_voucher,
        commands::create_expense_voucher_draft,
        commands::update_expense_voucher_draft,
        commands::post_expense_voucher,
        commands::cancel_expense_voucher,
        commands::get_expense_voucher,
        commands::list_expense_vouchers,
        commands::list_recurring_invoices,
        commands::create_recurring_invoice,
        commands::set_recurring_invoice_active,
        commands::generate_due_recurring_invoices,
        commands::get_profitability_report,
        commands::get_top_slow_sellers,
        commands::get_cash_credit_sales_summary,
        commands::get_payment_mode_summary,
        commands::get_msme_payables_ageing,
        commands::get_msme_settings,
        commands::set_msme_settings,
        commands::export_profitability_report,
        commands::export_top_slow_sellers,
        commands::export_cash_credit_summary,
        commands::export_payment_mode_summary,
        commands::export_msme_payables_report,
        commands::open_external_url,
        commands::validate_gstin_detailed,
        commands::get_gstin_provider_settings,
        commands::set_gstin_provider_settings,
        commands::lookup_gstin_with_provider,
        commands::apply_gstin_provider_result,
        commands::record_party_gstin_status,
        commands::get_party_gstin_warning,
        commands::preview_received_invoice_party_candidates,
        commands::preview_irn_response_party_candidates,
        commands::apply_imported_party_candidate,
        commands::wally::wally_status,
        commands::wally::wally_settings_get,
        commands::wally::wally_settings_set,
        commands::wally::wally_conversation_create,
        commands::wally::wally_conversation_list,
        commands::wally::wally_conversation_page,
        commands::wally::wally_archived_conversations,
        commands::wally::wally_conversation_archive,
        commands::wally::wally_conversation_get,
        commands::wally::wally_conversation_delete,
        commands::wally::wally_conversation_rename,
        commands::wally::wally_recent_activity,
        commands::wally::wally_chat_send,
        commands::wally::wally_invoice_extract,
        commands::wally::wally_invoice_review,
        commands::wally::wally_invoice_discard,
        commands::wally::wally_preferences_get,
        commands::wally::wally_preferences_set,
        commands::wally::wally_chat_cancel,
        commands::wally::wally_chat_poll,
        commands::wally::wally_chat_close,
        commands::wally::wally_model_download,
        commands::wally::wally_model_download_cancel,
        commands::wally::wally_model_remove,
        commands::wally::wally_model_terms_accept,
        commands::wally::wally_model_requirement,
        commands::wally::wally_conversation_mode_get,
        commands::wally::wally_conversation_mode_set,
        commands::wally::agent_action_list,
        commands::wally::agent_policy_get,
        commands::wally::agent_policy_set,
        commands::wally::agent_pin_list,
        commands::wally::agent_pin_set,
        commands::wally::agent_approval_list,
        commands::wally::agent_approval_approve,
        commands::wally::agent_approval_reject,
        commands::wally::agent_run_create,
        commands::wally::agent_run_list,
        commands::wally::agent_run_get,
        commands::wally::agent_run_next,
        commands::wally::agent_run_cancel,
        commands::wally::agent_run_resume,
        commands::wally::agent_activity_list,
        commands::edition::edition_get,
        commands::notifications::notifications_list,
        commands::notifications::notifications_push,
        commands::notifications::notifications_mark_read,
        commands::notifications::notifications_mark_all_read,
        commands::notifications::notifications_dismiss,
        commands::notifications::notifications_clear,
        commands::notifications::notification_settings_get,
        commands::notifications::notification_settings_set,
        commands::update::update_check,
        commands::update::update_auto_check,
        commands::update::update_status,
        commands::update::update_install,
        commands::update::update_cancel_auto_install,
        commands::update::update_set_work_guard,
    ];
    tauri_specta::Builder::new()
        .commands(all)
        // Event payloads are exported so the frontend never hand-duplicates
        // the streaming contract.
        .typ::<services::agent::ChatEvent>()
        .typ::<services::agent::ChatFailure>()
        .typ::<services::agent::ChatStart>()
        .typ::<services::agent::RunPoll>()
        .typ::<services::ai::download::DownloadProgress>()
        .typ::<services::ai::download::DownloadOutcome>()
        .typ::<services::ai::download::Requirement>()
        .typ::<commands::wally::ModelFailure>()
        .error_handling(tauri_specta::ErrorHandlingMode::Result)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let bindings = bindings();
    #[cfg(all(desktop, debug_assertions))]
    export_bindings(&bindings).expect("Failed to export IPC bindings");
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(tauri_plugin_fs::init())
        .plugin(commands::update::android_plugin());
    #[cfg(desktop)]
    let builder = builder
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }));
    let app = builder
        .invoke_handler(commands::auth::require_auth(bindings.invoke_handler()))
        .setup(|app| {
            let path = app.path().app_data_dir()?;
            let worker_path = path.clone();
            let (database, auth, log_guard) = tauri::async_runtime::block_on(
                tauri::async_runtime::spawn_blocking(move || -> db::DbResult<_> {
                    std::fs::create_dir_all(&path)?;
                    let appender = tracing_appender::rolling::Builder::new()
                        .rotation(tracing_appender::rolling::Rotation::DAILY)
                        .filename_prefix("backend")
                        .max_log_files(7)
                        .build(path.join("logs"))?;
                    let (writer, guard) = tracing_appender::non_blocking(appender);
                    let _ = tracing_subscriber::fmt()
                        .with_ansi(false)
                        .with_target(false)
                        .with_writer(writer)
                        .try_init();
                    let database = db::open(&path.join("billing.sqlite")).inspect_err(|_| {
                        tracing::error!(
                            operation = "database_startup",
                            "Database initialization failed"
                        );
                    })?;
                    let auth = services::auth::Auth::open(&path.join("auth.sqlite")).inspect_err(
                        |_| {
                            tracing::error!(
                                operation = "auth_startup",
                                "Auth initialization failed"
                            );
                        },
                    )?;
                    if services::data_safety::apply_pending_restore(&database, &path).is_err() {
                        tracing::error!(
                            operation = "staged_restore",
                            "Restore failed; previous database retained"
                        );
                        services::data_safety::discard_failed_restore(&path);
                    }
                    Ok((database, auth, guard))
                }),
            )?
            .map_err(|_| std::io::Error::other("Database initialization failed"))?;
            let database = Arc::new(database);
            app.manage(Arc::clone(&database));
            app.manage(Arc::new(auth));
            app.manage(log_guard);
            let manager = app.path().resource_dir().map_or_else(
                |_| crate::services::ai::ModelManager::new(),
                |resources| crate::services::ai::ModelManager::with_paths(
                    crate::services::ai::download::models_dir(&worker_path), resources,
                ),
            );
            app.manage(Arc::new(manager));
            let cache_dir = app.path().app_cache_dir().map_err(|_| std::io::Error::other("App cache path unavailable"))?;
            let wally_storage = Arc::new(services::wally_storage::WallyStorage::new(&worker_path, &cache_dir));
            app.manage(Arc::clone(&wally_storage));
            tauri::async_runtime::spawn_blocking(move || {
                if wally_storage.purge_expired().is_err() {
                    tracing::warn!(operation = "wally_remove_expired_reviews");
                }
            });
            app.manage(Arc::new(crate::services::agent::RunRegistry::new()));
            app.manage(Arc::new(commands::wally::DownloadRegistry::new()));
            // R01: install identity (UUID v4, app data, never sent in R01),
            // update state machine and pending download handles.
            let install_id = crate::services::update::load_or_create_install_id(&worker_path)
                .map_err(|_| std::io::Error::other("Install ID initialization failed"))?;
            app.manage(crate::services::update::InstallId(install_id));
            let update_runtime = Arc::new(crate::services::update::UpdateRuntime::new());
            let pending_updates = Arc::new(commands::update::PendingUpdates::new());
            app.manage(Arc::clone(&update_runtime));
            app.manage(Arc::clone(&pending_updates));
            let scheduler_app = app.handle().clone();
            let scheduler_db = Arc::clone(&database);
            let scheduler_runtime = Arc::clone(&update_runtime);
            let scheduler_pending = Arc::clone(&pending_updates);
            std::thread::Builder::new()
                .name("billify-update-scheduler".into())
                .spawn(move || {
                    // Cloud edition: first check after 30 s, then every 6 h with
                    // jitter and backoff. Free edition is checked locally and
                    // never makes a background network call.
                    std::thread::sleep(std::time::Duration::from_secs(
                        crate::services::update::CLOUD_STARTUP_DELAY_SECS,
                    ));
                    let mut failures = 0u32;
                    loop {
                        let edition = crate::services::edition::edition(&scheduler_db)
                            .unwrap_or(crate::services::edition::Edition::Free);
                        if edition == crate::services::edition::Edition::Cloud {
                            let result = tauri::async_runtime::block_on(
                                commands::update::run_scheduled_check(
                                    scheduler_app.clone(),
                                    Arc::clone(&scheduler_db),
                                    Arc::clone(&scheduler_runtime),
                                    Arc::clone(&scheduler_pending),
                                ),
                            );
                            match result {
                                Ok(status)
                                    if matches!(
                                        status.state,
                                        crate::services::update::UpdatePhase::UpToDate { .. }
                                            | crate::services::update::UpdatePhase::Available
                                            | crate::services::update::UpdatePhase::Downloading { .. }
                                            | crate::services::update::UpdatePhase::Verifying
                                            | crate::services::update::UpdatePhase::Ready
                                    ) =>
                                {
                                    failures = 0;
                                }
                                _ => failures = failures.saturating_add(1),
                            }
                        } else {
                            failures = 0;
                        }
                        let seed = u64::from_le_bytes(
                            uuid::Uuid::new_v4().as_bytes()[..8]
                                .try_into()
                                .unwrap_or([0; 8]),
                        );
                        std::thread::sleep(crate::services::update::cloud_check_delay(
                            failures, seed,
                        ));
                    }
                })?;
            std::thread::Builder::new()
                .name("billify-backup".into())
                .spawn(move || {
                    loop {
                        if services::data_safety::rolling_backup(&database, &worker_path, false)
                            .is_err()
                        {
                            tracing::warn!(
                                operation = "daily_backup",
                                "Daily backup did not complete"
                            );
                        }
                        std::thread::sleep(std::time::Duration::from_secs(15 * 60));
                    }
                })?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Application startup failed");
    let exit_started = std::sync::atomic::AtomicBool::new(false);
    app.run(move |app, event| {
        if let tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
            if exit_started.swap(true, std::sync::atomic::Ordering::AcqRel) {
                return;
            }
            let app = app.clone();
            let db = Arc::clone(&app.state::<Arc<db::Database>>());
            tauri::async_runtime::spawn_blocking(move || {
                if let Ok(dir) = app.path().app_data_dir()
                    && services::data_safety::rolling_backup(&db, &dir, true).is_err()
                {
                    tracing::warn!(operation = "exit_backup", "Exit backup did not complete");
                }
                app.exit(0);
            });
        }
    });
}

#[cfg(any(all(desktop, debug_assertions), test))]
fn export_bindings(
    builder: &tauri_specta::Builder<tauri::Wry>,
) -> Result<(), Box<dyn std::error::Error>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../src/types/generated/bindings.ts"
    );
    builder.export(specta_typescript::Typescript::default(), path)?;
    // rc.29 emits one `any` assertion in its generic Result runtime. Normalize
    // it to the declared error type without weakening project lint settings.
    let generated = std::fs::read_to_string(path)?;
    let generated = normalize_bindings(&generated)?;
    std::fs::write(path, generated)?;
    Ok(())
}

#[cfg(any(all(desktop, debug_assertions), test))]
fn normalize_bindings(generated: &str) -> Result<String, std::io::Error> {
    const EXPECTED: &str = "error: e as any";
    if generated.matches(EXPECTED).count() != 1 {
        return Err(std::io::Error::other(
            "Expected exactly one Specta Result assertion",
        ));
    }
    let normalized = generated.replace(EXPECTED, "error: e as E");
    if normalized
        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
        .any(|token| token == "any")
    {
        return Err(std::io::Error::other(
            "Unexpected any token in generated bindings",
        ));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    #[test]
    fn normalization_rejects_generator_drift() {
        for input in [
            "",
            "error: e as E",
            "error: e as any; error: e as any",
            "error: e as any; type Unsafe = any;",
        ] {
            assert!(
                super::normalize_bindings(input).is_err(),
                "accepted {input:?}"
            );
        }
        let normalized = super::normalize_bindings("error: e as any; const company = 1;").unwrap();
        assert_eq!(normalized, "error: e as E; const company = 1;");
    }
    #[test]
    fn export_bindings() {
        super::export_bindings(&super::bindings()).unwrap();
        let generated = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../src/types/generated/bindings.ts"
        ))
        .unwrap();
        assert_eq!(generated.matches("error: e as E").count(), 1);
        assert!(
            !generated
                .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                .any(|token| token == "any")
        );
        assert!(!generated.contains("greet"));
        #[cfg(not(billify_dev))]
        {
            for banned in [
                "editionSet",
                "updateSetEndpointOverride",
                "updateGetEndpointOverride",
                "wallySetDeveloperMode",
            ] {
                assert!(
                    !generated.contains(banned),
                    "production bindings contain developer command {banned}"
                );
            }
        }
    }

    #[cfg(not(billify_dev))]
    #[test]
    fn production_channel_omits_developer_commands_from_common_registration() {
        let source = include_str!("lib.rs");
        let macro_start = source
            .find("macro_rules! with_dev_commands")
            .expect("command macro missing");
        let macro_end = source
            .find("fn bindings()")
            .expect("bindings function missing");
        let macro_body = &source[macro_start..macro_end];
        let dev_cfg = macro_body
            .find("#[cfg(billify_dev)]")
            .expect("dev cfg branch missing");
        let prod_cfg = macro_body
            .find("#[cfg(not(billify_dev))]")
            .expect("production cfg branch missing");
        let dev_block = &macro_body[dev_cfg..prod_cfg];
        let prod_block = &macro_body[prod_cfg..];
        for command in [
            "commands::edition::edition_set",
            "commands::update::update_set_endpoint_override",
            "commands::update::update_get_endpoint_override",
            "commands::wally::wally_set_developer_mode",
        ] {
            assert!(
                dev_block.contains(command),
                "dev command missing from dev branch: {command}"
            );
            assert!(
                !prod_block.contains(command),
                "production command list contains developer command {command}"
            );
        }
        let call_start = source
            .find("with_dev_commands![")
            .expect("command macro call missing")
            + "with_dev_commands![".len();
        let call_end = source[call_start..]
            .find("];")
            .map(|offset| call_start + offset)
            .expect("command macro call end missing");
        let common = &source[call_start..call_end];
        for command in [
            "edition_set",
            "update_set_endpoint_override",
            "update_get_endpoint_override",
            "wally_set_developer_mode",
        ] {
            assert!(
                !common.contains(command),
                "common command list contains developer command {command}"
            );
        }
    }
}
