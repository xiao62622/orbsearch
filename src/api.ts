import { invoke } from "@tauri-apps/api/core";
import { save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  Article,
  ExportFormat,
  KeyKind,
  ProviderSettings,
  SearchResult,
  SettingsView,
} from "./types";

export function isTauriRuntime() {
  return "__TAURI_INTERNALS__" in window;
}

export function search(query: string, limit = 8): Promise<SearchResult[]> {
  return invoke<SearchResult[]>("search", { query, limit });
}

export function fetchArticle(url: string): Promise<Article> {
  return invoke<Article>("fetch_article", { url });
}

export function summarizeArticle(article: Article): Promise<string> {
  return invoke<string>("summarize_article", { article });
}

export function getSettings(): Promise<SettingsView> {
  return invoke<SettingsView>("get_settings");
}

export function saveProviderSettings(
  settings: ProviderSettings,
  searchApiKey?: string,
  summaryApiKey?: string,
): Promise<SettingsView> {
  return invoke<SettingsView>("save_provider_settings", {
    settings,
    searchApiKey: searchApiKey || null,
    summaryApiKey: summaryApiKey || null,
  });
}

export function clearApiKey(kind: KeyKind): Promise<SettingsView> {
  return invoke<SettingsView>("clear_api_key", { kind });
}

export function getRecentSearches(): Promise<string[]> {
  return invoke<string[]>("recent_searches");
}

export function setWindowShape(collapsed: boolean): Promise<void> {
  return invoke<void>("set_window_shape", { collapsed });
}

export function saveArticle(
  path: string,
  article: Article,
  format: ExportFormat,
): Promise<string> {
  return invoke<string>("save_article", { path, article, format });
}

export async function chooseExportPath(
  title: string,
  format: ExportFormat,
): Promise<string | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  const extension = format === "markdown" ? "md" : "html";
  return save({
    title: format === "markdown" ? "保存 Markdown" : "保存 HTML",
    defaultPath: `${title}.${extension}`,
    filters: [
      {
        name: format === "markdown" ? "Markdown" : "HTML",
        extensions: [extension],
      },
    ],
  });
}

export async function openOriginal(url: string): Promise<void> {
  const parsed = new URL(url);
  if (!["http:", "https:"].includes(parsed.protocol)) {
    throw new Error("unsupported URL");
  }
  await openUrl(parsed.toString());
}
