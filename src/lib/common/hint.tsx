/**
 * hint.tsx — "name + key binding" pill for React + Tauri (Windows / Android).
 *
 * Speed model
 *  - React renders the pill ONCE (static skeleton). Showing / hiding / moving it never
 *    goes through React: no state, no store, no virtual-DOM diff, no re-render.
 *  - Show  = 2 text-node writes + 1 transform write + 1 attribute write.
 *    Hide  = 1 attribute write (visibility toggle: paint only, no layout).
 *  - The pill's width is measured once per distinct label/keys and cached, so after the
 *    first time a hint is shown there is no forced layout at all.
 *  - Triggers are plain elements with data-* attributes: no wrappers, no per-element
 *    listeners. ~12 delegated listeners on `document` serve the whole app.
 *  - Nothing crosses the Tauri IPC bridge on hover (that would only add latency).
 *    Rust is used for one thing: reliable OS detection via tauri-plugin-os (sync, cached).
 */
import { useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { platform } from "@tauri-apps/plugin-os";

/* ───────────────────────────── platform (Tauri) ───────────────────────────── */

type OS = "windows" | "macos" | "linux" | "android" | "ios";

function detectOS(): OS {
  try {
    // Synchronous in Tauri v2: value is injected by the Rust plugin at startup.
    const p = platform();
    if (p === "windows" || p === "macos" || p === "android" || p === "ios") return p;
    return "linux";
  } catch {
    // Plain browser (vite dev outside Tauri) — fall back to UA sniffing.
    const ua = navigator.userAgent;
    if (/android/i.test(ua)) return "android";
    if (/iphone|ipad/i.test(ua)) return "ios";
    if (/mac/i.test(ua)) return "macos";
    return /win/i.test(ua) ? "windows" : "linux";
  }
}

const OS_NAME = detectOS();
const IS_APPLE = OS_NAME === "macos" || OS_NAME === "ios";

export function isModKey(event: Pick<KeyboardEvent, "ctrlKey" | "metaKey">) {
  return IS_APPLE ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
}

/* ───────────────────────────── key formatting ───────────────────────────── */

const KEY_LABELS: Record<string, string> = IS_APPLE
  ? {
      mod: "⌘", cmd: "⌘", meta: "⌘", ctrl: "⌃", control: "⌃", alt: "⌥", option: "⌥",
      shift: "⇧", enter: "↵", return: "↵", esc: "⎋", escape: "⎋", backspace: "⌫",
      delete: "⌦", tab: "⇥", space: "Space", up: "↑", down: "↓", left: "←", right: "→",
      plus: "+",
    }
  : {
      mod: "Ctrl", cmd: "Win", meta: "Win", ctrl: "Ctrl", control: "Ctrl", alt: "Alt",
      option: "Alt", shift: "Shift", enter: "Enter", return: "Enter", esc: "Esc",
      escape: "Esc", backspace: "Backspace", delete: "Del", tab: "Tab", space: "Space",
      up: "↑", down: "↓", left: "←", right: "→", plus: "+",
    };

const ARIA_KEYS: Record<string, string> = {
  mod: IS_APPLE ? "Meta" : "Control", ctrl: "Control", control: "Control", cmd: "Meta",
  meta: "Meta", alt: "Alt", option: "Alt", shift: "Shift", esc: "Escape",
  escape: "Escape", enter: "Enter", return: "Enter", space: " ", plus: "+",
  up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight",
};

const keyCache = new Map<string, string>();

/** "Mod+Shift+S" -> "Ctrl+Shift+S" (Windows/Android) or "⌘⇧S" (Apple). Cached. */
function formatKeys(raw: string): string {
  let out = keyCache.get(raw);
  if (out === undefined) {
    out = raw
      .split("+")
      .map((k) => k.trim())
      .filter(Boolean)
      .map((k) => KEY_LABELS[k.toLowerCase()] ?? (k.length === 1 ? k.toUpperCase() : k))
      .join(IS_APPLE ? "" : "+");
    keyCache.set(raw, out);
  }
  return out;
}

function toAriaShortcut(raw: string): string {
  return raw
    .split("+")
    .map((k) => k.trim())
    .map((k) => ARIA_KEYS[k.toLowerCase()] ?? (k.length === 1 ? k.toUpperCase() : k))
    .join("+");
}

/* ─────────────────────────────── public helper ───────────────────────────── */

/**
 * Spread onto any element:  <button {...hint("New chat", "Mod+N")} />
 * Key syntax: "+"-separated; Mod = Ctrl (Windows/Android) or ⌘ (Apple); "Plus" = the + key.
 * Omit `keys` for a name-only pill.
 */
export function hint(label: string, keys?: string) {
  return keys
    ? { "data-tip": label, "data-keys": keys, "aria-keyshortcuts": toAriaShortcut(keys) }
    : { "data-tip": label };
}

/* ───────────────────────────── imperative engine ─────────────────────────── */

const GAP = 6; //        px between element and pill (mouse / keyboard)
const TOUCH_GAP = 16; // larger on touch so the fingertip doesn't cover the pill
const EDGE = 8; //       min px from window edges
const LONG_PRESS_MS = 450;
const TOUCH_LINGER_MS = 1600;
const MOVE_SLOP = 10;
const WIDTH_CACHE_MAX = 256;

function attach(
  pill: HTMLElement,
  labelEl: HTMLElement,
  keysEl: HTMLElement,
  showKeysOnTouch: boolean,
) {
  const labelText = labelEl.appendChild(document.createTextNode(""));
  const keysText = keysEl.appendChild(document.createTextNode(""));
  let pillHeight: number | undefined;

  const widths = new Map<string, number>();
  let vw = window.innerWidth;
  let vh = window.innerHeight;

  let target: Element | null = null;
  let keysShown = true;

  let pressTimer = 0;
  let hideTimer = 0;
  let startX = 0;
  let startY = 0;
  let pressed = false;
  let swallowClickUntil = 0;

  const passive = { passive: true } as const;

  function findTip(n: EventTarget | null): Element | null {
    return n instanceof Element ? n.closest("[data-tip]") : null;
  }

  function hide() {
    if (!target) return;
    target = null;
    pill.removeAttribute("data-open");
  }

  function show(el: Element, touch: boolean) {
    if (el === target) return;
    const label = el.getAttribute("data-tip");
    if (!label) return;
    const raw = el.getAttribute("data-keys");
    const keys = raw && (!touch || showKeysOnTouch) ? formatKeys(raw) : "";

    // 1) read first (layout is clean here)
    const r = el.getBoundingClientRect();

    // 2) write content (skip writes that wouldn't change anything)
    if (labelText.nodeValue !== label) labelText.nodeValue = label;
    if (keysText.nodeValue !== keys) keysText.nodeValue = keys;
    const wantKeys = keys !== "";
    if (wantKeys !== keysShown) {
      keysShown = wantKeys;
      keysEl.hidden = !wantKeys;
      if (wantKeys) pill.removeAttribute("data-nokeys");
      else pill.setAttribute("data-nokeys", "");
    }

    // 3) width: cached after first sighting → no forced layout on repeat shows
    const cacheKey = wantKeys ? `${label}\u0001${keys}` : label;
    let w = widths.get(cacheKey);
    if (w === undefined) {
      w = pill.offsetWidth;
      if (widths.size >= WIDTH_CACHE_MAX) widths.clear();
      widths.set(cacheKey, w);
    }

    const pillH = (pillHeight ??= pill.offsetHeight);

    // 4) place: always below; flips above only if the window bottom would clip it
    const gap = touch ? TOUCH_GAP : GAP;
    let y = r.bottom + gap;
    if (y + pillH > vh - EDGE) {
      const up = r.top - gap - pillH;
      if (up >= EDGE) y = up;
    }
    const x = Math.max(EDGE, Math.min(r.left + (r.width - w) / 2, vw - w - EDGE));

    pill.style.transform = `translate3d(${Math.round(x)}px,${Math.round(y)}px,0)`;
    pill.setAttribute("data-open", "");
    target = el;
  }

  /* mouse / pen — instant in, instant out */
  function onOver(e: PointerEvent) {
    if (e.pointerType === "touch") return;
    const el = findTip(e.target);
    if (el) show(el, false);
  }

  function onOut(e: PointerEvent) {
    if (e.pointerType === "touch" || !target) return;
    const next = findTip(e.relatedTarget); // null when leaving the window
    if (next === target) return; // moving between children of the same element
    if (!next) hide(); // (if `next` is another hint element, onOver swaps to it)
  }

  /* touch long-press */
  function stopTracking() {
    window.clearTimeout(pressTimer);
    pressTimer = 0;
    document.removeEventListener("pointermove", onMove);
  }

  function onMove(e: PointerEvent) {
    if (Math.hypot(e.clientX - startX, e.clientY - startY) > MOVE_SLOP) stopTracking();
  }

  function onDown(e: PointerEvent) {
    window.clearTimeout(hideTimer);
    stopTracking();
    if (e.pointerType !== "touch") return hide(); // pressing dismisses the hover pill
    const el = findTip(e.target);
    if (!el) return hide();
    startX = e.clientX;
    startY = e.clientY;
    document.addEventListener("pointermove", onMove, passive);
    pressTimer = window.setTimeout(() => {
      pressTimer = 0;
      pressed = true;
      show(el, true);
    }, LONG_PRESS_MS);
  }

  function onUp(e: PointerEvent) {
    if (e.pointerType !== "touch") return;
    stopTracking();
    if (pressed) {
      pressed = false;
      swallowClickUntil = performance.now() + 500; // a long-press must not also "tap"
      hideTimer = window.setTimeout(hide, TOUCH_LINGER_MS);
    }
  }

  function onContextMenu(e: Event) {
    // Android WebView fires this on long-press; suppress it on hint elements
    if (pressed || (target && findTip(e.target))) e.preventDefault();
  }

  function onClickCapture(e: MouseEvent) {
    if (performance.now() < swallowClickUntil) {
      swallowClickUntil = 0;
      e.preventDefault();
      e.stopPropagation();
    }
  }

  /* keyboard */
  function onFocusIn(e: FocusEvent) {
    const el = findTip(e.target);
    if (el && (e.target as Element).matches(":focus-visible")) show(el, false);
  }
  function onFocusOut(e: FocusEvent) {
    if (target && findTip(e.target) === target) hide();
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") hide();
  }

  /* window changes invalidate geometry + cached widths */
  function onResize() {
    vw = window.innerWidth;
    vh = window.innerHeight;
    invalidateMeasurements();
  }
  function invalidateMeasurements() {
    widths.clear();
    pillHeight = undefined;
    hide();
  }

  const themeObserver = new MutationObserver(invalidateMeasurements);
  themeObserver.observe(document.documentElement, {
    attributes: true,
    attributeFilter: ["class", "style"],
  });

  document.addEventListener("pointerover", onOver, passive);
  document.addEventListener("pointerout", onOut, passive);
  document.addEventListener("pointerdown", onDown, passive);
  document.addEventListener("pointerup", onUp, passive);
  document.addEventListener("pointercancel", onUp, passive);
  document.addEventListener("contextmenu", onContextMenu);
  document.addEventListener("click", onClickCapture, true);
  document.addEventListener("focusin", onFocusIn);
  document.addEventListener("focusout", onFocusOut);
  document.addEventListener("keydown", onKey);
  window.addEventListener("scroll", hide, { capture: true, passive: true });
  window.addEventListener("resize", onResize, passive);
  window.addEventListener("blur", hide);
  document.fonts?.addEventListener("loadingdone", invalidateMeasurements);

  return () => {
    themeObserver.disconnect();
    stopTracking();
    window.clearTimeout(hideTimer);
    document.removeEventListener("pointerover", onOver);
    document.removeEventListener("pointerout", onOut);
    document.removeEventListener("pointerdown", onDown);
    document.removeEventListener("pointerup", onUp);
    document.removeEventListener("pointercancel", onUp);
    document.removeEventListener("contextmenu", onContextMenu);
    document.removeEventListener("click", onClickCapture, true);
    document.removeEventListener("focusin", onFocusIn);
    document.removeEventListener("focusout", onFocusOut);
    document.removeEventListener("keydown", onKey);
    window.removeEventListener("scroll", hide, true);
    window.removeEventListener("resize", onResize);
    window.removeEventListener("blur", hide);
    document.fonts?.removeEventListener("loadingdone", invalidateMeasurements);
    hide();
    labelText.remove();
    keysText.remove();
  };
}

/* ───────────────────────────────── the host ──────────────────────────────── */

export interface HintHostProps {
  /** Also show the key chip on touch long-press. Off by default (phones rarely have a keyboard). */
  showKeysOnTouch?: boolean;
}

/** Mount exactly once, near the app root. Renders once and never re-renders. */
export function HintHost({ showKeysOnTouch = false }: HintHostProps) {
  const pillRef = useRef<HTMLDivElement>(null);
  const labelRef = useRef<HTMLSpanElement>(null);
  const keysRef = useRef<HTMLSpanElement>(null);

  useEffect(
    () => attach(pillRef.current!, labelRef.current!, keysRef.current!, showKeysOnTouch),
    [showKeysOnTouch],
  );

  return createPortal(
    <div
      ref={pillRef}
      aria-hidden="true"
      className="pointer-events-none invisible fixed left-0 top-0 z-[9999] flex h-9 max-w-[calc(100vw-1rem)] select-none items-center gap-2.5 whitespace-nowrap rounded-lg border border-border bg-popover ps-3 pe-1.5 text-sm font-medium text-popover-foreground shadow-md will-change-transform data-open:visible data-nokeys:pe-3"
    >
      <span ref={labelRef} className="min-w-0 truncate" />
      <span
        ref={keysRef}
        className="h-6 shrink-0 rounded-sm bg-muted px-2 font-mono text-xs font-medium leading-6 text-muted-foreground"
      />
    </div>,
    document.body,
  );
}