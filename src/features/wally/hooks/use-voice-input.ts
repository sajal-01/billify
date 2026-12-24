// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback, useEffect, useRef, useState } from "react";

type SpeechResultEvent = {
  results: ArrayLike<ArrayLike<{ transcript: string }> & { isFinal: boolean }>;
};

type Recognition = {
  processLocally: boolean;
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  start: (track: MediaStreamTrack) => void;
  stop: () => void;
  abort: () => void;
  onstart: (() => void) | null;
  onresult: ((event: SpeechResultEvent) => void) | null;
  onerror: ((event: { error: string }) => void) | null;
  onend: (() => void) | null;
};

type LanguageOptions = {
  langs: string[];
  processLocally: true;
  quality: "dictation";
};
type RecognitionConstructor = {
  new (): Recognition;
  available?: (options: LanguageOptions) => Promise<string>;
  install?: (options: LanguageOptions) => Promise<boolean>;
};

function localRecognizer() {
  if (typeof window === "undefined") return undefined;
  const { SpeechRecognition, webkitSpeechRecognition } = window as unknown as {
    SpeechRecognition?: RecognitionConstructor;
    webkitSpeechRecognition?: RecognitionConstructor;
  };
  return [SpeechRecognition, webkitSpeechRecognition].find(
    (candidate) =>
      candidate?.prototype && "processLocally" in candidate.prototype,
  );
}

export type VoiceStatus =
  | "idle"
  | "starting"
  | "installing"
  | "listening"
  | "stopping"
  | "unsupported"
  | "denied"
  | "error";

export type VoiceIssue = {
  code:
    | "unsupported"
    | "mic-denied"
    | "mic-missing"
    | "mic-unavailable"
    | "language-unavailable"
    | "pack-needed"
    | "pack-install-failed"
    | "recognition-failed";
  message: string;
};

const unsupported: VoiceIssue = {
  code: "unsupported",
  message:
    "On-device dictation is not available here. You can still type your message.",
};
const micDenied: VoiceIssue = {
  code: "mic-denied",
  message:
    "Microphone access is blocked. In your device’s privacy settings, allow microphone access for this app or browser. Also check this site’s microphone permission, then try again.",
};
const micMissing: VoiceIssue = {
  code: "mic-missing",
  message:
    "No microphone was found. Connect one or select an input in your device’s sound settings, then try again.",
};
const micUnavailable: VoiceIssue = {
  code: "mic-unavailable",
  message:
    "Could not read the microphone. Check your device’s sound and privacy settings, or close other apps using the mic, then try again.",
};
const recognitionFailed: VoiceIssue = {
  code: "recognition-failed",
  message:
    "On-device dictation stopped unexpectedly. Try again or type your message.",
};

function microphoneIssue(error: unknown): VoiceIssue {
  const name =
    error && typeof error === "object" && "name" in error ? error.name : "";
  if (name === "NotAllowedError" || name === "SecurityError") return micDenied;
  if (name === "NotFoundError" || name === "OverconstrainedError")
    return micMissing;
  return micUnavailable;
}

function appendTranscript(base: string, text: string) {
  if (!base || !text) return base + text;
  return /\s$/.test(base) || /^\s/.test(text) ? base + text : `${base} ${text}`;
}

type Session = {
  recognition?: Recognition;
  stream?: MediaStream;
  context?: AudioContext;
  startedAt?: number;
  timer?: number;
  deadline?: number;
  stopping?: boolean;
};

function dispose(session: Session, abort: boolean) {
  window.clearInterval(session.timer);
  window.clearTimeout(session.deadline);
  if (session.recognition) {
    const recognition = session.recognition;
    recognition.onstart =
      recognition.onresult =
      recognition.onerror =
      recognition.onend =
        null;
    if (abort) {
      try {
        recognition.abort();
      } catch {
        // A recognizer that already disconnected must not prevent mic cleanup.
      }
    }
  }
  session.stream?.getTracks().forEach((track) => {
    track.onended = null;
    track.stop();
  });
  if (session.context) void session.context.close().catch(() => {});
}

