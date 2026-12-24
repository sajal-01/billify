// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback, useEffect, useRef, useState } from "react";
import { commands, type WallyDictationInput } from "@/types/generated/bindings";

/** Cache text only. Serialize saves and deletes so a late save cannot resurrect a discarded draft. */
export function useDictationCache(
  transcript: string,
  elapsedSeconds: number,
  language: WallyDictationInput["language"],
) {
  const [id, setId] = useState<string | null>(null);
  const current = useRef<string | null>(null);
  const queue = useRef<Promise<unknown>>(Promise.resolve());

  const enqueue = useCallback((task: () => Promise<unknown>) => {
    queue.current = queue.current.then(task).catch(() => undefined);
  }, []);

  const discard = useCallback(() => {
    const active = current.current;
    current.current = null;
    setId(null);
    if (active) enqueue(() => commands.wallyDictationDiscard(active));
  }, [enqueue]);

  const begin = useCallback(() => {
    discard();
    const next = globalThis.crypto?.randomUUID?.();
    if (next) {
      current.current = next;
      setId(next);
    }
  }, [discard]);

  useEffect(() => {
    if (!id || !transcript.trim()) return;
    const snapshot = transcript.trim().slice(0, 4000);
    const timer = window.setTimeout(() => {
      if (id !== current.current) return;
      enqueue(() => commands.wallyDictationSave({
        id,
        transcript: snapshot,
        duration_seconds: elapsedSeconds,
        language,
      }));
    }, 200);
    return () => window.clearTimeout(timer);
  }, [elapsedSeconds, enqueue, id, language, transcript]);

  useEffect(() => () => {
    const active = current.current;
    current.current = null;
    if (active) enqueue(() => commands.wallyDictationDiscard(active));
  }, [enqueue]);

  return { begin, discard };
}
