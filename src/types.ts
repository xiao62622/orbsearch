export interface VpnStatus {
  available: boolean;
  connected: boolean;
  ready: boolean;
}

export type SearchEngine =
  | "aggregate"
  | "google"
  | "bing"
  | "baidu"
  | "duckduckgo"
  | "mojeek"
  | "sogou";

export interface ProviderSettings {
  searchEngine: SearchEngine;
  searchApiUrl: string;
  summaryApiUrl: string;
  summaryModel: string;
  safetyApiUrl: string;
  appProxyUrl?: string;
  resultsPerPage: number;
  searchAssistantEnabled: boolean;
  researchEnabled: boolean;
  researchApiUrl: string;
  researchModel: string;
}

export interface SettingsView {
  settings: ProviderSettings;
  searchKeyConfigured: boolean;
  summaryKeyConfigured: boolean;
  safetyKeyConfigured: boolean;
}

export interface SearchResult {
  id: string;
  title: string;
  url: string;
  snippet: string;
  provider: string;
  region?: SearchRegion;
}

export type SearchRegion = "domestic" | "international";

export interface SearchPage {
  results: SearchResult[];
  page: number;
  pageSize: number;
  hasMore: boolean;
  assistant?: SearchAssistantInfo | null;
  notice?: string | null;
}

export interface SearchAssistantInfo {
  intent: string;
  label: string;
}

export type RiskLevel = "safe" | "suspicious" | "dangerous";

export interface SafetyReport {
  url: string;
  level: RiskLevel;
  reasons: string[];
  source: string;
}

export interface Article {
  title: string;
  url: string;
  siteName: string;
  markdown: string;
  wordCount: number;
  summary: string | null;
}

export type KeyKind = "search" | "summary" | "safety";
export type ExportFormat = "markdown" | "html";
