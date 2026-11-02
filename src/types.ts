export interface ProviderSettings {
  searchApiUrl: string;
  summaryApiUrl: string;
  summaryModel: string;
}

export interface SettingsView {
  settings: ProviderSettings;
  searchKeyConfigured: boolean;
  summaryKeyConfigured: boolean;
}

export interface SearchResult {
  id: string;
  title: string;
  url: string;
  snippet: string;
  provider: string;
}

export interface Article {
  title: string;
  url: string;
  siteName: string;
  markdown: string;
  wordCount: number;
  summary: string | null;
}

export type KeyKind = "searchApi" | "summaryApi";
export type ExportFormat = "markdown" | "html";
