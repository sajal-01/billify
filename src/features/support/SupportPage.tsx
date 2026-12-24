import { useEffect, useRef, useState, type FormEvent } from "react";
import { ArrowUpRight, MessageCircle, X } from "lucide-react";
import { useQuery } from "@tanstack/react-query";
import { SearchInput } from "@/components/ui/search-input";
import { Button } from "@/components/ui/button";
import { useToast } from "@/features/notifications/toast-store";
import { unwrapCommand } from "@/lib/ipc";
import { commands } from "@/types/generated/bindings";
import { supportDocsApi } from "./support-docs-api";

const field =
  "w-full rounded-md border border-input bg-background px-3 py-2 text-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-blue-500";

export function SupportPage() {
  return (
    <div className="mx-auto w-full max-w-5xl space-y-7 px-4 py-5 sm:px-8">
      <section
        aria-labelledby="support-title"
        className="rounded-xl bg-[#e7efff] px-5 py-7 text-[#102243] sm:px-9 dark:bg-[#15294d] dark:text-[#eef4ff]"
      >
        <h1 id="support-title" className="m-0 text-3xl font-semibold tracking-tight sm:text-4xl">
          Feedback and Support
        </h1>
        <p className="mt-2 mb-0 max-w-xl leading-relaxed">
          {__APP_ENV__ === "release"
            ? "Need help or want to share feedback? Send our support team a ticket below."
            : "Search the Gintee guides for an answer, or send our support team a ticket below."}
        </p>
      </section>
      {__APP_ENV__ !== "release" && <SupportDocumentation />}
      <SupportChat />
    </div>
  );
}

function SupportDocumentation() {
  const [query, setQuery] = useState("");
  const [settledQuery, setSettledQuery] = useState("");
  const toast = useToast();
  useEffect(() => {
    const timer = window.setTimeout(() => setSettledQuery(query.trim()), 180);
    return () => window.clearTimeout(timer);
  }, [query]);
  const search = useQuery({
    queryKey: ["support-docs", settledQuery],
    queryFn: () => supportDocsApi.search(settledQuery),
    enabled: settledQuery.length >= 2,
    staleTime: 60_000,
    gcTime: 60_000,
    retry: false,
  });
  const typed = query.trim().length >= 2;
  const waiting = typed && (query.trim() !== settledQuery || search.isFetching);

  return (
    <section aria-labelledby="support-documents" aria-busy={waiting}>
        <h2 id="support-documents" className="m-0 mb-3 text-xl">
          Documentation
        </h2>
        <SearchInput
          aria-label="Search documentation"
          maxLength={80}
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          placeholder="Search guides, e.g. restore a backup"
          wrapperClassName="max-w-2xl"
        />

        <p role="status" className="my-2 text-sm text-muted-foreground">
          {!typed
            ? "Enter at least two characters to search."
            : waiting
              ? "Searching…"
              : search.isError
                ? "Search is unavailable. Try another query."
                : search.data?.length
                  ? ""
                  : "No matching guides. Try a shorter phrase or a different word."}
        </p>
        {typed && !waiting && !!search.data?.length && (
          <ul className="divide-y divide-border">
            {search.data.map((article) => (
              <li key={article.url} className="py-3">
                <a
                  href={article.url}
                  className="inline-flex items-center gap-1.5 rounded text-base font-semibold text-blue-800 hover:underline focus-visible:outline-2 dark:text-blue-300"
                  onClick={(event) => {
                    event.preventDefault();
                    void supportDocsApi.open(article.url).catch(() =>
                      toast.error({
                        title: "Could not open guide",
                        body: "Check your browser and try again.",
                        persist: false,
                      }),
                    );
                  }}
                >
                  {article.title}
                  <ArrowUpRight size={14} aria-hidden />
                </a>
                <p className="mt-1 mb-0 text-sm text-muted-foreground">
                  {article.before}
                  <mark className="rounded-sm bg-yellow-300 text-slate-950">
                    {article.matched}
                  </mark>
                  {article.after}
                </p>
              </li>
            ))}
          </ul>
        )}
    </section>
  );
}

