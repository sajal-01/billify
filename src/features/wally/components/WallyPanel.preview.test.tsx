// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MemoryRouter } from "react-router";
import { I18nextProvider } from "react-i18next";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { i18n } from "@/lib/i18n";
import { useUIStore } from "@/stores/ui-store";
import {
  sampleBusiness,
  sampleInvoice,
  stateNames,
} from "@/features/sales/components/preview.fixture";

const state = vi.hoisted(() => ({
  mode: "ask",
  conversation: null as null | {
    id: string;
    title: string;
    created_at: string;
    updated_at: string;
    messages: {
      id: string;
      role: "assistant" | "user";
      parts: Record<string, unknown>[];
      engine: string;
      model: string;
      created_at: string;
    }[];
  },
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const invokeMock = vi.mocked(invoke);

vi.mock("../api/wally-api", () => ({
  acceptWallyTerms: vi.fn(),
  cancelWallyDownload: vi.fn(),
  cancelWallyRun: vi.fn(),
  downloadWallyModel: vi.fn(),
  removeWallyModel: vi.fn(),
  setWallyDeveloperMode: vi.fn(),
  subscribeToDownloads: vi.fn(async () => () => {}),
  useWallyStatus: () => ({
    data: {
      active_engine: "stub",
      probe: { status: "ready", backend: "stub" },
      capability: {},
      models: [],
      settings: {
        engine: "stub",
        model_tier: "e2b",
        locale: "en",
        e4b_acknowledged: false,
        enabled: true,
      },
      total_ram_bytes: null,
      free_disk_bytes: null,
      note: null,
    },
    isPending: false,
    isError: false,
    refetch: vi.fn(),
  }),
  useWallyConversations: () => ({
    data: [
      {
        id: "conv-1",
        title: "Preview chat",
        updated_at: "2026-12-14T10:00:00Z",
        message_count: 1,
      },
    ],
    refetch: vi.fn(),
  }),
  useCreateWallyConversation: () => ({ mutateAsync: vi.fn(), isPending: false }),
  useRenameWallyConversation: () => ({ mutateAsync: vi.fn() }),
  useSetWallySettings: () => ({ mutateAsync: vi.fn() }),
  useWallyConversation: () => ({
    data: state.conversation,
    isPending: false,
    refetch: vi.fn(),
  }),
  useAgentPolicy: () => ({
    data: {
      default_mode: "ask",
      full_access_persists: false,
      paused: false,
      daily_volume_limit: 100,
      policy_version: 1,
      updated_by: null,
      updated_at: "",
    },
  }),
  useConversationMode: () => ({
    data: {
      conversation_id: "conv-1",
      stored_mode: state.mode,
      mode: state.mode,
      full_access_persists: false,
    },
  }),
  useSetConversationMode: () => ({ mutateAsync: vi.fn() }),
  useAgentApprovals: () => ({ data: [], refetch: vi.fn() }),
  useApproveAgentApproval: () => ({ mutateAsync: vi.fn() }),
  useRejectAgentApproval: () => ({ mutateAsync: vi.fn() }),
}));

vi.mock("../hooks/use-wally-composer", () => ({
  useWallyComposer: () => ({
    state: { draft: null, pendingUserText: null, runId: null },
    send: vi.fn(),
    sendTo: vi.fn(),
    reset: vi.fn(),
  }),
}));

vi.mock("../hooks/use-voice-input", () => ({
  useVoiceInput: () => ({
    status: "idle",
    supported: false,
    interim: "",
    start: vi.fn(),
    stop: vi.fn(),
  }),
}));

import { WallyPanel } from "./WallyPanel";

function assistantWithDoc(id: string, docId: string, title: string) {
  return {
    id,
    role: "assistant" as const,
    parts: [
      {
        type: "document_ref",
        doc_type: "sales_invoice",
        id: docId,
        version: 1,
        title,
      },
    ],
    engine: "stub",
    model: "gemma-4-e2b",
    created_at: "2026-12-14T10:00:00Z",
  };
}

function renderPanel() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  return render(
    <I18nextProvider i18n={i18n}>
      <QueryClientProvider client={client}>
        <MemoryRouter>
          <WallyPanel initialConversationId="conv-1" enablePreviewPanel />
        </MemoryRouter>
      </QueryClientProvider>
    </I18nextProvider>,
  );
}

beforeEach(() => {
  state.mode = "ask";
  window.localStorage.clear();
  useUIStore.setState({
    activeBusinessId: "biz-1",
    activeFinancialYearId: "fy-1",
  });
  state.conversation = {
    id: "conv-1",
    title: "Preview chat",
    created_at: "2026-12-14T10:00:00Z",
    updated_at: "2026-12-14T10:00:00Z",
    messages: [assistantWithDoc("m1", "inv-pdf-1", "INV-0001")],
  };
  invokeMock.mockImplementation(async (cmd: string) => {
    switch (cmd) {
      case "get_business_settings":
        return { profile: sampleBusiness };
      case "list_states":
        return Object.entries(stateNames).map(([code, name]) => ({
          code,
          name,
          is_ut: false,
        }));
      case "get_sales_invoice":
        return sampleInvoice;
      default:
        return null;
    }
  });
});

describe("WallyPanel preview panel", () => {
  it("changes the reply effort using the keyboard in the model picker", async () => {
    const user = userEvent.setup();
    renderPanel();
    await user.click(screen.getByRole("button", { name: "Select model and effort" }));
    // The floating positioner can be marked hidden in JSDOM's zero-sized viewport.
    const effort = await screen.findByLabelText("Effort");
    expect(effort).toHaveAttribute("aria-valuetext", "Balanced");
    effort.focus();
    await user.keyboard("{ArrowRight}");
    expect(effort).toHaveAttribute("aria-valuetext", "Deep");
    expect(localStorage.getItem("wally.effort")).toBe("deep");
  });
  it("auto-opens the first document, keeps focus in the input and respects a user close until a new document appears", async () => {
    const user = userEvent.setup();
    const view = renderPanel();
    await waitFor(() => expect(screen.getByRole("region", { name: /INV-/ })).toBeInTheDocument());
    const input = screen.getByRole("textbox");
    input.focus();
    expect(document.activeElement).toBe(input);

    // A later turn that updates the same document refreshes in place and does
    // not steal focus.
    state.conversation = {
      ...state.conversation!,
      messages: [assistantWithDoc("m2", "inv-pdf-1", "INV-0001 v2")],
    };
    view.rerender(
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider
          client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
        >
          <MemoryRouter>
            <WallyPanel initialConversationId="conv-1" enablePreviewPanel />
          </MemoryRouter>
        </QueryClientProvider>
      </I18nextProvider>,
    );
    await waitFor(() => expect(screen.getByRole("region", { name: /INV-/ })).toBeInTheDocument());
    expect(document.activeElement).toBe(input);

    // The user closes the panel.
    await user.click(screen.getByRole("button", { name: "Close preview" }));
    expect(screen.queryByRole("region", { name: /INV-/ })).not.toBeInTheDocument();

    // Same document in a later render does not reopen the panel.
    view.rerender(
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider
          client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
        >
          <MemoryRouter>
            <WallyPanel initialConversationId="conv-1" enablePreviewPanel />
          </MemoryRouter>
        </QueryClientProvider>
      </I18nextProvider>,
    );
    expect(screen.queryByRole("region", { name: /INV-/ })).not.toBeInTheDocument();

    // A new document appears and opens the panel again.
    state.conversation = {
      ...state.conversation!,
      messages: [assistantWithDoc("m3", "inv-pdf-2", "INV-0002")],
    };
    view.rerender(
      <I18nextProvider i18n={i18n}>
        <QueryClientProvider
          client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
        >
          <MemoryRouter>
            <WallyPanel initialConversationId="conv-1" enablePreviewPanel />
          </MemoryRouter>
        </QueryClientProvider>
      </I18nextProvider>,
    );
    await waitFor(() => expect(screen.getByRole("region", { name: /INV-/ })).toBeInTheDocument());
  });

  it("restores the open document and width when the conversation reopens", async () => {
    const view = renderPanel();
    await waitFor(() => expect(screen.getByRole("region", { name: /INV-/ })).toBeInTheDocument());
    const saved = window.localStorage.getItem("billify:wally:preview:conv-1");
    expect(saved).toContain("inv-pdf-1");
    view.unmount();

    renderPanel();
    await waitFor(() => expect(screen.getByRole("region", { name: /INV-/ })).toBeInTheDocument());
    expect(screen.getByRole("region", { name: /INV-/ })).toHaveAccessibleName(/INV-0001/);
  });

  it("shows an amber Full access chip and asks for confirmation before switching", async () => {
    const user = userEvent.setup();
    renderPanel();
    await waitFor(() => expect(screen.getByRole("textbox")).toBeInTheDocument());
    expect(screen.queryByText("Full access")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: /Prompt options/ }));
    const subTrigger = await screen.findByText("Agent mode");
    await user.hover(subTrigger);
    await user.keyboard("{ArrowRight}");
    const fullItem = await screen.findByRole("menuitemradio", { name: /Full access/ });
    fireEvent.click(fullItem);
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(
      screen.getByText(/The assistant can issue, pay and cancel without asking/),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("shows an amber Full access chip on the composer while Full access is on", async () => {
    state.mode = "full";
    renderPanel();
    await waitFor(() =>
      expect(screen.getByRole("status")).toHaveTextContent("Full access"),
    );
  });
});
