import { invoke } from "@tauri-apps/api/core";

type SupportArticle = {
  title: string;
  url: string;
  before: string;
  matched: string;
  after: string;
};

// Kept out of the shared IPC client so release builds can drop both commands.
export const supportDocsApi = {
  search: (query: string) =>
    invoke<SupportArticle[]>("search_support_docs", { query }),
  open: (url: string) => invoke<null>("open_support_doc", { url }),
};
