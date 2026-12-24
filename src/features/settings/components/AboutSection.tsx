// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useTranslation } from "react-i18next";
import { i18n as appI18n } from "@/lib/i18n";
import { useAppInfo } from "@/lib/ipc";

const i18nProps = { i18n: appI18n };

export function AboutSection() {
  const { t } = useTranslation(undefined, i18nProps);
  const appInfo = useAppInfo();
  const buildLabel = __APP_ENV__ === "development"
    ? t("settings.about.buildDevelopment", { defaultValue: "Build: development" })
    : __APP_ENV__ === "release"
      ? t("settings.about.buildRelease", { defaultValue: "Build: release" })
      : t("settings.about.buildProduction");

  return (
    <section
      id="about"
      aria-labelledby="about-heading"
      className="diagnostic max-w-3xl space-y-3"
    >
      <div>
        <h2 id="about-heading" className="m-0">
          {t("settings.about.title")}
        </h2>
        <p className="m-0 mt-1 text-sm text-muted-foreground">
          {t("settings.about.description")}
        </p>
      </div>
      <dl className="m-0 grid grid-cols-1 gap-2 text-sm sm:grid-cols-3">
        <div>
          <dt className="text-muted-foreground">
            {t("settings.about.version")}
          </dt>
          <dd className="m-0 font-medium">{appInfo.data?.version ?? "—"}</dd>
        </div>
        <div>
          <dt className="text-muted-foreground">
            {t("settings.about.build")}
          </dt>
          <dd className="m-0 font-medium">{buildLabel}</dd>
        </div>
        <div>
          <dt className="text-muted-foreground">
            {t("settings.about.platform")}
          </dt>
          <dd className="m-0 font-medium">{appInfo.data?.platform ?? "—"}</dd>
        </div>
      </dl>
    </section>
  );
}
