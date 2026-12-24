// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import {
  ArrowUp,
  AudioLines,
  CalendarDays,
  ChartNoAxesColumn,
  Check,
  ChevronDown,
  Cloud,
  Cpu,
  Eraser,
  FileText,
  FileUp,
  Loader,
  Package,
  Pencil,
  Plus,
  ReceiptText,
  Settings,
  ShieldCheck,
  Sparkles,
  Square,
  UsersRound,
  X,
} from "lucide-react";
import { useTranslation } from "react-i18next";
import { MessageScroller } from "@shadcn/react/message-scroller";
import { useNavigate } from "react-router";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import {
  Attachment,
  AttachmentAction,
  AttachmentActions,
  AttachmentContent,
  AttachmentDescription,
  AttachmentMedia,
  AttachmentTitle,
} from "@/components/ui/attachment";

import { Button } from "@/components/ui/button";
import { DialogClose } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
  InputGroupAddon,
  InputGroupButton,
} from "@/components/ui/input-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Popover, PopoverContent, PopoverTitle, PopoverTrigger } from "@/components/ui/popover";
import { Slider } from "@/components/ui/slider";
import { formatBytes } from "@/lib/format";
import { unwrapCommand } from "@/lib/ipc";
import { cn } from "@/lib/utils";
import { commands, type ChatEffort, type ModelTier } from "@/types/generated/bindings";
import {
  acceptWallyTerms,
  cancelWallyDownload,

  discardWallyInvoice,
  downloadWallyModel,
  extractWallyInvoice,
  getWallyPreferences,
  removeWallyModel,
  setWallyPreferences,
  subscribeToDownloads,
  useCreateWallyConversation,
  useRenameWallyConversation,
  useSetWallySettings,
  useWallyConversation,
  useWallyConversations,
  useWallyStatus,
  type ModelProgressMap,
  type WallyPreferencesInput,
} from "../api/wally-api";
import {
  validateWallyInvoice,
  WALLY_INVOICE_ACCEPT,
  WALLY_INVOICE_REVIEW_PARAM,
} from "../lib/invoice-review";
import { useVoiceInput } from "../hooks/use-voice-input";
import { useDictationCache } from "../hooks/use-dictation-cache";
import { WallyVoiceAlert, WallyVoiceControl } from "./WallyVoiceControl";
import { useWallyComposer } from "../hooks/use-wally-composer";
import {
  toTranscriptEntry,
  type DocumentRef,
  type TranscriptEntry,
} from "../lib/transcript";
import {
  useAgentApprovals,
  useAgentPolicy,
  useApproveAgentApproval,
  useConversationMode,
  useRejectAgentApproval,
  useSetConversationMode,
} from "../api/wally-api";
import {
  DocumentPreviewPane,
  PreviewPanelLayout,
  previewPaneWidth,
} from "./DocumentPreviewPane";
import {
  PromptInput,
  PromptInputHeader,
  PromptInputTextarea,
} from "./PromptInput";
import { WallyDevModeToggle } from "../DevWallyModeToggle";
import { WallyMessage } from "./WallyMessage";
import { WallyModelCard, WallyModelCardSkeleton } from "./WallyModelCard";

/**
 * Starter tasks.
 *
 * Each one is a question the current build can answer from what Wally is given,
 * not a pretend action: Wally has no record access yet, so the card asks for a
 * figure rather than claiming it already has one.
 */
const SUGGESTIONS = [
  {
    icon: ChartNoAxesColumn,
    titleKey: "wally.suggestions.pnl.title",
    hintKey: "wally.suggestions.pnl.hint",
    promptKey: "wally.suggestions.pnl.prompt",
  },
  {
    icon: UsersRound,
    titleKey: "wally.suggestions.dues.title",
    hintKey: "wally.suggestions.dues.hint",
    promptKey: "wally.suggestions.dues.prompt",
  },
  {
    icon: Package,
    titleKey: "wally.suggestions.lowStock.title",
    hintKey: "wally.suggestions.lowStock.hint",
    promptKey: "wally.suggestions.lowStock.prompt",
  },
  {
    icon: ReceiptText,
    titleKey: "wally.suggestions.gst.title",
    hintKey: "wally.suggestions.gst.hint",
    promptKey: "wally.suggestions.gst.prompt",
  },
] as const;

type AgentMode = "ask" | "approve" | "full";

const AGENT_MODES = [
  {
    value: "ask",
    label: "Ask for approval",
    description: "Review every action before it runs.",
  },
  {
    value: "approve",
    label: "Approve for me",
    description: "Non-sensitive actions run automatically.",
  },
  {
    value: "full",
    label: "Full access",
    description: "Every action runs without confirmation.",
  },
] as const;

function WallyPreferencesFields() {
  const [preferences, setPreferences] = useState<WallyPreferencesInput | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    let active = true;
    void (async () => {
      try {
        const result = await getWallyPreferences();
        if (active) setPreferences(normalize(result));
      } catch {
        if (active) setError("Could not load Wally preferences.");
      }
    })();
    return () => { active = false; };
  }, [attempt]);

  function normalize(result: Awaited<ReturnType<typeof getWallyPreferences>>): WallyPreferencesInput {
    return {
      reply_style: result.reply_style === "concise" || result.reply_style === "detailed" ? result.reply_style : null,
      reuse_chat_context: result.reuse_chat_context,
    };
  }

  async function save() {
    if (!preferences || saving) return;
    setSaving(true);
    setError(null);
    setSaved(false);
    try {
      setPreferences(normalize(await setWallyPreferences(preferences)));
      setSaved(true);
    } catch {
      setError("Could not save Wally preferences. Try again.");
    } finally {
      setSaving(false);
    }
  }

  return (
    <fieldset className="mb-3 flex flex-col gap-2 rounded-md border p-3" disabled={saving}>
      <legend className="px-1 text-sm font-medium">Chat preferences</legend>
      {preferences ? (
        <>
          <label className="flex flex-wrap items-center justify-between gap-2 text-sm">
            Reply style
            <select
              className="min-h-9 rounded-md border border-input bg-background px-2"
              value={preferences.reply_style ?? "default"}
              onChange={({ target: { value } }) => {
                setSaved(false);
                setPreferences({ ...preferences, reply_style: value === "concise" || value === "detailed" ? value : null });
              }}
            >
              <option value="default">Default</option>
              <option value="concise">Concise</option>
              <option value="detailed">Detailed</option>
            </select>
          </label>
          <label className="flex flex-wrap items-center justify-between gap-2 text-sm">
            Reuse chat context
            <select
              className="min-h-9 rounded-md border border-input bg-background px-2"
              value={preferences.reuse_chat_context === null ? "default" : String(preferences.reuse_chat_context)}
              onChange={({ target: { value } }) => {
                setSaved(false);
                setPreferences({ ...preferences, reuse_chat_context: value === "default" ? null : value === "true" });
              }}
            >
              <option value="default">Default</option>
              <option value="true">Allow</option>
              <option value="false">Do not allow</option>
            </select>
          </label>
          <div className="flex flex-wrap items-center gap-2">
            <Button type="button" size="sm" variant="outline" onClick={() => void save()}>
              {saving ? "Saving preferences…" : "Save preferences"}
            </Button>
            {saved && <span role="status" className="text-xs">Preferences saved</span>}
          </div>
        </>
      ) : error ? (
        <Button type="button" size="sm" variant="outline" className="self-start" onClick={() => {
          setError(null);
          setAttempt((value) => value + 1);
        }}>Retry loading preferences</Button>
      ) : (
        <p role="status" className="text-xs text-muted-foreground">Loading preferences…</p>
      )}
      {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
    </fieldset>
  );
}

