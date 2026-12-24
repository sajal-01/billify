// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { format, isValid, parseISO } from "date-fns";
import { CalendarIcon } from "lucide-react";
import { useId, useState, useSyncExternalStore } from "react";
import type { DateRange } from "react-day-picker";
import { Button } from "@/components/ui/button";
import { Calendar } from "@/components/ui/calendar";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { cn } from "@/lib/utils";

const twoMonthsQuery = "(min-width: 42rem)";

function subscribeToWidth(onChange: () => void) {
  const media = window.matchMedia(twoMonthsQuery);
  media.addEventListener("change", onChange);
  return () => media.removeEventListener("change", onChange);
}

function readWideViewport() {
  return window.matchMedia(twoMonthsQuery).matches;
}

function parseDate(value: string) {
  const date = parseISO(value);
  return isValid(date) ? date : undefined;
}

function isoDate(date?: Date) {
  return date ? format(date, "yyyy-MM-dd") : "";
}

export function DateRangePicker({
  from,
  to,
  onChange,
  fromLabel = "Start date",
  toLabel = "End date",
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
  const [draft, setDraft] = useState<DateRange>();
  const [initialMonth, setInitialMonth] = useState<Date>();
  const descriptionId = useId();
  const wide = useSyncExternalStore(subscribeToWidth, readWideViewport);
  const start = parseDate(from);
  const end = parseDate(to);
  const rangeText =
    start || end
      ? `${start ? format(start, "MMM dd, yyyy") : fromLabel} – ${end ? format(end, "MMM dd, yyyy") : toLabel}`
      : label;

  function apply(range?: DateRange) {
    onChange(isoDate(range?.from), isoDate(range?.to));
    setOpen(false);
  }

  return (
    <Popover
      open={open}
      onOpenChange={(nextOpen) => {
        if (nextOpen) {
          setDraft(start || end ? { from: start, to: end } : undefined);
          setInitialMonth(start ?? end);
        }
        setOpen(nextOpen);
      }}
    >
      <PopoverTrigger
        aria-label={label}
        aria-describedby={start || end ? descriptionId : undefined}
        className={cn(
          "ui-field inline-flex max-w-full min-w-0 items-center justify-between gap-2 py-1.5 text-start font-normal",
          !(start || end) && "text-muted-foreground",
          className,
        )}
      >
        <span id={descriptionId} className="truncate tabular-nums">
          {rangeText}
        </span>
        <CalendarIcon aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
      </PopoverTrigger>
      <PopoverContent
        align="start"
        aria-label={label}
        className="max-h-(--available-height) w-auto max-w-[calc(100vw-1rem)] gap-0 overflow-auto p-0"
      >
        <Calendar
          mode="range"
          required
          resetOnSelect
          defaultMonth={initialMonth}
          numberOfMonths={wide ? 2 : 1}
          selected={draft}
          onSelect={setDraft}
          className="p-3 [--cell-size:var(--ui-calendar-cell)]"
          classNames={{ months: "relative flex gap-4" }}
        />
        <div className="flex flex-wrap items-center justify-between gap-x-2 border-t px-3 py-1">
          <Button
            type="button"
            variant="ghost"
            size="sm"
            onClick={() => apply()}
          >
            Clear
          </Button>
          <div className="flex items-center gap-1">
            {draft?.from && !draft.to && (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={() => apply({ from: undefined, to: draft.from })}
              >
                Use as end date
              </Button>
            )}
            <Button
              type="button"
              size="sm"
              disabled={!draft?.from && !draft?.to}
              onClick={() => apply(draft)}
            >
              Apply
            </Button>
          </div>
        </div>
      </PopoverContent>
    </Popover>
  );
}
