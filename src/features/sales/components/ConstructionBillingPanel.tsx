// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { DatePickerInput } from "@/components/ui/date-picker-input";
import { useEffect, useMemo, useState } from "react";
import {
  useFieldArray,
  useWatch,
  type Control,
  type UseFormRegister,
  type UseFormSetValue,
} from "react-hook-form";
import { DateRangePicker } from "@/components/ui/date-range-picker";
import { Button } from "@/components/ui/button";
import { HsnSearchInput } from "@/features/catalog/components/HsnPicker";
import { formatINR } from "@/lib/format";
import type { QueryScope } from "@/lib/ipc/query-keys";
import {
  useConstructionContext,
  useConstructionDeductions,
  useCreateProject,
  useCreateWorkOrder,
  useProjects,
  useWorkOrders,
} from "@/features/sales/api/sales-api";
import {
  CONSTRUCTION_GROUP_KINDS,
  CONSTRUCTION_ROLE_PRESETS,
  ROLE_PRESET_GROUPS,
  SITE_EXTRAS_PRESETS,
  cumulativeQty,
  percentComplete,
  qtyToThousandths,
  thousandthsToQty,
  type ConstructionRolePreset,
} from "@/features/sales/lib/construction";
import type {
  SalesInvoiceFormValues,
  SalesLineFormValues,
} from "@/features/sales/schemas/sales-schema";

export interface ConstructionBillingPanelProps {
  scope: QueryScope | null;
  invoiceId: string | null;
  partyId: string;
  control: Control<SalesInvoiceFormValues>;
  register: UseFormRegister<SalesInvoiceFormValues>;
  setValue: UseFormSetValue<SalesInvoiceFormValues>;
  lines: SalesLineFormValues[];
  constructionLineErrors?: Array<
    { this_bill_qty?: { message?: string } } | undefined
  >;
  previewGrandTotal?: string;
  previewTaxableTotal?: string;
  onPickItem: (index: number) => void;
  onAddLine: () => void;
}

function newGroupId(): string {
  if (typeof crypto !== "undefined" && "randomUUID" in crypto) {
    return crypto.randomUUID();
  }
  return `group-${Date.now()}-${Math.random().toString(16).slice(2)}`;
}

function moneyFromPaise(paise: bigint): string {
  const whole = paise / 100n;
  const frac = (paise % 100n).toString().padStart(2, "0");
  return `${whole}.${frac}`;
}

function moneyToPaise(value: string | null | undefined): bigint | null {
  const raw = (value ?? "").trim();
  if (!/^\d+(\.\d{1,2})?$/.test(raw)) return null;
  const [whole = "0", frac = ""] = raw.split(".");
  return BigInt(whole) * 100n + BigInt(frac.padEnd(2, "0").slice(0, 2));
}

