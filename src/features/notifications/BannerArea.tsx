// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { AlertTriangle, Info, X } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { i18n as appI18n } from "@/lib/i18n";
import { cn } from "@/lib/utils";
import { useUIStore } from "@/stores/ui-store";
import { useUpdateStatus } from "@/features/updates/api/updates-api";
import { useToastStore } from "./toast-store";

const i18nProps = { i18n: appI18n };

/**
 * In-page banner area for `useToast` notices that must not be missed when
 * toasts are turned off (for example data-risk errors).
 */
export function BannerArea() {
  const { t } = useTranslation(undefined, i18nProps);
  const banners = useToastStore((state) => state.banners);
  const dismissBanner = useToastStore((state) => state.dismissBanner);
  if (banners.length === 0) return null;

  return (
    <div
      className="no-print flex flex-col gap-2 px-3 pt-2"
      aria-label={t("toasts.region")}
    >
      {banners.map((banner) => {
        const isError = banner.severity === "error";
        return (
          <div
            key={banner.id}
            role={isError ? "alert" : "status"}
            data-banner-id={banner.id}
            className={cn(
              "flex items-start gap-2 rounded-lg border px-3 py-2 text-sm",
              isError
                ? "border-red-600/50 bg-red-50 text-red-900 dark:bg-red-950/40 dark:text-red-100"
                : "border-amber-600/50 bg-amber-50 text-amber-900 dark:bg-amber-950/40 dark:text-amber-100",
            )}
          >
            {isError ? (
              <AlertTriangle aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            ) : (
              <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            )}
            <div className="min-w-0 flex-1">
              <p className="m-0 font-semibold">{banner.title}</p>
              {banner.body && (
                <p className="m-0 mt-0.5 text-xs">{banner.body}</p>
              )}
              {banner.action && (
                <button
                  type="button"
                  className="mt-1.5 inline-flex min-h-7 items-center rounded-md border border-current/30 px-2 py-1 text-xs font-medium hover:bg-black/5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
                  onClick={banner.action.onClick}
                >
                  {banner.action.label}
                </button>
              )}
            </div>
            <button
              type="button"
              aria-label={t("toasts.bannerDismiss")}
              title={t("toasts.close")}
              className="inline-flex size-7 shrink-0 items-center justify-center rounded-md hover:bg-black/5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
              onClick={() => dismissBanner(banner.id)}
            >
              <X aria-hidden="true" className="size-4" />
            </button>
          </div>
        );
      })}
    </div>
  );
}

/**
 * Persistent in-page notice for an essential update. Shown by AppShell for
 * both editions once an essential update is active.
 */
export function EssentialUpdateBanner() {
  const { t, i18n } = useTranslation(undefined, i18nProps);
  const storeLanguage = useUIStore((state) => state.language);
  const language: "en" | "hi" =
    storeLanguage === "hi" || i18n.language === "hi" ? "hi" : "en";
  const updateQuery = useUpdateStatus();
  const status = updateQuery.data;
  const showEssential =
    status?.update?.flag === "essential" &&
    [
      "available",
      "downloading",
      "verifying",
      "ready",
      "installing",
      "restarting",
    ].includes(status.state.state);
  if (!showEssential || !status?.update) return null;

  const updateTitle =
    language === "hi" && status.update.i18n_hi_title
      ? status.update.i18n_hi_title
      : status.update.title;
  const updateDescription =
    language === "hi" && status.update.i18n_hi_description
      ? status.update.i18n_hi_description
      : status.update.description;

  return (
    <div
      className="no-print px-3 pt-2"
      aria-label={t("toasts.region")}
    >
      <div
        role="status"
        data-banner="essential-update"
        className="flex items-start gap-2 rounded-lg border border-blue-600/50 bg-blue-50 px-3 py-2 text-sm text-blue-950 dark:bg-blue-950/40 dark:text-blue-100"
      >
        <AlertTriangle aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        <div className="min-w-0 flex-1">
          <p className="m-0 font-semibold">
            {t("updates.flags.essential")} · {updateTitle}
          </p>
          {updateDescription && (
            <p className="m-0 mt-0.5 text-xs">{updateDescription}</p>
          )}
        </div>
        <Link
          to="/settings?section=updates"
          className="inline-flex min-h-7 shrink-0 items-center rounded-md border border-current/30 px-2 py-1 text-xs font-medium hover:bg-black/5 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
        >
          {t("updates.updateRequired.installNow")}
        </Link>
      </div>
    </div>
  );
}
