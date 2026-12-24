// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useEffect, useMemo, useReducer, useRef, useState } from "react";
import { useNavigate } from "react-router";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useUIStore } from "@/stores/ui-store";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useItemsList } from "@/features/catalog/api/catalog-api";
import { usePartiesList } from "@/features/parties/api/parties-api";
import { useBusinessSettings } from "@/features/setup/api/setup-api";
import { useWorkGuard } from "@/features/updates/api/updates-api";
import { InvoicePrintPreviewDialog } from "@/features/sales/components/InvoicePrintPreviewDialog";
import {
  buildUpiPaymentUri,
  generateUpiQrSvg,
} from "@/features/sales/pdf/upi-qr";
import {
  useDeleteHeldCart,
  useHeldCarts,
  useHoldCart,
  usePosCheckout,
} from "@/features/pos/api/pos-api";
import type {
  ItemDto,
  PosCheckoutResult,
  PosTenderInput,
  SalesInvoiceLineInput,
} from "@/types/generated/bindings";

const WALKIN_PARTY_ID = "party-walkin";

type CartLine = {
  key: string;
  itemId: string;
  name: string;
  unitCode: string;
  quantity: string;
  unitPrice: string;
  gstRateBps: number;
  cessBps: number;
  taxInclusive: boolean;
  treatment: string;
  hsnSac: string;
};

type CartState = { lines: CartLine[] };

type CartAction =
  | { type: "add"; item: ItemDto; qty: string }
  | { type: "setQty"; key: string; quantity: string }
  | { type: "setPrice"; key: string; unitPrice: string }
  | { type: "remove"; key: string }
  | { type: "clear" }
  | { type: "replace"; lines: CartLine[] };

let lineSeq = 0;
function nextKey(): string {
  lineSeq += 1;
  return `pos-line-${Date.now()}-${lineSeq}`;
}

function cartReducer(state: CartState, action: CartAction): CartState {
  switch (action.type) {
    case "add": {
      const { item, qty } = action;
      // Same item already on the cart: bump the quantity instead of a second
      // row, which keeps a 100-line scan session readable.
      const existing = state.lines.find((l) => l.itemId === item.id);
      if (existing) {
        return {
          lines: state.lines.map((l) =>
            l.key === existing.key
              ? { ...l, quantity: addQuantities(l.quantity, qty) }
              : l,
          ),
        };
      }
      return {
        lines: [
          ...state.lines,
          {
            key: nextKey(),
            itemId: item.id,
            name: item.name,
            unitCode: item.unit_code,
            quantity: qty.trim() || "1",
            unitPrice: item.mrp_inclusive ? item.mrp : item.sale_price,
            gstRateBps: item.tax_rate_bps ?? 0,
            cessBps: item.cess_bps ?? 0,
            taxInclusive: item.tax_inclusive || item.mrp_inclusive,
            treatment: "taxable",
            hsnSac: item.hsn_sac_code ?? "",
          },
        ],
      };
    }
    case "setQty":
      return {
        lines: state.lines.map((l) =>
          l.key === action.key ? { ...l, quantity: action.quantity } : l,
        ),
      };
    case "setPrice":
      return {
        lines: state.lines.map((l) =>
          l.key === action.key ? { ...l, unitPrice: action.unitPrice } : l,
        ),
      };
    case "remove":
      return { lines: state.lines.filter((l) => l.key !== action.key) };
    case "clear":
      return { lines: [] };
    case "replace":
      return { lines: action.lines };
  }
}

/** Adds two decimal quantity strings without floating point. */
function addQuantities(a: string, b: string): string {
  const scale = (v: string): number => {
    const [whole = "0", frac = ""] = v.trim().split(".");
    return parseInt(`${whole}${frac.padEnd(3, "0").slice(0, 3)}`, 10) || 0;
  };
  const sum = scale(a) + scale(b);
  const whole = Math.floor(sum / 1000);
  const frac = String(sum % 1000).padStart(3, "0").replace(/0+$/, "");
  return frac ? `${whole}.${frac}` : `${whole}`;
}

