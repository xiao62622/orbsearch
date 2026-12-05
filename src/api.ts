import { invoke } from "@tauri-apps/api/core";
import {
  disable as disableAutostart,
  enable as enableAutostart,
  isEnabled as isAutostartEnabled,
} from "@tauri-apps/plugin-autostart";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  Article,
  ExportFormat,
  KeyKind,
  ProviderSettings,
  SafetyReport,
  SearchPage,
  SearchResult,
  SettingsView,
  VpnStatus,
} from "./types";

export function isTauriRuntime() {
  return "__TAURI_INTERNALS__" in window;
}

export function getAutostartEnabled(): Promise<boolean> {
  return isAutostartEnabled();
}

export function setAutostartEnabled(enabled: boolean): Promise<void> {
  return enabled ? enableAutostart() : disableAutostart();
}

export function search(
  query: string,
  page = 1,
  pageSize = 8,
): Promise<SearchPage> {
  return invoke<SearchPage>("search", {
    query,
    page,
    limit: pageSize,
  });
}

export function getSearchSuggestions(query: string): Promise<string[]> {
  return invoke<string[]>("search_suggestions", { query });
}

export function recordSearch(query: string): Promise<void> {
  return invoke<void>("record_search", { query });
}

export function fetchArticle(url: string): Promise<Article> {
  return invoke<Article>("fetch_article", { url });
}

export function checkUrlSafety(urls: string[]): Promise<SafetyReport[]> {
  return invoke<SafetyReport[]>("check_url_safety", { urls });
}

export async function confirmDangerousOpen(
  url: string,
  reasons: string[],
): Promise<boolean> {
  const message = [
    "这个链接被标记为高风险：",
    ...reasons.map((reason) => `· ${reason}`),
    "",
    url,
    "",
    "仍要打开吗？",
  ].join("\n");

  if (!isTauriRuntime()) {
    return window.confirm(message);
  }
  return ask(message, { title: "安全提示", kind: "warning" });
}

export function summarizeArticle(article: Article): Promise<string> {
  return invoke<string>("summarize_article", { article });
}

export function getSettings(): Promise<SettingsView> {
  return invoke<SettingsView>("get_settings");
}

export function getVpnStatus(): Promise<VpnStatus> {
  return invoke<VpnStatus>("vpn_status");
}

export function setVpnConnection(connect: boolean, server: string): Promise<VpnStatus> {
  return invoke<VpnStatus>("set_vpn_connection", { connect, server });
}

export function saveProviderSettings(
  settings: ProviderSettings,
  searchApiKey?: string,
  summaryApiKey?: string,
  safetyApiKey?: string,
): Promise<SettingsView> {
  return invoke<SettingsView>("save_provider_settings", {
    settings,
    searchApiKey: searchApiKey || null,
    summaryApiKey: summaryApiKey || null,
    safetyApiKey: safetyApiKey || null,
  });
}

export function clearApiKey(kind: KeyKind): Promise<SettingsView> {
  return invoke<SettingsView>("clear_api_key", { kind });
}

export function getRecentSearches(): Promise<string[]> {
  return invoke<string[]>("recent_searches");
}

export function deleteRecentSearch(query: string): Promise<string[]> {
  return invoke<string[]>("delete_recent_search", { query });
}

export function clearRecentSearches(): Promise<string[]> {
  return invoke<string[]>("clear_recent_searches");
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

export function openWebsite(url: string): Promise<void> {
  return invoke<void>("open_website", { url });
}

export async function openOriginal(url: string): Promise<void> {
  const parsed = new URL(url);
  if (!["http:", "https:"].includes(parsed.protocol)) {
    throw new Error("unsupported URL");
  }
  if (isTauriRuntime()) {
    await openUrl(parsed.href);
  } else {
    window.open(parsed.href, "_blank", "noopener,noreferrer");
  }
}
