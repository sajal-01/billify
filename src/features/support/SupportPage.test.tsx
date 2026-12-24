import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, it, vi } from "vitest";
import { commands } from "@/types/generated/bindings";
import { SupportPage } from "./SupportPage";
import { supportDocsApi } from "./support-docs-api";

it("opens a highlighted guide and lets the user retry an offline ticket", async () => {
  const user = userEvent.setup();
  const guide = "https://example.test/DATA_SAFETY.html";
  const search = vi
    .spyOn(supportDocsApi, "search")
    .mockResolvedValue([
      {
        title: "Data and backups",
        url: guide,
        before: "Create a ",
        matched: "backup",
        after: " before changing devices.",
      },
    ]);
  const open = vi
    .spyOn(supportDocsApi, "open")
    .mockResolvedValue(null);
  const send = vi
    .spyOn(commands, "sendSupportTicket")
    .mockResolvedValueOnce({
      status: "error",
      error: {
        code: "SUPPORT_OFFLINE",
        message: "Turn on internet access using the header toggle.",
      },
    })
    .mockResolvedValueOnce({ status: "ok", data: null });
  const client = new QueryClient();
  try {
    render(
      <QueryClientProvider client={client}>
        <SupportPage />
      </QueryClientProvider>,
    );
    await user.type(screen.getByRole("searchbox"), "backup");
    const result = await screen.findByRole("link", {
      name: "Data and backups",
    });
    expect(search).toHaveBeenLastCalledWith("backup");
    expect(screen.getByText("backup", { selector: "mark" })).toBeVisible();
    await user.click(result);
    expect(open).toHaveBeenCalledWith(guide);

    await user.click(screen.getByRole("button", { name: "Open support chat" }));
    await user.click(
      screen.getByRole("button", { name: "Create support ticket" }),
    );
    await user.type(
      screen.getByLabelText("Reply email"),
      "customer@example.test",
    );
    await user.type(screen.getByLabelText("Subject"), "Backup question");
    await user.type(
      screen.getByLabelText(/Description/),
      "How do I restore my backup?",
    );
    await user.click(screen.getByRole("button", { name: "Send ticket" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("header toggle");
    await user.click(screen.getByRole("button", { name: "Send ticket" }));
    expect(await screen.findByText(/Ticket sent/)).toBeVisible();
    expect(send).toHaveBeenCalledTimes(2);
    expect(send.mock.calls[1][0]).toEqual(send.mock.calls[0][0]);
  } finally {
    client.clear();
    vi.restoreAllMocks();
  }
});
