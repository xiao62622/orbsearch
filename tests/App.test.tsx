import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

const apiMocks = vi.hoisted(() => ({
  chooseExportPath: vi.fn(),
  clearApiKey: vi.fn(),
  fetchArticle: vi.fn(),
  getRecentSearches: vi.fn(),
  getSettings: vi.fn(),
  openOriginal: vi.fn(),
  saveArticle: vi.fn(),
  saveProviderSettings: vi.fn(),
  search: vi.fn(),
  setWindowShape: vi.fn(),
  summarizeArticle: vi.fn(),
  isTauriRuntime: vi.fn(() => false),
}));

vi.mock("../src/api", () => apiMocks);

import App from "../src/App";
import type { Article, SearchResult } from "../src/types";

const result: SearchResult = {
  id: "result-1",
  title: "Tauri application architecture",
  url: "https://example.com/tauri",
  snippet: "A practical overview of Tauri desktop application architecture.",
  provider: "Configured Search API",
};

const article: Article = {
  title: "Tauri application architecture",
  url: "https://example.com/tauri",
  siteName: "Example Journal",
  markdown:
    "Tauri keeps the native shell small while delegating interface work to the webview.\n\nA provider supplies the public page text.",
  wordCount: 21,
  summary: null,
};

beforeEach(() => {
  vi.clearAllMocks();
  apiMocks.getRecentSearches.mockResolvedValue([]);
  apiMocks.search.mockResolvedValue([result]);
  apiMocks.fetchArticle.mockResolvedValue(article);
  apiMocks.summarizeArticle.mockResolvedValue("A concise generated summary.");
  apiMocks.chooseExportPath.mockImplementation(
    (title: string, format: "markdown" | "html") =>
      Promise.resolve(
        `C:\\exports\\${title}.${format === "markdown" ? "md" : "html"}`,
      ),
  );
  apiMocks.saveArticle.mockImplementation((path: string) =>
    Promise.resolve(path),
  );
  apiMocks.openOriginal.mockResolvedValue(undefined);
  apiMocks.getSettings.mockResolvedValue({
    settings: {
      searchApiUrl: "https://search.example.com",
      summaryApiUrl: "",
      summaryModel: "",
    },
    searchKeyConfigured: false,
    summaryKeyConfigured: false,
  });
  apiMocks.saveProviderSettings.mockResolvedValue({
    settings: {
      searchApiUrl: "https://search.example.com",
      summaryApiUrl: "",
      summaryModel: "",
    },
    searchKeyConfigured: true,
    summaryKeyConfigured: false,
  });
});

describe("OrbSearch", () => {
  it("opens the compact panel from the floating orb", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    expect(
      screen.getByRole("region", { name: "OrbSearch 搜索面板" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("searchbox", { name: "搜索关键词" })).toHaveFocus();
  });

  it("searches, opens a result, summarizes, and exports Markdown", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    const searchbox = screen.getByRole("searchbox", { name: "搜索关键词" });
    await user.type(searchbox, "tauri architecture{Enter}");

    expect(await screen.findByText(result.title)).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: "阅读 Tauri application architecture",
      }),
    );

    expect(
      await screen.findByRole("heading", { level: 1, name: article.title }),
    ).toBeInTheDocument();
    expect(screen.getByText("Example Journal")).toBeInTheDocument();
    expect(
      screen.getByText(/delegating interface work to the webview/i),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "打开原网页" }));
    expect(apiMocks.openOriginal).toHaveBeenCalledWith(article.url);

    await user.click(screen.getByRole("button", { name: "生成摘要" }));
    expect(
      await screen.findByText("A concise generated summary."),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "保存为 Markdown" }));
    expect(apiMocks.chooseExportPath).toHaveBeenCalledWith(
      "Tauri application architecture",
      "markdown",
    );
    expect(apiMocks.saveArticle).toHaveBeenCalledWith(
      "C:\\exports\\Tauri application architecture.md",
      article,
      "markdown",
    );
    expect(
      await screen.findByText("已保存 Tauri application architecture.md"),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "保存为 HTML" }));
    expect(apiMocks.saveArticle).toHaveBeenCalledWith(
      "C:\\exports\\Tauri application architecture.html",
      article,
      "html",
    );
  });

  it("saves provider endpoint and API key through separate fields", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.click(screen.getByRole("button", { name: "打开设置" }));

    const settings = screen.getByRole("region", {
      name: "OrbSearch 搜索面板",
    });
    expect(
      within(settings).getByRole("heading", { name: "Provider 设置" }),
    ).toBeInTheDocument();

    await user.type(
      within(settings).getByPlaceholderText(
        "https://api.example.com/search",
      ),
      "https://search.example.com",
    );
    const searchKey = within(settings).getByLabelText("Search API Key");
    await user.type(searchKey, "session-key");
    await user.click(
      within(settings).getByRole("button", { name: "保存设置" }),
    );

    expect(apiMocks.saveProviderSettings).toHaveBeenCalledWith(
      {
        searchApiUrl: "https://search.example.com",
        summaryApiUrl: "",
        summaryModel: "",
      },
      "session-key",
      undefined,
    );
    expect(await screen.findByText("设置已保存")).toBeInTheDocument();
  });
});
