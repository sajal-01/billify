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
          payments: "Payments",
          reports: "Reports",
          settings: "Settings",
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
          payments: "भुगतान",
          reports: "रिपोर्ट",
          settings: "सेटिंग्स",
        },
      },
    },
  },
});

/** For non-money counts only. Financial values use the exact string formatter. */
export const countFormatter = new Intl.NumberFormat("en-IN");
