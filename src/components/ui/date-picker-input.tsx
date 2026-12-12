// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { Popover } from "@base-ui/react/popover";
import {
  addDays,
  addMonths,
  endOfMonth,
  endOfWeek,
  format,
  isSameMonth,
  isValid,
  parseISO,
  startOfDay,
  startOfMonth,
  startOfWeek,
} from "date-fns";
import { CalendarIcon, ChevronLeftIcon, ChevronRightIcon } from "lucide-react";
import { useId, useLayoutEffect, useRef, useState } from "react";
import type { ComponentPropsWithRef, KeyboardEvent } from "react";
import { Controller } from "react-hook-form";
import type { Control, FieldPath, FieldValues } from "react-hook-form";
import { cn } from "@/lib/utils";

interface DatePickerInputProps extends Pick<
  ComponentPropsWithRef<"button">,
  | "id"
  | "className"
  | "disabled"
  | "name"
  | "ref"
  | "aria-label"
  | "aria-labelledby"
  | "aria-describedby"
  | "aria-invalid"
> {
  value: string;
  onValueChange: (value: string) => void;
  onBlur?: () => void;
  min?: string;
  max?: string;
  clearable?: boolean;
}

const weekdays = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
];
const dayClass =
  "inline-flex size-9 items-center justify-center rounded-md hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none aria-disabled:cursor-not-allowed aria-disabled:opacity-40 aria-disabled:hover:bg-transparent";
const dateValue = (date: Date) => format(date, "yyyy-MM-dd");

function parseDate(value: string | undefined) {
  if (!value || !/^\d{4}-\d{2}-\d{2}$/.test(value) || value.startsWith("0000-"))
    return null;
  const date = parseISO(value);
  return isValid(date) ? date : null;
}

