// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useTranslation } from "react-i18next";

export function SalesPage() {
  const { t } = useTranslation();
  return (
    <section aria-label={t("navigation.sales")}>
      <h1>{t("navigation.sales")}</h1>
      <p>No sales to display. Sales entry is not available yet.</p>
    </section>
  );
}