export function ConstructionBillingPanel({
  scope,
  invoiceId,
  partyId,
  control,
  register,
  setValue,
  lines,
  constructionLineErrors,
  previewGrandTotal,
  previewTaxableTotal,
  onPickItem,
  onAddLine,
}: ConstructionBillingPanelProps) {
  const [projectDraft, setProjectDraft] = useState({ name: "", site_address: "" });
  const [woDraft, setWoDraft] = useState({
    wo_no: "",
    wo_date: "",
    contract_value: "",
  });
  const [showProjectForm, setShowProjectForm] = useState(false);
  const [showWoForm, setShowWoForm] = useState(false);

  const projectsQuery = useProjects(scope);
  const createProject = useCreateProject(scope);

  const watchedConstruction = useWatch({ control, name: "construction" });
  const selectedProject = watchedConstruction?.project_id ?? "";
  const selectedWorkOrder = watchedConstruction?.work_order_id ?? "";
  const detailLines = useMemo(
    () => watchedConstruction?.lines ?? [],
    [watchedConstruction],
  );

  const workOrdersQuery = useWorkOrders(scope, selectedProject);
  const contextQuery = useConstructionContext(
    scope,
    selectedWorkOrder,
    invoiceId,
  );
  const createWorkOrder = useCreateWorkOrder(scope);

  const { fields: groupFields, append: appendGroup, remove: removeGroup } =
    useFieldArray({
      control,
      name: "construction.groups",
    });

  const deductionInput = useMemo(
    () => ({
      total_taxable: previewTaxableTotal?.trim() || "0",
      grand_total: previewGrandTotal?.trim() || "0",
      retention_percent: watchedConstruction?.retention_percent ?? "",
      advance_recovery_amount:
        watchedConstruction?.advance_recovery_amount ?? "",
      other_deduction_amount:
        watchedConstruction?.other_deduction_amount ?? "",
      labour_cess_percent: watchedConstruction?.labour_cess_percent ?? "",
      tds_info_amount: watchedConstruction?.tds_info_amount ?? "",
    }),
    [watchedConstruction, previewGrandTotal, previewTaxableTotal],
  );
  const deductionsQuery = useConstructionDeductions(
    selectedWorkOrder ? deductionInput : null,
  );

  // Derive previous quantities from issued running bills on the work order.
  useEffect(() => {
    const previous = contextQuery.data?.previous_by_boq ?? [];
    if (previous.length === 0) return;
    const map = new Map(previous.map((row) => [row.boq_item_no, row.previous_qty]));
    detailLines.forEach((detail, index) => {
      const boq = detail.boq_item_no?.trim();
      if (!boq || !map.has(boq)) return;
      const prior = map.get(boq) ?? "0";
      const currentThisBill =
        detail.this_bill_qty || lines[index]?.quantity || "0";
      const cumulative = cumulativeQty(prior, currentThisBill);
      setValue(`construction.lines.${index}.previous_qty`, prior, {
        shouldDirty: false,
      });
      if (cumulative !== null) {
        setValue(
          `construction.lines.${index}.cumulative_qty`,
          thousandthsToQty(cumulative),
          { shouldDirty: false },
        );
      }
      setValue(
        `construction.lines.${index}.percent_complete`,
        percentComplete(prior, currentThisBill, detail.contract_qty),
        { shouldDirty: false },
      );
    });
  }, [contextQuery.data, lines, detailLines, setValue]);

  function applyRolePreset(role: ConstructionRolePreset) {
    setValue("construction.role_preset", role, { shouldDirty: true });
    const presets = ROLE_PRESET_GROUPS[role];
    setValue(
      "construction.groups",
      presets.map((group, index) => ({
        id: newGroupId(),
        group_kind: group.group_kind as (typeof CONSTRUCTION_GROUP_KINDS)[number],
        label: group.label,
        default_sac: "",
        default_rate: "",
        sort_order: index,
      })),
      { shouldDirty: true },
    );
  }

  function applyGroupDefaults(groupId: string) {
    const group = groupFields.find((field) => field.id === groupId);
    if (!group) return;
    lines.forEach((line, lineIndex) => {
      if (detailLines[lineIndex]?.group_id !== groupId) return;
      if (!line.hsn_sac?.trim()) {
        setValue(`lines.${lineIndex}.hsn_sac`, group.default_sac ?? "", {
          shouldDirty: true,
        });
      }
      if (!line.unit_price?.trim()) {
        setValue(`lines.${lineIndex}.unit_price`, group.default_rate ?? "", {
          shouldDirty: true,
        });
      }
    });
  }

  function addExtraPreset(preset: (typeof SITE_EXTRAS_PRESETS)[number]) {
    const nextIndex = lines.length;
    onAddLine();
    setValue(`lines.${nextIndex}.unit_code`, preset.unit_code, {
      shouldDirty: true,
    });
    setValue(`lines.${nextIndex}.item_name`, preset.item_name, {
      shouldDirty: true,
    });
    setValue(`lines.${nextIndex}.quantity`, "1", { shouldDirty: true });
    setValue(`lines.${nextIndex}.unit_price`, preset.default_rate, {
      shouldDirty: true,
    });
    onPickItem(nextIndex);
  }

  const subtotals = useMemo(() => {
    const totals = new Map<string, bigint>();
    lines.forEach((line, index) => {
      const groupId = detailLines[index]?.group_id?.trim();
      if (!groupId) return;
      const current = totals.get(groupId) ?? 0n;
      // Stable draft subtotal from integer quantity-thousandths and rate paise.
      const qty = qtyToThousandths(line.quantity);
      const rate = moneyToPaise(line.unit_price);
      if (qty === null || rate === null) {
        totals.set(groupId, current);
      } else {
        totals.set(groupId, current + (BigInt(qty) * rate) / 1000n);
      }
    });
    return totals;
  }, [lines, detailLines]);

  const regeneratedNextRa = contextQuery.data?.next_ra_no ?? 1;
  const thisBill = previewGrandTotal ?? "0.00";

  return (
    <section
      aria-label="Construction work billing"
      className="diagnostic space-y-4 border-t border-border pt-4"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="m-0 text-base font-semibold">Construction work billing</h3>
        <div className="flex flex-wrap items-end gap-3">
          <div>
            <label
              htmlFor="construction_role_preset"
              className="block text-sm font-medium"
            >
              Role preset
            </label>
            <select
              id="construction_role_preset"
              className="mt-1 min-h-11 rounded-md border border-input bg-background px-3 py-2"
              onChange={(event) => {
                const role = event.target.value as ConstructionRolePreset;
                if (role) applyRolePreset(role);
              }}
              defaultValue=""
            >
              <option value="">Choose a preset…</option>
              {CONSTRUCTION_ROLE_PRESETS.map((preset) => (
                <option key={preset.id} value={preset.id}>
                  {preset.label}
                </option>
              ))}
            </select>
          </div>
        </div>
      </div>

      <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
        <div>
          <label htmlFor="construction_project" className="block text-sm font-medium">
            Project *
          </label>
          <select
            id="construction_project"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.project_id")}
            onChange={(event) => {
              setValue("construction.work_order_id", "", {
                shouldDirty: true,
              });
              register("construction.project_id").onChange(event);
            }}
          >
            <option value="">Select project…</option>
            {(Array.isArray(projectsQuery.data) ? projectsQuery.data : []).map((project) => (
              <option key={project.id} value={project.id}>
                {project.name}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="mt-1 text-xs text-primary underline"
            onClick={() => setShowProjectForm((open) => !open)}
          >
            {showProjectForm ? "Hide new project" : "Add project"}
          </button>
        </div>

        <div>
          <label htmlFor="construction_work_order" className="block text-sm font-medium">
            Work order *
          </label>
          <select
            id="construction_work_order"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.work_order_id")}
            onChange={(event) => {
              register("construction.work_order_id").onChange(event);
            }}
          >
            <option value="">Select work order…</option>
            {(Array.isArray(workOrdersQuery.data) ? workOrdersQuery.data : []).map((order) => (
              <option key={order.id} value={order.id}>
                {order.wo_no} — {formatINR(order.contract_value)}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="mt-1 text-xs text-primary underline"
            onClick={() => setShowWoForm((open) => !open)}
            disabled={!selectedProject}
          >
            {showWoForm ? "Hide new work order" : "Add work order"}
          </button>
        </div>

        <div>
          <label htmlFor="construction_bill_type" className="block text-sm font-medium">
            Bill type *
          </label>
          <select
            id="construction_bill_type"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.bill_type")}
          >
            <option value="running">Running (RA)</option>
            <option value="final">Final</option>
            <option value="advance">Advance</option>
            <option value="material_supply">Material supply</option>
            <option value="variation">Extra work / variation</option>
          </select>
        </div>

        <div>
          <label htmlFor="construction_ra" className="block text-sm font-medium">
            RA bill no
          </label>
          <input
            id="construction_ra"
            type="text"
            readOnly
            value={
              contextQuery.data?.next_ra_no
                ? `RA Bill No. ${contextQuery.data.next_ra_no} (auto on issue)`
                : "Auto on issue"
            }
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-muted px-3 py-2"
          />
        </div>

        <div className="min-w-0 sm:col-span-2">
          <DateRangePicker
            label="Bill period"
            from={watchedConstruction?.bill_period_from ?? ""}
            to={watchedConstruction?.bill_period_to ?? ""}
            onChange={(from, to) => {
              setValue("construction.bill_period_from", from, { shouldDirty: true });
              setValue("construction.bill_period_to", to, { shouldDirty: true, shouldValidate: true });
            }}
            className="w-full"
          />
        </div>
        <div>
          <label htmlFor="construction_role" className="block text-sm font-medium">
            Role
          </label>
          <select
            id="construction_role"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.role_preset")}
          >
            <option value="">Not set</option>
            {CONSTRUCTION_ROLE_PRESETS.map((preset) => (
              <option key={preset.id} value={preset.id}>
                {preset.label}
              </option>
            ))}
          </select>
        </div>
      </div>

      {showProjectForm && (
        <div className="grid gap-2 rounded border border-border p-3 sm:grid-cols-3">
          <div>
            <label htmlFor="new_project_name" className="block text-sm font-medium">
              Project name
            </label>
            <input
              id="new_project_name"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={projectDraft.name}
              onChange={(event) =>
                setProjectDraft((draft) => ({ ...draft, name: event.target.value }))
              }
            />
          </div>
          <div>
            <label htmlFor="new_project_site" className="block text-sm font-medium">
              Site address
            </label>
            <input
              id="new_project_site"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={projectDraft.site_address}
              onChange={(event) =>
                setProjectDraft((draft) => ({
                  ...draft,
                  site_address: event.target.value,
                }))
              }
            />
          </div>
          <div className="flex items-end">
            <Button
              type="button"
              onClick={() => {
                if (!projectDraft.name.trim() || !partyId) return;
                void createProject
                  .mutateAsync({
                    name: projectDraft.name.trim(),
                    party_id: partyId,
                    site_address: projectDraft.site_address.trim() || null,
                    default_sac: null,
                    is_active: true,
                  })
                  .then((project) => {
                    setValue("construction.project_id", project.id, {
                      shouldDirty: true,
                    });
                    setProjectDraft({ name: "", site_address: "" });
                    setShowProjectForm(false);
                  });
              }}
              disabled={createProject.isPending}
            >
              Save project
            </Button>
          </div>
        </div>
      )}

      {showWoForm && selectedProject && (
        <div className="grid gap-2 rounded border border-border p-3 sm:grid-cols-4">
          <div>
            <label htmlFor="new_wo_no" className="block text-sm font-medium">
              Work order no
            </label>
            <input
              id="new_wo_no"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={woDraft.wo_no}
              onChange={(event) =>
                setWoDraft((draft) => ({ ...draft, wo_no: event.target.value }))
              }
            />
          </div>
          <div>
            <label htmlFor="new_wo_date" className="block text-sm font-medium">
              WO date
            </label>
            <DatePickerInput
              id="new_wo_date"
              className="mt-1 min-h-11 w-full"
              value={woDraft.wo_date}
              onValueChange={(date) =>
                setWoDraft((draft) => ({ ...draft, wo_date: date }))
              }
            />
          </div>
          <div>
            <label htmlFor="new_wo_value" className="block text-sm font-medium">
              Contract value
            </label>
            <input
              id="new_wo_value"
              inputMode="decimal"
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
              value={woDraft.contract_value}
              onChange={(event) =>
                setWoDraft((draft) => ({
                  ...draft,
                  contract_value: event.target.value,
                }))
              }
            />
          </div>
          <div className="flex items-end">
            <Button
              type="button"
              onClick={() => {
                if (!woDraft.wo_no.trim() || !woDraft.wo_date) return;
                void createWorkOrder
                  .mutateAsync({
                    project_id: selectedProject,
                    wo_no: woDraft.wo_no.trim(),
                    wo_date: woDraft.wo_date,
                    contract_value: woDraft.contract_value.trim() || "0.00",
                    approved_variations: "0.00",
                    notes: null,
                  })
                  .then((order) => {
                    setValue("construction.work_order_id", order.id, {
                      shouldDirty: true,
                    });
                    setWoDraft({ wo_no: "", wo_date: "", contract_value: "" });
                    setShowWoForm(false);
                  });
              }}
              disabled={createWorkOrder.isPending}
            >
              Save work order
            </Button>
          </div>
        </div>
      )}

      <div aria-live="polite" className="grid gap-3 rounded border border-border p-3 sm:grid-cols-4">
        <div>
          <p className="text-xs text-muted-foreground">Contract value</p>
          <p className="m-0 font-semibold">
            {formatINR(contextQuery.data?.contract_value ?? "0.00")}
          </p>
        </div>
        <div>
          <p className="text-xs text-muted-foreground">Billed to date</p>
          <p className="m-0 font-semibold">
            {formatINR(contextQuery.data?.billed_to_date ?? "0.00")}
          </p>
        </div>
        <div>
          <p className="text-xs text-muted-foreground">This bill</p>
          <p className="m-0 font-semibold">{formatINR(thisBill)}</p>
        </div>
        <div>
          <p className="text-xs text-muted-foreground">Balance to bill</p>
          <p className="m-0 font-semibold">
            {formatINR(contextQuery.data?.balance_to_bill ?? "0.00")}
          </p>
        </div>
      </div>

      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h4 className="m-0 text-sm font-semibold">Groups and quantities</h4>
          <Button
            type="button"
            variant="outline"
            onClick={() =>
              appendGroup({
                id: newGroupId(),
                group_kind: "custom",
                label: "Custom group",
                default_sac: "",
                default_rate: "",
                sort_order: groupFields.length,
              })
            }
          >
            Add group
          </Button>
        </div>
        {groupFields.length === 0 && (
          <p className="m-0 text-sm text-muted-foreground">
            Choose a role preset or add a group to start.
          </p>
        )}
        {groupFields.map((group, index) => (
          <div
            key={group.id}
            className="grid gap-2 rounded border border-border p-2 sm:grid-cols-6"
          >
            <div className="sm:col-span-2">
              <label
                htmlFor={`group_label_${group.id}`}
                className="block text-xs font-medium"
              >
                Group label
              </label>
              <input
                id={`group_label_${group.id}`}
                className="mt-1 min-h-9 w-full rounded border border-input bg-background px-2 py-1"
                {...register(`construction.groups.${index}.label`)}
              />
            </div>
            <div>
              <label
                htmlFor={`group_kind_${group.id}`}
                className="block text-xs font-medium"
              >
                Kind
              </label>
              <select
                id={`group_kind_${group.id}`}
                className="mt-1 min-h-9 w-full rounded border border-input bg-background px-2 py-1"
                {...register(`construction.groups.${index}.group_kind`)}
              >
                {CONSTRUCTION_GROUP_KINDS.map((kind) => (
                  <option key={kind} value={kind}>
                    {kind}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label
                htmlFor={`group_sac_${group.id}`}
                className="block text-xs font-medium"
              >
                Default SAC
              </label>
              <div className="mt-1">
                <HsnSearchInput
                  id={`group_sac_${group.id}`}
                  code={watchedConstruction?.groups?.[index]?.default_sac ?? ""}
                  itemType="services"
                  onTextChange={(text) =>
                    setValue(`construction.groups.${index}.default_sac`, text, {
                      shouldDirty: true,
                    })
                  }
                  onSelect={({ code }) =>
                    setValue(`construction.groups.${index}.default_sac`, code, {
                      shouldDirty: true,
                    })
                  }
                />
              </div>
            </div>
            <div>
              <label
                htmlFor={`group_rate_${group.id}`}
                className="block text-xs font-medium"
              >
                Default rate
              </label>
              <input
                id={`group_rate_${group.id}`}
                inputMode="decimal"
                className="mt-1 min-h-9 w-full rounded border border-input bg-background px-2 py-1"
                {...register(`construction.groups.${index}.default_rate`)}
              />
            </div>
            <div className="flex items-end gap-1">
              <span className="text-xs">
                Subtotal {formatINR(moneyFromPaise(subtotals.get(group.id) ?? 0n))}
              </span>
              <Button
                type="button"
                variant="ghost"
                onClick={() => applyGroupDefaults(group.id)}
                title="Apply this group's SAC and rate to its lines when empty"
              >
                Apply
              </Button>
              <Button
                type="button"
                variant="ghost"
                onClick={() => removeGroup(index)}
                aria-label={`Remove group ${group.label}`}
              >
                ×
              </Button>
            </div>
          </div>
        ))}
      </div>

      <div className="overflow-x-auto">
        <table data-slot="table" className="w-full border-collapse text-xs">
          <thead>
            <tr className="border-b border-border text-left">
              <th className="p-1">#</th>
              <th className="p-1">Item</th>
              <th className="p-1">Group</th>
              <th className="p-1">BOQ</th>
              <th className="p-1">Contract</th>
              <th className="p-1">Previous</th>
              <th className="p-1">This bill</th>
              <th className="p-1">Cumulative</th>
              <th className="p-1">%</th>
              <th className="p-1">Variation</th>
            </tr>
          </thead>
          <tbody>
            {lines.map((line, index) => {
              const detail = detailLines[index];
              const previous = detail?.previous_qty ?? "0";
              const thisBillQty = detail?.this_bill_qty || line.quantity;
              const cumulative = cumulativeQty(previous, thisBillQty);
              const hasQuantityError = Boolean(
                constructionLineErrors?.[index] &&
                  "this_bill_qty" in
                    (constructionLineErrors[index] as Record<string, unknown>),
              );
              return (
                <tr key={index} className="border-b border-border/60">
                  <td className="p-1">{index + 1}</td>
                  <td className="p-1">
                    {line.item_name || <span className="text-muted-foreground">No item</span>}
                  </td>
                  <td className="p-1">
                    <select
                      aria-label={`Group for line ${index + 1}`}
                      className="min-h-9 rounded border border-input bg-background px-1 py-1"
                      {...register(`construction.lines.${index}.group_id`)}
                    >
                      <option value="">Ungrouped</option>
                      {groupFields.map((group) => (
                        <option key={group.id} value={group.id}>
                          {group.label}
                        </option>
                      ))}
                    </select>
                  </td>
                  <td className="p-1">
                    <input
                      aria-label={`BOQ item number for line ${index + 1}`}
                      className="min-h-9 w-20 rounded border border-input bg-background px-1"
                      {...register(`construction.lines.${index}.boq_item_no`)}
                    />
                  </td>
                  <td className="p-1">
                    <input
                      aria-label={`Contract quantity for line ${index + 1}`}
                      inputMode="decimal"
                      className="min-h-9 w-20 rounded border border-input bg-background px-1"
                      {...register(`construction.lines.${index}.contract_qty`)}
                    />
                  </td>
                  <td className="p-1">
                    <input
                      readOnly
                      aria-label={`Previous quantity for line ${index + 1}`}
                      className="min-h-9 w-20 rounded border border-input bg-muted px-1"
                      value={thousandthsToQty(
                        cumulativeQty(previous, "0") ?? 0,
                      )}
                      {...register(`construction.lines.${index}.previous_qty`)}
                    />
                  </td>
                  <td className="p-1">
                    <input
                      aria-label={`This bill quantity for line ${index + 1}`}
                      inputMode="decimal"
                      aria-invalid={hasQuantityError || undefined}
                      className="min-h-9 w-20 rounded border border-input bg-background px-1"
                      placeholder={line.quantity || "0"}
                      {...register(`construction.lines.${index}.this_bill_qty`)}
                    />
                  </td>
                  <td className="p-1">
                    <input
                      readOnly
                      aria-label={`Cumulative quantity for line ${index + 1}`}
                      className="min-h-9 w-20 rounded border border-input bg-muted px-1"
                      value={cumulative === null ? "" : thousandthsToQty(cumulative)}
                      {...register(`construction.lines.${index}.cumulative_qty`)}
                    />
                  </td>
                  <td className="p-1">
                    {percentComplete(previous, thisBillQty, detail?.contract_qty)}%
                  </td>
                  <td className="p-1">
                    <input
                      type="checkbox"
                      aria-label={`Flag line ${index + 1} as a variation`}
                      {...register(`construction.lines.${index}.is_variation`)}
                    />
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {constructionLineErrors && (
          <div role="alert" aria-live="assertive" className="mt-2 text-sm text-destructive">
            {constructionLineErrors.map((error, index) => {
              const message = error?.this_bill_qty?.message;
              return message ? <p key={index}>{message}</p> : null;
            })}
          </div>
        )}
      </div>

      <div className="space-y-2">
        <h4 className="m-0 text-sm font-semibold">Site extras quick-add</h4>
        <div className="flex flex-wrap gap-2">
          {SITE_EXTRAS_PRESETS.map((preset) => (
            <Button
              key={preset.item_name}
              type="button"
              variant="outline"
              onClick={() => addExtraPreset(preset)}
            >
              {preset.item_name}
            </Button>
          ))}
        </div>
      </div>

      <div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <div>
          <label htmlFor="retention_percent" className="block text-sm font-medium">
            Retention %
          </label>
          <input
            id="retention_percent"
            inputMode="decimal"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.retention_percent")}
          />
        </div>
        <div>
          <label htmlFor="advance_recovery" className="block text-sm font-medium">
            Advance recovery
          </label>
          <input
            id="advance_recovery"
            inputMode="decimal"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.advance_recovery_amount")}
          />
        </div>
        <div>
          <label htmlFor="other_deduction" className="block text-sm font-medium">
            Other deduction
          </label>
          <input
            id="other_deduction"
            inputMode="decimal"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.other_deduction_amount")}
          />
        </div>
        <div>
          <label htmlFor="other_deduction_label" className="block text-sm font-medium">
            Other deduction label
          </label>
          <input
            id="other_deduction_label"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.other_deduction_label")}
          />
        </div>
        <div>
          <label htmlFor="labour_cess" className="block text-sm font-medium">
            Labour cess % (domain/verify)
          </label>
          <input
            id="labour_cess"
            inputMode="decimal"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.labour_cess_percent")}
          />
        </div>
        <div>
          <label htmlFor="tds_info" className="block text-sm font-medium">
            TDS (information only)
          </label>
          <input
            id="tds_info"
            inputMode="decimal"
            className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2"
            {...register("construction.tds_info_amount")}
          />
        </div>
        <div className="rounded border border-border bg-muted p-3 sm:col-span-2">
          <p className="m-0 text-xs text-muted-foreground">
            Deductions (GST stays on gross)
          </p>
          <p className="m-0 text-sm">
            Retention {formatINR(deductionsQuery.data?.retention_amount ?? "0.00")} ·
            Advance {formatINR(deductionsQuery.data?.advance_recovery_amount ?? "0.00")} ·
            Other {formatINR(deductionsQuery.data?.other_deduction_amount ?? "0.00")} ·
            Cess {formatINR(deductionsQuery.data?.labour_cess_amount ?? "0.00")}
          </p>
          <p className="m-0 text-sm font-semibold">
            Net payable {formatINR(deductionsQuery.data?.net_payable ?? "0.00")}
          </p>
          <p className="m-0 text-xs text-muted-foreground">
            {deductionsQuery.data?.net_payable_in_words ?? ""}
          </p>
          <p className="m-0 text-xs text-muted-foreground">
            TDS shown for information:{" "}
            {formatINR(deductionsQuery.data?.tds_info_amount ?? "0.00")}
          </p>
        </div>
      </div>

      {regeneratedNextRa > 1 && (
        <p className="m-0 text-xs text-muted-foreground">
          {contextQuery.data?.issued_bills.length ?? 0} issued bill(s) on this work
          order.
        </p>
      )}
    </section>
  );
}