/** Local-only session text. The parent owns the typed draft and its persistence. */
export function useVoiceInput({
  locale,
  onTranscript,
}: {
  locale: string;
  /** Legacy final-chunk callback. Omit when composing from the live `transcript` snapshot. */
  onTranscript?: (text: string) => void;
}) {
  const language: "hi-IN" | "en-IN" = /^hi(?:-|$)/i.test(locale) ? "hi-IN" : "en-IN";
  const [status, setStatus] = useState<VoiceStatus>("idle");
  const [issue, setIssue] = useState<VoiceIssue | null>(null);
  const [transcript, setTranscript] = useState("");
  const [interim, setInterim] = useState("");
  const [elapsedSeconds, setElapsedSeconds] = useState(0);
  const [analyser, setAnalyser] = useState<AnalyserNode | null>(null);
  const current = useRef<Session | null>(null);
  const transcriptHandler = useRef(onTranscript);

  useEffect(() => {
    transcriptHandler.current = onTranscript;
  }, [onTranscript]);

  const finish = useCallback(
    (session: Session, problem?: VoiceIssue, abort = false) => {
      if (current.current !== session) return;
      current.current = null;
      dispose(session, abort);
      setAnalyser(null);
      setInterim("");
      if (session.startedAt !== undefined) {
        setElapsedSeconds(
          Math.floor((performance.now() - session.startedAt) / 1000),
        );
      }
      setIssue(problem ?? null);
      setStatus(
        problem?.code === "unsupported"
          ? "unsupported"
          : problem?.code === "mic-denied"
            ? "denied"
            : problem
              ? "error"
              : "idle",
      );
    },
    [],
  );

  const stop = useCallback(() => {
    const session = current.current;
    if (!session || session.stopping) return;
    if (session.startedAt === undefined || !session.recognition) {
      finish(session, undefined, true);
      return;
    }
    session.stopping = true;
    setStatus("stopping");
    setAnalyser(null);
    window.clearInterval(session.timer);
    setElapsedSeconds(
      Math.floor((performance.now() - session.startedAt) / 1000),
    );
    session.startedAt = undefined;
    // Let the recognizer flush its last result, but don't hold the mic indefinitely.
    session.deadline = window.setTimeout(
      () => finish(session, undefined, true),
      1500,
    );
    try {
      session.recognition.stop();
    } catch {
      finish(session, undefined, true);
    }
  }, [finish]);

  const clear = useCallback(() => {
    if (current.current) finish(current.current, undefined, true);
    setStatus("idle");
    setIssue(null);
    setTranscript("");
    setInterim("");
    setElapsedSeconds(0);
  }, [finish]);

  const start = useCallback(async () => {
    if (current.current) return;
    const session: Session = {};
    current.current = session;
    setStatus("starting");
    setIssue(null);
    setTranscript("");
    setElapsedSeconds(0);

    const SpeechRecognition = localRecognizer();
    if (
      !SpeechRecognition ||
      typeof navigator.mediaDevices?.getUserMedia !== "function" ||
      typeof AudioContext === "undefined"
    ) {
      finish(session, unsupported);
      return;
    }

    const languageUnavailable: VoiceIssue = {
      code: "language-unavailable",
      message: `This browser or app does not offer on-device dictation for ${language}. Try the other dictation language or type your message.`,
    };
    try {
      const recognition = new SpeechRecognition();
      recognition.processLocally = true;
      if (recognition.processLocally !== true) {
        finish(session, unsupported);
        return;
      }
      if (SpeechRecognition.available) {
        const availability = await SpeechRecognition.available({
          langs: [language],
          processLocally: true,
          quality: "dictation",
        });
        if (current.current !== session) return;
        if (availability !== "available") {
          finish(
            session,
            SpeechRecognition.install &&
              (availability === "downloadable" ||
                availability === "downloading")
              ? {
                  code: "pack-needed",
                  message: `Download the ${language} speech pack to dictate on this device.`,
                }
              : languageUnavailable,
          );
          return;
        }
      }

      let stream: MediaStream;
      try {
        stream = await navigator.mediaDevices.getUserMedia({ audio: true });
      } catch (error) {
        finish(session, microphoneIssue(error));
        return;
      }
      if (current.current !== session) {
        stream.getTracks().forEach((track) => track.stop());
        return;
      }
      session.stream = stream;
      const track = stream.getAudioTracks()[0];
      if (track?.readyState !== "live") {
        finish(session, micMissing);
        return;
      }
      track.onended = () => finish(session, micUnavailable, true);

      const context = new AudioContext();
      session.context = context;
      const meter = context.createAnalyser();
      meter.fftSize = 512;
      context.createMediaStreamSource(stream).connect(meter);
      // The graph does not connect to speakers or a recorder.
      if (context.state === "suspended") void context.resume().catch(() => {});

      session.recognition = recognition;
      recognition.lang = language;
      recognition.continuous = true;
      recognition.interimResults = true;
      recognition.onstart = () => {
        if (
          current.current !== session ||
          session.startedAt !== undefined ||
          session.stopping
        )
          return;
        window.clearTimeout(session.deadline);
        const startedAt = performance.now();
        session.startedAt = startedAt;
        setStatus("listening");
        setAnalyser(meter);
        session.timer = window.setInterval(() => {
          setElapsedSeconds(Math.floor((performance.now() - startedAt) / 1000));
        }, 200);
      };
      let deliveredFinals = 0;
      recognition.onresult = ({ results }) => {
        if (current.current !== session) return;
        let finalText = "";
        let interimText = "";
        let newFinalText = "";
        for (let i = 0; i < results.length; i += 1) {
          const result = results[i];
          const text = result[0]?.transcript ?? "";
          if (result.isFinal) {
            finalText = appendTranscript(finalText, text);
            if (i >= deliveredFinals)
              newFinalText = appendTranscript(newFinalText, text);
            deliveredFinals = Math.max(deliveredFinals, i + 1);
          } else {
            interimText = appendTranscript(interimText, text);
          }
        }
        setTranscript(appendTranscript(finalText, interimText).trim());
        setInterim(interimText.trim());
        if (newFinalText.trim())
          transcriptHandler.current?.(newFinalText.trim());
      };
      recognition.onerror = ({ error }) => {
        const problem =
          error === "not-allowed"
            ? micDenied
            : error === "audio-capture"
              ? micUnavailable
              : error === "language-not-supported"
                ? languageUnavailable
                : error === "service-not-allowed" || error === "unsupported"
                  ? unsupported
                  : error === "no-speech" || error === "aborted"
                    ? undefined
                    : recognitionFailed;
        finish(session, problem, true);
      };
      recognition.onend = () => finish(session);
      session.deadline = window.setTimeout(
        () => finish(session, recognitionFailed, true),
        10_000,
      );
      recognition.start(track);
    } catch {
      finish(session, session.stream ? recognitionFailed : unsupported, true);
    }
  }, [finish, language]);

  const installLanguagePack = useCallback(async () => {
    if (current.current || issue?.code !== "pack-needed") return false;
    const SpeechRecognition = localRecognizer();
    if (!SpeechRecognition?.install) return false;
    const session: Session = {};
    current.current = session;
    setStatus("installing");
    setIssue(null);
    let installed = false;
    try {
      installed = await SpeechRecognition.install({
        langs: [language],
        processLocally: true,
        quality: "dictation",
      });
    } catch {
      // Installation can be blocked by browser policy or fail without connectivity.
    }
    if (current.current !== session) return false;
    finish(
      session,
      installed
        ? undefined
        : {
            code: "pack-install-failed",
            message: `Could not download the ${language} speech pack. Check your connection and browser settings, then try dictation again.`,
          },
    );
    return installed;
  }, [finish, issue, language]);

  useEffect(
    () => () => {
      const session = current.current;
      current.current = null;
      if (session) dispose(session, true);
    },
    [],
  );

  return {
    supported: Boolean(
      localRecognizer() &&
      typeof navigator.mediaDevices?.getUserMedia === "function" &&
      typeof AudioContext !== "undefined",
    ),
    language,
    status,
    issue,
    transcript,
    interim,
    elapsedSeconds,
    analyser,
    start,
    stop,
    clear,
    installLanguagePack,
  };
}
