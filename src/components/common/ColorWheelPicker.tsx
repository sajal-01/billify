// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback, useEffect, useId, useRef, useState } from "react";

export const PRESET_ACCENT_COLORS = [
  { label: "Royal Blue", hex: "#1D4ED8" },
  { label: "Sky Construction", hex: "#0284C7" },
  { label: "Challan Purple", hex: "#6D28D9" },
  { label: "Quotation Violet", hex: "#7C3AED" },
  { label: "Deep Indigo", hex: "#3B0764" },
  { label: "Graphite Dark", hex: "#1E293B" },
  { label: "Emerald", hex: "#0F766E" },
  { label: "Crimson", hex: "#BE123C" },
] as const;

export function normalizeHexColor(
  raw: string | null | undefined,
  fallback = "#1D4ED8",
): string {
  const t = (raw ?? "").trim().toUpperCase();
  return /^#[0-9A-F]{6}$/.test(t) ? t : fallback;
}

export function hexToRgb(hex: string): [number, number, number] {
  const clean = normalizeHexColor(hex).slice(1);
  return [
    Number.parseInt(clean.slice(0, 2), 16),
    Number.parseInt(clean.slice(2, 4), 16),
    Number.parseInt(clean.slice(4, 6), 16),
  ];
}

export function rgbToHex(r: number, g: number, b: number): string {
  const clamp = (n: number) =>
    Math.max(0, Math.min(255, Math.round(n)))
      .toString(16)
      .padStart(2, "0")
      .toUpperCase();
  return `#${clamp(r)}${clamp(g)}${clamp(b)}`;
}

export function hsvToRgb(
  h: number,
  s: number,
  v: number,
): [number, number, number] {
  const hue = ((h % 360) + 360) % 360;
  const c = v * s;
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1));
  const m = v - c;
  let r = 0;
  let g = 0;
  let b = 0;
  if (hue < 60) {
    r = c;
    g = x;
  } else if (hue < 120) {
    r = x;
    g = c;
  } else if (hue < 180) {
    g = c;
    b = x;
  } else if (hue < 240) {
    g = x;
    b = c;
  } else if (hue < 300) {
    r = x;
    b = c;
  } else {
    r = c;
    b = x;
  }
  return [
    Math.round((r + m) * 255),
    Math.round((g + m) * 255),
    Math.round((b + m) * 255),
  ];
}

export function rgbToHsv(
  r: number,
  g: number,
  b: number,
): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const delta = max - min;
  let h = 0;
  if (delta !== 0) {
    if (max === rn) h = 60 * (((gn - bn) / delta) % 6);
    else if (max === gn) h = 60 * ((bn - rn) / delta + 2);
    else h = 60 * ((rn - gn) / delta + 4);
  }
  if (h < 0) h += 360;
  const s = max === 0 ? 0 : delta / max;
  return [h, s, max];
}