export function DatePickerInput({
  value,
  onValueChange,
  onBlur,
  min,
  max,
  clearable = true,
  id,
  className,
  disabled,
  name,
  ref,
  "aria-describedby": describedBy,
  ...aria
}: DatePickerInputProps) {
  const [open, setOpen] = useState(false);
  const [activeDate, setActiveDate] = useState(() => startOfDay(new Date()));
  const activeDayRef = useRef<HTMLButtonElement>(null);
  const moveFocus = useRef(false);
  const descriptionId = useId();
  const monthId = useId();
  const selected = parseDate(value);
  const today = startOfDay(new Date());
  const activeValue = dateValue(activeDate);
  const todayValue = dateValue(today);
  const minDate = parseDate(min) ?? parseISO("0001-01-01");
  const maxDate = parseDate(max) ?? parseISO("9999-12-31");
  const month = startOfMonth(activeDate);
  const gridStart = startOfWeek(month);
  const gridEnd = endOfWeek(endOfMonth(month));
  const weeks: Date[][] = [];
  for (let week = gridStart; week <= gridEnd; week = addDays(week, 7)) {
    weeks.push(weekdays.map((_, index) => addDays(week, index)));
  }

  useLayoutEffect(() => {
    if (moveFocus.current) {
      moveFocus.current = false;
      activeDayRef.current?.focus();
    }
  }, [activeDate]);

  function moveTo(date: Date, focusDay = false) {
    const target = date < minDate ? minDate : date > maxDate ? maxDate : date;
    moveFocus.current = focusDay;
    setActiveDate(target);
  }

  function onDayKey(event: KeyboardEvent<HTMLButtonElement>, day: Date) {
    let target: Date;
    switch (event.key) {
      case "ArrowLeft":
        target = addDays(day, -1);
        break;
      case "ArrowRight":
        target = addDays(day, 1);
        break;
      case "ArrowUp":
        target = addDays(day, -7);
        break;
      case "ArrowDown":
        target = addDays(day, 7);
        break;
      case "Home":
        target = startOfWeek(day);
        break;
      case "End":
        target = endOfWeek(day);
        break;
      case "PageUp":
        target = addMonths(day, event.shiftKey ? -12 : -1);
        break;
      case "PageDown":
        target = addMonths(day, event.shiftKey ? 12 : 1);
        break;
      default:
        return;
    }
    event.preventDefault();
    moveTo(target, true);
  }

  function commit(next: string) {
    onValueChange(next);
    onBlur?.();
    setOpen(false);
  }

  const display = selected ? format(selected, "dd/MM/yyyy") : "Pick a date";

  return (
    <Popover.Root
      open={open}
      onOpenChange={(next) => {
        if (next) moveTo(selected ?? today);
        else onBlur?.();
        setOpen(next);
      }}
    >
      <Popover.Trigger
        {...aria}
        ref={ref}
        id={id}
        type="button"
        disabled={disabled}
        aria-describedby={
          describedBy ? `${describedBy} ${descriptionId}` : descriptionId
        }
        onBlur={(event) => {
          if (event.currentTarget.getAttribute("aria-expanded") !== "true")
            onBlur?.();
        }}
        className={cn(
          "inline-flex min-h-11 min-w-36 items-center justify-between gap-2 rounded-md border border-input bg-background px-3 py-2 text-left text-sm font-normal whitespace-nowrap hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none disabled:opacity-50 aria-invalid:border-destructive",
          !selected && "text-muted-foreground",
          className,
        )}
      >
        <span>{display}</span>
        <CalendarIcon
          aria-hidden="true"
          className="size-4 shrink-0 text-muted-foreground"
        />
      </Popover.Trigger>
      <span id={descriptionId} hidden>
        {display}
      </span>
      {name && (
        <input type="hidden" name={name} value={value} disabled={disabled} />
      )}
      <Popover.Portal>
        <Popover.Positioner
          align="start"
          sideOffset={4}
          collisionPadding={8}
          className="z-50"
        >
          <Popover.Popup
            initialFocus={activeDayRef}
            className="max-h-(--available-height) overflow-auto rounded-lg border bg-popover p-2 text-sm text-popover-foreground shadow-md outline-none"
          >
            <Popover.Title className="sr-only">Choose date</Popover.Title>
            <div className="flex items-center justify-between gap-1">
              {([-1, 1] as const).map((direction) => {
                const target = addMonths(activeDate, direction);
                const unavailable =
                  endOfMonth(target) < minDate ||
                  startOfMonth(target) > maxDate;
                const Icon = direction < 0 ? ChevronLeftIcon : ChevronRightIcon;
                return (
                  <button
                    key={direction}
                    type="button"
                    aria-label={direction < 0 ? "Previous month" : "Next month"}
                    aria-disabled={unavailable}
                    className={cn(dayClass, direction === 1 && "order-last")}
                    onClick={() => {
                      if (!unavailable) moveTo(target);
                    }}
                  >
                    <Icon aria-hidden="true" className="size-4" />
                  </button>
                );
              })}
              <div id={monthId} aria-live="polite" className="font-medium">
                {format(month, "LLLL yyyy")}
              </div>
            </div>
            <table
              role="grid"
              aria-labelledby={monthId}
              className="border-separate border-spacing-0 text-center"
            >
              <thead>
                <tr>
                  {weekdays.map((day) => (
                    <th
                      key={day}
                      scope="col"
                      aria-label={day}
                      className="py-1 text-xs font-normal text-muted-foreground"
                    >
                      {day.slice(0, 2)}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {weeks.map((week) => (
                  <tr key={week[0].getTime()}>
                    {week.map((day) => {
                      if (!isSameMonth(day, month))
                        return <td key={day.getTime()} />;
                      const iso = dateValue(day);
                      const active = iso === activeValue;
                      const unavailable = day < minDate || day > maxDate;
                      const isToday = iso === todayValue;
                      return (
                        <td key={iso} aria-selected={iso === value}>
                          <button
                            ref={active ? activeDayRef : undefined}
                            type="button"
                            tabIndex={active ? 0 : -1}
                            aria-label={format(day, "PPPP")}
                            aria-current={isToday ? "date" : undefined}
                            aria-disabled={unavailable}
                            className={cn(
                              dayClass,
                              iso === value
                                ? "bg-primary text-primary-foreground hover:bg-primary/90"
                                : isToday && "border border-primary bg-primary/70 text-primary-foreground hover:bg-primary/70",
                            )}
                            onKeyDown={(event) => onDayKey(event, day)}
                            onClick={() => {
                              if (!unavailable) commit(iso);
                            }}
                          >
                            {day.getDate()}
                          </button>
                        </td>
                      );
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
            {clearable && value && (
              <div className="mt-1 flex justify-end border-t pt-1">
                <button
                  type="button"
                  className="min-h-9 rounded-md px-2 hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring"
                  onClick={() => commit("")}
                >
                  Clear date
                </button>
              </div>
            )}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

export function FormDatePickerInput<T extends FieldValues>({
  control,
  name,
  disabled,
  ...props
}: Omit<
  DatePickerInputProps,
  "name" | "value" | "onValueChange" | "onBlur" | "ref"
> & {
  control: Control<T>;
  name: FieldPath<T>;
}) {
  return (
    <Controller
      control={control}
      name={name}
      disabled={disabled}
      render={({ field: { onChange, value, ...field }, fieldState }) => (
        <DatePickerInput
          aria-invalid={fieldState.invalid || undefined}
          {...props}
          {...field}
          value={value ?? ""}
          onValueChange={onChange}
        />
      )}
    />
  );
}