function SupportChat() {
  const [open, setOpen] = useState(false);
  const [showForm, setShowForm] = useState(false);
  const [sending, setSending] = useState(false);
  const [sent, setSent] = useState(false);
  const [error, setError] = useState("");
  const ticket = useRef<{ fingerprint: string; requestId: string }>(null);
  const inFlight = useRef(false);
  const panel = useRef<HTMLElement>(null);
  const toast = useToast();

  async function send(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (inFlight.current) return;
    const fields = new FormData(event.currentTarget);
    const email = String(fields.get("email")).trim();
    const subject = String(fields.get("subject")).trim();
    const description = String(fields.get("description")).trim();
    if (!email || subject.length < 3 || description.length < 10) {
      setError(
        "Enter a reply email, a subject of at least 3 characters and a description of at least 10 characters.",
      );
      return;
    }
    const fingerprint = JSON.stringify([email, subject, description]);
    const requestId =
      ticket.current?.fingerprint === fingerprint
        ? ticket.current.requestId
        : crypto.randomUUID();
    ticket.current = { fingerprint, requestId };
    inFlight.current = true;
    setSending(true);
    setError("");
    try {
      await unwrapCommand(
        commands.sendSupportTicket({
          email,
          subject,
          description,
          request_id: requestId,
        }),
      );
      ticket.current = null;
      setSent(true);
      setShowForm(false);
    } catch (failure) {
      const message =
        failure instanceof Error
          ? failure.message
          : "Unable to send your ticket. Try again.";
      setError(message);
      toast.error({
        title: "Ticket could not be sent",
        body: message,
        persist: false,
      });
    } finally {
      inFlight.current = false;
      setSending(false);
    }
  }

  useEffect(() => {
    if (open) panel.current?.focus();
  }, [open]);

  return (
    <section
      className="rounded-xl border bg-card"
      aria-labelledby="support-chat"
    >
      <div className="flex flex-wrap items-center justify-between gap-3 p-5">
        <div>
          <h2 id="support-chat" className="m-0 text-xl">
            Contact tech support
          </h2>
          <p className="mt-1 mb-0 text-sm text-muted-foreground">
            Report a problem or share feedback. We’ll reply by email.
          </p>
        </div>
        <Button
          onClick={() => setOpen(!open)}
          aria-expanded={open}
          aria-controls="support-chat-panel"
        >
          {open ? <X size={18} /> : <MessageCircle size={18} />}
          {open ? "Close chat" : "Open support chat"}
        </Button>
      </div>
      <section
        ref={panel}
        tabIndex={-1}
        hidden={!open}
        id="support-chat-panel"
        aria-label="Support chat"
        className="space-y-4 border-t p-5"
      >
        <p className="m-0 w-fit rounded-xl rounded-tl-sm bg-muted px-4 py-3">
          Hi! Create a support ticket and tell us how we can help.
        </p>
        {sent && (
          <p role="status" className="text-sm text-foreground">
            Ticket sent. Look for a reply at the email address you provided.
          </p>
        )}
        {!showForm && (
          <Button
            variant="outline"
            onClick={() => {
              setSent(false);
              setShowForm(true);
            }}
          >
            Create support ticket
          </Button>
        )}
        {showForm && (
          <form
            onSubmit={send}
            className="grid max-w-2xl gap-4 rounded-lg border bg-background p-4 sm:p-5"
          >
            <label className="grid gap-1.5 text-sm font-medium">
              Reply email
              <input
                className={field}
                name="email"
                type="email"
                required
                maxLength={254}
                autoComplete="email"
              />
            </label>
            <label className="grid gap-1.5 text-sm font-medium">
              Subject
              <input
                className={field}
                name="subject"
                required
                minLength={3}
                maxLength={250}
              />
            </label>
            <label className="grid gap-1.5 text-sm font-medium">
              Description
              <span className="font-normal text-muted-foreground">
                Describe what happened. Leave out passwords, payment details and
                customer records.
              </span>
              <textarea
                className={field}
                name="description"
                required
                minLength={10}
                maxLength={8000}
                rows={5}
              />
            </label>
            {error && (
              <p className="m-0 text-sm text-destructive" role="alert">
                {error}
              </p>
            )}
            <div className="flex flex-wrap justify-end gap-2">
              <Button
                type="button"
                variant="outline"
                disabled={sending}
                onClick={() => {
                  setError("");
                  setShowForm(false);
                }}
              >
                Cancel
              </Button>
              <Button type="submit" disabled={sending}>
                {sending ? "Sending…" : "Send ticket"}
              </Button>
            </div>
          </form>
        )}
      </section>
    </section>
  );
}
