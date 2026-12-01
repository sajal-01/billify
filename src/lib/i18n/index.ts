// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import i18next from "i18next";
import { initReactI18next } from "react-i18next";

export const i18n = i18next.createInstance();
void i18n.use(initReactI18next).init({
  lng: "en",
  fallbackLng: "en",
  supportedLngs: ["en", "hi"],
  initAsync: false,
  interpolation: { escapeValue: false },
  resources: {
    en: {
      translation: {
        navigation: {
          sales: "Sales",
          parties: "Parties",
          dashboard: "Dashboard",
          purchases: "Purchases",
          items: "Items",
          catalog: "Items",
          inventory: "Inventory",
          production: "Production",
          payments: "Payments",
          reports: "Reports",
          settings: "Settings",
        },
        parties: {
          title: "Parties",
          subtitle: "Manage customers, vendors, GSTIN details, and opening balances.",
          addParty: "Add party",
          editParty: "Edit party",
          quickAddTitle: "Quick add party",
          importCsv: "Import CSV",
          exportCsv: "Export CSV",
          searchPlaceholder: "Search by name, GSTIN, phone, or city…",
          empty: "No parties match your current filters.",
          loading: "Loading parties…",
          errorLoad: "Unable to load parties.",
          retry: "Retry",
          tabs: {
            overview: "Overview",
            ledger: "Ledger",
            invoices: "Invoices",
          },
          ledgerPlaceholder: "Party ledger will appear here once transactions and payments are enabled.",
          invoicesPlaceholder: "Linked sales and purchase invoices will appear here once invoicing is enabled.",
        },
        catalog: {
          title: "Items & Catalog",
          subtitle: "Manage goods, services, HSN/SAC codes, UQC units, and GST rates.",
          addItem: "Add item",
          editItem: "Edit item",
          manageUnits: "Manage units",
          importCsv: "Import CSV",
          exportCsv: "Export CSV",
          searchPlaceholder: "Search by item name, SKU, or HSN/SAC…",
          empty: "No items match your current filters.",
          loading: "Loading catalog…",
          errorLoad: "Unable to load items.",
          retry: "Retry",
        },
        sales: {
          title: "Sales Invoices",
          subtitle: "Create GST invoices, credit notes, and debit notes.",
          newInvoice: "New invoice",
          searchPlaceholder: "Search by invoice number or party name…",
          empty: "No sales documents match your current filters.",
          loading: "Loading sales documents…",
          errorLoad: "Unable to load sales documents.",
          retry: "Retry",
        },
        reports: {
          title: "Accounting & Reports",
          subtitle:
            "Read-only trial balance, account ledger, day book, P&L, balance sheet, reconciliations, and Chart of Accounts.",
        },
      },
    },
    hi: {
      translation: {
        navigation: {
          sales: "बिक्री",
          parties: "पक्ष",
          dashboard: "डैशबोर्ड",
          purchases: "खरीद",
          items: "वस्तुएँ",
          catalog: "वस्तुएँ",
          inventory: "भंडार",
          production: "उत्पादन",
          payments: "भुगतान",
          reports: "रिपोर्ट",
          settings: "सेटिंग्स",
        },
        parties: {
          title: "पक्ष",
          addParty: "नया पक्ष जोड़ें",
          importCsv: "CSV आयात",
          exportCsv: "CSV निर्यात",
        },
        catalog: {
          title: "वस्तुएँ और सेवाएँ",
          addItem: "नई वस्तु जोड़ें",
          importCsv: "CSV आयात",
          exportCsv: "CSV निर्यात",
        },
        sales: {
          title: "बिक्री चालान",
          newInvoice: "नया चालान",
        },
        reports: {
          title: "लेखांकन और रिपोर्ट",
          subtitle:
            "ट्रायल बैलेंस, खाता बही, डे बुक, लाभ-हानि, बैलेंस शीट, मिलान और खाता चार्ट।",
        },
      },
    },
  },
});

/** For non-money counts only. Financial values use the exact string formatter. */
export const countFormatter = new Intl.NumberFormat("en-IN");
