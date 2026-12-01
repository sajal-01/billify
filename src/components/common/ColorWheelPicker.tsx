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

export function pickReadableTextColor(bgHex: string): "#FFFFFF" | "#0F172A" {
  const lum = relativeLuminance(bgHex);
  const contrastWhite = 1.05 / (lum + 0.05);
  const contrastDark = (lum + 0.05) / 0.05;
  return contrastWhite >= contrastDark ? "#FFFFFF" : "#0F172A";
}

interface ColorWheelPickerProps {
  value: string;
  onChange: (hex: string) => void;
  disabled?: boolean;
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
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const draggingRef = useRef(false);
  const hexInputId = useId();
  const nativeInputId = useId();
  const valueRangeId = useId();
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
        const [pr, pg, pb] = hsvToRgb(angle < 0 ? angle + 360 : angle, s, vNorm);
        data[idx] = pr;
        data[idx + 1] = pg;
        data[idx + 2] = pb;
        data[idx + 3] = 255;
      }
    }
    ctx.putImageData(imageData, 0, 0);
  }, [brightnessPct, radius, wheelSize]);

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
      const nextHex = rgbToHex(nr, ng, nb);
      setEditingHex(null);
      onChange(nextHex);
    },
    [brightnessPct, disabled, onChange, radius, setEditingHex, wheelSize],
  );

  const markerAngle = (hue * Math.PI) / 180;
  const markerDist = sat * (radius - 4);
  const markerX = radius + Math.cos(markerAngle) * markerDist;
  const markerY = radius + Math.sin(markerAngle) * markerDist;
  const textOnAccent = pickReadableTextColor(safeHex);
  const isHexInvalid = !/^#[0-9A-F]{6}$/.test(hexDraft.trim().toUpperCase());

  return (
    <div className="flex flex-wrap items-start gap-5">
      <div
        className="relative shrink-0 select-none"
        style={{ width: wheelSize, height: wheelSize }}
      >
        <canvas
          ref={canvasRef}
          width={wheelSize}
          height={wheelSize}
          aria-label="Invoice accent color wheel"
          role="application"
          className={`rounded-full border border-border shadow-sm ${
            disabled ? "cursor-not-allowed opacity-60" : "cursor-crosshair"
          }`}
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
        />
        <span
          aria-hidden="true"
          className="pointer-events-none absolute h-3.5 w-3.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow ring-1 ring-slate-900/60"
          style={{
            left: `${markerX}px`,
            top: `${markerY}px`,
            backgroundColor: safeHex,
          }}
        />
      </div>

      <div className="min-w-[220px] flex-1 space-y-3">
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
                  const next = normalizeHexColor(e.target.value, safeHex);
                  setEditingHex(null);
                  onChange(next);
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

          <div className="min-w-[120px] flex-1">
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
                  onChange(raw.trim());
                }
              }}
              className="mt-1 min-h-11 w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-sm uppercase"
            />
          </div>
        </div>

        <div>
          <label
            htmlFor={valueRangeId}
            className="flex justify-between text-xs font-medium text-muted-foreground"
          >
            <span>Wheel brightness</span>
            <span>{brightnessPct}%</span>
          </label>
          <input
            id={valueRangeId}
            type="range"
            min={20}
            max={100}
            value={brightnessPct}
            disabled={disabled}
            onChange={(e) => {
              const v = Number(e.target.value) / 100;
              const [nr, ng, nb] = hsvToRgb(hue, sat, v);
              const nextHex = rgbToHex(nr, ng, nb);
              setEditingHex(null);
              onChange(nextHex);
            }}
            className="mt-1 w-full"
            style={{ accentColor: safeHex }}
          />
        </div>

        <div>
          <div className="mb-1.5 text-xs font-medium text-muted-foreground">
            Template preset colors
          </div>
          <div className="flex flex-wrap gap-2">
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
                  onClick={() => {
                    setEditingHex(null);
                    onChange(preset.hex);
                  }}
                  className={`flex min-h-9 items-center gap-1.5 rounded-md border px-2 py-1 text-xs ${
                    active
                      ? "border-foreground font-semibold ring-2 ring-ring"
                      : "border-border hover:border-foreground/50"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className="h-4 w-4 rounded-full border border-black/15"
                    style={{ backgroundColor: preset.hex }}
                  />
                  <span>{preset.label}</span>
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