const EFFORTS = ["fast", "balanced", "deep"] as const;
const EFFORT_LABEL: Record<ChatEffort, string> = { fast: "Fast", balanced: "Balanced", deep: "Deep" };
const EFFORT_HINT: Record<ChatEffort, string> = {
  fast: "Shorter replies with less chat history.",
  balanced: "More room for a complete reply.",
  deep: "More room to think and answer. Takes longer on this device.",
};

const CLOUD_MODELS = [
  { id: "gemini", label: "Gemini", provider: "Google" },
  { id: "openai", label: "GPT", provider: "OpenAI" },
  { id: "claude", label: "Claude", provider: "Anthropic" },
] as const;

/**
 * The Wally conversation surface.
 *
 * Deliberately one pane: header, transcript, composer. Model settings live
 * behind a disclosure so the chat remains the default view.
 */
export function WallyPanel({
  className,
  initialConversationId,
  onConversationSelected,
  enablePreviewPanel = false,
}: {
  className?: string;
  /** Chat selected in the URL, so the full-page route can be linked. */
  initialConversationId?: string | null;
  onConversationSelected?: (id: string | null) => void;
  /** Full-screen chat enables the right-hand document preview panel. */
  enablePreviewPanel?: boolean;
}) {
  const { t } = useTranslation();
  const navigate = useNavigate();
  const status = useWallyStatus();
  const conversations = useWallyConversations();
  const create = useCreateWallyConversation();
  const rename = useRenameWallyConversation();
  const updateSettings = useSetWallySettings();

  const [localSelectedId, setLocalSelectedId] = useState<string | null>(null);
  // On the full-page route the URL owns the selection, so a recent-chat link
  // can switch threads without remounting (and losing a live turn).
  const controlled = initialConversationId !== undefined;
  const selectedId = controlled
    ? (initialConversationId ?? null)
    : localSelectedId;
  const [editingTitle, setEditingTitle] = useState(false);
  const [titleDraft, setTitleDraft] = useState("");
  const skipTitleSave = useRef(false);
  const [showModels, setShowModels] = useState(false);
  const settingsId = useId();
  const gear = useRef<SVGSVGElement>(null);
  const gearSpin = useRef<Animation | null>(null);
  const [micSettingsError, setMicSettingsError] = useState(false);
  const [speechNetworkError, setSpeechNetworkError] = useState<string | null>(null);
  const [hideVoiceIssue, setHideVoiceIssue] = useState(false);
  const [input, setInput] = useState("");
  const [busyTier, setBusyTier] = useState<ModelTier | null>(null);
  const [modelError, setModelError] = useState<string | null>(null);
  const [progress, setProgress] = useState<ModelProgressMap>({});
  const [attachment, setAttachment] = useState<File | null>(null);
  const [invoiceReviewId, setInvoiceReviewId] = useState<string | null>(null);
  const [invoiceError, setInvoiceError] = useState<string | null>(null);
  const [invoiceBusy, setInvoiceBusy] = useState(false);
  const [cloudModel, setCloudModel] = useState<string | null>(null);
  const [effort, setEffort] = useState<ChatEffort>(() => {
    const saved = localStorage.getItem("wally.effort");
    return saved === "fast" || saved === "deep" ? saved : "balanced";
  });
  const fileInputRef = useRef<HTMLInputElement>(null);
  const promptRef = useRef<HTMLTextAreaElement>(null);
  // Derived, not synchronised: opening Wally resumes the most recent thread
  // until the user picks another one, with no effect-driven extra render.
  const conversationId =
    selectedId ?? conversations.data?.[0]?.id ?? null;
  const setConversationId = (id: string | null) => {
    if (!controlled) setLocalSelectedId(id);
    onConversationSelected?.(id);
  };
  const conversation = useWallyConversation(conversationId);


  // Agent mode comes from Rust (per conversation, with a business default).
  const policy = useAgentPolicy();
  const conversationMode = useConversationMode(conversationId);
  const setModeMutation = useSetConversationMode();
  const effectiveMode: AgentMode = (conversationMode.data?.mode ??
    policy.data?.default_mode ??
    "ask") as AgentMode;
  const [showFullConfirm, setShowFullConfirm] = useState(false);

  // Approvals for this conversation, keyed by id so a card reflects the
  // current state after approve or reject.
  const approvalsQuery = useAgentApprovals(conversationId, null);
  const approveMutation = useApproveAgentApproval();
  const rejectMutation = useRejectAgentApproval();
  const [busyApprovalId, setBusyApprovalId] = useState<string | null>(null);
  const approvalsById = useMemo(() => {
    const map: Record<string, {
      id: string;
      action_key: string;
      state: string;
      effect_text: string;
      stale: boolean;
      record_type: string | null;
      record_id: string | null;
      record_version: number | null;
    }> = {};
    for (const approval of approvalsQuery.data ?? []) {
      map[approval.id] = {
        id: approval.id,
        action_key: approval.action_key,
        state: approval.state,
        effect_text: approval.effect_text,
        stale: approval.stale,
        record_type: approval.record_type,
        record_id: approval.record_id,
        record_version: approval.record_version,
      };
    }
    return map;
  }, [approvalsQuery.data]);

  // Preview panel state, remembered per conversation.
  const [openDocument, setOpenDocument] = useState<DocumentRef | null>(null);
  const [previewWidth, setPreviewWidth] = useState<number>(
    previewPaneWidth.default,
  );
  const lastAutoDocKey = useRef<string | null>(null);
  const closedDocKey = useRef<string | null>(null);
  const userClosedPanel = useRef(false);
  const loadedConversation = useRef<string | null>(null);

  useEffect(() => {
    if (!conversationId) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- clearing the panel when no conversation is selected
      setOpenDocument(null);
      loadedConversation.current = null;
      return;
    }
    if (loadedConversation.current === conversationId) return;
    loadedConversation.current = conversationId;
    userClosedPanel.current = false;
    closedDocKey.current = null;
    try {
      const raw = window.localStorage.getItem(
        `billify:wally:preview:${conversationId}`,
      );
      if (raw) {
        const saved = JSON.parse(raw) as {
          document?: DocumentRef | null;
          width?: number;
        };
        setOpenDocument(saved.document ?? null);
        if (typeof saved.width === "number") setPreviewWidth(saved.width);
      } else {
        setOpenDocument(null);
      }
    } catch {
      setOpenDocument(null);
    }
    // When a saved panel state exists, treat the last document as already
    // seen so reopening a conversation does not override the restored state.
    // With no saved state, let the auto-open effect show the latest document.
    let hadSavedState: boolean;
    try {
      hadSavedState =
        window.localStorage.getItem(`billify:wally:preview:${conversationId}`) !==
        null;
    } catch {
      hadSavedState = false;
    }
    if (!hadSavedState) {
      lastAutoDocKey.current = null;
      return;
    }
    const persisted = conversation.data?.messages ?? [];
    const lastAssistant = [...persisted]
      .reverse()
      .find((message) => message.role === "assistant");
    if (lastAssistant) {
      const entry = toTranscriptEntry(
        lastAssistant.id,
        "assistant",
        lastAssistant.parts,
        lastAssistant.created_at,
      );
      const doc = entry.documents[0];
      lastAutoDocKey.current = doc
        ? `${doc.docType}:${doc.id}:${doc.version ?? ""}`
        : null;
    } else {
      lastAutoDocKey.current = null;
    }
  }, [conversationId, conversation.data]);

  const persistPreview = useCallback(
    (document: DocumentRef | null, width: number) => {
      if (!conversationId) return;
      try {
        window.localStorage.setItem(
          `billify:wally:preview:${conversationId}`,
          JSON.stringify({ document, width }),
        );
      } catch {
        // Storage is best-effort; the panel still works for this session.
      }
    },
    [conversationId],
  );

  const openPreview = useCallback(
    (document: DocumentRef) => {
      userClosedPanel.current = false;
      setOpenDocument(document);
      persistPreview(document, previewWidth);
    },
    [persistPreview, previewWidth],
  );

  const closePreview = useCallback(() => {
    userClosedPanel.current = true;
    if (openDocument) {
      closedDocKey.current = `${openDocument.docType}:${openDocument.id}:${openDocument.version ?? ""}`;
    }
    setOpenDocument(null);
    persistPreview(null, previewWidth);
  }, [openDocument, persistPreview, previewWidth]);

  const changePreviewWidth = useCallback(
    (width: number) => {
      setPreviewWidth(width);
      persistPreview(openDocument, width);
    },
    [openDocument, persistPreview],
  );

  const composer = useWallyComposer({ conversationId });
  const voice = useVoiceInput({ locale: status.data?.settings?.locale ?? "en" });
  const dictation = useDictationCache(voice.transcript, voice.elapsedSeconds, voice.language);
  const dictatedText = voice.transcript?.trim() ?? "";
  const composedInput = dictatedText
    ? `${input}${input && !/\s$/.test(input) ? " " : ""}${dictatedText}`.slice(0, 4000)
    : input;
  const voiceActive = ["starting", "listening", "stopping", "installing"].includes(voice.status);
  const clearVoice = () => {
    voice.clear();
    dictation.discard();
  };
  const startVoice = () => {
    setInput(composedInput);
    setHideVoiceIssue(false);
    setMicSettingsError(false);
    setSpeechNetworkError(null);
    voice.clear();
    dictation.begin();
    void voice.start();
    promptRef.current?.focus();
  };
  const openMicSettings = async () => {
    try {
      await unwrapCommand(commands.wallyMicrophoneSettings());
      setMicSettingsError(false);
    } catch {
      setMicSettingsError(true);
    }
  };
  const toggleSettings = () => {
    if (!showModels && voiceActive) voice.stop();
    gearSpin.current?.cancel();
    if (!window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches) {
      gearSpin.current = gear.current?.animate?.(
        [{ transform: "rotate(0deg)" }, { transform: "rotate(360deg)" }],
        { duration: 360, easing: "ease-out" },
      ) ?? null;
    }
    setShowModels((open) => !open);
  };

  const entries = useMemo<TranscriptEntry[]>(() => {
    const persisted = (conversation.data?.messages ?? []).map((message) =>
      toTranscriptEntry(message.id, message.role, message.parts, message.created_at),
    );
    // While a turn is in flight the persisted history may already include the
    // user message (it is written before the worker starts). Rendering both it
    // and the optimistic copy would duplicate the bubble, so the optimistic
    // copy is suppressed once the server copy is present.
    const userIndex = persisted.findIndex((entry) => entry.key === composer.state.userMessageId);
    if (composer.state.pendingUserText && userIndex === -1 &&
        (composer.state.userMessageId || composer.state.draft?.status === "streaming")) {
      persisted.push(
        toTranscriptEntry(
          composer.state.userMessageId ?? "pending-user",
          "user",
          [{ type: "text", text: composer.state.pendingUserText }],
          "",
        ),
      );
    }
    const draft = composer.state.draft;
    if (draft) {
      const draftEntry = toTranscriptEntry("draft", "assistant", draft.parts, "");
      // The refetched history includes the finished turn. Keep the draft only
      // until that copy arrives so the answer is never rendered twice.
      const alreadyPersisted = userIndex >= 0 && persisted[userIndex + 1]?.role === "assistant";
      if (!alreadyPersisted) persisted.push(draftEntry);
    }
    return persisted;
  }, [conversation.data, composer.state.draft, composer.state.pendingUserText, composer.state.userMessageId]);

  // Agent-opened previews: open for the first document produced in a turn,
  // never steal focus, and do not reopen after a user close until a new
  // document appears.
  useEffect(() => {
    if (!enablePreviewPanel) return;
    const lastAssistant = [...entries]
      .reverse()
      .find((entry) => entry.role === "assistant" && entry.documents.length > 0);
    const doc = lastAssistant?.documents[0];
    if (!doc) return;
    const key = `${doc.docType}:${doc.id}:${doc.version ?? ""}`;
    if (lastAutoDocKey.current === key) return;
    lastAutoDocKey.current = key;
    if (userClosedPanel.current && closedDocKey.current === key) return;
    userClosedPanel.current = false;
    setOpenDocument(doc);
    persistPreview(doc, previewWidth);
  }, [entries, enablePreviewPanel, persistPreview, previewWidth]);

  const startTitleEdit = () => {
    if (!conversationId) return;
    skipTitleSave.current = false;
    setTitleDraft(conversation.data?.title ?? "");
    setEditingTitle(true);
  };

  const saveTitle = async () => {
    if (skipTitleSave.current) {
      skipTitleSave.current = false;
      return;
    }
    if (!conversationId) {
      setEditingTitle(false);
      return;
    }
    const title = titleDraft.trim();
    if (!title || title === conversation.data?.title) {
      setEditingTitle(false);
      return;
    }
    try {
      await rename.mutateAsync({ id: conversationId, title });
    } catch {
      // Keep the old name; the header stays editable.
    }
    setEditingTitle(false);
  };

  const applyMode = async (mode: AgentMode) => {
    let target = conversationId;
    if (!target) {
      const created = await create.mutateAsync();
      setConversationId(created.id);
      target = created.id;
    }
    try {
      await setModeMutation.mutateAsync({ conversationId: target, mode });
    } catch {
      // The Rust command owns validation; keep the stored mode on failure.
    }
  };

  const requestModeChange = (value: AgentMode) => {
    if (value === effectiveMode) return;
    if (value === "full") {
      setShowFullConfirm(true);
      return;
    }
    void applyMode(value);
  };

  const approveApproval = async (id: string) => {
    setBusyApprovalId(id);
    try {
      await approveMutation.mutateAsync(id);
      await approvalsQuery.refetch();
      await conversation.refetch();
    } finally {
      setBusyApprovalId(null);
    }
  };

  const rejectApproval = async (id: string) => {
    setBusyApprovalId(id);
    try {
      await rejectMutation.mutateAsync(id);
      await approvalsQuery.refetch();
      await conversation.refetch();
    } finally {
      setBusyApprovalId(null);
    }
  };

  const submit = async () => {
    if (invoiceBusy || create.isPending || composer.state.draft?.status === "streaming") return;
    if (attachment) {
      setInvoiceBusy(true);
      setInvoiceError(null);
      try {
        let target = conversationId;
        if (!target) {
          target = (await create.mutateAsync()).id;
          setConversationId(target);
        }
        setInvoiceReviewId(await extractWallyInvoice(target, attachment));
        setAttachment(null);
      } catch {
        setInvoiceError("Could not extract this invoice. Try again or choose another file.");
      } finally {
        setInvoiceBusy(false);
      }
      return;
    }
    const text = composedInput;
    if (!text.trim()) return;
    clearVoice();
    setInput("");
    if (!conversationId) {
      const created = await create.mutateAsync();
      setConversationId(created.id);
      await composer.sendTo(created.id, text, effort);
    } else {
      await composer.send(text, effort);
    }
  };

  // Download lifecycle is event driven: progress streams while the worker runs,
  // and the final state is re-read from the database on settle.
  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let cancelled = false;
    void subscribeToDownloads({
      onProgress: (item) => {
        setProgress((current) => ({ ...current, [item.tier]: item }));
      },
      onSettled: () => {
        setBusyTier(null);
        setProgress({});
        void status.refetch();
      },
    }).then((dispose) => {
      if (cancelled) dispose();
      else unlisten = dispose;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [status]);

  /** Start a suggested task as a normal turn. */
  const runSuggestion = async (text: string) => {
    setInput("");
    if (!conversationId) {
      const created = await create.mutateAsync();
      setConversationId(created.id);
      await composer.sendTo(created.id, text, effort);
    } else {
      await composer.send(text, effort);
    }
  };

  const selectModel = async (tier: ModelTier) => {
    setModelError(null);
    setBusyTier(tier);
    try {
      await updateSettings.mutateAsync({
        engine: "litert",
        model_tier: tier,
        locale: status.data?.settings.locale ?? "en",
        // Selecting E4B is itself the acknowledgement; the warning is shown
        // beside the row before this control becomes available.
        e4b_acknowledged: tier === "e4b",
      });
    } catch (error) {
      setModelError(
        error instanceof Error ? error.message : t("wally.models.selectFailed"),
      );
    } finally {
      setBusyTier(null);
    }
  };

  /** Accepting the terms is the user's decision to proceed, so start at once. */
  const acceptTerms = async (tier: ModelTier) => {
    setModelError(null);
    try {
      await acceptWallyTerms(tier);
      await status.refetch();
      await downloadModel(tier);
    } catch (error) {
      setModelError(
        error instanceof Error ? error.message : t("wally.models.termsFailed"),
      );
    }
  };

  const downloadModel = async (tier: ModelTier) => {
    setModelError(null);
    setBusyTier(tier);
    try {
      await downloadWallyModel(tier);
    } catch (error) {
      setBusyTier(null);
      setModelError(
        error instanceof Error ? error.message : t("wally.models.downloadFailed"),
      );
    }
  };

  const cancelDownload = async (tier: ModelTier) => {
    try {
      await cancelWallyDownload(tier);
    } catch (error) {
      setModelError(
        error instanceof Error ? error.message : t("wally.models.downloadFailed"),
      );
    }
  };

  const removeModel = async (tier: ModelTier) => {
    setModelError(null);
    try {
      await removeWallyModel(tier);
      await status.refetch();
    } catch (error) {
      setModelError(
        error instanceof Error ? error.message : t("wally.models.removeFailed"),
      );
    }
  };

  const developerMode = status.data?.models.some((model) => model.developer_visible) ?? false;

  // A download is observable through the catalogue itself. Polling it while
  // busy means the progress bar and the controls stay correct even when the
  // window lacks the event capability — the failure mode that used to leave
  // every model button permanently disabled.
  useEffect(() => {
    if (busyTier === null) return;
    const interval = window.setInterval(() => {
      void status.refetch();
    }, 700);
    return () => window.clearInterval(interval);
  }, [busyTier, status]);

  // A finished download flips to ready, or back to not_installed when it
  // failed. Derive the busy flag from that instead of setting state in an
  // effect, so the controls can never stay locked.
  const busyTierResolved = (() => {
    if (busyTier === null) return null;
    const row = status.data?.models.find((model) => model.tier === busyTier);
    if (!row) return busyTier;
    const settled =
      row.state === "ready" ||
      (row.state === "not_installed" && row.progress_percent === null);
    return settled ? null : busyTier;
  })();

  const streaming = composer.state.draft?.status === "streaming";

  const localTier = status.data?.settings?.model_tier ?? "e2b";
  const localModels = Array.isArray(status.data?.models)
    ? status.data.models
    : [];
  const selectedCloud = cloudModel
    ? CLOUD_MODELS.find((model) => model.id === cloudModel)
    : null;
  const modelLabel = selectedCloud
    ? selectedCloud.label
    : localTier === "e4b"
      ? "Gemma 4 E4B"
      : "Gemma 4 E2B";

  const handleModelChange = (value: string) => {
    if (value.startsWith("cloud:")) {
      setCloudModel(value.slice("cloud:".length));
      return;
    }
    if (value === "e2b" || value === "e4b") {
      setCloudModel(null);
      void selectModel(value);
    }
  };

  const selectInvoice = (files: FileList | null) => {
    if (!files?.length || invoiceBusy || invoiceReviewId) return;
    if (files.length !== 1) {
      setInvoiceError("Choose one supplier invoice at a time.");
      return;
    }
    const file = files[0];
    const error = validateWallyInvoice(file);
    setInvoiceError(error);
    setAttachment(error ? null : file);
  };

  const openInvoiceReview = () => {
    if (!invoiceReviewId) return;
    const query = new URLSearchParams({ [WALLY_INVOICE_REVIEW_PARAM]: invoiceReviewId });
    setInvoiceReviewId(null);
    void navigate(`/purchases/new?${query}`);
  };

  const discardInvoiceReview = async () => {
    if (!invoiceReviewId || invoiceBusy) return;
    setInvoiceBusy(true);
    setInvoiceError(null);
    try {
      await discardWallyInvoice(invoiceReviewId);
      setInvoiceReviewId(null);
    } catch {
      setInvoiceError("Could not discard this invoice review. Try again.");
    } finally {
      setInvoiceBusy(false);
    }
  };

  const reviewButton = (
    <Button type="button" size="sm" disabled={invoiceBusy} onClick={openInvoiceReview}>
      Review purchase bill
    </Button>
  );

  const insertToday = () => {
    const today = new Date().toLocaleDateString();
    setInput((value) => (value ? `${value} ${today}` : today));
  };

  const chatSurface = (
    <div className={cn("relative flex h-full min-h-0 flex-col", className)}>
      <header className="flex shrink-0 items-center gap-2 border-b px-3 py-2">
        {editingTitle ? (
          <form
            className="flex min-w-0 flex-1 items-center gap-1"
            onSubmit={(event) => {
              event.preventDefault();
              void saveTitle();
            }}
          >
            <input
              autoFocus
              value={titleDraft}
              maxLength={60}
              aria-label="Chat name"
              onChange={(event) => setTitleDraft(event.target.value)}
              onFocus={(event) => event.currentTarget.select()}
              onBlur={() => void saveTitle()}
              onKeyDown={(event) => {
                if (event.key === "Escape") {
                  event.preventDefault();
                  skipTitleSave.current = true;
                  setEditingTitle(false);
                }
              }}
              className="h-7 min-w-0 flex-1 rounded-md border border-input bg-background px-2 text-sm font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring/50"
            />
            <Button
              type="submit"
              variant="ghost"
              size="icon-sm"
              aria-label="Save chat name"
              onMouseDown={(event) => event.preventDefault()}
            >
              <Check aria-hidden="true" />
            </Button>
          </form>
        ) : (
          <div className="group flex min-w-0 flex-1 items-center gap-1">
            <h2 className="m-0 min-w-0 truncate text-sm font-semibold leading-tight">
              {conversation.data?.title ?? "New Chat"}
            </h2>
            <Button
              variant="ghost"
              size="icon-xs"
              className="shrink-0 opacity-0 transition-opacity group-hover:opacity-100 focus-visible:opacity-100"
              aria-label="Rename chat"
              title="Rename chat"
              disabled={!conversationId}
              onClick={startTitleEdit}
            >
              <Pencil aria-hidden="true" />
            </Button>
          </div>
        )}
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          aria-label={t("wally.chatSettings", { defaultValue: "Chat settings" })}
          title={t("wally.chatSettings", { defaultValue: "Chat settings" })}
          aria-expanded={showModels}
          aria-controls={showModels ? settingsId : undefined}
          onClick={toggleSettings}
        >
          <Settings ref={gear} aria-hidden="true" />
        </Button>
      </header>

      <div className="relative flex min-h-0 flex-1">
      {showModels && (
        <aside
          id={settingsId}
          aria-label={t("wally.chatSettings", { defaultValue: "Chat settings" })}
          className={cn(
            "absolute inset-0 z-30 min-h-0 overflow-y-auto overscroll-contain bg-background p-3",
            enablePreviewPanel && "md:static md:order-last md:w-[min(23rem,45%)] md:shrink-0 md:border-s",
          )}
        >
          <WallyPreferencesFields />
          {status.isPending ? (
            <WallyModelCardSkeleton />
          ) : status.isError ? (
            <Alert variant="destructive">
              <AlertTitle>{t("wally.statusFailed")}</AlertTitle>
              <AlertDescription>
                <Button size="sm" variant="outline" onClick={() => void status.refetch()}>
                  {t("wally.retry")}
                </Button>
              </AlertDescription>
            </Alert>
          ) : (
            <>
              <WallyModelCard
                status={status.data}
                progress={progress}
                activeTier={status.data.settings.model_tier}
                busyTier={busyTierResolved}
                error={modelError}
                onSelect={(tier) => void selectModel(tier)}
                onAcceptTerms={(tier) => void acceptTerms(tier)}
                onDownload={(tier) => void downloadModel(tier)}
                onCancelDownload={(tier) => void cancelDownload(tier)}
                onRemove={(tier) => void removeModel(tier)}
              />
              {__BILLIFY_DEV__ ? (
                <WallyDevModeToggle
                  developerVisible={developerMode}
                  onChanged={() => status.refetch()}
                />
              ) : null}
            </>
          )}
        </aside>
      )}

      <div className={cn(
        "relative flex min-h-0 min-w-0 flex-1 flex-col",
        showModels && (enablePreviewPanel ? "hidden md:flex" : "hidden"),
      )}>
      <MessageScroller.Provider key={conversationId ?? "new"} autoScroll>
      <MessageScroller.Root className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <MessageScroller.Viewport className="wally-transcript min-h-0 min-w-0 flex-1 overflow-x-hidden overflow-y-auto overscroll-contain px-5 py-3">
        {conversation.isPending && conversationId && entries.length === 0 ? (
          <div className="flex flex-col gap-3">
            <Skeleton className="h-12 w-2/3" />
            <Skeleton className="ms-auto h-8 w-1/2" />
            <Skeleton className="h-20 w-3/4" />
          </div>
        ) : entries.length === 0 ? (
          <div className="flex h-full min-h-0 flex-col items-center justify-center gap-3 text-center">
            <span className="flex size-10 items-center justify-center rounded-full bg-muted">
              <Sparkles aria-hidden="true" className="size-5 text-muted-foreground" />
            </span>
            <div>
              <p className="m-0 text-sm font-medium">{t("wally.empty.title")}</p>
              <p className="m-0 mt-1 max-w-[28ch] text-xs text-muted-foreground">
                {t("wally.empty.body")}
              </p>
            </div>
            <div className="grid w-full max-w-md grid-cols-1 gap-2 sm:grid-cols-2">
              {SUGGESTIONS.map((suggestion) => (
                <button
                  key={suggestion.titleKey}
                  type="button"
                  className="flex min-w-0 flex-col gap-1 rounded-lg border bg-card p-2.5 text-left transition-colors hover:border-primary/50 hover:bg-accent/40 focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:outline-none"
                  disabled={invoiceBusy || Boolean(attachment)}
                  onClick={() => void runSuggestion(t(suggestion.promptKey))}
                >
                  <span className="flex items-center gap-1.5 text-xs font-medium text-foreground">
                    <suggestion.icon aria-hidden="true" className="size-3.5 text-muted-foreground" />
                    <span className="truncate">{t(suggestion.titleKey)}</span>
                  </span>
                  <span className="text-[11px] leading-snug text-muted-foreground">
                    {t(suggestion.hintKey)}
                  </span>
                </button>
              ))}
            </div>
          </div>
        ) : (
          <MessageScroller.Content className="mx-auto flex w-full max-w-3xl flex-col gap-4">
            {entries.map((entry) => (
              <MessageScroller.Item key={entry.key} messageId={entry.key} scrollAnchor={entry.role === "user"}>
              <WallyMessage
                entry={entry}
                streaming={entry.key === "draft" && streaming}
                onOpenDocument={enablePreviewPanel ? openPreview : undefined}
                activeDocumentKey={
                  openDocument
                    ? `${openDocument.docType}:${openDocument.id}`
                    : null
                }
                approvals={approvalsById}
                onApprove={(id) => void approveApproval(id)}
                onReject={(id) => void rejectApproval(id)}
                busyApprovalId={busyApprovalId}
              />
              </MessageScroller.Item>
            ))}
          </MessageScroller.Content>
        )}

        {composer.state.draft?.status === "error" && (
          <Alert variant="destructive" className="mt-3">
            <AlertTitle>{t("wally.errorTitle")}</AlertTitle>
            <AlertDescription>
              <p className="m-0">
                {composer.state.draft.error?.message ?? t("wally.errorBody")}
              </p>
              {composer.state.draft.error?.hint && (
                <p className="m-0 mt-1 text-xs">{composer.state.draft.error.hint}</p>
              )}
            </AlertDescription>
          </Alert>
        )}
      </MessageScroller.Viewport>
      <MessageScroller.Button
        behavior="auto"
        className="absolute bottom-1.5 left-1/2 -translate-x-1/2 [&:not([data-active])]:hidden"
        render={<Button variant="outline" size="sm" />}
      >
        Jump to latest
      </MessageScroller.Button>
      </MessageScroller.Root>
      </MessageScroller.Provider>

      <div className="shrink-0 border-t border-border/60 px-3 pt-2 pb-3">
        {status.data?.probe.kind === "unavailable" && !status.data.capability.tools && (
          <p className="mb-2 text-sm text-muted-foreground" role="status">
            {status.data.probe.reason}
          </p>
        )}
        <PromptInput
          onSubmit={(event) => {
            event.preventDefault();
            void submit();
          }}
        >
          {attachment && (
            <PromptInputHeader>
              <Attachment size="sm">
                <AttachmentMedia><FileText aria-hidden="true" /></AttachmentMedia>
                <AttachmentContent>
                  <AttachmentTitle>{attachment.name}</AttachmentTitle>
                  <AttachmentDescription>
                    {formatBytes(String(attachment.size))} · Local invoice extraction
                  </AttachmentDescription>
                </AttachmentContent>
                <AttachmentActions>
                  <AttachmentAction
                    type="button"
                    aria-label={`Remove ${attachment.name}`}
                    disabled={invoiceBusy}
                    onClick={() => {
                      setAttachment(null);
                      setInvoiceError(null);
                    }}
                  >
                    <X aria-hidden="true" />
                  </AttachmentAction>
                </AttachmentActions>
              </Attachment>
            </PromptInputHeader>
          )}

          <input
            ref={fileInputRef}
            type="file"
            accept={WALLY_INVOICE_ACCEPT}
            aria-label="Supplier invoice"
            className="sr-only"
            tabIndex={-1}
            onChange={(event) => {
              selectInvoice(event.target.files);
              event.target.value = "";
            }}
          />

          <PromptInputTextarea
            ref={promptRef}
            value={composedInput}
            onChange={(event) => {
              if (voiceActive || dictatedText) clearVoice();
              setInput(event.target.value);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
                event.preventDefault();
                void submit();
              }
            }}
            rows={2}
            maxLength={4000}
            placeholder={t("wally.placeholder")}
            aria-label={t("wally.placeholder")}
            readOnly={streaming}
          />

          <InputGroupAddon align="block-end" className="flex-wrap">
            <DropdownMenu>
              <DropdownMenuTrigger
                className="flex size-8 min-h-0 min-w-0 shrink-0 items-center justify-center rounded-full border border-input bg-background p-0 text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
                aria-label="Prompt options"
                title={`Prompt options · ${t("wally.agentMode.title")}: ${t(
                  `wally.agentMode.${effectiveMode}.label`,
                )}`}
              >
                <Plus aria-hidden="true" className="size-4" />
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start" side="top" className="w-60">
                <DropdownMenuItem
                  disabled={streaming || invoiceBusy || invoiceReviewId !== null}
                  onClick={() => fileInputRef.current?.click()}
                >
                  <FileUp aria-hidden="true" />
                  <span className="flex flex-col">
                    {attachment ? "Replace supplier invoice" : "Attach supplier invoice"}
                    <span className="text-xs text-muted-foreground">
                      CSV, XLSX, DOCX, PDF, PNG, JPEG · 5 MiB max
                    </span>
                  </span>
                </DropdownMenuItem>
                <DropdownMenuItem onClick={insertToday}>
                  <CalendarDays aria-hidden="true" /> Insert today&apos;s date
                </DropdownMenuItem>
                <DropdownMenuItem
                  disabled={invoiceBusy || (!composedInput && !attachment && !voiceActive)}
                  onClick={() => {
                    clearVoice();
                    setInput("");
                    setAttachment(null);
                    setInvoiceError(null);
                  }}
                >
                  <Eraser aria-hidden="true" /> Clear input
                </DropdownMenuItem>
                <DropdownMenuSeparator />
                <DropdownMenuSub>
                  <DropdownMenuSubTrigger>
                    <ShieldCheck aria-hidden="true" /> {t("wally.agentMode.title")}
                  </DropdownMenuSubTrigger>
                  <DropdownMenuSubContent className="w-64">
                    <DropdownMenuRadioGroup
                      value={effectiveMode}
                      onValueChange={(value) => {
                        if (
                          value === "ask" ||
                          value === "approve" ||
                          value === "full"
                        )
                          requestModeChange(value);
                      }}
                    >
                      {AGENT_MODES.map((mode) => (
                        <DropdownMenuRadioItem
                          key={mode.value}
                          value={mode.value}
                          className="items-start"
                        >
                          <span className="flex min-w-0 flex-col gap-0.5">
                            <span>{t(`wally.agentMode.${mode.value}.label`)}</span>
                            <span className="text-xs text-muted-foreground">
                              {t(`wally.agentMode.${mode.value}.description`)}
                            </span>
                          </span>
                        </DropdownMenuRadioItem>
                      ))}
                    </DropdownMenuRadioGroup>
                  </DropdownMenuSubContent>
                </DropdownMenuSub>
              </DropdownMenuContent>
            </DropdownMenu>

            {effectiveMode === "full" && (
              <span
                role="status"
                className="ml-1 rounded-full bg-amber-100 px-2 py-0.5 text-[10px] font-semibold text-amber-900"
              >
                {t("wally.agentMode.fullChip")}
              </span>
            )}

            <span className="ml-auto" aria-hidden="true" />

            <Popover>
              <PopoverTrigger
                render={<Button variant="outline" size="sm" className="min-w-0 rounded-full" />}
                aria-label="Select model and effort"
                title={cloudModel ? "Cloud preview — replies still run on device" : undefined}
              >
                {cloudModel ? <Cloud aria-hidden="true" data-icon="inline-start" /> : <Cpu aria-hidden="true" data-icon="inline-start" />}
                <span className="max-w-24 truncate">{modelLabel}</span>
                {cloudModel && <span className="text-muted-foreground">Preview</span>}
                <span className="text-muted-foreground">{EFFORT_LABEL[effort]}</span>
                <ChevronDown aria-hidden="true" data-icon="inline-end" />
              </PopoverTrigger>
              <PopoverContent align="end" side="top" className="max-w-[calc(100vw-2rem)]">
                <PopoverTitle>Model and effort</PopoverTitle>
                <fieldset className="flex flex-col gap-1">
                  <legend className="text-xs text-muted-foreground">On device</legend>
                  {status.isPending && <p className="text-xs">Loading models…</p>}
                  {!status.isPending && !localModels.length && <p className="text-xs">No local model installed</p>}
                  {localModels.map((model) => (
                    <Button
                      key={model.tier}
                      type="button"
                      size="sm"
                      variant="ghost"
                      className="justify-start"
                      aria-pressed={!cloudModel && localTier === model.tier}
                      disabled={streaming || model.state !== "ready"}
                      onClick={() => handleModelChange(model.tier)}
                    >
                      <Cpu aria-hidden="true" data-icon="inline-start" />
                      {model.tier === "e2b" ? "Gemma 4 E2B" : "Gemma 4 E4B"}
                      <span className="ms-auto capitalize text-muted-foreground">{model.state.replace("_", " ")}</span>
                      {!cloudModel && localTier === model.tier && <Check aria-hidden="true" data-icon="inline-end" />}
                    </Button>
                  ))}
                </fieldset>
                <details className="text-xs text-muted-foreground">
                  <summary className="cursor-pointer">Cloud preview · replies stay on device</summary>
                  {CLOUD_MODELS.map((model) => (
                    <Button key={model.id} type="button" variant="ghost" size="sm" disabled={streaming}
                      aria-pressed={cloudModel === model.id} onClick={() => handleModelChange(`cloud:${model.id}`)}>
                      {model.label}
                    </Button>
                  ))}
                </details>
                <div className="flex flex-col gap-2 border-t pt-2">
                  <div className="flex items-center justify-between text-xs">
                    <span className="font-medium">Effort</span>
                    <span className="text-muted-foreground">{EFFORT_LABEL[effort]}</span>
                  </div>
                  <Slider
                    min={0}
                    max={EFFORTS.length - 1}
                    step={1}
                    value={EFFORTS.indexOf(effort)}
                    getAriaLabel={() => "Effort"}
                    getAriaValueText={() => EFFORT_LABEL[effort]}
                    onValueChange={(value) => {
                      const next = EFFORTS[typeof value === "number" ? value : value[0]];
                      if (!next) return;
                      setEffort(next);
                      localStorage.setItem("wally.effort", next);
                    }}
                  />
                  <div className="flex justify-between text-xs text-muted-foreground" aria-hidden="true">
                    {EFFORTS.map((level) => <span key={level}>{EFFORT_LABEL[level]}</span>)}
                  </div>
                  <p className="text-xs text-muted-foreground">{EFFORT_HINT[effort]}</p>
                </div>
              </PopoverContent>
            </Popover>

            {voiceActive ? (
              <WallyVoiceControl
                status={voice.status}
                elapsedSeconds={voice.elapsedSeconds}
                analyser={voice.analyser}
                onStop={() => {
                  voice.stop();
                  promptRef.current?.focus();
                }}
              />
            ) : (
              <InputGroupButton
                type="button"
                size="icon-sm"
                variant="outline"
                className="rounded-full"
                aria-label="Ask by voice"
                title="Ask by voice"
                disabled={streaming}
                onClick={startVoice}
              >
                <AudioLines aria-hidden="true" />
              </InputGroupButton>
            )}

            {streaming ? (
              <InputGroupButton
                type="button"
                size="icon-sm"
                variant="outline"
                className="rounded-full"
                aria-label={t("wally.stop")}
                title={t("wally.stop")}
                onClick={composer.stop}
              >
                <Square aria-hidden="true" />
              </InputGroupButton>
            ) : (
              <InputGroupButton
                type="submit"
                size="icon-sm"
                variant="default"
                className="rounded-full"
                aria-label={attachment ? "Extract invoice locally" : t("wally.send")}
                title={attachment ? "Extract invoice locally" : t("wally.send")}
                disabled={(!attachment && !composedInput.trim()) || create.isPending || invoiceBusy}
              >
                {create.isPending || invoiceBusy ? (
                  <Loader aria-hidden="true" className="animate-spin" />
                ) : (
                  <ArrowUp aria-hidden="true" />
                )}
              </InputGroupButton>
            )}
          </InputGroupAddon>
        </PromptInput>
        {voice.issue && !hideVoiceIssue && (
          <div className="mx-auto mt-2 max-w-3xl">
            <WallyVoiceAlert
              issue={voice.issue}
              onInstall={async () => {
                try {
                  const network = await unwrapCommand(commands.automationStatus());
                  if (!network?.online) {
                    setSpeechNetworkError("Turn on Gintee’s network access before downloading a speech pack.");
                    return;
                  }
                  setSpeechNetworkError(null);
                  await voice.installLanguagePack();
                } catch {
                  setSpeechNetworkError("Could not check Gintee’s network setting.");
                }
              }}
              onOpenSettings={() => void openMicSettings()}
              onDismiss={() => { setHideVoiceIssue(true); setMicSettingsError(false); }}
              settingsError={micSettingsError}
            />
            {speechNetworkError && <p role="alert" className="text-xs text-destructive">{speechNetworkError}</p>}
          </div>
        )}
        <p className="mx-auto mt-2 max-w-3xl px-1 text-[11px] text-muted-foreground">
          {t("wally.disclaimer")}
        </p>
        {attachment && (
          <p role="status" className="mx-auto mt-1 max-w-3xl px-1 text-xs text-muted-foreground">
            {invoiceBusy
              ? "Extracting invoice on this device…"
              : "Extract on this device. The invoice and any typed message will not be sent to chat."}
          </p>
        )}
        {invoiceReviewId && (
          <div className="mx-auto mt-2 flex max-w-3xl flex-wrap items-center gap-2 rounded-md border bg-background p-2">
            <span role="status" className="text-xs">Invoice ready to review</span>
            {enablePreviewPanel ? reviewButton : <DialogClose render={reviewButton} />}
            <Button type="button" size="sm" variant="outline" disabled={invoiceBusy} onClick={() => void discardInvoiceReview()}>
              Discard review
            </Button>
          </div>
        )}
        {invoiceError && (
          <p role="alert" className="mx-auto mt-1 max-w-3xl px-1 text-xs text-destructive">{invoiceError}</p>
        )}
      </div>
      </div>
      </div>

      {showFullConfirm && (
        <div
          className="absolute inset-0 z-50 flex items-center justify-center bg-black/40 p-4"
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="full-access-title"
        >
          <div className="flex w-full max-w-sm flex-col gap-3 rounded-lg border bg-background p-4 shadow-lg">
            <h2 id="full-access-title" className="m-0 text-sm font-semibold">
              {t("wally.agentMode.fullConfirmTitle")}
            </h2>
            <p className="m-0 text-xs text-muted-foreground">
              {t("wally.agentMode.fullConfirmBody")}
            </p>
            <div className="flex justify-end gap-2">
              <Button
                variant="outline"
                size="sm"
                onClick={() => setShowFullConfirm(false)}
              >
                {t("wally.agentMode.cancel")}
              </Button>
              <Button
                size="sm"
                onClick={() => {
                  setShowFullConfirm(false);
                  void applyMode("full");
                }}
              >
                {t("wally.agentMode.confirmFull")}
              </Button>
            </div>
          </div>
        </div>
      )}
    </div>
  );

  if (!enablePreviewPanel) return chatSurface;

  return (
    <PreviewPanelLayout
      open={Boolean(openDocument) && !showModels}
      panel={
        openDocument && !showModels ? (
          <DocumentPreviewPane
            key={`${openDocument.docType}:${openDocument.id}`}
            document={openDocument}
            onClose={closePreview}
            width={previewWidth}
            onWidthChange={changePreviewWidth}
          />
        ) : null
      }
    >
      {chatSurface}
    </PreviewPanelLayout>
  );
}

export { removeWallyModel };
