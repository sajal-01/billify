import { createContext } from "react";

// undefined: inline header; null: Windows frame waiting for its DOM slot.
export const AppChromeHeaderContext = createContext<
  HTMLDivElement | null | undefined
>(undefined);
