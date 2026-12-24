import { useContext, useEffect, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useNavigate } from "react-router";
import {
  ArrowLeft,
  ArrowRight,
  PanelLeftClose,
  PanelLeftOpen,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { hint, HintHost } from "@/lib/common/hint";
import { AppChromeHeaderContext } from "./AppChromeHeaderContext";
import "./AppChromeHeader.css";

const menus = {
  File: ["New window", "Open…"],
  Edit: ["Undo", "Redo", "Cut", "Copy", "Paste"],
  View: ["Zoom in", "Zoom out", "Actual size"],
  Help: ["Support", "Help topics", "About Gintee"],
};

export function AppChromeHeader({
  sidebarOpen,
  onToggle,
  center,
  children,
}: {
  sidebarOpen?: boolean;
  onToggle?: () => void;
  center?: ReactNode;
  children?: ReactNode;
}) {
  const slot = useContext(AppChromeHeaderContext);
  const navigate = useNavigate();
  useEffect(() => {
    if (!onToggle) return;
    const toggle = onToggle;
    function onKey(e: KeyboardEvent) {
      if (
        e.defaultPrevented ||
        e.repeat ||
        e.isComposing ||
        e.shiftKey ||
        (e.target instanceof Element &&
          e.target.closest(
            'input, textarea, select, [contenteditable]:not([contenteditable="false"]), [role="dialog"], [role="menu"]',
          ))
      )
        return;
      if (
        !e.altKey &&
        (e.ctrlKey || e.metaKey) &&
        e.key.toLowerCase() === "b"
      ) {
        e.preventDefault();
        toggle();
      } else if (
        e.altKey &&
        !e.ctrlKey &&
        !e.metaKey &&
        (e.key === "ArrowLeft" || e.key === "ArrowRight")
      ) {
        e.preventDefault();
        void navigate(e.key === "ArrowLeft" ? -1 : 1);
      }
    }
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [navigate, onToggle]);
  const ToggleIcon = sidebarOpen ? PanelLeftClose : PanelLeftOpen;
  const toggleLabel = sidebarOpen ? "Collapse sidebar" : "Expand sidebar";
  const header = (
    <header className="app-chrome-header no-print">
      {onToggle && (
        <>
          <button
            type="button"
            className="chrome-action chrome-action-icon app-chrome-sidebar-toggle"
            aria-label={toggleLabel}
            aria-expanded={sidebarOpen}
            aria-controls="workspace-secondary-sidebar"
            {...hint(toggleLabel, "Mod+B")}
            onClick={onToggle}
          >
            <ToggleIcon aria-hidden="true" size={20} strokeWidth={2.5} />
          </button>
          <button
            type="button"
            className="chrome-action chrome-action-icon"
            aria-label="Back"
            {...hint("Back", "Alt+Left")}
            onClick={() => void navigate(-1)}
          >
            <ArrowLeft size={16} />
          </button>
          <button
            type="button"
            className="chrome-action chrome-action-icon"
            aria-label="Forward"
            {...hint("Forward", "Alt+Right")}
            onClick={() => void navigate(1)}
          >
            <ArrowRight size={16} />
          </button>
          <div className="app-chrome-menus">
            {Object.entries(menus).map(([label, items]) => (
              <DropdownMenu key={label}>
                <DropdownMenuTrigger className="chrome-action" {...hint(`${label} menu`)}>
                  {label}
                </DropdownMenuTrigger>
                <DropdownMenuContent align="start">
                  {items.map((item) => (
                    <DropdownMenuItem
                      key={item}
                      disabled={item !== "Support"}
                      onClick={
                        item === "Support"
                          ? () => void navigate("/support")
                          : undefined
                      }
                    >
                      {item}
                    </DropdownMenuItem>
                  ))}
                </DropdownMenuContent>
              </DropdownMenu>
            ))}
          </div>
        </>
      )}
      <div className="app-chrome-spacer" data-tauri-drag-region />
      {center && (
        <>
          <div className="app-chrome-center">{center}</div>
          <div className="app-chrome-spacer" data-tauri-drag-region />
        </>
      )}
      {children}
    </header>
  );
  return (
    <>
      {slot === undefined ? header : slot && createPortal(header, slot)}
      <HintHost />
    </>
  );
}