function relativeLuminance(hex: string): number {
  const [r, g, b] = hexToRgb(hex).map((v) => {
    const s = v / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2.x contrast ratio between two `#RRGGBB` colours. */
export function contrastRatio(fgHex: string, bgHex: string): number {
  const a = relativeLuminance(fgHex);
  const b = relativeLuminance(bgHex);
  const lighter = Math.max(a, b);
  const darker = Math.min(a, b);
  return (lighter + 0.05) / (darker + 0.05);
}

/**
 * Picks white, the dark slate or pure black for text on an accent surface.
 * Guarantees WCAG AA (4.5:1) for every 24-bit background because white or black
 * always clears the threshold at the crossover point.
 */
export function pickReadableTextColor(
  bgHex: string,
): "#FFFFFF" | "#0F172A" | "#000000" {
  const white = contrastRatio("#FFFFFF", bgHex);
  const slate = contrastRatio("#0F172A", bgHex);
  if (white >= 4.5 && white >= slate) return "#FFFFFF";
  if (slate >= 4.5) return "#0F172A";
  const black = contrastRatio("#000000", bgHex);
  if (black >= 4.5) return "#000000";
  return white >= slate ? "#FFFFFF" : "#0F172A";
}

interface ColorWheelPickerProps {
  value: string;
  onChange: (hex: string) => void;
  disabled?: boolean;
  /** Fit the picker into a narrow Settings column without changing the default layout. */
  compact?: boolean;
}

export function ColorWheelPicker({
  value,
  onChange,
  disabled = false,
  compact = false,
}: ColorWheelPickerProps) {
  const safeHex = normalizeHexColor(value);
  const wheelSize = compact ? 136 : 168;
  const radius = wheelSize / 2;

  const [editingHex, setEditingHex] = useState<string | null>(null);
  const [hueSelection, setHueSelection] = useState<{
    hex: string;
    degrees: number;
  } | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const draggingRef = useRef(false);
  const hexInputId = useId();
  const nativeInputId = useId();
  const valueRangeId = useId();
  const presetLabelId = useId();
  const hexDraft = editingHex ?? safeHex;

  const [r, g, b] = hexToRgb(safeHex);
  const [hue, sat, brightness] = rgbToHsv(r, g, b);
  const brightnessPct = Math.max(20, Math.round(brightness * 100));

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const imageData = ctx.createImageData(wheelSize, wheelSize);
    const data = imageData.data;
    const vNorm = brightnessPct / 100;

    for (let y = 0; y < wheelSize; y++) {
      for (let x = 0; x < wheelSize; x++) {
        const dx = x - radius;
        const dy = y - radius;
        const dist = Math.sqrt(dx * dx + dy * dy);
        const idx = (y * wheelSize + x) * 4;
        if (dist > radius) {
          data[idx + 3] = 0;
          continue;
        }
        const angle = (Math.atan2(dy, dx) * 180) / Math.PI;
        const s = Math.min(1, dist / radius);
        const [pr, pg, pb] = hsvToRgb(
          angle < 0 ? angle + 360 : angle,
          s,
          vNorm,
        );
        data[idx] = pr;
        data[idx + 1] = pg;
        data[idx + 2] = pb;
        data[idx + 3] = 255;
      }
    }
    ctx.putImageData(imageData, 0, 0);
  }, [brightnessPct, radius, wheelSize]);

  const selectColor = useCallback(
    (hex: string) => {
      setEditingHex(null);
      setHueSelection(null);
      onChange(hex);
    },
    [onChange, setEditingHex, setHueSelection],
  );

  const pickAtPoint = useCallback(
    (clientX: number, clientY: number) => {
      if (disabled) return;
      const canvas = canvasRef.current;
      if (!canvas) return;
      const rect = canvas.getBoundingClientRect();
      const scaleX = wheelSize / Math.max(1, rect.width);
      const scaleY = wheelSize / Math.max(1, rect.height);
      const x = (clientX - rect.left) * scaleX - radius;
      const y = (clientY - rect.top) * scaleY - radius;
      const dist = Math.min(radius, Math.sqrt(x * x + y * y));
      const angle = (Math.atan2(y, x) * 180) / Math.PI;
      const nextHue = angle < 0 ? angle + 360 : angle;
      const nextSat = dist / radius;
      const [nr, ng, nb] = hsvToRgb(nextHue, nextSat, brightnessPct / 100);
      selectColor(rgbToHex(nr, ng, nb));
    },
    [brightnessPct, disabled, radius, selectColor, wheelSize],
  );

  const markerAngle = (hue * Math.PI) / 180;
  const markerDist = sat * (radius - 4);
  const markerX = radius + Math.cos(markerAngle) * markerDist;
  const markerY = radius + Math.sin(markerAngle) * markerDist;
  const textOnAccent = pickReadableTextColor(safeHex);
  const isHexInvalid = !/^#[0-9A-F]{6}$/.test(hexDraft.trim().toUpperCase());

  const wheel = (
    <div
      className={`relative shrink-0 select-none ${compact ? "mx-auto aspect-square w-full max-w-34" : ""}`}
      style={compact ? undefined : { width: wheelSize, height: wheelSize }}
    >
      <canvas
        ref={canvasRef}
        width={wheelSize}
        height={wheelSize}
        aria-label="Invoice accent color wheel"
        aria-disabled={disabled || undefined}
        role="application"
        className={`rounded-full border border-border shadow-sm ${
          disabled ? "cursor-not-allowed opacity-60" : "cursor-crosshair"
        } ${compact ? "block size-full touch-none" : ""}`}
        onPointerDown={(e) => {
          if (disabled) return;
          draggingRef.current = true;
          e.currentTarget.setPointerCapture?.(e.pointerId);
          pickAtPoint(e.clientX, e.clientY);
        }}
        onPointerMove={(e) => {
          if (draggingRef.current) {
            pickAtPoint(e.clientX, e.clientY);
          }
        }}
        onPointerUp={() => {
          draggingRef.current = false;
        }}
        onPointerCancel={() => {
          draggingRef.current = false;
        }}
        onLostPointerCapture={() => {
          draggingRef.current = false;
        }}
      />
      <span
        aria-hidden="true"
        className="pointer-events-none absolute h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow ring-1 ring-slate-900/60"
        style={{
          left: `${(markerX / wheelSize) * 100}%`,
          top: `${(markerY / wheelSize) * 100}%`,
          backgroundColor: safeHex,
        }}
      />
    </div>
  );

  const hexField = (
    <div className={compact ? "min-w-0" : "min-w-30 flex-1"}>
      <label
        htmlFor={hexInputId}
        className="block text-xs font-medium text-muted-foreground"
      >
        Hex color
      </label>
      <input
        id={hexInputId}
        type="text"
        value={hexDraft}
        disabled={disabled}
        maxLength={7}
        spellCheck={false}
        autoCapitalize="characters"
        aria-invalid={isHexInvalid ? true : undefined}
        onFocus={() => setEditingHex(safeHex)}
        onBlur={() => setEditingHex(null)}
        onChange={(e) => {
          const raw = e.target.value.toUpperCase();
          setEditingHex(raw);
          if (/^#[0-9A-F]{6}$/.test(raw.trim())) {
            setHueSelection(null);
            onChange(raw.trim());
          }
        }}
        className={`mt-1 w-full rounded-md border border-input bg-background font-mono text-sm uppercase ${compact ? "h-8 px-2" : "min-h-11 px-3 py-2"}`}
      />
    </div>
  );

  const brightnessField = (
    <div className={compact ? "min-w-0" : undefined}>
      <label
        htmlFor={valueRangeId}
        className="flex justify-between text-xs font-medium text-muted-foreground"
      >
        <span>{compact ? "Brightness" : "Wheel brightness"}</span>
        <span aria-hidden={compact || undefined}>{brightnessPct}%</span>
      </label>
      <input
        id={valueRangeId}
        type="range"
        min={20}
        max={100}
        value={brightnessPct}
        aria-label={compact ? "Wheel brightness" : undefined}
        aria-valuetext={compact ? `${brightnessPct}%` : undefined}
        disabled={disabled}
        onChange={(e) => {
          const v = Number(e.target.value) / 100;
          const [nr, ng, nb] = hsvToRgb(hue, sat, v);
          selectColor(rgbToHex(nr, ng, nb));
        }}
        className={`mt-1 w-full ${compact ? "block h-8" : ""}`}
        style={{ accentColor: safeHex }}
      />
    </div>
  );

  const presets = (
    <div
      role={compact ? "group" : undefined}
      aria-labelledby={compact ? presetLabelId : undefined}
    >
      <div
        id={presetLabelId}
        className={
          compact
            ? "sr-only"
            : "mb-1.5 text-xs font-medium text-muted-foreground"
        }
      >
        Template preset colors
      </div>
      <div className={`flex flex-wrap ${compact ? "gap-1" : "gap-2"}`}>
        {PRESET_ACCENT_COLORS.map((preset) => {
          const active = safeHex === preset.hex;
          return (
            <button
              key={preset.hex}
              type="button"
              disabled={disabled}
              title={`${preset.label} (${preset.hex})`}
              aria-label={`Select accent color ${preset.label}`}
              aria-pressed={active}
              onClick={() => selectColor(preset.hex)}
              className={`${compact ? "size-8 min-h-0 min-w-0 rounded-full border p-0 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring" : "flex min-h-9 items-center gap-1.5 rounded-md border px-2 py-1 text-xs"} ${
                active
                  ? "border-foreground font-semibold ring-2 ring-ring"
                  : "border-border hover:border-foreground/50"
              }`}
              style={compact ? { backgroundColor: preset.hex } : undefined}
            >
              {!compact && (
                <>
                  <span
                    aria-hidden="true"
                    className="h-4 w-4 rounded-full border border-black/15"
                    style={{ backgroundColor: preset.hex }}
                  />
                  <span>{preset.label}</span>
                </>
              )}
            </button>
          );
        })}
      </div>
    </div>
  );

  if (compact) {
    // Keep keyboard steps stable when nearby hues round to the same RGB color.
    const hueDegrees =
      hueSelection?.hex === safeHex
        ? hueSelection.degrees
        : Math.min(359, Math.round(hue));
    return (
      <div className="w-full max-w-72 min-w-0 space-y-2">
        {wheel}
        <div className="flex items-center gap-2">
          <input
            type="range"
            aria-label="Hue"
            aria-valuetext={`${hueDegrees}°`}
            min={0}
            max={359}
            value={hueDegrees}
            disabled={disabled}
            onChange={(e) => {
              const nextHue = Number(e.target.value);
              const [nr, ng, nb] = hsvToRgb(
                nextHue,
                sat || 1,
                brightness || brightnessPct / 100,
              );
              const hex = rgbToHex(nr, ng, nb);
              setHueSelection({ hex, degrees: nextHue });
              setEditingHex(null);
              onChange(hex);
            }}
            className="h-6 min-w-0 flex-1 cursor-pointer appearance-none rounded-full focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring disabled:cursor-not-allowed disabled:opacity-60 [&::-moz-range-thumb]:size-4 [&::-moz-range-thumb]:rounded-full [&::-moz-range-thumb]:border-2 [&::-moz-range-thumb]:border-white [&::-moz-range-thumb]:bg-slate-900 [&::-webkit-slider-thumb]:size-4 [&::-webkit-slider-thumb]:appearance-none [&::-webkit-slider-thumb]:rounded-full [&::-webkit-slider-thumb]:border-2 [&::-webkit-slider-thumb]:border-white [&::-webkit-slider-thumb]:bg-slate-900"
            style={{
              background:
                "linear-gradient(to right, #f00, #ff0, #0f0, #0ff, #00f, #f0f, #f00)",
            }}
          />
          <span
            role="img"
            aria-label={`Color preview: ${safeHex}`}
            className="size-8 shrink-0 rounded-md border border-border"
            style={{ backgroundColor: safeHex }}
          />
        </div>
        <div className="grid grid-cols-[5.5rem_minmax(0,1fr)] gap-2">
          {hexField}
          {brightnessField}
        </div>
        {presets}
      </div>
    );
  }

  return (
    <div className="flex flex-wrap items-start gap-5">
      {wheel}
      <div className="min-w-55 flex-1 space-y-3">
        <div className="flex flex-wrap items-center gap-3">
          <div>
            <label
              htmlFor={nativeInputId}
              className="block text-xs font-medium text-muted-foreground"
            >
              Color swatch
            </label>
            <div className="mt-1 flex items-center gap-2">
              <input
                id={nativeInputId}
                type="color"
                value={safeHex}
                disabled={disabled}
                onChange={(e) => {
                  selectColor(normalizeHexColor(e.target.value, safeHex));
                }}
                className="h-11 w-14 cursor-pointer rounded border border-input bg-background p-1"
              />
              <span
                className="inline-flex h-11 items-center rounded border px-3 text-xs font-semibold"
                style={{
                  backgroundColor: safeHex,
                  color: textOnAccent,
                  borderColor: safeHex,
                }}
              >
                Preview Header
              </span>
            </div>
          </div>
          {hexField}
        </div>
        {brightnessField}
        {presets}
      </div>
    </div>
  );
}
