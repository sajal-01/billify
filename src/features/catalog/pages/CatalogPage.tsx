// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useTranslation } from "react-i18next";

export function CatalogPage() {
  const { t } = useTranslation();
  return (
    <section aria-label={t("navigation.catalog")}>
      <h1>{t("navigation.catalog")}</h1>
    </section>
  );
}
