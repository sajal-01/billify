import { useTranslation } from "react-i18next";

export function SettingsPage() {
  const { t } = useTranslation();
  return (
    <section aria-label={t("navigation.settings")}>
      <h1>{t("navigation.settings")}</h1>
    </section>
  );
}
