import { useTranslation } from "react-i18next";

export function CatalogPage() {
  const { t } = useTranslation();
  return (
    <section aria-label={t("navigation.catalog")}>
      <h1>{t("navigation.catalog")}</h1>
    </section>
  );
}
