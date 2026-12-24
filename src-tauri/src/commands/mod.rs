// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

pub(crate) mod auth;
pub(crate) mod automation;
pub(crate) mod edition;
pub(crate) mod notifications;
pub(crate) mod support;
pub(crate) mod update;
pub(crate) mod wally;

use crate::services::reports::{Dashboard, ReportInput, ReportPage};
use crate::{
    db::Database,
    services::{
        self, AppError, AppInfo, DbHealth,
        accounting::{AccountDto, BackfillJournalsResult, CreateAccountInput},
        accounting_reports::{
            AccountLedgerDto, AccountLedgerInput, AccountingPeriodInput,
            AccountingReconciliationDto, BalanceSheetDto, BalanceSheetInput, DayBookDto,
            DayBookInput, ProfitAndLossDto, TrialBalanceDto,
        },
        approvals::{ApprovalRequestDto, ApprovalRuleDto},
        audit::{AuditLogPageDto, ListAuditLogInput},
        banking::{
            BankAccountDto, BankChargeAccountSettingDto, CreateBankAccountInput,
            SetBankChargeAccountInput,
        },
        banking_reconcile::{
            BankDraftDto, ConfirmMatchInput, CreateBankDraftInput, LineProposalsDto,
            ListBankDraftsInput, MatchProposalsInput, PdcRegisterInput, PdcRemindersInput,
            PdcRowDto, ReconciliationStatementDto, ReconciliationStatementInput, StatementLineDto,
        },
        banking_statement::{
            BankStatementLineDto, CommitStatementInput, CommitStatementResult,
            ListStatementLinesInput, PreviewStatementInput, SaveStatementMappingInput,
            SavedStatementMappingDto, StatementPreviewResult,
        },
        batches::{
            AssignItemStockToBatchInput, AssignItemStockToSerialsInput, BatchPickSuggestionsResult,
            CreateItemBatchInput, ExpiringBatchesResult, GetBatchPickSuggestionsInput,
            GetExpiringBatchesInput, ItemBatchDto, ItemSerialDto, ListItemBatchesInput,
            ListItemBatchesResult, ListItemSerialsInput, ListItemSerialsResult,
            SetSerialWarrantyInput,
        },
        catalog::{
            BulkUpdateItemsInput, BulkUpdateItemsResult, CreateHsnSacInput, CreateUnitInput,
            HsnRateHistoryDto, HsnSacDto, ItemCsvCommitResult, ItemCsvPreviewResult, ItemDto,
            ItemInput, ListItemsInput, ListItemsResult, SetHsnRateInput, TaxRateDto, UnitDto,
        },
        construction::{
            ConstructionContextDto, ConstructionDeductionsDto, ConstructionDeductionsInput,
            ConstructionInvoiceDto, ConstructionInvoiceInput, ListWorkOrdersInput, ProjectDto,
            ProjectInput, WorkOrderDto, WorkOrderInput,
        },
        data_safety::{self, BackupAction, BackupActivity, BackupSettings, BackupStatus},
        documents::{
            CommercialDetailsDto, ConvertDocumentInput, DocumentLinkDto, DocumentWorkflowDto,
            OpenPurchaseOrderDto, PendingReturnDto, PurchaseOrderTrackingDto,
            SaveCommercialDetailsInput, TransitionDocumentInput,
        },
        einvoice_registration::{
            EinvoiceRegistrationDto, ImportEinvoiceResponseInput, ListPendingIrnInput,
            PendingIrnInvoiceDto, PortalCancellationDto, RecordPortalCancellationInput,
        },
        expenses::{
            CostCentreSummaryInput, CostCentreSummaryRowDto, ExpensePreviewDto, ExpenseVoucherDto,
            ExpenseVoucherInput, ListExpenseVouchersInput,
        },
        gst_preview::{InvoicePreviewInput, InvoicePreviewResult},
        gstin_lookup::{
            ApplyGstinLookupInput, ApplyImportedPartyInput, GstinLookupPreviewDto,
            GstinProviderSettingsDto, ImportedPartyCandidateDto, LookupGstinInput,
            RecordPartyGstinStatusInput, SetGstinProviderSettingsInput,
        },
        gstin_validation::{GstinValidationDto, validate_gstin_offline},
        gstr_preparation::{
            GstfilingInput, Gstr1ExportStatusDto, Gstr1PreflightDto, Gstr1SectionDto,
            Gstr1SectionExportDto, Gstr3bSummaryDto, Gstr3bTablesDto,
        },
        inventory::{
            ItemStockLedgerInput, ItemStockLedgerResult, ListStockSummaryInput,
            ListStockSummaryResult, ListStockTransfersInput, ListStockTransfersResult,
            NegativeStockPolicyDto, OpeningStockInput, ReorderReportInput, ReorderReportResult,
            SlowMovingStockInput, SlowMovingStockResult, StockAdjustmentInput, StockAgeingInput,
            StockAgeingResult, StockMutationResult, StockSummaryItemDto, StockTransferDto,
            StockTransferInput, UpdateItemTrackingFlagsInput, WarehouseDto, WarehouseInput,
        },
        invoice_templates::{
            DocumentTemplateConfigDto, LayoutDefaultOwner, LayoutId,
            SaveDocumentTemplateConfigInput, SaveTemplateDesignSettingsInput,
            TemplateDesignSettingsDto,
        },
        manufacturing::{
            BomDto, BomInput, CancelProductionOrderInput, CompleteProductionOrderInput,
            ListBomsInput, ListBomsResult, ListProductionOrdersInput, ListProductionOrdersResult,
            ProductionFeasibilityDto, ProductionOrderDto, ProductionOrderInput,
            StartProductionOrderInput,
        },
        orders::{
            CommissionReportInput, CostCentreDto, CostCentreInput, PendingOrderDto,
            PendingOrdersInput, SalesmanCommissionReportDto, SalesmanDto, SalesmanInput,
        },
        parties::{
            ListPartiesInput, ListPartiesResult, PartyCsvCommitResult, PartyCsvPreviewResult,
            PartyDto, PartyDuplicateCheck, PartyInput, PartyMutationResult,
        },
        payments::{
            AgeingQueryInput, AgeingReportDto, ListPaymentsInput, ListPaymentsResult,
            OpenInvoiceDto, PartyLedgerDto, PartyLedgerInput, PaymentAllocationInput, PaymentDto,
            RecordPaymentInput,
        },
        pdf_export::{
            ExportPartyLedgerPdfInput, ExportPurchasePdfInput, ExportSalesInvoicePdfInput,
            ExportedPdfResult,
        },
        pos::{HoldCartInput, PosCheckoutInput, PosCheckoutResult, PosHeldCartDto, PosUpiQrResult},
        pricing::{
            AssignPartyPriceListInput, CreditCheckDto, CreditCheckInput, PartyItemHistoryDto,
            PartyItemHistoryInput, PartyItemPriceDto, PriceListDto, PriceListInput,
            PriceListSlabDto, ResolvePricesInput, ResolvePricesResult, SchemeDto, SchemeInput,
            SetPartyItemPriceInput, SetPriceListSlabsInput, UpdateCreditActionsInput,
        },
        profitability::{
            CashCreditSummaryDto, MsmeAgeingInput, MsmePayablesAgeingDto, MsmeSettingsDto,
            PaymentModeSummaryDto, ProfitabilityInput, ProfitabilityReportDto, SalesSummaryInput,
            SetMsmeSettingsInput, TopSlowInput, TopSlowSellersDto,
        },
        purchases::{
            LastPoRateDto, ListPurchaseBillsInput, ListPurchaseBillsResult, PurchaseBillDto,
            PurchaseBillInput,
        },
        rcm_self_invoice::{
            GenerateRcmSelfInvoiceInput, RcmSelfInvoiceDto, RcmSelfInvoiceExportInput,
        },
        received_invoices::{
            CommitReceivedInvoiceInput, CommitReceivedInvoiceResult, ConfirmPossibleMatchInput,
            ExportPurchaseRegisterInput, FollowupMessageDto, FollowupMessageInput, Gstr2bReportDto,
            Gstr2bToleranceDto, ImsDecisionExportDto, ImsExportStatusDto, ImsPreviewDto,
            ItcSummaryDto, ListReceivedInvoicesInput, PeriodInput, PreviewImsJsonInput,
            PreviewReceivedInvoiceInput, ReceivedInvoiceDto, ReceivedInvoicePreviewResult,
            ReconciliationInput, ReconciliationRowDto, SaveReceivedInvoiceMappingInput,
            SavedReceivedInvoiceMappingDto, SetGstr2bToleranceInput, SetImsDecisionInput,
            SupplierFollowupDto,
        },
        recurring::{CreateRecurringInvoiceInput, RecurringInvoiceDto, RecurringRunResultDto},
        reminders::{
            DueBillNotificationDto, DueBillNotificationsInput, DueSoonSettingDto,
            MarkRemindedInput, PartyReminderSettingsDto, PaymentReminderDto, PaymentRemindersInput,
            SetDueSoonSettingInput, SetReminderOptOutInput,
        },
        sales::{
            ListSalesInvoicesInput, ListSalesInvoicesResult, SalesInvoiceDto, SalesInvoiceInput,
        },
        setup::{
            BusinessSettingsDto, CompleteSetupInput, InvoiceTemplatePreferenceDto, SetupStatus,
            StateOption, UpdateBusinessProfileInput, UpdateSeriesPrefixInput,
        },
        variants::{
            CreateVariantMatrixInput, ListItemVariantsInput, SetItemVariantParentInput,
            VariantGridDto, VariantRollupDto,
        },
    },
};
#[cfg(any(desktop, target_os = "android"))]
use age::secrecy::{ExposeSecret, SecretString};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{path::PathBuf, sync::Arc};

