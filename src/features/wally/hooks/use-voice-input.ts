// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback, useEffect, useRef, useState } from "react";

/**
 * Local speech-to-text for the composer.
 *
 * Uses the Web Speech API's on-device `SpeechRecognition` when the runtime
 * exposes it. Nothing is sent to a server by this hook: transcripts come from
 * the recogniser the platform runs locally, and the recording never leaves the
 * device. When the runtime has no recogniser the hook reports
 * `unsupported` and the button explains that text entry still works.
 */

type SpeechRecognitionLike = {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  maxAlternatives: number;
  start: () => void;
  stop: () => void;
  abort: () => void;
  onresult: ((event: SpeechResultEvent) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
};

type SpeechResultEvent = {
  resultIndex: number;
  results: ArrayLike<
    ArrayLike<{ transcript: string }> & { isFinal: boolean; length: number }
  >;
};

type RecognitionConstructor = new () => SpeechRecognitionLike;

function recognitionConstructor(): RecognitionConstructor | null {
  if (typeof window === "undefined") return null;
  const candidate = window as unknown as {
    SpeechRecognition?: RecognitionConstructor;
    webkitSpeechRecognition?: RecognitionConstructor;
  };
  return candidate.SpeechRecognition ?? candidate.webkitSpeechRecognition ?? null;
}

export type VoiceStatus = "idle" | "listening" | "unsupported" | "denied";

export function useVoiceInput(options: {
  locale: string;
  onTranscript: (text: string) => void;
}) {
  const { locale, onTranscript } = options;
  const [status, setStatus] = useState<VoiceStatus>("idle");
  const [interim, setInterim] = useState("");
  const recognitionRef = useRef<SpeechRecognitionLike | null>(null);
  const transcriptHandler = useRef(onTranscript);
  useEffect(() => {
    transcriptHandler.current = onTranscript;
  }, [onTranscript]);

  const supported = recognitionConstructor() !== null;

  const stop = useCallback(() => {
    recognitionRef.current?.stop();
  }, []);

  const start = useCallback(() => {
    if (recognitionRef.current) return;
    const Recognition = recognitionConstructor();
    if (!Recognition) {
      setStatus("unsupported");
      return;
    }
    const recognition = new Recognition();
    recognition.lang = locale === "hi" ? "hi-IN" : "en-IN";
    recognition.continuous = false;
    recognition.interimResults = true;
    recognition.maxAlternatives = 1;

    recognition.onresult = (event) => {
      let finalText = "";
      let interimText = "";
      for (let index = event.resultIndex; index < event.results.length; index += 1) {
        const result = event.results[index];
        const transcript = result[0]?.transcript ?? "";
        if (result.isFinal) finalText += transcript;
        else interimText += transcript;
      }
      setInterim(interimText);
      if (finalText.trim()) {
        transcriptHandler.current(finalText.trim());
        setInterim("");
      }
    };
    recognition.onerror = (event) => {
      if (event.error === "not-allowed" || event.error === "service-not-allowed") {
        setStatus("denied");
      } else if (event.error === "unsupported") {
        setStatus("unsupported");
      }
      setInterim("");
      recognitionRef.current = null;
    };
    recognition.onend = () => {
      recognitionRef.current = null;
      setInterim("");
      setStatus((current) => (current === "denied" ? current : "idle"));
    };

    recognitionRef.current = recognition;
    try {
      recognition.start();
      setStatus("listening");
    } catch {
      recognitionRef.current = null;
      setStatus("unsupported");
    }
  }, [locale]);

  useEffect(() => () => recognitionRef.current?.abort(), []);

  return { supported, status, interim, start, stop };
}
