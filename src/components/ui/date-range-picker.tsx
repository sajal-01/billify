// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Popover } from "@base-ui/react/popover";
import { format, isValid, parseISO } from "date-fns";
import { CalendarDays } from "lucide-react";
import { useId, useState } from "react";
import { DatePickerInput } from "@/components/ui/date-picker-input";
import { cn } from "@/lib/utils";

function displayDate(value: string) {
  if (!value) return "Pick a date";
  const parsed = parseISO(value);
  return isValid(parsed) ? format(parsed, "dd/MM/yyyy") : "Pick a date";
}

export function DateRangePicker({
  from,
  to,
  onChange,
  fromLabel = "Date from",
  toLabel = "Date to",
  label = "Date range",
  className,
}: {
  from: string;
  to: string;
  onChange: (from: string, to: string) => void;
  fromLabel?: string;
  toLabel?: string;
  label?: string;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const fromId = useId();
  const toId = useId();
  const rangeText = from || to
    ? `${from ? displayDate(from) : "Start date"} – ${to ? displayDate(to) : "End date"}`
    : label;

  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        type="button"
        aria-label={label}
        className={cn(
          "inline-flex min-h-11 min-w-0 max-w-full items-center justify-start gap-2 rounded-md border border-input bg-background px-3 py-2 text-left text-sm hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
          className,
        )}
      >
        <CalendarDays aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
        <span className="truncate">{rangeText}</span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner align="start" sideOffset={4} collisionPadding={8} className="z-50">
          <Popover.Popup
            aria-label={label}
            className="max-h-(--available-height) max-w-[calc(100vw-1rem)] overflow-auto rounded-lg border bg-popover p-3 text-popover-foreground shadow-md outline-none"
          >
            <Popover.Title className="mb-3 text-sm font-semibold">{label}</Popover.Title>
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="min-w-0 space-y-1">
                <label htmlFor={fromId} className="text-xs font-medium">{fromLabel}</label>
                <DatePickerInput
                  id={fromId}
                  aria-label={fromLabel}
                  value={from}
                  onValueChange={(value) => onChange(value, to)}
                  max={to || undefined}
                  clearable={false}
                  className="w-full"
                />
              </div>
              <div className="min-w-0 space-y-1">
                <label htmlFor={toId} className="text-xs font-medium">{toLabel}</label>
                <DatePickerInput
                  id={toId}
                  aria-label={toLabel}
                  value={to}
                  onValueChange={(value) => onChange(from, value)}
                  min={from || undefined}
                  clearable={false}
                  className="w-full"
                />
              </div>
            </div>
            <div className="mt-3 flex items-center justify-between gap-3 border-t border-border pt-3">
              <button
                type="button"
                className="min-h-9 rounded-md px-3 text-sm text-muted-foreground hover:bg-accent hover:text-foreground"
                onClick={() => onChange("", "")}
              >
                Clear
              </button>
              <button
                type="button"
                className="min-h-9 rounded-md bg-primary px-4 text-sm font-medium text-primary-foreground hover:bg-primary/90"
                onClick={() => setOpen(false)}
              >
                Done
              </button>
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