#[cfg(any(desktop, target_os = "android"))]
use tauri_plugin_dialog::DialogExt;
#[cfg(target_os = "android")]
use tauri_plugin_dialog::FilePath;
#[cfg(target_os = "android")]
use tauri_plugin_fs::{FsExt, OpenOptions};

/// P13: the in-app assistant may create and edit drafts, but it may never
/// issue, cancel, restore or back up. Tauri callers default to the user; the
/// agent action layer must pass `caller = "agent"` and is rejected here even if
/// a future tool forgets its own guard.
pub(crate) fn require_user_caller(caller: Option<&str>) -> Result<(), AppError> {
    if caller.map(str::trim) == Some("agent") {
        return Err(AppError {
            code: "FORBIDDEN_CALLER".into(),
            message: "The assistant cannot perform this action. Ask the user to do it.".into(),
            fields: None,
        });
    }
    Ok(())
}

#[cfg(test)]
mod caller_tests {
    use super::require_user_caller;

    #[test]
    fn agent_is_rejected_from_privileged_commands() {
        let error = require_user_caller(Some("agent")).unwrap_err();
        assert_eq!(error.code, "FORBIDDEN_CALLER");
    }

    #[test]
    fn user_and_missing_callers_are_allowed() {
        assert!(require_user_caller(Some("user")).is_ok());
        assert!(require_user_caller(None).is_ok());
        assert!(require_user_caller(Some(" agent ")).is_err());
    }
}

