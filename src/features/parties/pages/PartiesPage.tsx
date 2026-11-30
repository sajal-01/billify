import { useTranslation } from "react-i18next";

export function PartiesPage() {
  const { t } = useTranslation();
  return (
    <section aria-label={t("navigation.parties")}>
      <h1>{t("navigation.parties")}</h1>
    </section>
  );
}
