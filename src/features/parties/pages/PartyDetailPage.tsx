// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { LayoutDefaultSetting } from "@/features/documents/LayoutDefaultSetting";
import { Pencil, UserMinus, UserPlus } from "lucide-react";
import { useState } from "react";
import { useParams } from "react-router";
import { useTranslation } from "react-i18next";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { PageActions } from "@/components/common/PageActions";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { formatINR } from "@/lib/format";
import { IpcError } from "@/lib/ipc";
import { useUIStore } from "@/stores/ui-store";
import {
  useDeactivateParty,
  usePartyDetail,
  useRestoreParty,
} from "@/features/parties/api/parties-api";
import { PartyForm } from "@/features/parties/components/PartyForm";
import { PartyLedgerPanel } from "@/features/payments/components/PartyLedgerPanel";

export function PartyDetailPage() {
  const { partyId } = useParams();
  const { t } = useTranslation();
  const businessId = useUIStore((s) => s.activeBusinessId);
  const financialYearId = useUIStore((s) => s.activeFinancialYearId);
  const scope =
    businessId && financialYearId ? { businessId, financialYearId } : null;

  const partyQuery = usePartyDetail(scope, partyId);
  const deactivateMutation = useDeactivateParty(scope);
  const restoreMutation = useRestoreParty(scope);

  const [editOpen, setEditOpen] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);
  const [actionStatus, setActionStatus] = useState<string | null>(null);

  if (partyQuery.isPending) {
    return <p role="status">Loading party…</p>;
  }
  if (partyQuery.isError || !partyQuery.data) {
    return (
      <div role="alert" className="diagnostic space-y-3">
        <p>Unable to load party details.</p>
        <PageActions backTo="/parties" />
      </div>
    );
  }

  const party = partyQuery.data;

  async function handleToggleActive() {
    setActionError(null);
    setActionStatus(null);
    try {
      if (party.is_active) {
        await deactivateMutation.mutateAsync(party.id);
        setActionStatus("Party deactivated.");
      } else {
        await restoreMutation.mutateAsync(party.id);
        setActionStatus("Party restored.");
      }
    } catch (err: unknown) {
      setActionError(
        err instanceof IpcError ? err.message : "Action failed. Try again.",
      );
    }
  }

  return (
    <section aria-label={party.name} className="space-y-4">
      <PageActions backTo="/parties">
        <Button
          type="button"
          variant={party.is_active ? "destructive" : "outline"}
          disabled={deactivateMutation.isPending || restoreMutation.isPending}
          onClick={() => void handleToggleActive()}
        >
          {party.is_active ? (
            <UserMinus className="size-4" aria-hidden="true" />
          ) : (
            <UserPlus className="size-4" aria-hidden="true" />
          )}
          {party.is_active ? "Deactivate" : "Restore"}
        </Button>
        <Button type="button" onClick={() => setEditOpen(true)}>
          <Pencil className="size-4" aria-hidden="true" />
          {t("parties.editParty")}
        </Button>
      </PageActions>

      <div>
        <h1 className="mt-0 mb-1">{party.name}</h1>
        <div className="flex flex-wrap gap-2 text-xs font-medium">
          <span className="rounded border border-border bg-muted px-2 py-1 uppercase">
            {party.party_type}
          </span>
          <span
            className={`rounded border px-2 py-1 ${
              party.is_active
                ? "border-success text-success"
                : "border-warning text-foreground"
            }`}
          >
            {party.is_active ? "Active" : "Inactive"}
          </span>
        </div>
      </div>

      {actionStatus && (
        <p role="status" className="rounded border border-success p-2 text-sm text-success">
          {actionStatus}
        </p>
      )}
      {actionError && (
        <p role="alert" className="rounded border border-destructive p-2 text-sm text-destructive">
          {actionError}
        </p>
      )}

      <Tabs defaultValue="overview">
        <TabsList>
          <TabsTrigger value="overview">{t("parties.tabs.overview")}</TabsTrigger>
          <TabsTrigger value="ledger">{t("parties.tabs.ledger")}</TabsTrigger>
          <TabsTrigger value="invoices">{t("parties.tabs.invoices")}</TabsTrigger>
        </TabsList>

        <TabsContent value="overview" className="pt-3">
          <div className="grid gap-4 sm:grid-cols-2">
            <div className="diagnostic">
              <h2>Tax &amp; Contact</h2>
              <dl>
                <dt>GSTIN</dt>
                <dd>{party.gstin ?? "Unregistered"}</dd>
                <dt>PAN</dt>
                <dd>{party.pan ?? "—"}</dd>
                <dt>Phone</dt>
                <dd>{party.phone ?? "—"}</dd>
                <dt>Email</dt>
                <dd>{party.email ?? "—"}</dd>
              </dl>
            </div>
            <div className="diagnostic">
              <h2>Credit &amp; Opening Balance</h2>
              <dl>
                <dt>Opening balance</dt>
                <dd>
                  {formatINR(party.opening_balance)}{" "}
                  {party.opening_balance_type.toUpperCase()}
                </dd>
                <dt>Credit limit</dt>
                <dd>{formatINR(party.credit_limit)}</dd>
                <dt>Credit days</dt>
                <dd>{party.credit_days} days</dd>
              </dl>
            </div>
            <div className="diagnostic">
              <h2>Billing address</h2>
              <p className="m-0">
                {[
                  party.billing_address_line1,
                  party.billing_address_line2,
                  party.billing_city,
                  party.billing_state_code,
                  party.billing_pincode,
                ]
                  .filter(Boolean)
                  .join(", ") || "—"}
              </p>
            </div>
            <div className="diagnostic">
              <h2>Shipping address</h2>
              <p className="m-0">
                {[
                  party.shipping_address_line1,
                  party.shipping_address_line2,
                  party.shipping_city,
                  party.shipping_state_code,
                  party.shipping_pincode,
                ]
                  .filter(Boolean)
                  .join(", ") || "—"}
              </p>
            </div>
          </div>
          <LayoutDefaultSetting key={party.id} owner={{ party: party.id }} />
        </TabsContent>

        <TabsContent value="ledger" className="pt-3">
          <PartyLedgerPanel partyId={party.id} scope={scope} />
        </TabsContent>

        <TabsContent value="invoices" className="pt-3">
          <div className="diagnostic">
            <p className="m-0 text-muted-foreground">
              {t("parties.invoicesPlaceholder")}
            </p>
          </div>
        </TabsContent>
      </Tabs>

      <Dialog open={editOpen} onOpenChange={setEditOpen}>
        <DialogContent className="max-h-[90dvh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>{t("parties.editParty")}</DialogTitle>
            <DialogDescription>Update party details.</DialogDescription>
          </DialogHeader>
          <PartyForm
            initialParty={party}
            onSuccess={() => {
              setEditOpen(false);
              setActionStatus("Party updated.");
            }}
            onCancel={() => setEditOpen(false)}
          />
        </DialogContent>
      </Dialog>
    </section>
  );
}