#[tauri::command]
#[specta::specta]
pub async fn app_info(db: tauri::State<'_, Arc<Database>>) -> Result<AppInfo, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::app_info(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn db_health(db: tauri::State<'_, Arc<Database>>) -> Result<DbHealth, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::db_health(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

/// Whole-machine CPU and memory sample for the AI health card.
#[tauri::command]
#[specta::specta]
pub async fn system_stats() -> Result<services::system_stats::SystemStats, AppError> {
    tauri::async_runtime::spawn_blocking(services::system_stats::sample)
        .await
        .map_err(|_| AppError::internal("system_stats_worker"))?
}

#[tauri::command]
#[specta::specta]
pub fn calc_invoice_preview(input: InvoicePreviewInput) -> Result<InvoicePreviewResult, AppError> {
    services::gst_preview::calc_invoice_preview(input)
}

#[tauri::command]
#[specta::specta]
pub async fn get_setup_status(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<SetupStatus, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::get_setup_status(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_states(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<StateOption>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::list_states(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn complete_setup(
    db: tauri::State<'_, Arc<Database>>,
    input: CompleteSetupInput,
) -> Result<SetupStatus, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::complete_setup(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_business_settings(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<BusinessSettingsDto, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::get_business_settings(&db, &data_dir)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_business_profile(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: UpdateBusinessProfileInput,
) -> Result<BusinessSettingsDto, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::update_business_profile(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn upload_business_logo(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    bytes: Vec<u8>,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::upload_business_logo(&db, &data_dir, &bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_document_series_prefixes(
    db: tauri::State<'_, Arc<Database>>,
    updates: Vec<UpdateSeriesPrefixInput>,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::update_document_series_prefixes(&db, updates)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_invoice_template_preference(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<InvoiceTemplatePreferenceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::get_invoice_template_preference(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_business_logo(db: tauri::State<'_, Arc<Database>>) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::remove_business_logo(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn upload_business_signature(
    db: tauri::State<'_, Arc<Database>>,
    bytes: Vec<u8>,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::upload_business_signature(&db, &bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn remove_business_signature(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::setup::remove_business_signature(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn validate_and_encode_image(bytes: Vec<u8>) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || services::setup::encode_validated_image(&bytes))
        .await
        .map_err(|_| AppError::internal("image_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_template_design_settings(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<TemplateDesignSettingsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::get_template_design_settings(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn save_template_design_settings(
    db: tauri::State<'_, Arc<Database>>,
    input: SaveTemplateDesignSettingsInput,
) -> Result<TemplateDesignSettingsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::save_template_design_settings(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_document_layout(
    db: tauri::State<'_, Arc<Database>>,
    document: services::invoice_templates::LayoutDocument,
) -> Result<Option<LayoutId>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::get_document_layout(&db, document)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_layout_default(
    db: tauri::State<'_, Arc<Database>>,
    owner: LayoutDefaultOwner,
) -> Result<Option<LayoutId>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::get_layout_default(&db, owner)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_layout_default(
    db: tauri::State<'_, Arc<Database>>,
    owner: LayoutDefaultOwner,
    layout_id: Option<LayoutId>,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::set_layout_default(&db, owner, layout_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_document_template_config(
    db: tauri::State<'_, Arc<Database>>,
    doc_scope: String,
    doc_id: String,
) -> Result<Option<DocumentTemplateConfigDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::get_document_template_config(&db, doc_scope, doc_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn save_document_template_config(
    db: tauri::State<'_, Arc<Database>>,
    input: SaveDocumentTemplateConfigInput,
) -> Result<DocumentTemplateConfigDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::invoice_templates::save_document_template_config(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_invoice_template_preference(
    db: tauri::State<'_, Arc<Database>>,
    template_id: String,
) -> Result<InvoiceTemplatePreferenceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::setup::set_invoice_template_preference(&db, template_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn check_party_duplicates(
    db: tauri::State<'_, Arc<Database>>,
    name: Option<String>,
    gstin: Option<String>,
    exclude_id: Option<String>,
) -> Result<PartyDuplicateCheck, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::parties::check_party_duplicates(&db, name, gstin, exclude_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_party(
    db: tauri::State<'_, Arc<Database>>,
    input: PartyInput,
) -> Result<PartyMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::create_party(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: PartyInput,
) -> Result<PartyMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::update_party(&db, id, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn deactivate_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PartyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::deactivate_party(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn restore_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<PartyDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::restore_party(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_party(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PartyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::get_party(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_parties(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPartiesInput,
) -> Result<ListPartiesResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::list_parties(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

fn decode_csv_upload(contents_base64: &str, max_bytes: usize) -> Result<Vec<u8>, AppError> {
    if contents_base64.len() > max_bytes.div_ceil(3) * 4 {
        return Err(AppError {
            code: "VALIDATION_ERROR".into(),
            message: format!(
                "CSV file must be between 1 byte and {} MiB.",
                max_bytes / (1024 * 1024)
            ),
            fields: None,
        });
    }
    STANDARD.decode(contents_base64).map_err(|_| AppError {
        code: "VALIDATION_ERROR".into(),
        message: "CSV upload is not valid base64.".into(),
        fields: None,
    })
}

#[tauri::command]
#[specta::specta]
pub async fn preview_parties_csv_import(
    db: tauri::State<'_, Arc<Database>>,
    contents_base64: String,
) -> Result<PartyCsvPreviewResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_csv_upload(&contents_base64, services::parties::MAX_CSV_BYTES)?;
        services::parties::preview_parties_csv_import(&db, bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn commit_parties_csv_import(
    db: tauri::State<'_, Arc<Database>>,
    contents_base64: String,
) -> Result<PartyCsvCommitResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_csv_upload(&contents_base64, services::parties::MAX_CSV_BYTES)?;
        services::parties::commit_parties_csv_import(&db, bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_parties_csv(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPartiesInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::parties::export_parties_csv(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_units(
    db: tauri::State<'_, Arc<Database>>,
    active_only: bool,
) -> Result<Vec<UnitDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::list_units(&db, active_only))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_unit(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateUnitInput,
) -> Result<UnitDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::create_unit(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn toggle_unit_active(
    db: tauri::State<'_, Arc<Database>>,
    code: String,
    is_active: bool,
) -> Result<UnitDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::catalog::toggle_unit_active(&db, code, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_tax_rates(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<TaxRateDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::list_tax_rates(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn search_hsn_sac(
    db: tauri::State<'_, Arc<Database>>,
    search: Option<String>,
    item_type: Option<String>,
) -> Result<Vec<HsnSacDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::catalog::search_hsn_sac(&db, search, item_type)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn search_hsn_options(
    db: tauri::State<'_, Arc<Database>>,
    search: String,
    item_type: Option<String>,
) -> Result<Vec<services::hsn_reference::HsnOptionDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::hsn_reference::search(&db, &search, item_type.as_deref())
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_hsn_sac(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateHsnSacInput,
) -> Result<HsnSacDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::create_hsn_sac(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn find_item_by_barcode(
    db: tauri::State<'_, Arc<Database>>,
    barcode: String,
) -> Result<Option<ItemDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::catalog::find_item_by_barcode(&db, barcode)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn bulk_update_items(
    db: tauri::State<'_, Arc<Database>>,
    input: BulkUpdateItemsInput,
) -> Result<BulkUpdateItemsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::bulk_update_items(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_hsn_rate(
    db: tauri::State<'_, Arc<Database>>,
    input: SetHsnRateInput,
) -> Result<HsnRateHistoryDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::set_hsn_rate(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_hsn_rate_history(
    db: tauri::State<'_, Arc<Database>>,
    hsn_sac_id: String,
) -> Result<Vec<HsnRateHistoryDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::catalog::list_hsn_rate_history(&db, hsn_sac_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_item(
    db: tauri::State<'_, Arc<Database>>,
    input: ItemInput,
) -> Result<ItemDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::create_item(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_item(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: ItemInput,
) -> Result<ItemDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::update_item(&db, id, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn deactivate_item(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<ItemDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::deactivate_item(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn restore_item(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<ItemDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::restore_item(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_item(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<ItemDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::get_item(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_items(
    db: tauri::State<'_, Arc<Database>>,
    input: ListItemsInput,
) -> Result<ListItemsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::list_items(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_items_csv_import(
    db: tauri::State<'_, Arc<Database>>,
    contents_base64: String,
) -> Result<ItemCsvPreviewResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_csv_upload(&contents_base64, services::catalog::MAX_CSV_BYTES)?;
        services::catalog::preview_items_csv_import(&db, bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn commit_items_csv_import(
    db: tauri::State<'_, Arc<Database>>,
    contents_base64: String,
) -> Result<ItemCsvCommitResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_csv_upload(&contents_base64, services::catalog::MAX_CSV_BYTES)?;
        services::catalog::commit_items_csv_import(&db, bytes)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_items_csv(
    db: tauri::State<'_, Arc<Database>>,
    input: ListItemsInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::catalog::export_items_csv(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_sales_draft(
    db: tauri::State<'_, Arc<Database>>,
    input: SalesInvoiceInput,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::sales::create_sales_draft(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_sales_draft(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: SalesInvoiceInput,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::sales::update_sales_draft(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn issue_sales_invoice(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<SalesInvoiceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::sales::issue_sales_invoice(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_sales_invoice(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    reason: String,
    caller: Option<String>,
) -> Result<SalesInvoiceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::sales::cancel_sales_invoice(&db, id, reason)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn duplicate_sales_invoice_as_draft(
    db: tauri::State<'_, Arc<Database>>,
    source_id: String,
    target_doc_date: String,
    target_financial_year_id: String,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::sales::duplicate_sales_invoice_as_draft(
            &db,
            source_id,
            target_doc_date,
            target_financial_year_id,
        )
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn duplicate_sales_document_as_type(
    db: tauri::State<'_, Arc<Database>>,
    source_id: String,
    target_doc_type: Option<String>,
    target_doc_date: String,
    target_financial_year_id: String,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::sales::duplicate_sales_document_as_type(
            &db,
            source_id,
            target_doc_type,
            target_doc_date,
            target_financial_year_id,
        )
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_last_sale_rates(
    db: tauri::State<'_, Arc<Database>>,
    party_id: String,
    item_ids: Vec<String>,
) -> Result<Vec<services::sales::LastSaleRateDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::sales::get_last_sale_rates(&db, party_id, item_ids)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn import_einvoice_response(
    db: tauri::State<'_, Arc<Database>>,
    input: ImportEinvoiceResponseInput,
    caller: Option<String>,
) -> Result<EinvoiceRegistrationDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::einvoice_registration::import_response(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_einvoice_registration(
    db: tauri::State<'_, Arc<Database>>,
    invoice_id: String,
) -> Result<Option<EinvoiceRegistrationDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::einvoice_registration::get_for_invoice(&db, invoice_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_pending_irn_invoices(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPendingIrnInput,
) -> Result<Vec<PendingIrnInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::einvoice_registration::list_pending(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn record_portal_einvoice_cancellation(
    db: tauri::State<'_, Arc<Database>>,
    input: RecordPortalCancellationInput,
    caller: Option<String>,
) -> Result<PortalCancellationDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::einvoice_registration::record_portal_cancellation(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_sales_invoice(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::sales::get_sales_invoice(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_sales_invoices(
    db: tauri::State<'_, Arc<Database>>,
    input: ListSalesInvoicesInput,
) -> Result<ListSalesInvoicesResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::sales::list_sales_invoices(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_projects(
    db: tauri::State<'_, Arc<Database>>,
    party_id: Option<String>,
) -> Result<Vec<ProjectDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::list_projects(&db, party_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_project(
    db: tauri::State<'_, Arc<Database>>,
    input: ProjectInput,
) -> Result<ProjectDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::construction::create_project(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_project(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: ProjectInput,
) -> Result<ProjectDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::update_project(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_work_orders(
    db: tauri::State<'_, Arc<Database>>,
    input: ListWorkOrdersInput,
) -> Result<Vec<WorkOrderDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::list_work_orders(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_work_order(
    db: tauri::State<'_, Arc<Database>>,
    input: WorkOrderInput,
) -> Result<WorkOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::create_work_order(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_work_order(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: WorkOrderInput,
) -> Result<WorkOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::update_work_order(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_document_workflow(
    db: tauri::State<'_, Arc<Database>>,
    doc_type: String,
    id: String,
) -> Result<DocumentWorkflowDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::get_document_workflow(&db, doc_type, id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn transition_document(
    db: tauri::State<'_, Arc<Database>>,
    input: TransitionDocumentInput,
) -> Result<DocumentWorkflowDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::transition_document(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn convert_document(
    db: tauri::State<'_, Arc<Database>>,
    input: ConvertDocumentInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::documents::convert_document(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_document_links(
    db: tauri::State<'_, Arc<Database>>,
    doc_type: String,
    id: String,
) -> Result<Vec<DocumentLinkDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::list_document_links(&db, doc_type, id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_commercial_details(
    db: tauri::State<'_, Arc<Database>>,
    doc_type: String,
    id: String,
) -> Result<CommercialDetailsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::get_commercial_details(&db, doc_type, id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn save_commercial_details(
    db: tauri::State<'_, Arc<Database>>,
    input: SaveCommercialDetailsInput,
) -> Result<CommercialDetailsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::save_commercial_details(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_purchase_order_tracking(
    db: tauri::State<'_, Arc<Database>>,
    po_id: String,
) -> Result<PurchaseOrderTrackingDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::documents::po_tracking(&db, po_id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn link_advance_receipt(
    db: tauri::State<'_, Arc<Database>>,
    proforma_id: String,
    payment_id: String,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::link_advance_receipt(&db, proforma_id, payment_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn revise_quotation(
    db: tauri::State<'_, Arc<Database>>,
    quotation_id: String,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::revise_quotation(&db, quotation_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn mark_challan_delivered(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    receiver_name: String,
    ack_at: String,
) -> Result<SalesInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::mark_challan_delivered(&db, id, receiver_name, ack_at)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_pending_returns(
    db: tauri::State<'_, Arc<Database>>,
    as_of_date: String,
) -> Result<Vec<PendingReturnDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::list_pending_returns(&db, as_of_date)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_open_purchase_orders(
    db: tauri::State<'_, Arc<Database>>,
    business_id: String,
    financial_year_id: String,
) -> Result<Vec<OpenPurchaseOrderDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::documents::list_open_purchase_orders(&db, business_id, financial_year_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_prospect(
    db: tauri::State<'_, Arc<Database>>,
    name: String,
    phone: Option<String>,
) -> Result<PartyMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::parties::create_prospect(&db, name, phone)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn save_construction_details(
    db: tauri::State<'_, Arc<Database>>,
    invoice_id: String,
    input: ConstructionInvoiceInput,
) -> Result<ConstructionInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::save_construction_details(&db, invoice_id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_construction_details(
    db: tauri::State<'_, Arc<Database>>,
    invoice_id: String,
) -> Result<Option<ConstructionInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::get_construction_details(&db, invoice_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_construction_context(
    db: tauri::State<'_, Arc<Database>>,
    work_order_id: String,
    exclude_invoice_id: Option<String>,
) -> Result<ConstructionContextDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::get_construction_context(&db, work_order_id, exclude_invoice_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn calc_construction_deductions(
    input: ConstructionDeductionsInput,
) -> Result<ConstructionDeductionsDto, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        services::construction::calc_construction_deductions(input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[cfg(desktop)]
fn pdf_save_path(
    app: &tauri::AppHandle,
    title: &str,
    file_name: &str,
) -> Result<PathBuf, AppError> {
    let Some(target) = app
        .dialog()
        .file()
        .add_filter("PDF document", &["pdf"])
        .set_title(title)
        .set_file_name(file_name)
        .blocking_save_file()
    else {
        return Err(AppError {
            code: "DIALOG_CANCELLED".into(),
            message: "PDF save was cancelled.".into(),
            fields: None,
        });
    };
    let mut path = target
        .into_path()
        .map_err(|_| AppError::internal("pdf_save_target"))?;
    if !path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
    {
        path.set_extension("pdf");
    }
    Ok(path)
}

#[tauri::command]
#[specta::specta]
pub async fn export_sales_invoice_pdf(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ExportSalesInvoicePdfInput,
) -> Result<ExportedPdfResult, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(desktop)]
        let target_path = Some(pdf_save_path(&app, "Save invoice PDF", "Invoice.pdf")?);
        #[cfg(not(desktop))]
        let target_path: Option<PathBuf> = None;
        services::pdf_export::export_sales_invoice_pdf(
            &db,
            &data_dir,
            input,
            target_path.as_deref(),
        )
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_operational_report(
    db: tauri::State<'_, Arc<Database>>,
    input: ReportInput,
) -> Result<ReportPage, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reports::get_operational_report(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_operational_report(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ReportInput,
    excel: bool,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::reports::export_operational_report(&db, &data_dir, input, excel)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_dashboard(
    db: tauri::State<'_, Arc<Database>>,
    financial_year_id: String,
) -> Result<Dashboard, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reports::get_dashboard(&db, &financial_year_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn record_payment(
    db: tauri::State<'_, Arc<Database>>,
    input: RecordPaymentInput,
) -> Result<PaymentDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::payments::record_payment(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn edit_payment_allocations(
    db: tauri::State<'_, Arc<Database>>,
    payment_id: String,
    allocations: Vec<PaymentAllocationInput>,
) -> Result<PaymentDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::payments::edit_payment_allocations(&db, payment_id, allocations)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_cheque_status(
    db: tauri::State<'_, Arc<Database>>,
    payment_id: String,
    cheque_status: String,
) -> Result<PaymentDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::payments::update_cheque_status(&db, payment_id, cheque_status)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn reverse_payment(
    db: tauri::State<'_, Arc<Database>>,
    payment_id: String,
    reversal_date: String,
    reason: String,
    mark_cheque_bounced: bool,
) -> Result<PaymentDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::payments::reverse_payment(
            &db,
            payment_id,
            reversal_date,
            reason,
            mark_cheque_bounced,
        )
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_payment(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PaymentDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::payments::get_payment(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_payments(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPaymentsInput,
) -> Result<ListPaymentsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::payments::list_payments(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_party_open_invoices(
    db: tauri::State<'_, Arc<Database>>,
    party_id: String,
    as_of_date: Option<String>,
) -> Result<Vec<OpenInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::payments::list_party_open_invoices(&db, party_id, as_of_date)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_outstanding_ageing(
    db: tauri::State<'_, Arc<Database>>,
    input: AgeingQueryInput,
) -> Result<AgeingReportDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::payments::get_outstanding_ageing(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_party_ledger(
    db: tauri::State<'_, Arc<Database>>,
    input: PartyLedgerInput,
) -> Result<PartyLedgerDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::payments::get_party_ledger(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_party_ledger_pdf(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ExportPartyLedgerPdfInput,
) -> Result<ExportedPdfResult, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::pdf_export::export_party_ledger_pdf(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_party_open_purchase_bills(
    db: tauri::State<'_, Arc<Database>>,
    party_id: String,
    as_of_date: Option<String>,
) -> Result<Vec<OpenInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::payments::list_party_open_purchase_bills(&db, party_id, as_of_date)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_purchase_draft(
    db: tauri::State<'_, Arc<Database>>,
    input: PurchaseBillInput,
) -> Result<PurchaseBillDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::create_purchase_draft(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_purchase_draft(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: PurchaseBillInput,
) -> Result<PurchaseBillDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::update_purchase_draft(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn post_purchase_bill(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<PurchaseBillDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::purchases::post_purchase_bill(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_purchase_bill(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    reason: String,
    caller: Option<String>,
) -> Result<PurchaseBillDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::cancel_purchase_bill(&db, id, reason)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn generate_rcm_self_invoice(
    db: tauri::State<'_, Arc<Database>>,
    input: GenerateRcmSelfInvoiceInput,
    caller: Option<String>,
) -> Result<RcmSelfInvoiceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::rcm_self_invoice::generate(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_rcm_self_invoice(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<RcmSelfInvoiceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::rcm_self_invoice::get(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn find_rcm_self_invoice_for_bill(
    db: tauri::State<'_, Arc<Database>>,
    purchase_bill_id: String,
) -> Result<Option<RcmSelfInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::rcm_self_invoice::find_for_purchase_bill(&db, purchase_bill_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[cfg(any(desktop, target_os = "android"))]
#[tauri::command]
#[specta::specta]
pub async fn export_rcm_self_invoice_json(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: RcmSelfInvoiceExportInput,
) -> Result<bool, AppError> {
    use services::gst_export;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let export = gst_export::prepare_rcm(&db, input)?;
        let picker = app
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .set_title("Save RCM self-invoice JSON")
            .set_file_name(export.file_name());
        let Some(target) = picker.blocking_save_file() else {
            return Ok(false);
        };
        gst_export::save_rcm(&db, export, |bytes| {
            #[cfg(desktop)]
            {
                let path = target
                    .into_path()
                    .map_err(|_| AppError::internal("gst_export_target"))?;
                gst_export::write_json_to_path(&path, bytes)
            }
            #[cfg(target_os = "android")]
            {
                let mut options = OpenOptions::new();
                options.read(false).write(true).truncate(true);
                let writer = open_picked_document(&app, target, options)?;
                gst_export::write_json(writer, bytes)
            }
        })?;
        Ok(true)
    })
    .await
    .map_err(|_| AppError::internal("gst_export_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_purchase_bill(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<PurchaseBillDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::purchases::get_purchase_bill(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_purchase_bills(
    db: tauri::State<'_, Arc<Database>>,
    input: ListPurchaseBillsInput,
) -> Result<ListPurchaseBillsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::list_purchase_bills(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn last_po_rates(
    db: tauri::State<'_, Arc<Database>>,
    vendor_id: String,
    item_ids: Vec<String>,
) -> Result<Vec<LastPoRateDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::last_po_rates(&db, vendor_id, item_ids)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn duplicate_purchase_as_doc_type(
    db: tauri::State<'_, Arc<Database>>,
    source_id: String,
    target_doc_type: Option<String>,
    target_bill_date: String,
    target_financial_year_id: String,
) -> Result<PurchaseBillDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::duplicate_purchase_as_doc_type(
            &db,
            source_id,
            target_doc_type,
            target_bill_date,
            target_financial_year_id,
        )
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_purchase_pdf(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ExportPurchasePdfInput,
) -> Result<ExportedPdfResult, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(desktop)]
        let target_path = Some(pdf_save_path(&app, "Save purchase PDF", "Purchase.pdf")?);
        #[cfg(not(desktop))]
        let target_path: Option<PathBuf> = None;
        services::pdf_export::export_purchase_pdf(&db, &data_dir, input, target_path.as_deref())
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn check_vendor_invoice_duplicate(
    db: tauri::State<'_, Arc<Database>>,
    vendor_id: String,
    financial_year_id: String,
    vendor_invoice_no: String,
    doc_type: String,
    exclude_id: Option<String>,
) -> Result<bool, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::purchases::check_vendor_invoice_duplicate(
            &db,
            vendor_id,
            financial_year_id,
            vendor_invoice_no,
            doc_type,
            exclude_id,
        )
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_warehouses(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<WarehouseDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::inventory::list_warehouses(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_stock_summary(
    db: tauri::State<'_, Arc<Database>>,
    input: ListStockSummaryInput,
) -> Result<ListStockSummaryResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::get_stock_summary_with_rollup(&db, input, true)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_low_stock_items(
    db: tauri::State<'_, Arc<Database>>,
    warehouse_id: Option<String>,
) -> Result<Vec<StockSummaryItemDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::get_low_stock_items(&db, warehouse_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_item_stock_ledger(
    db: tauri::State<'_, Arc<Database>>,
    input: ItemStockLedgerInput,
) -> Result<ItemStockLedgerResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::get_item_stock_ledger(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_stock_adjustment(
    db: tauri::State<'_, Arc<Database>>,
    input: StockAdjustmentInput,
) -> Result<StockMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::create_stock_adjustment(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_opening_stock(
    db: tauri::State<'_, Arc<Database>>,
    input: OpeningStockInput,
) -> Result<StockMutationResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::inventory::set_opening_stock(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_negative_stock_policy(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<NegativeStockPolicyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::get_negative_stock_policy(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_negative_stock_policy(
    db: tauri::State<'_, Arc<Database>>,
    policy: String,
) -> Result<NegativeStockPolicyDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::set_negative_stock_policy(&db, policy)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_item_tracking_flags(
    db: tauri::State<'_, Arc<Database>>,
    input: UpdateItemTrackingFlagsInput,
) -> Result<StockSummaryItemDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::update_item_tracking_flags(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_item_batch(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateItemBatchInput,
) -> Result<ItemBatchDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::batches::create_item_batch(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_item_batches(
    db: tauri::State<'_, Arc<Database>>,
    input: ListItemBatchesInput,
) -> Result<ListItemBatchesResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::batches::list_item_batches(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_expiring_batches(
    db: tauri::State<'_, Arc<Database>>,
    input: GetExpiringBatchesInput,
) -> Result<ExpiringBatchesResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::batches::get_expiring_batches(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_batch_pick_suggestions(
    db: tauri::State<'_, Arc<Database>>,
    input: GetBatchPickSuggestionsInput,
) -> Result<BatchPickSuggestionsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::batches::get_batch_pick_suggestions(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_item_serials(
    db: tauri::State<'_, Arc<Database>>,
    input: ListItemSerialsInput,
) -> Result<ListItemSerialsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::batches::list_item_serials(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_serial_warranty(
    db: tauri::State<'_, Arc<Database>>,
    input: SetSerialWarrantyInput,
) -> Result<ItemSerialDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::batches::set_serial_warranty(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn assign_item_stock_to_batch(
    db: tauri::State<'_, Arc<Database>>,
    input: AssignItemStockToBatchInput,
    caller: Option<String>,
) -> Result<ItemBatchDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::batches::assign_item_stock_to_batch(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn assign_item_stock_to_serials(
    db: tauri::State<'_, Arc<Database>>,
    input: AssignItemStockToSerialsInput,
    caller: Option<String>,
) -> Result<ListItemSerialsResult, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::batches::assign_item_stock_to_serials(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_price_list(
    db: tauri::State<'_, Arc<Database>>,
    input: PriceListInput,
) -> Result<PriceListDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pricing::create_price_list(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_price_lists(
    db: tauri::State<'_, Arc<Database>>,
    include_inactive: bool,
) -> Result<Vec<PriceListDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::list_price_lists(&db, include_inactive)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_price_list_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
) -> Result<PriceListDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::set_price_list_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_price_list_slabs(
    db: tauri::State<'_, Arc<Database>>,
    price_list_id: String,
) -> Result<Vec<PriceListSlabDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::list_price_list_slabs(&db, price_list_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_price_list_slabs(
    db: tauri::State<'_, Arc<Database>>,
    input: SetPriceListSlabsInput,
) -> Result<Vec<PriceListSlabDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::set_price_list_slabs(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn assign_party_price_list(
    db: tauri::State<'_, Arc<Database>>,
    input: AssignPartyPriceListInput,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::assign_party_price_list(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_party_item_price(
    db: tauri::State<'_, Arc<Database>>,
    input: SetPartyItemPriceInput,
) -> Result<PartyItemPriceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::set_party_item_price(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_scheme(
    db: tauri::State<'_, Arc<Database>>,
    input: SchemeInput,
) -> Result<SchemeDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pricing::create_scheme(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_schemes(
    db: tauri::State<'_, Arc<Database>>,
    include_inactive: bool,
) -> Result<Vec<SchemeDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::list_schemes(&db, include_inactive)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_scheme_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
) -> Result<SchemeDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::set_scheme_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn resolve_prices(
    db: tauri::State<'_, Arc<Database>>,
    input: ResolvePricesInput,
) -> Result<ResolvePricesResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pricing::resolve_prices(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_party_item_history(
    db: tauri::State<'_, Arc<Database>>,
    input: PartyItemHistoryInput,
) -> Result<Vec<PartyItemHistoryDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::get_party_item_history(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_credit_check(
    db: tauri::State<'_, Arc<Database>>,
    input: CreditCheckInput,
) -> Result<CreditCheckDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pricing::get_credit_check(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_credit_actions(
    db: tauri::State<'_, Arc<Database>>,
    input: UpdateCreditActionsInput,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::pricing::update_credit_actions(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_variant_matrix(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateVariantMatrixInput,
) -> Result<VariantGridDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::variants::create_variant_matrix(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_item_variants(
    db: tauri::State<'_, Arc<Database>>,
    input: ListItemVariantsInput,
) -> Result<VariantGridDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::variants::list_item_variants(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_item_variant_parent(
    db: tauri::State<'_, Arc<Database>>,
    input: SetItemVariantParentInput,
) -> Result<ItemDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::variants::set_item_variant_parent(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_variant_rollup(
    db: tauri::State<'_, Arc<Database>>,
    warehouse_id: Option<String>,
) -> Result<Vec<VariantRollupDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::variants::get_variant_rollup(&db, warehouse_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_stock_ageing(
    db: tauri::State<'_, Arc<Database>>,
    input: StockAgeingInput,
) -> Result<StockAgeingResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::inventory::get_stock_ageing(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_slow_moving_stock(
    db: tauri::State<'_, Arc<Database>>,
    input: SlowMovingStockInput,
) -> Result<SlowMovingStockResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::get_slow_moving_stock(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_reorder_report(
    db: tauri::State<'_, Arc<Database>>,
    input: ReorderReportInput,
) -> Result<ReorderReportResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::get_reorder_report(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_all_warehouses(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<WarehouseDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let conn =
            db.0.lock()
                .map_err(|_| AppError::internal("database_lock"))?;
        services::inventory::list_warehouses_conn_pub(&conn, false)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_warehouse(
    db: tauri::State<'_, Arc<Database>>,
    input: WarehouseInput,
) -> Result<WarehouseDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::inventory::create_warehouse(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_warehouse(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: WarehouseInput,
) -> Result<WarehouseDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::update_warehouse(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_warehouse_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
) -> Result<WarehouseDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::set_warehouse_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_stock_transfer(
    db: tauri::State<'_, Arc<Database>>,
    input: StockTransferInput,
    caller: Option<String>,
) -> Result<StockTransferDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::create_stock_transfer(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_stock_transfer(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<StockTransferDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::inventory::get_stock_transfer(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_stock_transfers(
    db: tauri::State<'_, Arc<Database>>,
    input: ListStockTransfersInput,
) -> Result<ListStockTransfersResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::list_stock_transfers(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_stock_transfer(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    reason: String,
    caller: Option<String>,
) -> Result<StockTransferDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::inventory::cancel_stock_transfer(&db, id, reason)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_bom(
    db: tauri::State<'_, Arc<Database>>,
    input: BomInput,
) -> Result<BomDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::manufacturing::create_bom(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_bom(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: BomInput,
) -> Result<BomDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::update_bom(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_bom_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
) -> Result<BomDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::set_bom_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_bom(db: tauri::State<'_, Arc<Database>>, id: String) -> Result<BomDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::manufacturing::get_bom(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_boms(
    db: tauri::State<'_, Arc<Database>>,
    input: ListBomsInput,
) -> Result<ListBomsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::manufacturing::list_boms(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn check_production_feasibility(
    db: tauri::State<'_, Arc<Database>>,
    finished_item_id: String,
    qty: String,
) -> Result<ProductionFeasibilityDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::check_production_feasibility(&db, finished_item_id, qty)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_production_order_draft(
    db: tauri::State<'_, Arc<Database>>,
    input: ProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::create_production_order_draft(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_production_order_draft(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: ProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::update_production_order_draft(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn start_production_order(
    db: tauri::State<'_, Arc<Database>>,
    input: StartProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::start_production_order(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn complete_production_order(
    db: tauri::State<'_, Arc<Database>>,
    input: CompleteProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::complete_production_order(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_production_order(
    db: tauri::State<'_, Arc<Database>>,
    input: CancelProductionOrderInput,
) -> Result<ProductionOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::cancel_production_order(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_production_order(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<ProductionOrderDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::get_production_order(&db, id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_production_orders(
    db: tauri::State<'_, Arc<Database>>,
    input: ListProductionOrdersInput,
) -> Result<ListProductionOrdersResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::manufacturing::list_production_orders(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_accounts(
    db: tauri::State<'_, Arc<Database>>,
    active_only: bool,
) -> Result<Vec<AccountDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting::list_accounts(&db, active_only)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_account(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateAccountInput,
) -> Result<AccountDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::accounting::create_account(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_account_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
) -> Result<AccountDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting::set_account_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn backfill_journals(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<BackfillJournalsResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::accounting::backfill_journals(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_trial_balance(
    db: tauri::State<'_, Arc<Database>>,
    input: AccountingPeriodInput,
) -> Result<TrialBalanceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting_reports::get_trial_balance(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_account_ledger(
    db: tauri::State<'_, Arc<Database>>,
    input: AccountLedgerInput,
) -> Result<AccountLedgerDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting_reports::get_account_ledger(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_day_book(
    db: tauri::State<'_, Arc<Database>>,
    input: DayBookInput,
) -> Result<DayBookDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting_reports::get_day_book(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_profit_and_loss(
    db: tauri::State<'_, Arc<Database>>,
    input: AccountingPeriodInput,
) -> Result<ProfitAndLossDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting_reports::get_profit_and_loss(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_balance_sheet(
    db: tauri::State<'_, Arc<Database>>,
    input: BalanceSheetInput,
) -> Result<BalanceSheetDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting_reports::get_balance_sheet(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_accounting_reconciliation(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<AccountingReconciliationDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::accounting_reports::get_accounting_reconciliation(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

fn backup_data_dir(app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    services::workspaces::data_dir(app)
}

#[tauri::command]
#[specta::specta]
pub async fn get_backup_status(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
) -> Result<BackupStatus, AppError> {
    let db = Arc::clone(&db);
    let data_dir = backup_data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || data_safety::get_backup_status(&db, &data_dir))
        .await
        .map_err(|_| AppError::internal("backup_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_backup_activity(
    db: tauri::State<'_, Arc<Database>>,
    all: bool,
) -> Result<Vec<BackupActivity>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || data_safety::get_backup_activity(&db, all))
        .await
        .map_err(|_| AppError::internal("backup_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_backup_settings(
    db: tauri::State<'_, Arc<Database>>,
    settings: BackupSettings,
) -> Result<(), AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || data_safety::set_backup_settings(&db, settings))
        .await
        .map_err(|_| AppError::internal("backup_worker"))?
}

#[cfg(any(desktop, target_os = "android"))]
fn backup_picker(app: &tauri::AppHandle) -> tauri_plugin_dialog::FileDialogBuilder<tauri::Wry> {
    let picker = app.dialog().file();
    #[cfg(desktop)]
    let picker = picker.add_filter("Gintee backup", &["billify"]);
    // Android document providers may not recognize the custom extension's MIME type.
    picker
}

#[cfg(target_os = "android")]
fn open_picked_document(
    app: &tauri::AppHandle,
    document: FilePath,
    options: OpenOptions,
) -> Result<std::fs::File, AppError> {
    if !matches!(&document, FilePath::Url(url) if url.scheme() == "content") {
        return Err(AppError::internal("picked_document_uri"));
    }
    app.fs()
        .open(document, options)
        .map_err(|_| AppError::internal("picked_document_open"))
}

#[cfg(any(desktop, target_os = "android"))]
#[tauri::command]
#[specta::specta]
pub async fn export_gst_portal_json(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: services::gst_export::GstPortalExportInput,
) -> Result<bool, AppError> {
    use services::gst_export;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let export = gst_export::prepare(&db, input)?;
        let picker = app
            .dialog()
            .file()
            .add_filter("JSON", &["json"])
            .set_title("Save GST portal JSON")
            .set_file_name(export.file_name());
        let Some(target) = picker.blocking_save_file() else {
            return Ok(false);
        };
        gst_export::save(&db, export, |bytes| {
            #[cfg(desktop)]
            {
                let path = target
                    .into_path()
                    .map_err(|_| AppError::internal("gst_export_target"))?;
                gst_export::write_json_to_path(&path, bytes)
            }
            #[cfg(target_os = "android")]
            {
                let mut options = OpenOptions::new();
                options.read(false).write(true).truncate(true);
                let writer = open_picked_document(&app, target, options)?;
                gst_export::write_json(writer, bytes)
            }
        })?;
        Ok(true)
    })
    .await
    .map_err(|_| AppError::internal("gst_export_worker"))?
}

#[cfg(any(desktop, target_os = "android"))]
#[tauri::command]
#[specta::specta]
pub async fn create_manual_backup(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    runtime: tauri::State<'_, Arc<services::update::UpdateRuntime>>,
    password: Option<String>,
    caller: Option<String>,
) -> Result<Option<BackupAction>, AppError> {
    require_user_caller(caller.as_deref())?;
    let runtime = Arc::clone(&runtime);
    let _guard = services::update::WorkGuardToken::acquire(&runtime, "backup")?;
    let password = password.map(SecretString::from);
    let db = Arc::clone(&db);
    let data_dir = backup_data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let Some(target) = backup_picker(&app)
            .set_title("Save Gintee backup")
            .set_file_name(format!(
                "Gintee-{}.billify",
                chrono::Utc::now().format("%Y%m%d-%H%M%SZ")
            ))
            .blocking_save_file()
        else {
            return Ok(None);
        };

        // Keep the password zeroizing while waiting on the picker; only the service takes a String.
        let service_password = || {
            password
                .as_ref()
                .map(|secret| secret.expose_secret().to_owned())
        };
        #[cfg(desktop)]
        {
            let target = target
                .into_path()
                .map_err(|_| AppError::internal("backup_target_path"))?;
            data_safety::backup_to_path(&db, &data_dir, &target, service_password())?;
        }
        #[cfg(target_os = "android")]
        {
            let mut options = OpenOptions::new();
            options.read(false).write(true).truncate(true);
            let writer = open_picked_document(&app, target, options)?;
            data_safety::backup_to_writer(&db, &data_dir, writer, service_password())?;
        }

        Ok(Some(BackupAction {
            message: "Backup saved.".into(),
            restart_required: false,
        }))
    })
    .await
    .map_err(|_| AppError::internal("backup_worker"))?
}

#[cfg(any(desktop, target_os = "android"))]
#[tauri::command]
#[specta::specta]
pub async fn restore_backup(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    runtime: tauri::State<'_, Arc<services::update::UpdateRuntime>>,
    password: Option<String>,
    caller: Option<String>,
) -> Result<Option<BackupAction>, AppError> {
    require_user_caller(caller.as_deref())?;
    let runtime = Arc::clone(&runtime);
    let _guard = services::update::WorkGuardToken::acquire(&runtime, "backup")?;
    let password = password.map(SecretString::from);
    let db = Arc::clone(&db);
    let data_dir = backup_data_dir(&app)?;
    let picker_app = app.clone();
    let staged = tauri::async_runtime::spawn_blocking(move || -> Result<bool, AppError> {
        let Some(source) = backup_picker(&picker_app)
            .set_title("Open Gintee backup")
            .blocking_pick_file()
        else {
            return Ok(false);
        };
        #[cfg(desktop)]
        let reader = {
            let source = source
                .into_path()
                .map_err(|_| AppError::internal("backup_source_path"))?;
            std::fs::File::open(source).map_err(|_| AppError::internal("backup_source_open"))?
        };
        #[cfg(target_os = "android")]
        let reader = {
            let mut options = OpenOptions::new();
            options.read(true);
            open_picked_document(&picker_app, source, options)?
        };
        let password = password
            .as_ref()
            .map(|secret| secret.expose_secret().to_owned());
        data_safety::stage_restore(&db, &data_dir, reader, password)?;
        Ok(true)
    })
    .await
    .map_err(|_| AppError::internal("backup_worker"))??;
    if !staged {
        return Ok(None);
    }

    #[cfg(desktop)]
    let message = {
        app.request_restart();
        "Restore staged. Gintee is restarting to apply it."
    };
    #[cfg(target_os = "android")]
    let message = {
        let message = "Restore staged. Restart required: reopen Gintee after it closes.";
        // Show the instruction natively because shutdown can interrupt IPC delivery.
        app.dialog()
            .message(message)
            .title("Restart required")
            .buttons(tauri_plugin_dialog::MessageDialogButtons::OkCustom(
                "Close Gintee".into(),
            ))
            .show(move |confirmed| {
                if confirmed {
                    app.exit(0);
                }
            });
        message
    };
    Ok(Some(BackupAction {
        message: message.into(),
        restart_required: true,
    }))
}

#[cfg(any(desktop, target_os = "android"))]
#[tauri::command]
#[specta::specta]
pub async fn export_all_data(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    runtime: tauri::State<'_, Arc<services::update::UpdateRuntime>>,
) -> Result<Option<BackupAction>, AppError> {
    let runtime = Arc::clone(&runtime);
    let _guard = services::update::WorkGuardToken::acquire(&runtime, "export")?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        let Some(target) = app
            .dialog()
            .file()
            .set_title("Save Gintee data export")
            .add_filter("ZIP archive", &["zip"])
            .set_file_name(format!(
                "{} billify-data.zip",
                chrono::Local::now().format("%Y-%m-%d_%H-%M-%S")
            ))
            .blocking_save_file()
        else {
            return Ok(None);
        };

        let data_dir = backup_data_dir(&app)?;
        #[cfg(desktop)]
        {
            let path = target
                .into_path()
                .map_err(|_| AppError::internal("full_export_target"))?;
            data_safety::export_all_data(&db, &data_dir, &path)?;
        }
        #[cfg(target_os = "android")]
        data_safety::export_to_document(&db, &data_dir, || {
            let mut options = OpenOptions::new();
            options.read(false).write(true).truncate(true);
            open_picked_document(&app, target, options)
        })?;

        Ok(Some(BackupAction {
            message: "Data export saved.".into(),
            restart_required: false,
        }))
    })
    .await
    .map_err(|_| AppError::internal("full_export_worker"))?
}

// ---------------------------------------------------------------------------
// POS counter billing (B08). Checkout issues and posts, so the agent is
// refused exactly like every other issue path.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn pos_checkout(
    db: tauri::State<'_, Arc<Database>>,
    input: PosCheckoutInput,
    caller: Option<String>,
) -> Result<PosCheckoutResult, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pos::checkout(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn pos_hold_cart(
    db: tauri::State<'_, Arc<Database>>,
    input: HoldCartInput,
    caller: Option<String>,
) -> Result<PosHeldCartDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pos::hold_cart(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn pos_list_held_carts(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<PosHeldCartDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pos::list_held_carts(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn pos_delete_held_cart(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<(), AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pos::delete_held_cart(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn pos_upi_qr(
    db: tauri::State<'_, Arc<Database>>,
    invoice_id: String,
) -> Result<PosUpiQrResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::pos::upi_qr(&db, invoice_id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// Sharing and reminders (B09). Offline only: URLs are built and validated in
// Rust, and opened via the OS default handler; nothing is sent over a network.
// ---------------------------------------------------------------------------

#[cfg(desktop)]
pub(crate) fn open_via_os_handler(target: &str) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        // rundll32 url.dll,FileProtocolHandler opens a URL or mailto with the
        // user's default app. No shell is spawned; `target` is one argument.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", target])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map(|_| ())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "android")]
    {
        // Android URLs are opened by the update installer plugin; the generic
        // sharing handler has no Android intent bridge of its own.
        let _ = target;
        Ok(())
    }
}

/// Opens a WhatsApp or email link in the user's own client. The URL is built
/// here from a validated phone/email and a capped, encoded message; the final
/// allowlist accepts only `https://wa.me/<digits>` and `mailto:`.
#[tauri::command]
#[specta::specta]
pub async fn open_share_url(
    kind: String,
    phone: Option<String>,
    email: Option<String>,
    subject: Option<String>,
    message: String,
    caller: Option<String>,
) -> Result<(), AppError> {
    require_user_caller(caller.as_deref())?;
    let url = match kind.trim() {
        "whatsapp" => {
            services::sharing::build_whatsapp_url(phone.as_deref().unwrap_or(""), &message)?
        }
        "email" => services::sharing::build_mailto_url(
            email.as_deref().unwrap_or(""),
            subject.as_deref().unwrap_or(""),
            &message,
        )?,
        _ => {
            return Err(AppError {
                code: "VALIDATION_ERROR".into(),
                message: "Unsupported share target.".into(),
                fields: None,
            });
        }
    };
    services::sharing::validate_external_url(&url)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(desktop)]
        {
            open_via_os_handler(&url).map_err(|_| AppError::internal("open_share_url"))?;
        }
        Ok(())
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

/// Opens an allowlisted external URL with the user's default browser or mail
/// client. Only `https://wa.me/<digits>`, `mailto:` and the exact GST portal
/// search page URL are accepted.
#[tauri::command]
#[specta::specta]
pub async fn open_external_url(url: String, caller: Option<String>) -> Result<(), AppError> {
    require_user_caller(caller.as_deref())?;
    services::sharing::validate_external_url(&url)?;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(desktop)]
        {
            open_via_os_handler(&url).map_err(|_| AppError::internal("open_external_url"))?;
        }
        Ok(())
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

/// Reveals a saved PDF in the OS file manager. Validates that the path is an
/// absolute, existing `.pdf` file before calling the file manager.
#[tauri::command]
#[specta::specta]
pub async fn reveal_exported_file(path: String, caller: Option<String>) -> Result<(), AppError> {
    require_user_caller(caller.as_deref())?;
    let canonical = services::sharing::validate_export_path(&path)?;
    #[cfg(target_os = "android")]
    let _ = &canonical;
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(desktop)]
        {
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                std::process::Command::new("explorer.exe")
                    .arg(format!("/select,{}", canonical.to_string_lossy()))
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|_| AppError::internal("reveal_exported_file"))?;
            }
            #[cfg(target_os = "macos")]
            {
                std::process::Command::new("open")
                    .args(["-R", &canonical.to_string_lossy()])
                    .spawn()
                    .map_err(|_| AppError::internal("reveal_exported_file"))?;
            }
            #[cfg(all(unix, not(target_os = "macos")))]
            {
                let parent = canonical.parent().unwrap_or(&canonical);
                std::process::Command::new("xdg-open")
                    .arg(parent)
                    .spawn()
                    .map_err(|_| AppError::internal("reveal_exported_file"))?;
            }
        }
        Ok(())
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_payment_reminders(
    db: tauri::State<'_, Arc<Database>>,
    input: PaymentRemindersInput,
) -> Result<Vec<PaymentReminderDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reminders::list_payment_reminders(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_party_reminder_opt_out(
    db: tauri::State<'_, Arc<Database>>,
    input: SetReminderOptOutInput,
    caller: Option<String>,
) -> Result<PartyReminderSettingsDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reminders::set_party_reminder_opt_out(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn mark_party_reminded(
    db: tauri::State<'_, Arc<Database>>,
    input: MarkRemindedInput,
    caller: Option<String>,
) -> Result<PartyReminderSettingsDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reminders::mark_party_reminded(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_party_reminder_settings(
    db: tauri::State<'_, Arc<Database>>,
    party_id: String,
) -> Result<PartyReminderSettingsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reminders::get_party_reminder_settings(&db, party_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_due_bill_notifications(
    db: tauri::State<'_, Arc<Database>>,
    input: DueBillNotificationsInput,
) -> Result<Vec<DueBillNotificationDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reminders::get_due_bill_notifications(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_due_soon_setting(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<DueSoonSettingDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::reminders::get_due_soon_setting(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_due_soon_setting(
    db: tauri::State<'_, Arc<Database>>,
    input: SetDueSoonSettingInput,
    caller: Option<String>,
) -> Result<DueSoonSettingDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::reminders::set_due_soon_setting(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// Bank reconciliation (B10). Bank accounts mapped to ledger accounts.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn list_bank_accounts(
    db: tauri::State<'_, Arc<Database>>,
    active_only: bool,
) -> Result<Vec<BankAccountDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking::list_bank_accounts(&db, active_only)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_bank_account(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateBankAccountInput,
    caller: Option<String>,
) -> Result<BankAccountDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::banking::create_bank_account(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_bank_account_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
    caller: Option<String>,
) -> Result<BankAccountDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking::set_bank_account_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_bank_charge_account_setting(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<BankChargeAccountSettingDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking::get_bank_charge_account_setting(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_bank_charge_account_setting(
    db: tauri::State<'_, Arc<Database>>,
    input: SetBankChargeAccountInput,
    caller: Option<String>,
) -> Result<BankChargeAccountSettingDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking::set_bank_charge_account_setting(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// Bank reconciliation (B10 task 2): statement import with saved mappings.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn preview_bank_statement_import(
    db: tauri::State<'_, Arc<Database>>,
    input: PreviewStatementInput,
) -> Result<StatementPreviewResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_statement::preview_statement_import(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn save_bank_statement_mapping(
    db: tauri::State<'_, Arc<Database>>,
    input: SaveStatementMappingInput,
    caller: Option<String>,
) -> Result<SavedStatementMappingDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_statement::save_statement_mapping(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn commit_bank_statement_import(
    db: tauri::State<'_, Arc<Database>>,
    input: CommitStatementInput,
    caller: Option<String>,
) -> Result<CommitStatementResult, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_statement::commit_statement_import(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_bank_statement_lines(
    db: tauri::State<'_, Arc<Database>>,
    input: ListStatementLinesInput,
) -> Result<Vec<BankStatementLineDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_statement::list_statement_lines(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// Bank reconciliation (B10 task 3): match proposals, confirm/unmatch, drafts.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn list_bank_match_proposals(
    db: tauri::State<'_, Arc<Database>>,
    input: MatchProposalsInput,
) -> Result<Vec<LineProposalsDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::list_match_proposals(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn confirm_bank_match(
    db: tauri::State<'_, Arc<Database>>,
    input: ConfirmMatchInput,
    caller: Option<String>,
) -> Result<StatementLineDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::confirm_match(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn unmatch_bank_line(
    db: tauri::State<'_, Arc<Database>>,
    line_id: String,
    caller: Option<String>,
) -> Result<StatementLineDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::unmatch_line(&db, line_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_bank_draft(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateBankDraftInput,
    caller: Option<String>,
) -> Result<BankDraftDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::create_bank_draft(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_bank_drafts(
    db: tauri::State<'_, Arc<Database>>,
    input: ListBankDraftsInput,
) -> Result<Vec<BankDraftDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::list_bank_drafts(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn post_bank_draft(
    db: tauri::State<'_, Arc<Database>>,
    draft_id: String,
    caller: Option<String>,
) -> Result<BankDraftDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::post_bank_draft(&db, draft_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn discard_bank_draft(
    db: tauri::State<'_, Arc<Database>>,
    draft_id: String,
    caller: Option<String>,
) -> Result<BankDraftDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::discard_bank_draft(&db, draft_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_bank_reconciliation_statement(
    db: tauri::State<'_, Arc<Database>>,
    input: ReconciliationStatementInput,
) -> Result<ReconciliationStatementDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::get_reconciliation_statement(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_pdc_register(
    db: tauri::State<'_, Arc<Database>>,
    input: PdcRegisterInput,
) -> Result<Vec<PdcRowDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::list_pdc_register(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_pdc_reminders(
    db: tauri::State<'_, Arc<Database>>,
    input: PdcRemindersInput,
) -> Result<Vec<PdcRowDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::banking_reconcile::get_pdc_reminders(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// B11: approvals and audit viewer
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn get_approval_rules(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<ApprovalRuleDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::approvals::get_rules(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_approval_rule(
    db: tauri::State<'_, Arc<Database>>,
    action: String,
    enabled: bool,
    threshold: Option<String>,
) -> Result<ApprovalRuleDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::approvals::set_rule(&db, &action, enabled, threshold)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_approval_requests(
    db: tauri::State<'_, Arc<Database>>,
    status: Option<String>,
) -> Result<Vec<ApprovalRequestDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::approvals::list_requests(&db, status.as_deref())
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn approve_approval_request(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<ApprovalRequestDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::approvals::approve(&db, &id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn reject_approval_request(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<ApprovalRequestDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::approvals::reject(&db, &id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_audit_log(
    db: tauri::State<'_, Arc<Database>>,
    input: ListAuditLogInput,
) -> Result<AuditLogPageDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::audit::list_audit_log(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_audit_log(
    db: tauri::State<'_, Arc<Database>>,
    input: ListAuditLogInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::audit::export_audit_log(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// B12a: GSTR-2B reconciliation and offline IMS (normalised generic import).
// Nothing here posts to journals, stock or purchase bills.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn preview_received_invoice_import(
    db: tauri::State<'_, Arc<Database>>,
    input: PreviewReceivedInvoiceInput,
) -> Result<ReceivedInvoicePreviewResult, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr2b_adapter::detect_source_format(input.file_name.as_deref(), &input.bytes)?;
        services::received_invoices::preview_received_invoice_import(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn save_received_invoice_mapping(
    db: tauri::State<'_, Arc<Database>>,
    input: SaveReceivedInvoiceMappingInput,
    caller: Option<String>,
) -> Result<SavedReceivedInvoiceMappingDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::save_received_invoice_mapping(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn commit_received_invoice_import(
    db: tauri::State<'_, Arc<Database>>,
    input: CommitReceivedInvoiceInput,
    caller: Option<String>,
) -> Result<CommitReceivedInvoiceResult, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr2b_adapter::detect_source_format(input.file_name.as_deref(), &input.bytes)?;
        services::received_invoices::commit_received_invoice_import(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_received_invoices(
    db: tauri::State<'_, Arc<Database>>,
    input: ListReceivedInvoicesInput,
) -> Result<Vec<ReceivedInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::list_received_invoices(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr2b_reconciliation(
    db: tauri::State<'_, Arc<Database>>,
    input: ReconciliationInput,
) -> Result<Vec<ReconciliationRowDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::get_gstr2b_reconciliation(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr2b_tolerance_settings(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Gstr2bToleranceDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::get_gstr2b_tolerance_settings(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_gstr2b_tolerance_settings(
    db: tauri::State<'_, Arc<Database>>,
    input: SetGstr2bToleranceInput,
    caller: Option<String>,
) -> Result<Gstr2bToleranceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::set_gstr2b_tolerance_settings(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_ims_decision(
    db: tauri::State<'_, Arc<Database>>,
    input: SetImsDecisionInput,
    caller: Option<String>,
) -> Result<ReceivedInvoiceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::set_ims_decision(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_itc_summary(
    db: tauri::State<'_, Arc<Database>>,
    input: PeriodInput,
) -> Result<ItcSummaryDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::get_itc_summary(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_supplier_followups(
    db: tauri::State<'_, Arc<Database>>,
    input: PeriodInput,
) -> Result<Vec<SupplierFollowupDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::list_supplier_followups(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn build_supplier_followup_message(
    db: tauri::State<'_, Arc<Database>>,
    input: FollowupMessageInput,
) -> Result<FollowupMessageDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::build_supplier_followup_message(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub fn get_ims_export_status() -> ImsExportStatusDto {
    services::received_invoices::get_ims_export_status()
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr2b_report(
    db: tauri::State<'_, Arc<Database>>,
    input: ReconciliationInput,
) -> Result<Gstr2bReportDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::get_gstr2b_report(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn confirm_gstr2b_possible_match(
    db: tauri::State<'_, Arc<Database>>,
    input: ConfirmPossibleMatchInput,
    caller: Option<String>,
) -> Result<Gstr2bReportDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::confirm_gstr2b_possible_match(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_ims_json_import(
    db: tauri::State<'_, Arc<Database>>,
    input: PreviewImsJsonInput,
) -> Result<ImsPreviewDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::preview_ims_json_import(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn commit_ims_json_import(
    db: tauri::State<'_, Arc<Database>>,
    input: PreviewImsJsonInput,
    caller: Option<String>,
) -> Result<CommitReceivedInvoiceResult, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::commit_ims_json_import(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn build_ims_decision_export(
    db: tauri::State<'_, Arc<Database>>,
    input: PeriodInput,
) -> Result<ImsDecisionExportDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::build_ims_decision_export(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_ims_decisions(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: PeriodInput,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::export_ims_decisions(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_gstr2b_report(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ReconciliationInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::export_gstr2b_report(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_purchase_register_template(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ExportPurchaseRegisterInput,
) -> Result<String, AppError> {
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::received_invoices::export_purchase_register_template(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// B13: GSTR-1 pre-filing checks and GSTR-3B preparation (read-only).
// The GSTR-1 export is refused: no official export format is verified.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn get_gstr1_preflight(
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
) -> Result<Gstr1PreflightDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::get_gstr1_preflight(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr1_export_status(
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
) -> Result<Gstr1ExportStatusDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::get_gstr1_export_status(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn request_gstr1_export(
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
    caller: Option<String>,
) -> Result<(), AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::request_gstr1_export(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr1_prepared_sections(
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
) -> Result<Vec<Gstr1SectionDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::get_gstr1_prepared_sections(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr3b_summary(
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
) -> Result<Gstr3bSummaryDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::get_gstr3b_summary(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstr3b_tables(
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
) -> Result<Gstr3bTablesDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::get_gstr3b_tables(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_gstr3b_csv(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::export_gstr3b_csv(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_gstr1_section_csvs(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: GstfilingInput,
    caller: Option<String>,
) -> Result<Gstr1SectionExportDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::gstr_preparation::export_gstr1_section_csvs(&db, &data_dir, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// B14: sales orders, salesman/broker, cost centres, expense vouchers and
// recurring invoice drafts.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn list_pending_sales_orders(
    db: tauri::State<'_, Arc<Database>>,
    input: PendingOrdersInput,
) -> Result<Vec<PendingOrderDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::orders::list_pending_sales_orders(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_salesmen(
    db: tauri::State<'_, Arc<Database>>,
    active_only: Option<bool>,
) -> Result<Vec<SalesmanDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::orders::list_salesmen(&db, active_only.unwrap_or(false))
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_salesman(
    db: tauri::State<'_, Arc<Database>>,
    input: SalesmanInput,
    caller: Option<String>,
) -> Result<SalesmanDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::orders::create_salesman(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_salesman(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: SalesmanInput,
    caller: Option<String>,
) -> Result<SalesmanDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::orders::update_salesman(&db, id, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_salesman_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
    caller: Option<String>,
) -> Result<SalesmanDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::orders::set_salesman_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_salesman_commission_report(
    db: tauri::State<'_, Arc<Database>>,
    input: CommissionReportInput,
) -> Result<SalesmanCommissionReportDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::orders::get_salesman_commission_report(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_cost_centres(
    db: tauri::State<'_, Arc<Database>>,
    active_only: Option<bool>,
) -> Result<Vec<CostCentreDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::orders::list_cost_centres(&db, active_only.unwrap_or(false))
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_cost_centre(
    db: tauri::State<'_, Arc<Database>>,
    input: CostCentreInput,
    caller: Option<String>,
) -> Result<CostCentreDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::orders::create_cost_centre(&db, input))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_cost_centre_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
    caller: Option<String>,
) -> Result<CostCentreDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::orders::set_cost_centre_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_cost_centre_summary(
    db: tauri::State<'_, Arc<Database>>,
    input: CostCentreSummaryInput,
) -> Result<Vec<CostCentreSummaryRowDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::get_cost_centre_summary(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_expense_voucher(
    db: tauri::State<'_, Arc<Database>>,
    input: ExpenseVoucherInput,
) -> Result<ExpensePreviewDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::preview_expense_voucher(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_expense_voucher_draft(
    db: tauri::State<'_, Arc<Database>>,
    input: ExpenseVoucherInput,
    caller: Option<String>,
) -> Result<ExpenseVoucherDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::create_expense_voucher_draft(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn update_expense_voucher_draft(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    input: ExpenseVoucherInput,
    caller: Option<String>,
) -> Result<ExpenseVoucherDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::update_expense_voucher_draft(&db, id, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn post_expense_voucher(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    caller: Option<String>,
) -> Result<ExpenseVoucherDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::expenses::post_expense_voucher(&db, id))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn cancel_expense_voucher(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    reason: String,
    caller: Option<String>,
) -> Result<ExpenseVoucherDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::cancel_expense_voucher(&db, id, reason)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_expense_voucher(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
) -> Result<ExpenseVoucherDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::get_expense_voucher_by_id(&db, id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_expense_vouchers(
    db: tauri::State<'_, Arc<Database>>,
    input: ListExpenseVouchersInput,
) -> Result<Vec<ExpenseVoucherDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::expenses::list_expense_vouchers(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn list_recurring_invoices(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<Vec<RecurringInvoiceDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::recurring::list_recurring_invoices(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn create_recurring_invoice(
    db: tauri::State<'_, Arc<Database>>,
    input: CreateRecurringInvoiceInput,
    caller: Option<String>,
) -> Result<RecurringInvoiceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::recurring::create_recurring_invoice(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_recurring_invoice_active(
    db: tauri::State<'_, Arc<Database>>,
    id: String,
    is_active: bool,
    caller: Option<String>,
) -> Result<RecurringInvoiceDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::recurring::set_recurring_invoice_active(&db, id, is_active)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn generate_due_recurring_invoices(
    db: tauri::State<'_, Arc<Database>>,
    today: String,
    caller: Option<String>,
) -> Result<RecurringRunResultDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::recurring::generate_due_recurring_invoices(&db, &today)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// B15: profitability, top/slow sellers, payment-mode summary and MSME ageing.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn get_profitability_report(
    db: tauri::State<'_, Arc<Database>>,
    input: ProfitabilityInput,
) -> Result<ProfitabilityReportDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::get_profitability_report(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_top_slow_sellers(
    db: tauri::State<'_, Arc<Database>>,
    input: TopSlowInput,
) -> Result<TopSlowSellersDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::get_top_slow_sellers(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_cash_credit_sales_summary(
    db: tauri::State<'_, Arc<Database>>,
    input: SalesSummaryInput,
) -> Result<CashCreditSummaryDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::get_cash_credit_sales_summary(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_payment_mode_summary(
    db: tauri::State<'_, Arc<Database>>,
    input: SalesSummaryInput,
) -> Result<PaymentModeSummaryDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::get_payment_mode_summary(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_msme_payables_ageing(
    db: tauri::State<'_, Arc<Database>>,
    input: MsmeAgeingInput,
) -> Result<MsmePayablesAgeingDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::get_msme_payables_ageing(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_msme_settings(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<MsmeSettingsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || services::profitability::get_msme_settings(&db))
        .await
        .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_msme_settings(
    db: tauri::State<'_, Arc<Database>>,
    input: SetMsmeSettingsInput,
    caller: Option<String>,
) -> Result<MsmeSettingsDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::set_msme_settings(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_profitability_report(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: ProfitabilityInput,
    excel: bool,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::export_profitability_report(&db, &data_dir, input, excel)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_top_slow_sellers(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: TopSlowInput,
    excel: bool,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::export_top_slow_sellers(&db, &data_dir, input, excel)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_cash_credit_summary(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: SalesSummaryInput,
    excel: bool,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::export_cash_credit_summary(&db, &data_dir, input, excel)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_payment_mode_summary(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: SalesSummaryInput,
    excel: bool,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::export_payment_mode_summary(&db, &data_dir, input, excel)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn export_msme_payables_report(
    app: tauri::AppHandle,
    db: tauri::State<'_, Arc<Database>>,
    input: MsmeAgeingInput,
    excel: bool,
    caller: Option<String>,
) -> Result<String, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    let data_dir = services::workspaces::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        services::profitability::export_msme_payables_report(&db, &data_dir, input, excel)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

// ---------------------------------------------------------------------------
// G01: offline GSTIN validation, party GSTIN verification, optional provider
// lookup and creating/updating parties from imported files.
// ---------------------------------------------------------------------------

#[tauri::command]
#[specta::specta]
pub async fn validate_gstin_detailed(gstin: String) -> Result<GstinValidationDto, AppError> {
    Ok(validate_gstin_offline(gstin))
}

#[tauri::command]
#[specta::specta]
pub async fn get_gstin_provider_settings(
    db: tauri::State<'_, Arc<Database>>,
) -> Result<GstinProviderSettingsDto, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::get_gstin_provider_settings(&db)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn set_gstin_provider_settings(
    db: tauri::State<'_, Arc<Database>>,
    input: SetGstinProviderSettingsInput,
    caller: Option<String>,
) -> Result<GstinProviderSettingsDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::set_gstin_provider_settings(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn lookup_gstin_with_provider(
    db: tauri::State<'_, Arc<Database>>,
    input: LookupGstinInput,
    caller: Option<String>,
) -> Result<GstinLookupPreviewDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::lookup_gstin_with_provider(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn apply_gstin_provider_result(
    db: tauri::State<'_, Arc<Database>>,
    input: ApplyGstinLookupInput,
    caller: Option<String>,
) -> Result<services::parties::PartyDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::apply_gstin_provider_result(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn record_party_gstin_status(
    db: tauri::State<'_, Arc<Database>>,
    input: RecordPartyGstinStatusInput,
    caller: Option<String>,
) -> Result<services::parties::PartyDto, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::record_party_gstin_status(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn get_party_gstin_warning(
    db: tauri::State<'_, Arc<Database>>,
    party_id: String,
) -> Result<Option<String>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::get_party_gstin_warning(&db, party_id)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_received_invoice_party_candidates(
    db: tauri::State<'_, Arc<Database>>,
    gstin: String,
    tax_period: String,
) -> Result<Vec<ImportedPartyCandidateDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::preview_received_invoice_party_candidates(&db, &gstin, &tax_period)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn preview_irn_response_party_candidates(
    db: tauri::State<'_, Arc<Database>>,
    response_json: String,
) -> Result<Vec<ImportedPartyCandidateDto>, AppError> {
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::preview_irn_response_party_candidates(&db, &response_json)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn apply_imported_party_candidate(
    db: tauri::State<'_, Arc<Database>>,
    input: ApplyImportedPartyInput,
    caller: Option<String>,
) -> Result<services::parties::PartyMutationResult, AppError> {
    require_user_caller(caller.as_deref())?;
    let db = Arc::clone(&db);
    tauri::async_runtime::spawn_blocking(move || {
        services::gstin_lookup::apply_imported_party_candidate(&db, input)
    })
    .await
    .map_err(|_| AppError::internal("database_worker"))?
}
