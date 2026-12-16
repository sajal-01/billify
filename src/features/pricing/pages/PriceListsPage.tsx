// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { PageHeader } from "@/components/common/PageHeader";
import { Button } from "@/components/ui/button";
import { useUIStore } from "@/stores/ui-store";
import { formatINR } from "@/lib/format";
import { IpcError, unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import type { PriceListDto, SchemeDto } from "@/types/generated/bindings";

type Tab = "lists" | "schemes" | "credit";

type SchemeType = "buy_x_get_y" | "item_discount" | "category_discount";
const FREE_GST_TREATMENTS = [
  "same_as_item",
  "zero_rated",
  "exempt",
  "nil_rated",
] as const;

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** Parses a whole percent ("12") into basis points without floating point. */
function wholePercentToBps(raw: string): number {
  const value = raw.trim();
  if (!/^\d{1,3}$/.test(value)) return 0;
  return parseInt(value, 10) * 100;
}

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof IpcError ? err.message : fallback;
}

/**
 * B07: price lists, schemes and credit controls.
 *
 * A price list carries effective dates and quantity slabs; a scheme is either
 * buy-X-get-Y or a date-bound discount. Free-goods GST treatment is a legal
 * question: it is configurable here and flagged until the owner's CA confirms.
 */
export function PriceListsPage() {
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;
  const qc = useQueryClient();

  const [tab, setTab] = useState<Tab>("lists");
  const [banner, setBanner] = useState<string | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  // Price list form
  const [listName, setListName] = useState("");
  const [listFrom, setListFrom] = useState(todayISO());
  const [listTo, setListTo] = useState("");
  const [listDefault, setListDefault] = useState(false);
  const [selectedList, setSelectedList] = useState<PriceListDto | null>(null);
  const [slabItemId, setSlabItemId] = useState("");
  const [slabQty, setSlabQty] = useState("1");
  const [slabPrice, setSlabPrice] = useState("");

  // Scheme form
  const [schemeName, setSchemeName] = useState("");
  const [schemeType, setSchemeType] = useState<SchemeType>("buy_x_get_y");
  const [schemeItemId, setSchemeItemId] = useState("");
  const [schemeCategory, setSchemeCategory] = useState("");
  const [schemeBuy, setSchemeBuy] = useState("10");
  const [schemeFree, setSchemeFree] = useState("1");
  const [schemeBps, setSchemeBps] = useState("0");
  const [schemeFrom, setSchemeFrom] = useState(todayISO());
  const [schemeTo, setSchemeTo] = useState("");
  const [schemeTreatment, setSchemeTreatment] =
    useState<(typeof FREE_GST_TREATMENTS)[number]>("same_as_item");

  const listsQuery = useQuery({
    queryKey: scope ? [...["pricing"], "lists"] : ["pricing", "lists", "disabled"],
    queryFn: () => unwrapCommand(commands.listPriceLists(true)),
    enabled: scope !== null,
  });
  const schemesQuery = useQuery({
    queryKey: scope
      ? [...["pricing"], "schemes"]
      : ["pricing", "schemes", "disabled"],
    queryFn: () => unwrapCommand(commands.listSchemes(true)),
    enabled: scope !== null,
  });
  const slabsQuery = useQuery({
    queryKey: ["pricing", "slabs", selectedList?.id ?? "none"],
    queryFn: () => {
      if (!selectedList) throw new Error("No price list selected.");
      return unwrapCommand(commands.listPriceListSlabs(selectedList.id));
    },
    enabled: selectedList !== null,
  });
  const itemsQuery = useItemsList(scope, {
    search: "",
    itemType: "goods",
    activeFilter: "active",
    lowStockOnly: false,
    sortBy: "name",
    sortDir: "asc",
    limit: 500,
    offset: 0,
  });

  const invalidate = () => {
    void qc.invalidateQueries({ queryKey: ["pricing"] });
  };

  const createList = useMutation({
    mutationFn: () =>
      unwrapCommand(
        commands.createPriceList({
          name: listName.trim(),
          description: null,
          effective_from: listFrom,
          effective_to: listTo.trim() || null,
          is_default: listDefault,
        }),
      ),
    onSuccess: (list) => {
      setListName("");
      setSelectedList(list);
      invalidate();
    },
  });

  const saveSlabs = useMutation({
    mutationFn: (slabs: { item_id: string; min_quantity: string; price: string }[]) => {
      if (!selectedList) throw new Error("No price list selected.");
      return unwrapCommand(
        commands.setPriceListSlabs({
          price_list_id: selectedList.id,
          slabs,
        }),
      );
    },
    onSuccess: () => {
      invalidate();
      setBanner(t("pricing.slabsSaved"));
    },
  });

  const createScheme = useMutation({
    mutationFn: () =>
      unwrapCommand(
        commands.createScheme({
          name: schemeName.trim(),
          scheme_type: schemeType,
          item_id:
            schemeType === "category_discount" ? null : schemeItemId || null,
          category:
            schemeType === "category_discount" ? schemeCategory.trim() : null,
          buy_qty: schemeType === "buy_x_get_y" ? schemeBuy : null,
          free_qty: schemeType === "buy_x_get_y" ? schemeFree : null,
          // Basis points from a percent typed by the user; whole percent only,
          // so no float ever touches a money path.
          discount_bps:
            schemeType === "buy_x_get_y"
              ? 0
              : wholePercentToBps(schemeBps),
          effective_from: schemeFrom,
          effective_to: schemeTo.trim() || null,
          free_line_gst_treatment: schemeTreatment,
          gst_confirmed: false,
        }),
      ),
    onSuccess: () => {
      setSchemeName("");
      invalidate();
      setBanner(t("pricing.schemeSaved"));
    },
  });

  const items = itemsQuery.data?.items ?? [];
  const lists = listsQuery.data ?? [];
  const schemes = schemesQuery.data ?? [];
  const slabs = slabsQuery.data ?? [];

  function handleMutationError(err: unknown, fallback: string) {
    setErrorBanner(errorMessage(err, fallback));
  }

  return (
    <section aria-label="Price lists" className="min-w-0 space-y-4">
      <PageHeader title={t("pricing.title")} description={t("pricing.subtitle")} />

      {banner && (
        <p role="status" className="rounded-md border border-success p-2 text-sm text-success">
          {banner}
        </p>
      )}
      {errorBanner && (
        <p role="alert" className="rounded-md border border-destructive p-2 text-sm text-destructive">
          {errorBanner}
        </p>
      )}

      <div className="flex flex-wrap gap-2" role="tablist" aria-label="Views">
        {(
          [
            ["lists", t("pricing.listsTab")],
            ["schemes", t("pricing.schemesTab")],
            ["credit", t("pricing.creditTab")],
          ] as const
        ).map(([key, label]) => (
          <button
            key={key}
            type="button"
            role="tab"
            aria-selected={tab === key}
            onClick={() => setTab(key)}
            className={`min-h-11 rounded border px-3 text-sm ${
              tab === key
                ? "border-foreground bg-secondary font-medium"
                : "border-border"
            }`}
          >
            {label}
          </button>
        ))}
      </div>

      {tab === "lists" && (
        <div className="space-y-4">
          <div className="grid gap-3 rounded-md border border-border p-3 sm:grid-cols-5">
            <div className="sm:col-span-2">
              <label htmlFor="price_list_name" className="block text-xs font-medium">
                {t("pricing.listName")}
              </label>
              <input
                id="price_list_name"
                type="text"
                value={listName}
                onChange={(e) => setListName(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="price_list_from" className="block text-xs font-medium">
                {t("pricing.effectiveFrom")}
              </label>
              <input
                id="price_list_from"
                type="date"
                value={listFrom}
                onChange={(e) => setListFrom(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="price_list_to" className="block text-xs font-medium">
                {t("pricing.effectiveTo")}
              </label>
              <input
                id="price_list_to"
                type="date"
                value={listTo}
                onChange={(e) => setListTo(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div className="flex flex-col justify-end gap-2">
              <label className="flex min-h-11 items-center gap-2 text-sm">
                <input
                  type="checkbox"
                  checked={listDefault}
                  onChange={(e) => setListDefault(e.target.checked)}
                />
                {t("pricing.isDefault")}
              </label>
              <Button
                type="button"
                className="min-h-11"
                disabled={!listName.trim() || createList.isPending}
                onClick={() =>
                  createList.mutate(undefined, {
                    onError: (err) =>
                      handleMutationError(err, t("pricing.createFailed")),
                  })
                }
              >
                {t("pricing.addList")}
              </Button>
            </div>
          </div>

          <div className="grid gap-4 lg:grid-cols-2">
            <div className="overflow-x-auto">
              <table className="w-full text-sm">
                <caption className="sr-only">Price lists</caption>
                <thead>
                  <tr className="border-b text-left">
                    <th scope="col" className="py-2 pr-3">
                      {t("pricing.listName")}
                    </th>
                    <th scope="col" className="py-2 pr-3">
                      {t("pricing.effectiveFrom")}
                    </th>
                    <th scope="col" className="py-2 pr-3">
                      {t("pricing.effectiveTo")}
                    </th>
                    <th scope="col" className="py-2">
                      {t("pricing.isDefault")}
                    </th>
                  </tr>
                </thead>
                <tbody>
                  {lists.length === 0 && (
                    <tr>
                      <td colSpan={4} className="py-3 text-muted-foreground">
                        {t("pricing.noLists")}
                      </td>
                    </tr>
                  )}
                  {lists.map((list) => (
                    <tr
                      key={list.id}
                      className={`border-b ${
                        selectedList?.id === list.id ? "bg-secondary" : ""
                      }`}
                    >
                      <td className="py-2 pr-3">
                        <button
                          type="button"
                          className="min-h-11 text-left underline"
                          onClick={() => setSelectedList(list)}
                        >
                          {list.name}
                        </button>
                      </td>
                      <td className="py-2 pr-3">{list.effective_from}</td>
                      <td className="py-2 pr-3">{list.effective_to ?? "—"}</td>
                      <td className="py-2">
                        {list.is_default ? t("pricing.defaultBadge") : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>

            <div className="space-y-2 rounded-md border border-border p-3">
              <h3 className="m-0 text-sm font-medium">
                {selectedList
                  ? t("pricing.slabsFor", { name: selectedList.name })
                  : t("pricing.chooseList")}
              </h3>
              {selectedList && (
                <>
                  <div className="grid gap-2 sm:grid-cols-3">
                    <div>
                      <label htmlFor="slab_item" className="block text-xs font-medium">
                        {t("pricing.item")}
                      </label>
                      <select
                        id="slab_item"
                        value={slabItemId}
                        onChange={(e) => setSlabItemId(e.target.value)}
                        className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                      >
                        <option value="">{t("pricing.selectItem")}</option>
                        {items.map((item) => (
                          <option key={item.id} value={item.id}>
                            {item.name}
                          </option>
                        ))}
                      </select>
                    </div>
                    <div>
                      <label htmlFor="slab_qty" className="block text-xs font-medium">
                        {t("pricing.minQuantity")}
                      </label>
                      <input
                        id="slab_qty"
                        type="text"
                        inputMode="decimal"
                        value={slabQty}
                        onChange={(e) => setSlabQty(e.target.value)}
                        className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                      />
                    </div>
                    <div>
                      <label htmlFor="slab_price" className="block text-xs font-medium">
                        {t("pricing.price")}
                      </label>
                      <input
                        id="slab_price"
                        type="text"
                        inputMode="decimal"
                        value={slabPrice}
                        onChange={(e) => setSlabPrice(e.target.value)}
                        className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                      />
                    </div>
                  </div>
                  <Button
                    type="button"
                    variant="secondary"
                    className="min-h-11"
                    disabled={!slabItemId || !slabPrice.trim()}
                    onClick={() => {
                      const next = [
                        ...slabs.map((slab) => ({
                          item_id: slab.item_id,
                          min_quantity: slab.min_quantity,
                          price: slab.price,
                        })),
                        {
                          item_id: slabItemId,
                          min_quantity: slabQty.trim() || "1",
                          price: slabPrice.trim(),
                        },
                      ];
                      saveSlabs.mutate(next, {
                        onError: (err) =>
                          handleMutationError(err, t("pricing.slabsFailed")),
                      });
                    }}
                  >
                    {t("pricing.addSlab")}
                  </Button>
                  <table className="w-full text-sm">
                    <caption className="sr-only">Slabs for this list</caption>
                    <thead>
                      <tr className="border-b text-left">
                        <th scope="col" className="py-1 pr-3">
                          {t("pricing.item")}
                        </th>
                        <th scope="col" className="py-1 pr-3 text-right">
                          {t("pricing.minQuantity")}
                        </th>
                        <th scope="col" className="py-1 text-right">
                          {t("pricing.price")}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {slabs.length === 0 && (
                        <tr>
                          <td colSpan={3} className="py-2 text-muted-foreground">
                            {t("pricing.noSlabs")}
                          </td>
                        </tr>
                      )}
                      {slabs.map((slab) => (
                        <tr key={slab.id} className="border-b">
                          <td className="py-1 pr-3">{slab.item_name}</td>
                          <td className="py-1 pr-3 text-right">
                            {slab.min_quantity}
                          </td>
                          <td className="py-1 text-right">
                            {formatINR(slab.price)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </>
              )}
            </div>
          </div>
        </div>
      )}

      {tab === "schemes" && (
        <div className="space-y-4">
          <div className="grid gap-3 rounded-md border border-border p-3 sm:grid-cols-4">
            <div>
              <label htmlFor="scheme_name" className="block text-xs font-medium">
                {t("pricing.schemeName")}
              </label>
              <input
                id="scheme_name"
                type="text"
                value={schemeName}
                onChange={(e) => setSchemeName(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="scheme_type" className="block text-xs font-medium">
                {t("pricing.schemeType")}
              </label>
              <select
                id="scheme_type"
                value={schemeType}
                onChange={(e) =>
                  setSchemeType(e.target.value as SchemeType)
                }
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              >
                <option value="buy_x_get_y">{t("pricing.buyXGetY")}</option>
                <option value="item_discount">{t("pricing.itemDiscount")}</option>
                <option value="category_discount">
                  {t("pricing.categoryDiscount")}
                </option>
              </select>
            </div>
            {schemeType === "category_discount" ? (
              <div>
                <label htmlFor="scheme_category" className="block text-xs font-medium">
                  {t("pricing.category")}
                </label>
                <input
                  id="scheme_category"
                  type="text"
                  value={schemeCategory}
                  onChange={(e) => setSchemeCategory(e.target.value)}
                  className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                />
              </div>
            ) : (
              <div>
                <label htmlFor="scheme_item" className="block text-xs font-medium">
                  {t("pricing.item")}
                </label>
                <select
                  id="scheme_item"
                  value={schemeItemId}
                  onChange={(e) => setSchemeItemId(e.target.value)}
                  className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                >
                  <option value="">{t("pricing.selectItem")}</option>
                  {items.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.name}
                    </option>
                  ))}
                </select>
              </div>
            )}
            {schemeType === "buy_x_get_y" ? (
              <>
                <div>
                  <label htmlFor="scheme_buy" className="block text-xs font-medium">
                    {t("pricing.buyQty")}
                  </label>
                  <input
                    id="scheme_buy"
                    type="text"
                    inputMode="decimal"
                    value={schemeBuy}
                    onChange={(e) => setSchemeBuy(e.target.value)}
                    className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                  />
                </div>
                <div>
                  <label htmlFor="scheme_free" className="block text-xs font-medium">
                    {t("pricing.freeQty")}
                  </label>
                  <input
                    id="scheme_free"
                    type="text"
                    inputMode="decimal"
                    value={schemeFree}
                    onChange={(e) => setSchemeFree(e.target.value)}
                    className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                  />
                </div>
              </>
            ) : (
              <div>
                <label htmlFor="scheme_discount" className="block text-xs font-medium">
                  {t("pricing.discountPercent")}
                </label>
                <input
                  id="scheme_discount"
                  type="text"
                  inputMode="decimal"
                  value={schemeBps}
                  onChange={(e) => setSchemeBps(e.target.value)}
                  className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                />
              </div>
            )}
            <div>
              <label htmlFor="scheme_from" className="block text-xs font-medium">
                {t("pricing.effectiveFrom")}
              </label>
              <input
                id="scheme_from"
                type="date"
                value={schemeFrom}
                onChange={(e) => setSchemeFrom(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            <div>
              <label htmlFor="scheme_to" className="block text-xs font-medium">
                {t("pricing.effectiveTo")}
              </label>
              <input
                id="scheme_to"
                type="date"
                value={schemeTo}
                onChange={(e) => setSchemeTo(e.target.value)}
                className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
              />
            </div>
            {schemeType === "buy_x_get_y" && (
              <div>
                <label htmlFor="scheme_treatment" className="block text-xs font-medium">
                  {t("pricing.freeGstTreatment")}
                </label>
                <select
                  id="scheme_treatment"
                  value={schemeTreatment}
                  onChange={(e) =>
                    setSchemeTreatment(
                      e.target.value as (typeof FREE_GST_TREATMENTS)[number],
                    )
                  }
                  className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
                >
                  {FREE_GST_TREATMENTS.map((value) => (
                    <option key={value} value={value}>
                      {t(`pricing.freeGst.${value}`)}
                    </option>
                  ))}
                </select>
              </div>
            )}
            <div className="flex items-end">
              <Button
                type="button"
                className="min-h-11"
                disabled={!schemeName.trim() || createScheme.isPending}
                onClick={() =>
                  createScheme.mutate(undefined, {
                    onError: (err) =>
                      handleMutationError(err, t("pricing.schemeFailed")),
                  })
                }
              >
                {t("pricing.addScheme")}
              </Button>
            </div>
          </div>

          <p className="m-0 rounded-md border border-amber-300 bg-amber-50 p-2 text-xs text-amber-900">
            {t("pricing.gstDisclaimer")}
          </p>

          <div className="overflow-x-auto">
            <table className="w-full text-sm">
              <caption className="sr-only">Schemes</caption>
              <thead>
                <tr className="border-b text-left">
                  <th scope="col" className="py-2 pr-3">
                    {t("pricing.schemeName")}
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    {t("pricing.schemeType")}
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    {t("pricing.effectiveFrom")}
                  </th>
                  <th scope="col" className="py-2 pr-3">
                    {t("pricing.effectiveTo")}
                  </th>
                  <th scope="col" className="py-2">
                    GST
                  </th>
                </tr>
              </thead>
              <tbody>
                {schemes.length === 0 && (
                  <tr>
                    <td colSpan={5} className="py-3 text-muted-foreground">
                      {t("pricing.noSchemes")}
                    </td>
                  </tr>
                )}
                {schemes.map((scheme: SchemeDto) => (
                  <tr key={scheme.id} className="border-b">
                    <td className="py-2 pr-3">{scheme.name}</td>
                    <td className="py-2 pr-3">
                      {scheme.scheme_type === "buy_x_get_y"
                        ? `${t("pricing.buyXGetY")}: ${scheme.buy_qty} → ${scheme.free_qty}`
                        : `${scheme.discount_bps / 100}%`}
                    </td>
                    <td className="py-2 pr-3">{scheme.effective_from}</td>
                    <td className="py-2 pr-3">{scheme.effective_to ?? "—"}</td>
                    <td className="py-2">
                      {scheme.gst_confirmed ? (
                        t("pricing.gstConfirmed")
                      ) : (
                        <span className="text-amber-700">
                          {t("pricing.gstUnconfirmed")}
                        </span>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {tab === "credit" && <CreditActionsSection onSaved={() => setBanner(t("pricing.creditSaved"))} />}
    </section>
  );
}

function CreditActionsSection({ onSaved }: { onSaved: () => void }) {
  const { t } = useTranslation();
  const [creditAction, setCreditAction] = useState<"warn" | "block">("warn");
  const [overdueAction, setOverdueAction] = useState<"warn" | "block">("warn");
  const [error, setError] = useState<string | null>(null);

  const save = useMutation({
    mutationFn: () =>
      unwrapCommand(
        commands.updateCreditActions({
          credit_limit_action: creditAction,
          overdue_invoice_action: overdueAction,
        }),
      ),
    onSuccess: onSaved,
    onError: (err) => setError(errorMessage(err, t("pricing.creditFailed"))),
  });

  return (
    <div className="space-y-3 rounded-md border border-border p-3">
      <h3 className="m-0 text-sm font-medium">{t("pricing.creditTitle")}</h3>
      <p className="m-0 text-xs text-muted-foreground">
        {t("pricing.creditHint")}
      </p>
      {error && (
        <p role="alert" className="text-sm text-destructive">
          {error}
        </p>
      )}
      <div className="grid gap-3 sm:grid-cols-2">
        <div>
          <label htmlFor="credit_action" className="block text-xs font-medium">
            {t("pricing.whenOverLimit")}
          </label>
          <select
            id="credit_action"
            value={creditAction}
            onChange={(e) => setCreditAction(e.target.value as "warn" | "block")}
            className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
          >
            <option value="warn">{t("pricing.warn")}</option>
            <option value="block">{t("pricing.block")}</option>
          </select>
        </div>
        <div>
          <label htmlFor="overdue_action" className="block text-xs font-medium">
            {t("pricing.whenOverdue")}
          </label>
          <select
            id="overdue_action"
            value={overdueAction}
            onChange={(e) => setOverdueAction(e.target.value as "warn" | "block")}
            className="mt-1 min-h-11 w-full rounded border border-input bg-background px-2 text-sm"
          >
            <option value="warn">{t("pricing.warn")}</option>
            <option value="block">{t("pricing.block")}</option>
          </select>
        </div>
      </div>
      <Button
        type="button"
        className="min-h-11"
        disabled={save.isPending}
        onClick={() => save.mutate()}
      >
        {t("pricing.saveCredit")}
      </Button>
    </div>
  );
}