/** Formats thousandths as a quantity string. */
function thousandthsToQty(v: number): string {
  const whole = Math.floor(v / 1000);
  const frac = String(Math.abs(v) % 1000)
    .padStart(3, "0")
    .replace(/0+$/, "");
  return frac ? `${whole}.${frac}` : `${whole}`;
}

function qtyToThousandths(v: string): number {
  const [whole = "0", frac = ""] = v.trim().split(".");
  return parseInt(`${whole}${frac.padEnd(3, "0").slice(0, 3)}`, 10) || 0;
}

/** Parses a rupee decimal string ("12.5") to integer paise with BigInt. */
function decimalToPaiseBigInt(v: string): bigint {
  const clean = v.trim();
  if (!/^\d+(\.\d{1,2})?$/.test(clean)) return 0n;
  const [whole = "0", frac = ""] = clean.split(".");
  return BigInt(whole) * 100n + BigInt(frac.padEnd(2, "0").slice(0, 2) || "0");
}

function todayISO(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(
    d.getDate(),
  ).padStart(2, "0")}`;
}

function errorMessage(err: unknown, fallback: string): string {
  return err instanceof IpcError ? err.message : fallback;
}

type TenderRow = {
  mode: "cash" | "card" | "upi" | "bank";
  amount: string;
  reference: string;
};

/**
 * B08: POS counter billing.
 *
 * A full-screen till over the ordinary sales issue path. Scan or search an
 * item, adjust quantity, choose a customer (walk-in by default), split the
 * payment across modes, and checkout. Checkout is one atomic Rust transaction;
 * a UPI payment is recorded only when the cashier confirms it here.
 */
export function PosPage() {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const [cart, dispatch] = useReducer(cartReducer, { lines: [] });
  useWorkGuard("pos_cart", cart.lines.length > 0);
  const [search, setSearch] = useState("");
  const [partyId, setPartyId] = useState<string>(WALKIN_PARTY_ID);
  const [tenders, setTenders] = useState<TenderRow[]>([
    { mode: "cash", amount: "", reference: "" },
  ]);
  const [error, setError] = useState<string | null>(null);
  const [success, setSuccess] = useState<PosCheckoutResult | null>(null);
  const [printOpen, setPrintOpen] = useState(false);
  const [heldOpen, setHeldOpen] = useState(false);
  const [holdLabel, setHoldLabel] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  // One key per cart session, regenerated after a completed sale so a retry
  // within the same cart cannot double-bill but the next sale can proceed.
  const idempotencyRef = useRef<string>(crypto.randomUUID());
  const submitLockRef = useRef(false);

  const itemsQuery = useItemsList(scope, {
    search: search.trim(),
    itemType: "goods",
    activeFilter: "active",
    lowStockOnly: false,
    sortBy: "name",
    sortDir: "asc",
    limit: 20,
    offset: 0,
  });
  const partiesQuery = usePartiesList(scope, {
    search: "",
    partyType: "customer",
    activeFilter: "active",
    sortBy: "name",
    sortDir: "asc",
    limit: 500,
    offset: 0,
  });
  const businessQuery = useBusinessSettings(scope);
  const heldQuery = useHeldCarts(heldOpen);
  const checkoutMutation = usePosCheckout();
  const holdMutation = useHoldCart();
  const deleteHeldMutation = useDeleteHeldCart();

  const profile = businessQuery.data?.profile;
  const isWalkin = partyId === WALKIN_PARTY_ID;
  const chosenParty = partiesQuery.data?.items.find((p) => p.id === partyId);

  const totalByItem = useMemo(() => {
    let qty = 0;
    for (const l of cart.lines) qty += qtyToThousandths(l.quantity);
    return thousandthsToQty(qty);
  }, [cart.lines]);

  // Local running total for display only, computed in integer paise with
  // BigInt (no floats). The authoritative total still comes from Rust at
  // checkout; this never feeds any stored amount.
  const provisionalTotal = useMemo(() => {
    let totalPaise = 0n;
    for (const l of cart.lines) {
      const qtyThou = BigInt(qtyToThousandths(l.quantity));
      const pricePaise = decimalToPaiseBigInt(l.unitPrice);
      // qty is in thousandths of a unit, price in paise per unit.
      totalPaise += (qtyThou * pricePaise) / 1000n;
    }
    const whole = totalPaise / 100n;
    const frac = (totalPaise % 100n).toString().padStart(2, "0");
    return `${whole}.${frac}`;
  }, [cart.lines]);

  useEffect(() => {
    searchRef.current?.focus();
  }, []);

  const matches = itemsQuery.data?.items ?? [];

  function handleScanSubmit(e: React.FormEvent) {
    e.preventDefault();
    const term = search.trim();
    if (!term) return;
    // Exact barcode or SKU wins; otherwise add the first matching item.
    const exact = matches.find(
      (i) =>
        i.sku === term ||
        i.barcodes.some((b) => b.is_active && b.barcode === term),
    );
    const pick = exact ?? matches[0];
    if (pick) {
      dispatch({ type: "add", item: pick, qty: "1" });
      setSearch("");
      setError(null);
    }
  }

  function addItem(item: ItemDto) {
    dispatch({ type: "add", item, qty: "1" });
    setSearch("");
    setError(null);
    searchRef.current?.focus();
  }

  function handleTenderChange(index: number, patch: Partial<TenderRow>) {
    setTenders((rows) =>
      rows.map((r, i) => (i === index ? { ...r, ...patch } : r)),
    );
  }

  function addTender() {
    setTenders((rows) => [...rows, { mode: "upi", amount: "", reference: "" }]);
  }

  function removeTender(index: number) {
    setTenders((rows) => rows.filter((_, i) => i !== index));
  }

  function buildLines(): SalesInvoiceLineInput[] {
    return cart.lines.map((l) => ({
      item_id: l.itemId,
      quantity: l.quantity,
      unit_code: l.unitCode,
      unit_price: l.unitPrice,
      discount: { kind: "none" },
      tax_inclusive: l.taxInclusive,
      treatment: l.treatment,
      is_optional: false,
      scheme_discount_steps: null,
    }));
  }

  async function handleCheckout() {
    if (submitLockRef.current) return;
    setError(null);
    setSuccess(null);
    if (cart.lines.length === 0) {
      setError(t("pos.emptyCart"));
      return;
    }
    const tenderRows: PosTenderInput[] = tenders
      .filter((row) => row.amount.trim() !== "")
      .map((row) => ({
        mode: row.mode,
        amount: row.amount.trim(),
        reference: row.reference.trim() || null,
      }));
    if (tenderRows.length === 0) {
      setError(t("pos.needTender"));
      return;
    }
    submitLockRef.current = true;
    try {
      const result = await checkoutMutation.mutateAsync({
        idempotency_key: idempotencyRef.current,
        doc_date: todayISO(),
        financial_year_id: financialYearId ?? "",
        party_id: partyId === WALKIN_PARTY_ID ? null : partyId,
        warehouse_id: null,
        series_id: null,
        lines: buildLines(),
        tenders: tenderRows,
        notes: null,
      });
      setSuccess(result);

      // Reset the cart for the next sale. A new unique key is generated so the
      // next sale cannot reuse the completed one's idempotency key.
      idempotencyRef.current = crypto.randomUUID();
      dispatch({ type: "clear" });
      setTenders([{ mode: "cash", amount: "", reference: "" }]);
      setPartyId(WALKIN_PARTY_ID);
      setSearch("");
      setPrintOpen(true);
    } catch (err) {
      setError(errorMessage(err, t("pos.checkoutFailed")));
    } finally {
      submitLockRef.current = false;
    }
  }

  async function handleHold() {
    if (cart.lines.length === 0) return;
    try {
      await holdMutation.mutateAsync({
        label: holdLabel.trim() || t("pos.defaultHoldLabel"),
        party_id: partyId === WALKIN_PARTY_ID ? null : partyId,
        item_count: cart.lines.length,
        running_total: provisionalTotal,
        cart_json: JSON.stringify({ lines: cart.lines }),
      });
      dispatch({ type: "clear" });
      setHoldLabel("");
      setTenders([{ mode: "cash", amount: "", reference: "" }]);
    } catch (err) {
      setError(errorMessage(err, t("pos.holdFailed")));
    }
  }

  function recallCart(cartJson: string) {
    try {
      const parsed = JSON.parse(cartJson) as { lines?: CartLine[] };
      if (Array.isArray(parsed.lines)) {
        dispatch({ type: "replace", lines: parsed.lines });
        setHeldOpen(false);
      }
    } catch {
      setError(t("pos.recallFailed"));
    }
  }

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key === "F4") {
        e.preventDefault();
        document.getElementById("pos-tender-amount-0")?.focus();
      } else if (e.key === "F8") {
        e.preventDefault();
        void handleHold();
      } else if (e.key === "F9") {
        e.preventDefault();
        setHeldOpen((v) => !v);
      } else if (e.key === "F10") {
        e.preventDefault();
        void handleCheckout();
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  return (
    <section
      aria-label={t("pos.title")}
      className="flex h-screen flex-col bg-background text-foreground"
    >
      <header className="flex items-center justify-between border-b p-3">
        <h1 className="m-0 text-lg font-semibold">{t("pos.title")}</h1>
        <div className="flex items-center gap-2">
          <label htmlFor="pos-party" className="text-sm">
            {t("pos.party")}
          </label>
          <select
            id="pos-party"
            className="min-h-11 rounded-md border border-input bg-background px-2"
            value={partyId}
            onChange={(e) => setPartyId(e.target.value)}
          >
            <option value={WALKIN_PARTY_ID}>{t("pos.walkin")}</option>
            {(partiesQuery.data?.items ?? []).map((p) => (
              <option key={p.id} value={p.id}>
                {p.name}
              </option>
            ))}
          </select>
          <Button
            type="button"
            variant="outline"
            onClick={() => setHeldOpen((v) => !v)}
          >
            {t("pos.heldCarts")} (F9)
          </Button>
          <Button type="button" variant="outline" onClick={() => navigate("/pos")}>
            {t("pos.close")}
          </Button>
        </div>
      </header>

      {error && (
        <p role="alert" aria-live="assertive" className="m-2 text-sm text-destructive">
          {error}
        </p>
      )}

      <div className="grid min-h-0 flex-1 grid-cols-1 gap-3 p-3 md:grid-cols-[2fr_1fr]">
        <div className="flex min-h-0 flex-col gap-2">
          <form onSubmit={handleScanSubmit} className="flex gap-2">
            <Input
              ref={searchRef}
              aria-label={t("pos.scanOrSearch")}
              placeholder={t("pos.scanOrSearch")}
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              autoFocus
            />
            <Button type="submit">{t("pos.add")}</Button>
          </form>

          {search.trim() !== "" && matches.length > 0 && (
            <ul
              className="max-h-48 overflow-auto rounded-md border"
              aria-label={t("pos.matches")}
            >
              {matches.map((item) => (
                <li key={item.id}>
                  <button
                    type="button"
                    className="flex w-full items-center justify-between px-2 py-1 text-left hover:bg-muted"
                    onClick={() => addItem(item)}
                  >
                    <span>
                      {item.name}
                      {item.sku ? ` (${item.sku})` : ""}
                    </span>
                    <span className="text-sm text-muted-foreground">
                      {formatINR(item.sale_price)}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}

          <div className="min-h-0 flex-1 overflow-auto rounded-md border">
            <table data-slot="table" className="w-full text-sm">
              <thead>
                <tr className="border-b text-left">
                  <th className="p-2">{t("pos.item")}</th>
                  <th className="p-2">{t("pos.qty")}</th>
                  <th className="p-2">{t("pos.price")}</th>
                  <th className="p-2">
                    <span className="sr-only">{t("pos.remove")}</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {cart.lines.map((line) => (
                  <tr key={line.key} className="border-b">
                    <td className="p-2">{line.name}</td>
                    <td className="p-2">
                      <Input
                        aria-label={`${t("pos.qty")} ${line.name}`}
                        className="w-24"
                        value={line.quantity}
                        onChange={(e) =>
                          dispatch({
                            type: "setQty",
                            key: line.key,
                            quantity: e.target.value,
                          })
                        }
                      />
                    </td>
                    <td className="p-2">
                      <Input
                        aria-label={`${t("pos.price")} ${line.name}`}
                        className="w-28"
                        value={line.unitPrice}
                        onChange={(e) =>
                          dispatch({
                            type: "setPrice",
                            key: line.key,
                            unitPrice: e.target.value,
                          })
                        }
                      />
                    </td>
                    <td className="p-2">
                      <Button
                        type="button"
                        variant="outline"
                        aria-label={`${t("pos.remove")} ${line.name}`}
                        onClick={() =>
                          dispatch({ type: "remove", key: line.key })
                        }
                      >
                        ×
                      </Button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>

        <aside className="flex min-h-0 flex-col gap-3 overflow-auto rounded-md border p-3">
          <div aria-live="polite">
            <p className="m-0 text-sm text-muted-foreground">
              {t("pos.items")}: {cart.lines.length} · {t("pos.qty")}:{" "}
              {totalByItem}
            </p>
            <p className="m-0 text-2xl font-semibold">
              {formatINR(provisionalTotal)}
            </p>
            {isWalkin && (
              <p className="m-0 text-xs text-muted-foreground">
                {t("pos.walkinNote")}
              </p>
            )}
            {!isWalkin && chosenParty && (
              <p className="m-0 text-xs text-muted-foreground">
                {chosenParty.name}
              </p>
            )}
          </div>

          <div className="space-y-2" aria-label={t("pos.tender")}>
            <h2 className="m-0 text-sm font-semibold">{t("pos.tender")}</h2>
            {tenders.map((row, index) => (
              <div key={index} className="flex items-center gap-1">
                <select
                  aria-label={`${t("pos.mode")} ${index + 1}`}
                  className="min-h-11 rounded-md border border-input bg-background px-1"
                  value={row.mode}
                  onChange={(e) =>
                    handleTenderChange(index, {
                      mode: e.target.value as TenderRow["mode"],
                    })
                  }
                >
                  <option value="cash">{t("pos.cash")}</option>
                  <option value="card">{t("pos.card")}</option>
                  <option value="upi">{t("pos.upi")}</option>
                  <option value="bank">{t("pos.bank")}</option>
                </select>
                <Input
                  id={`pos-tender-amount-${index}`}
                  aria-label={`${t("pos.amount")} ${index + 1}`}
                  placeholder="0.00"
                  value={row.amount}
                  onChange={(e) =>
                    handleTenderChange(index, { amount: e.target.value })
                  }
                />
                {tenders.length > 1 && (
                  <Button
                    type="button"
                    variant="outline"
                    aria-label={`${t("pos.remove")} ${index + 1}`}
                    onClick={() => removeTender(index)}
                  >
                    ×
                  </Button>
                )}
              </div>
            ))}
            <Button type="button" variant="outline" onClick={addTender}>
              {t("pos.addTender")}
            </Button>
          </div>

          <div className="mt-auto flex flex-col gap-2">
            <Button
              type="button"
              variant="outline"
              disabled={holdMutation.isPending}
              onClick={() => void handleHold()}
            >
              {t("pos.hold")} (F8)
            </Button>
            <Button
              type="button"
              disabled={checkoutMutation.isPending}
              onClick={() => void handleCheckout()}
            >
              {t("pos.checkout")} (F10)
            </Button>
          </div>
        </aside>
      </div>

      {heldOpen && (
        <div
          role="dialog"
          aria-label={t("pos.heldCarts")}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/40 p-4"
        >
          <div className="max-h-[80vh] w-full max-w-md overflow-auto rounded-md bg-background p-4">
            <div className="mb-2 flex items-center justify-between">
              <h2 className="m-0 text-base font-semibold">
                {t("pos.heldCarts")}
              </h2>
              <Button
                type="button"
                variant="outline"
                onClick={() => setHeldOpen(false)}
              >
                {t("pos.close")}
              </Button>
            </div>
            {(heldQuery.data ?? []).length === 0 && (
              <p className="text-sm text-muted-foreground">
                {t("pos.noHeld")}
              </p>
            )}
            <ul className="m-0 list-none space-y-2 p-0">
              {(heldQuery.data ?? []).map((held) => (
                <li
                  key={held.id}
                  className="flex items-center justify-between rounded border p-2"
                >
                  <div>
                    <p className="m-0 font-medium">{held.label}</p>
                    <p className="m-0 text-xs text-muted-foreground">
                      {held.item_count} {t("pos.items")} ·{" "}
                      {formatINR(held.running_total)}
                    </p>
                  </div>
                  <div className="flex gap-1">
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => recallCart(held.cart_json)}
                    >
                      {t("pos.recall")}
                    </Button>
                    <Button
                      type="button"
                      variant="outline"
                      onClick={() => void deleteHeldMutation.mutateAsync(held.id)}
                    >
                      {t("pos.remove")}
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}

      {success && !printOpen && (
        <div
          role="dialog"
          aria-label={t("pos.saleComplete")}
          className="fixed inset-x-0 bottom-0 z-40 p-3"
        >
          <div className="mx-auto w-full max-w-md space-y-3 rounded-md border bg-background p-4 shadow-lg">
            <h2 className="m-0 text-lg font-semibold">
              {t("pos.saleComplete")}
            </h2>
            <p className="m-0">
              {t("pos.billNumber")}:{" "}
              <span className="font-medium">{success.invoice.doc_number}</span>
            </p>
            <p className="m-0">
              {t("pos.total")}: {formatINR(success.grand_total)}
            </p>
            {success.change_due !== "0.00" && (
              <p className="m-0 font-medium" role="status">
                {t("pos.changeDue")}: {formatINR(success.change_due)}
              </p>
            )}
            {success.credit_due !== "0.00" && (
              <p className="m-0 text-sm text-amber-700">
                {t("pos.creditDue")}: {formatINR(success.credit_due)}
              </p>
            )}
            {success.tenders.some((row) => row.mode === "upi") &&
              profile?.bank_upi_id && (
                <UpiQrBlock
                  upiId={profile.bank_upi_id}
                  payeeName={profile.trade_name ?? profile.legal_name}
                  amount={success.grand_total}
                  docNumber={success.invoice.doc_number ?? null}
                  label={t("pos.upiQr")}
                />
              )}
            <div className="flex flex-wrap gap-2">
              <Button type="button" onClick={() => setPrintOpen(true)}>
                {t("pos.printReceipt")}
              </Button>
              <Button
                type="button"
                variant="outline"
                onClick={() =>
                  navigate(
                    `/sales/new?docType=credit_note&linkedInvoiceId=${success.invoice.id}`,
                  )
                }
              >
                {t("pos.returnOrExchange")}
              </Button>
              <Button
                type="button"
                variant="outline"
                onClick={() => setSuccess(null)}
              >
                {t("pos.nextSale")}
              </Button>
            </div>
          </div>
        </div>
      )}

      {success && printOpen && (
        <InvoicePrintPreviewDialog
          key={success.invoice.id}
          open={printOpen}
          onOpenChange={setPrintOpen}
          invoice={success.invoice}
          scope={scope}
          initialPaper="thermal80"
        />
      )}
    </section>
  );
}

function UpiQrBlock({
  upiId,
  payeeName,
  amount,
  docNumber,
  label,
}: {
  upiId: string;
  payeeName: string;
  amount: string;
  docNumber: string | null;
  label: string;
}) {
  const uri = buildUpiPaymentUri({ upiId, payeeName, amount, docNumber });
  const [svg, setSvg] = useState<string | null>(null);
  useEffect(() => {
    if (!uri) return;
    let active = true;
    void generateUpiQrSvg(uri)
      .then((result) => {
        if (active) setSvg(result);
      })
      .catch(() => {
        if (active) setSvg(null);
      });
    return () => {
      active = false;
    };
  }, [uri]);
  if (!uri || !svg) return null;
  return (
    <div className="flex items-center gap-2" aria-label={label}>
      <img
        src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`}
        alt={label}
        width={120}
        height={120}
      />
      <p className="m-0 text-xs text-muted-foreground">{amount}</p>
    </div>
  );
}

