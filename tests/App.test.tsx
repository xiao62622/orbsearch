import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

const apiMocks = vi.hoisted(() => ({
  checkUrlSafety: vi.fn(),
  chooseExportPath: vi.fn(),
  clearApiKey: vi.fn(),
  clearRecentSearches: vi.fn(),
  confirmDangerousOpen: vi.fn(),
  deleteRecentSearch: vi.fn(),
  fetchArticle: vi.fn(),
  getAutostartEnabled: vi.fn(),
  getRecentSearches: vi.fn(),
  getSearchSuggestions: vi.fn(),
  getSettings: vi.fn(),
  getVpnStatus: vi.fn(),
  setVpnConnection: vi.fn(),
  openOriginal: vi.fn(),
  openWebsite: vi.fn(),
  recordSearch: vi.fn(),
  saveArticle: vi.fn(),
  saveProviderSettings: vi.fn(),
  search: vi.fn(),
  setAutostartEnabled: vi.fn(),
  setWindowShape: vi.fn(),
  summarizeArticle: vi.fn(),
  isTauriRuntime: vi.fn(() => false),
}));

const windowMocks = vi.hoisted(() => ({
  close: vi.fn(),
  setSize: vi.fn(),
  show: vi.fn(),
  startDragging: vi.fn(),
}));

vi.mock("../src/api", () => apiMocks);
vi.mock("@tauri-apps/api/window", () => ({
  LogicalSize: class LogicalSize {
    constructor(
      public width: number,
      public height: number,
    ) {}
  },
  getCurrentWindow: () => windowMocks,
}));

import App from "../src/App";
import { MarkdownReader } from "../src/components/MarkdownReader";
import type { Article, SafetyReport, SearchPage, SearchResult, SettingsView } from "../src/types";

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

function pendingRequest<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason: Error) => void;
  const promise = new Promise<T>((accept, fail) => {
    resolve = accept;
    reject = fail;
  });
  return { promise, resolve, reject };
}

beforeEach(() => {
  vi.clearAllMocks();
  apiMocks.isTauriRuntime.mockReturnValue(false);
  apiMocks.getVpnStatus.mockResolvedValue({ available: true, connected: false, ready: false });
  apiMocks.getRecentSearches.mockResolvedValue([]);
  apiMocks.getSearchSuggestions.mockResolvedValue([]);
  apiMocks.deleteRecentSearch.mockResolvedValue([]);
  apiMocks.clearRecentSearches.mockResolvedValue([]);
  apiMocks.recordSearch.mockResolvedValue(undefined);
  apiMocks.getAutostartEnabled.mockResolvedValue(false);
  apiMocks.setAutostartEnabled.mockResolvedValue(undefined);
  apiMocks.search.mockResolvedValue({
    results: [result],
    page: 1,
    pageSize: 8,
    hasMore: false,
  });
  apiMocks.checkUrlSafety.mockImplementation((urls: string[]) =>
    Promise.resolve(
      urls.map((url) => ({
        url,
        level: "safe" as const,
        reasons: [],
        source: "local",
      })),
    ),
  );
  apiMocks.confirmDangerousOpen.mockResolvedValue(true);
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
  apiMocks.openWebsite.mockResolvedValue(undefined);
  apiMocks.getSettings.mockResolvedValue({
    settings: {
      searchEngine: "aggregate",
      searchApiUrl: "https://search.example.com",
      summaryApiUrl: "",
      summaryModel: "",
      safetyApiUrl: "",
      resultsPerPage: 8,
      searchAssistantEnabled: true,
      researchEnabled: false,
      researchApiUrl: "",
      researchModel: "",
    },
    searchKeyConfigured: false,
    summaryKeyConfigured: false,
    safetyKeyConfigured: false,
  });
  apiMocks.saveProviderSettings.mockResolvedValue({
    settings: {
      searchEngine: "aggregate",
      searchApiUrl: "https://search.example.com",
      summaryApiUrl: "",
      summaryModel: "",
      safetyApiUrl: "",
      resultsPerPage: 8,
      searchAssistantEnabled: true,
      researchEnabled: false,
      researchApiUrl: "",
      researchModel: "",
    },
    searchKeyConfigured: true,
    summaryKeyConfigured: false,
    safetyKeyConfigured: false,
  });
  windowMocks.close.mockResolvedValue(undefined);
  windowMocks.setSize.mockResolvedValue(undefined);
  windowMocks.show.mockResolvedValue(undefined);
  windowMocks.startDragging.mockResolvedValue(undefined);
});

describe("OrbSearch", () => {
  it("opens the compact panel from the floating orb", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    expect(
      screen.getByRole("region", { name: "OrbSearch 搜索面板" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "搜索关键词" })).toHaveFocus();
  });

  it("waits for the desktop window before playing each entrance", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    const showOrb = pendingRequest<void>();
    const expandShape = pendingRequest<void>();
    windowMocks.show.mockReturnValueOnce(showOrb.promise);
    apiMocks.setWindowShape.mockResolvedValueOnce(undefined).mockReturnValueOnce(expandShape.promise);
    const user = userEvent.setup();
    render(<App />);

    await waitFor(() => expect(windowMocks.show).toHaveBeenCalledTimes(1));
    expect(screen.getByRole("main")).toHaveAttribute("data-window-ready", "false");
    await act(async () => showOrb.resolve());
    expect(screen.getByRole("main")).toHaveAttribute("data-window-ready", "true");

    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    expect(apiMocks.setWindowShape).toHaveBeenLastCalledWith(false);
    expect(windowMocks.show).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("main")).toHaveAttribute("data-window-ready", "false");
    await act(async () => expandShape.resolve());
    expect(windowMocks.show).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("main")).toHaveAttribute("data-window-ready", "true");
  });

  it("shows VPN routing as active only after Windows confirms the routes", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    const offline = { available: true, connected: false, ready: false };
    const ready = { available: true, connected: true, ready: true };
    apiMocks.setVpnConnection.mockImplementation(async (connect: boolean, server: string) => {
      if (connect && !server) throw new Error("首次连接需要填写 VPN 服务器地址。");
      const state = connect ? ready : offline;
      apiMocks.getVpnStatus.mockResolvedValue(state);
      return state;
    });
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.click(screen.getByRole("button", { name: "打开设置" }));
    const panel = within(await screen.findByRole("region", { name: "VPN 分流" }));
    expect(await panel.findByText("未连接")).toBeVisible();
    await user.click(panel.getByRole("button", { name: "连接并启用分流" }));
    expect(await panel.findByRole("alert")).toHaveTextContent("服务器地址");
    await user.type(panel.getByLabelText("IKEv2 服务器"), "vpn.example.org");
    await user.click(panel.getByRole("button", { name: "连接并启用分流" }));
    expect(await panel.findByText("分流已启用")).toBeVisible();
    expect(apiMocks.setVpnConnection).toHaveBeenCalledWith(true, "vpn.example.org");
    await user.click(panel.getByRole("button", { name: "断开 VPN" }));
    expect(await panel.findByText("未连接")).toBeVisible();
  });

  it("keeps window controls in the header and puts autostart in settings", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    expect(
      screen.getByRole("button", { name: "收起搜索面板" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "关闭 OrbSearch" }),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "打开设置" }));
    expect(
      await screen.findByRole("button", { name: "开启开机自启动" }),
    ).toBeInTheDocument();
  });

  it("drags the orb, toggles autostart, and closes the window", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    apiMocks.getAutostartEnabled
      .mockResolvedValueOnce(false)
      .mockResolvedValueOnce(true);
    const user = userEvent.setup();
    render(<App />);

    const orb = screen.getByRole("button", { name: "打开 OrbSearch" });
    orb.setPointerCapture = vi.fn();
    orb.hasPointerCapture = vi.fn(() => true);
    orb.releasePointerCapture = vi.fn();
    fireEvent.pointerDown(orb, {
      button: 0,
      clientX: 10,
      clientY: 10,
      pointerId: 1,
    });
    fireEvent.pointerMove(orb, {
      clientX: 20,
      clientY: 20,
      pointerId: 1,
    });
    expect(windowMocks.startDragging).toHaveBeenCalledTimes(1);

    await user.click(orb);
    await user.click(screen.getByRole("button", { name: "打开设置" }));
    const autostart = await screen.findByRole("button", {
      name: "开启开机自启动",
    });
    await waitFor(() => expect(autostart).toBeEnabled());
    await user.click(autostart);
    expect(apiMocks.setAutostartEnabled).toHaveBeenCalledWith(true);

    await user.click(
      screen.getByRole("button", { name: "关闭 OrbSearch" }),
    );
    expect(windowMocks.close).toHaveBeenCalledTimes(1);
  });

  it("searches, opens a result, summarizes, and exports Markdown", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    const searchbox = screen.getByRole("combobox", { name: "搜索关键词" });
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
    expect(apiMocks.openWebsite).toHaveBeenCalledWith(article.url);
    expect(apiMocks.openOriginal).not.toHaveBeenCalled();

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

  it("locks both export formats until the dialog is cancelled or the write finishes", async () => {
    const dialog = pendingRequest<string | null>();
    const write = pendingRequest<string>();
    apiMocks.chooseExportPath.mockReturnValueOnce(dialog.promise);
    apiMocks.saveArticle.mockReturnValueOnce(write.promise);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(screen.getByRole("combobox"), "tauri{Enter}");
    await user.click(await screen.findByRole("button", { name: `阅读 ${result.title}` }));

    const markdown = await screen.findByRole("button", { name: "保存为 Markdown" });
    const html = screen.getByRole("button", { name: "保存为 HTML" });
    await user.click(markdown);
    expect(markdown).toHaveAttribute("aria-busy", "true");
    expect(markdown).toBeDisabled();
    expect(html).toBeDisabled();
    await user.click(html);
    expect(apiMocks.chooseExportPath).toHaveBeenCalledTimes(1);

    await act(async () => dialog.resolve(null));
    expect(markdown).toBeEnabled();
    expect(html).toBeEnabled();
    expect(apiMocks.saveArticle).not.toHaveBeenCalled();

    await user.click(html);
    expect(html).toHaveAttribute("aria-busy", "true");
    expect(markdown).toBeDisabled();
    await act(async () => write.reject(new Error("disk full")));
    expect(await screen.findByText("操作未完成，请稍后重试。")).toBeVisible();
    expect(markdown).toBeEnabled();
    expect(html).toBeEnabled();
  });

  it("updates search results while typing and resets for an empty query", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    const searchbox = screen.getByRole("combobox", {
      name: "搜索关键词",
    });
    await user.type(searchbox, "tauri architecture");

    expect(await screen.findByText(result.title)).toBeInTheDocument();
    expect(apiMocks.search).toHaveBeenCalledWith(
      "tauri architecture",
      1,
      8,
    );

    await user.clear(searchbox);

    expect(screen.queryByText(result.title)).not.toBeInTheDocument();
    expect(screen.getByText("从一个问题开始")).toBeInTheDocument();
  });

  it.each([250, 1300])(
    "uses the pending live search when Enter is pressed after %i ms",
    async (waitBeforeEnter) => {
      vi.useFakeTimers();
      try {
        apiMocks.isTauriRuntime.mockReturnValue(true);
        let completeSearch!: (page: SearchPage) => void;
        apiMocks.search.mockReturnValueOnce(new Promise<SearchPage>((resolve) => {
          completeSearch = resolve;
        }));
        render(<App />);
        await act(async () => {
          fireEvent.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
        });
        const input = screen.getByRole("combobox", { name: "搜索关键词" });
        fireEvent.change(input, { target: { value: "tauri " } });
        await act(() => vi.advanceTimersByTimeAsync(waitBeforeEnter));
        expect(apiMocks.search.mock.calls).toEqual([["tauri", 1, 8]]);

        fireEvent.keyDown(input, { key: "Enter" });
        expect(input).toHaveValue("tauri");
        expect(apiMocks.search).toHaveBeenCalledTimes(1);
        await act(async () => {
          completeSearch({ results: [result], page: 1, pageSize: 8, hasMore: false });
        });
        await act(() => vi.advanceTimersByTimeAsync(1300));

        expect(screen.getByText(result.title)).toBeInTheDocument();
        expect(apiMocks.search).toHaveBeenCalledTimes(1);
        expect(apiMocks.recordSearch.mock.calls).toEqual([["tauri"]]);
        expect(apiMocks.checkUrlSafety).toHaveBeenCalledTimes(1);
      } finally {
        vi.useRealTimers();
      }
    },
  );

  it("combines local and online suggestions and searches a keyboard selection once", async () => {
    vi.useFakeTimers();
    try {
      apiMocks.isTauriRuntime.mockReturnValue(true);
      apiMocks.getRecentSearches.mockResolvedValue(["Tauri guides", "Python"]);
      apiMocks.getSearchSuggestions.mockResolvedValue(["tauri guides", "tauri plugins"]);
      render(<App />);
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
      });
      const input = screen.getByRole("combobox", { name: "搜索关键词" });
      fireEvent.change(input, { target: { value: "tau" } });
      fireEvent.change(input, { target: { value: "tauri" } });

      const suggestions = within(screen.getByRole("listbox", { name: "搜索建议" }));
      expect(suggestions.getAllByRole("option").map((option) => option.textContent)).toEqual([
        "tauri",
        "Tauri guides",
      ]);
      expect(apiMocks.getSearchSuggestions).not.toHaveBeenCalled();
      await act(() => vi.advanceTimersByTimeAsync(250));
      expect(suggestions.getAllByRole("option").map((option) => option.textContent)).toEqual([
        "tauri",
        "Tauri guides",
        "tauri plugins",
      ]);
      expect(apiMocks.getSearchSuggestions.mock.calls).toEqual([["tauri"]]);

      fireEvent.keyDown(input, { key: "ArrowDown" });
      fireEvent.keyDown(input, { key: "ArrowDown" });
      const selected = suggestions.getByRole("option", { name: "Tauri guides", selected: true });
      expect(input).toHaveAttribute("aria-activedescendant", selected.id);
      fireEvent.keyDown(input, { key: "Enter" });
      await act(() => vi.advanceTimersByTimeAsync(250));

      expect(input).toHaveValue("Tauri guides");
      expect(input).toHaveAttribute("aria-expanded", "false");
      expect(apiMocks.search.mock.calls.filter(([query]) => query === "Tauri guides")).toEqual([
        ["Tauri guides", 1, 8],
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("closes suggestions with Escape, and supports selecting one with the mouse", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    apiMocks.getSearchSuggestions.mockResolvedValue(["重庆天气"]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    const input = screen.getByRole("combobox", { name: "搜索关键词" });
    await user.type(input, "重庆");
    await user.keyboard("{Escape}");
    expect(input).toHaveFocus();
    expect(input).toHaveValue("重庆");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();

    await user.click(input);
    await user.click(await screen.findByRole("option", { name: "重庆天气" }));
    expect(input).toHaveValue("重庆天气");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(apiMocks.search).toHaveBeenCalledWith("重庆天气", 1, 8);

    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: "打开 OrbSearch" })).toBeVisible();
  });

  it("keeps the current suggestions when an older lookup finishes late", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    let finishOlderLookup!: (terms: string[]) => void;
    apiMocks.getSearchSuggestions
      .mockReturnValueOnce(new Promise<string[]>((resolve) => {
        finishOlderLookup = resolve;
      }))
      .mockResolvedValueOnce(["重庆天气"]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    const input = screen.getByRole("combobox", { name: "搜索关键词" });
    await user.type(input, "重");
    await waitFor(() => expect(apiMocks.getSearchSuggestions).toHaveBeenCalledWith("重"));
    await user.type(input, "庆");
    expect(await screen.findByRole("option", { name: "重庆天气" })).toBeVisible();

    await act(async () => finishOlderLookup(["重新开始"]));
    expect(screen.getByRole("option", { name: "重庆天气" })).toBeVisible();
    expect(screen.queryByRole("option", { name: "重新开始" })).not.toBeInTheDocument();
  });

  it("waits for Chinese input composition before searching or showing suggestions", async () => {
    vi.useFakeTimers();
    try {
      apiMocks.isTauriRuntime.mockReturnValue(true);
      render(<App />);
      await act(async () => {
        fireEvent.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
      });
      const input = screen.getByRole("combobox", { name: "搜索关键词" });

      fireEvent.compositionStart(input);
      fireEvent.change(input, { target: { value: "chong" } });
      fireEvent.keyDown(input, { key: "Enter", isComposing: true });
      fireEvent.submit(screen.getByRole("search"));
      await act(() => vi.advanceTimersByTimeAsync(250));
      expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
      expect(apiMocks.search).not.toHaveBeenCalled();
      expect(apiMocks.getSearchSuggestions).not.toHaveBeenCalled();

      fireEvent.change(input, { target: { value: "重庆" } });
      fireEvent.compositionEnd(input, { data: "重庆" });
      expect(screen.getByRole("option", { name: "重庆" })).toBeVisible();
      await act(() => vi.advanceTimersByTimeAsync(250));
      expect(apiMocks.search.mock.calls).toEqual([["重庆", 1, 8]]);
      expect(apiMocks.getSearchSuggestions.mock.calls).toEqual([["重庆"]]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("opens result titles in the app and provides a browser button", async () => {
    const sites = [
      { ...result, id: "cn", title: "清华大学", url: "https://www.tsinghua.edu.cn/" },
      { ...result, id: "intl", title: "Python Docs", url: "https://docs.python.org/3/" },
    ];
    apiMocks.search.mockResolvedValue({ results: sites, page: 1, pageSize: 8, hasMore: false });
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(screen.getByRole("combobox"), "网站");

    for (const site of sites) {
      await user.click(
        await screen.findByRole("button", { name: `在应用内打开 ${site.title}` }),
      );
      expect(apiMocks.openWebsite).toHaveBeenCalledWith(site.url);
    }
    expect(apiMocks.openOriginal).not.toHaveBeenCalled();
    expect(apiMocks.fetchArticle).not.toHaveBeenCalled();

    for (const site of sites) {
      await user.click(
        screen.getByRole("button", { name: `在浏览器中打开 ${site.title}` }),
      );
      expect(apiMocks.openOriginal).toHaveBeenCalledWith(site.url);
    }
    expect(apiMocks.openWebsite).toHaveBeenCalledTimes(sites.length);
  });

  it("marks the external browser button busy and allows retrying a failed launch", async () => {
    const launch = pendingRequest<void>();
    apiMocks.openOriginal.mockReturnValueOnce(launch.promise);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(screen.getByRole("combobox"), "tauri{Enter}");
    const browser = await screen.findByRole("button", { name: `在浏览器中打开 ${result.title}` });
    await user.click(browser);

    expect(browser).toHaveAttribute("aria-busy", "true");
    expect(browser).toBeDisabled();
    await user.click(browser);
    expect(apiMocks.openOriginal).toHaveBeenCalledTimes(1);
    await act(async () => launch.reject(new Error("browser unavailable")));
    expect(await screen.findByText("无法在浏览器中打开网页。")).toBeVisible();
    expect(browser).toBeEnabled();
    await user.click(browser);
    expect(apiMocks.openOriginal).toHaveBeenCalledTimes(2);
  });

  it("keeps search results available when the in-app window cannot open", async () => {
    apiMocks.openWebsite.mockRejectedValueOnce(new Error("window creation failed"));
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(screen.getByRole("combobox"), "tauri architecture");
    await user.click(
      await screen.findByRole("button", { name: `在应用内打开 ${result.title}` }),
    );

    expect(await screen.findByText("无法在应用内打开网页。")).toBeInTheDocument();
    expect(apiMocks.openOriginal).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: `在浏览器中打开 ${result.title}` }),
    ).toBeEnabled();
  });

  it.each(["safe", "dangerous"] as const)(
    "waits for a pending safety check before opening a %s result",
    async (level) => {
      let finishCheck!: (reports: SafetyReport[]) => void;
      apiMocks.checkUrlSafety.mockReturnValueOnce(
        new Promise<SafetyReport[]>((resolve) => {
          finishCheck = resolve;
        }),
      );
      apiMocks.confirmDangerousOpen.mockResolvedValue(false);
      const user = userEvent.setup();
      render(<App />);
      await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
      await user.type(screen.getByRole("combobox"), "tauri architecture");

      const websiteButton = await screen.findByRole("button", {
        name: `在应用内打开 ${result.title}`,
      });
      expect(websiteButton).toBeEnabled();
      await user.click(websiteButton);
      expect(websiteButton).toBeDisabled();
      expect(screen.getByText("正在检查链接安全性…")).toBeInTheDocument();
      await user.click(websiteButton);
      expect(apiMocks.openWebsite).not.toHaveBeenCalled();
      expect(apiMocks.confirmDangerousOpen).not.toHaveBeenCalled();

      const reasons = level === "dangerous" ? ["安全浏览库标记为钓鱼"] : [];
      finishCheck([{ url: result.url, level, reasons, source: "remote" }]);
      await waitFor(() => expect(websiteButton).toBeEnabled());
      if (level === "dangerous") {
        expect(apiMocks.confirmDangerousOpen).toHaveBeenCalledExactlyOnceWith(
          result.url,
          reasons,
        );
        expect(apiMocks.openWebsite).not.toHaveBeenCalled();
      } else {
        expect(apiMocks.confirmDangerousOpen).not.toHaveBeenCalled();
        expect(apiMocks.openWebsite).toHaveBeenCalledExactlyOnceWith(result.url);
      }
    },
  );

  it.each(["empty", "error"])("opens fallback search in the app on %s", async (outcome) => {
    if (outcome === "error") {
      apiMocks.search.mockRejectedValue(new Error("built-in web search is temporarily unavailable"));
    } else {
      apiMocks.search.mockResolvedValue({ results: [], page: 1, pageSize: 8, hasMore: false });
    }
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    const query = "中文 C++ & Rust";
    await user.type(screen.getByRole("combobox"), query);
    await user.click(await screen.findByRole("button", { name: "百度搜索" }));
    await user.click(screen.getByRole("button", { name: "必应搜索" }));
    await user.click(screen.getByRole("button", { name: "Google 搜索" }));
    const [baidu, bing, google] = apiMocks.openWebsite.mock.calls.map(([url]) => new URL(url));
    expect([baidu.hostname, baidu.searchParams.get("wd")]).toEqual(["www.baidu.com", query]);
    expect([bing.hostname, bing.searchParams.get("q")]).toEqual(["www.bing.com", query]);
    expect([google.hostname, google.searchParams.get("q")]).toEqual(["www.google.com", query]);
    expect(apiMocks.openOriginal).not.toHaveBeenCalled();
  });

  it("uses the configured result count for searches", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    apiMocks.getSettings.mockResolvedValue({
      settings: {
        searchEngine: "aggregate",
        searchApiUrl: "",
        summaryApiUrl: "",
        summaryModel: "",
        safetyApiUrl: "",
        resultsPerPage: 15,
        searchAssistantEnabled: true,
      researchEnabled: false,
      researchApiUrl: "",
      researchModel: "",
      },
      searchKeyConfigured: false,
      summaryKeyConfigured: false,
      safetyKeyConfigured: false,
    });
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri",
    );

    expect(await screen.findByText(result.title)).toBeInTheDocument();
    expect(apiMocks.search).toHaveBeenCalledWith("tauri", 1, 15);
  });

  it("shows the local search assistant strategy", async () => {
    apiMocks.search.mockResolvedValue({
      results: [result],
      page: 1,
      pageSize: 8,
      hasMore: false,
      assistant: {
        intent: "programming",
        label: "技术文档",
      },
    });
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri api",
    );

    expect(
      await screen.findByText("搜索辅助：技术文档优先"),
    ).toBeInTheDocument();
  });

  it("shows when search falls back from the configured API", async () => {
    apiMocks.search.mockResolvedValue({
      results: [result],
      page: 1,
      pageSize: 8,
      hasMore: false,
      notice: "外接搜索 API 未返回可用结果，已自动切换到内置搜索。",
    });
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri",
    );

    expect(
      await screen.findByText(
        "外接搜索 API 未返回可用结果，已自动切换到内置搜索。",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText(result.title)).toBeInTheDocument();
  });

  it("loads the next and previous result pages", async () => {
    const secondResult: SearchResult = {
      ...result,
      id: "result-2",
      title: "Second page result",
      url: "https://example.com/second",
    };
    const secondPage = pendingRequest<SearchPage>();
    apiMocks.search.mockImplementation((_query: string, page: number) =>
      page === 1
        ? Promise.resolve({
            results: [result],
            page: 1,
            pageSize: 8,
            hasMore: true,
          })
        : secondPage.promise,
    );
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri",
    );

    expect(await screen.findByText(result.title)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "下一页" }));

    expect(screen.getByText(result.title)).toBeVisible();
    expect(screen.getByText("正在加载第 2 页…")).toBeVisible();
    await act(async () => {
      secondPage.resolve({
        results: [secondResult],
        page: 2,
        pageSize: 8,
        hasMore: false,
      });
    });
    expect(await screen.findByText(secondResult.title)).toBeInTheDocument();
    expect(apiMocks.search).toHaveBeenCalledWith("tauri", 2, 8);
    expect(screen.getByText("第 2 页")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "上一页" }));

    expect(await screen.findByText(result.title)).toBeInTheDocument();
    expect(screen.getByText("第 1 页")).toBeInTheDocument();
  });

  it("confirms a fresh live result once before allowing a new search", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    const input = screen.getByRole("combobox", { name: "搜索关键词" });
    await user.type(input, "tauri");
    expect(await screen.findByText(result.title)).toBeVisible();

    await user.keyboard("{Enter}");
    expect(apiMocks.search).toHaveBeenCalledTimes(1);
    expect(screen.getByText(result.title)).toBeVisible();

    await user.keyboard("{Enter}");
    expect(apiMocks.search).toHaveBeenCalledTimes(2);
  });

  it("deletes individual search history entries and clears the list", async () => {
    apiMocks.isTauriRuntime.mockReturnValue(true);
    apiMocks.getRecentSearches.mockResolvedValue(["rust", "tauri"]);
    apiMocks.deleteRecentSearch.mockResolvedValue(["rust"]);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));

    expect(await screen.findByText("tauri")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "删除历史记录 tauri" }),
    );

    expect(apiMocks.deleteRecentSearch).toHaveBeenCalledWith("tauri");
    expect(screen.queryByText("tauri")).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "清空搜索历史" }),
    );
    expect(apiMocks.clearRecentSearches).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("rust")).not.toBeInTheDocument();
  });

  it("opens the original page when article extraction fails", async () => {
    apiMocks.fetchArticle.mockRejectedValueOnce(
      new Error("page requires authentication"),
    );
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );
    await user.click(
      await screen.findByRole("button", {
        name: "阅读 Tauri application architecture",
      }),
    );

    expect(
      await screen.findByRole("heading", { name: "无法读取此页面" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "打开原网页" }));

    expect(apiMocks.openWebsite).toHaveBeenCalledWith(result.url);
    expect(apiMocks.openOriginal).not.toHaveBeenCalled();
  });

  it("explains when a page is rendered only by scripts", async () => {
    apiMocks.fetchArticle.mockRejectedValueOnce(
      new Error("page is rendered by JavaScript and exposes no static article text"),
    );
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );
    await user.click(
      await screen.findByRole("button", {
        name: "阅读 Tauri application architecture",
      }),
    );

    expect(
      await screen.findByText(
        "该页面由脚本动态渲染，只能读取静态正文。可以点「打开原网页」查看。",
      ),
    ).toBeInTheDocument();
  });

  it("explains network-level failures instead of a generic error", async () => {
    apiMocks.fetchArticle.mockRejectedValueOnce(
      new Error("provider request failed: could not connect to the remote host"),
    );
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );
    await user.click(
      await screen.findByRole("button", {
        name: "阅读 Tauri application architecture",
      }),
    );

    expect(
      await screen.findByText(
        "无法连接到该站点，可能被站点或网络拦截。可以点「打开原网页」查看。",
      ),
    ).toBeInTheDocument();
  });

  it("resolves relative article links against the source URL", async () => {
    const openOriginal = vi.fn().mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(
      <MarkdownReader
        baseUrl="https://example.com/guides/tauri"
        markdown="[Architecture](/docs/architecture)"
        onOpenOriginal={openOriginal}
      />,
    );

    await user.click(
      screen.getByRole("link", { name: "Architecture" }),
    );

    expect(openOriginal).toHaveBeenCalledWith(
      "https://example.com/docs/architecture",
    );
  });

  it("prevents repeat activation of an article link while its window opens", async () => {
    const launch = pendingRequest<void>();
    apiMocks.openWebsite.mockReturnValueOnce(launch.promise);
    apiMocks.fetchArticle.mockResolvedValueOnce({ ...article, markdown: "[Architecture](/docs)" });
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(screen.getByRole("combobox"), "tauri{Enter}");
    await user.click(await screen.findByRole("button", { name: `阅读 ${result.title}` }));

    const getLink = () => screen.getByRole("link", { name: /Architecture/ });
    await user.click(await screen.findByRole("link", { name: "Architecture" }));
    expect(getLink()).toHaveAttribute("aria-disabled", "true");
    await user.click(getLink());
    expect(apiMocks.openWebsite).toHaveBeenCalledExactlyOnceWith("https://example.com/docs");
    await act(async () => launch.resolve());
    expect(getLink()).not.toHaveAttribute("aria-disabled", "true");
  });

  it("finds text in the article as the find query changes", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );
    await user.click(
      await screen.findByRole("button", {
        name: "阅读 Tauri application architecture",
      }),
    );

    await user.keyboard("{Control>}f{/Control}");
    const findInput = await screen.findByRole("searchbox", {
      name: "在文章中查找",
    });
    expect(findInput).toHaveFocus();

    await user.type(findInput, "webview");
    expect(screen.getByLabelText("匹配数量")).toHaveTextContent("1/1");

    await user.clear(findInput);
    await user.type(findInput, "missing");
    expect(screen.getByLabelText("匹配数量")).toHaveTextContent("无匹配");

    await user.keyboard("{Escape}");
    expect(
      screen.queryByRole("searchbox", { name: "在文章中查找" }),
    ).not.toBeInTheDocument();
    expect(
      screen.getByRole("heading", { level: 1, name: article.title }),
    ).toBeInTheDocument();
  });

  it("marks a risky result and asks before opening it", async () => {
    apiMocks.checkUrlSafety.mockResolvedValue([
      {
        url: result.url,
        level: "dangerous",
        reasons: ["域名疑似冒充 paypal 并诱导登录"],
        source: "local",
      },
    ]);
    apiMocks.confirmDangerousOpen.mockResolvedValue(false);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );

    expect(await screen.findByText("高风险")).toBeInTheDocument();
    expect(await screen.findByText("1 条需注意")).toBeInTheDocument();

    const readerButton = screen.getByRole("button", {
      name: "阅读 Tauri application architecture",
    });
    const websiteButton = screen.getByRole("button", {
      name: `在应用内打开 ${result.title}`,
    });
    const browserButton = screen.getByRole("button", {
      name: `在浏览器中打开 ${result.title}`,
    });
    await user.click(readerButton);
    await user.click(websiteButton);
    await user.click(browserButton);
    expect(apiMocks.confirmDangerousOpen).toHaveBeenCalledWith(result.url, [
      "域名疑似冒充 paypal 并诱导登录",
    ]);
    expect(apiMocks.confirmDangerousOpen).toHaveBeenCalledTimes(3);
    expect(apiMocks.fetchArticle).not.toHaveBeenCalled();
    expect(apiMocks.openWebsite).not.toHaveBeenCalled();
    expect(apiMocks.openOriginal).not.toHaveBeenCalled();

    apiMocks.confirmDangerousOpen.mockResolvedValue(true);
    await user.click(websiteButton);
    expect(apiMocks.openWebsite).toHaveBeenCalledWith(result.url);
    await user.click(browserButton);
    expect(apiMocks.openOriginal).toHaveBeenCalledWith(result.url);
    await user.click(readerButton);
    expect(apiMocks.fetchArticle).toHaveBeenCalledWith(result.url);
  });

  it("keeps safe results unmarked but verified", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );

    expect(await screen.findByTitle("未发现明显风险")).toBeInTheDocument();
    expect(screen.getByText("已检测 1 条")).toBeInTheDocument();
    expect(screen.getByText("未发现风险")).toBeInTheDocument();
    expect(screen.queryByText("高风险")).not.toBeInTheDocument();
    expect(apiMocks.checkUrlSafety).toHaveBeenCalledWith([result.url]);
  });

  it("reports when the safety check itself fails", async () => {
    apiMocks.checkUrlSafety.mockRejectedValueOnce(new Error("ipc failed"));
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(
      screen.getByRole("combobox", { name: "搜索关键词" }),
      "tauri architecture{Enter}",
    );

    expect(
      await screen.findByText("安全检测暂不可用，结果未经信誉核对"),
    ).toBeInTheDocument();
    expect(screen.getByText(result.title)).toBeInTheDocument();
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

    await user.selectOptions(
      within(settings).getByLabelText("每页搜索结果数量"),
      "15",
    );
    await user.click(
      within(settings).getByRole("checkbox", { name: /搜索辅助/ }),
    );
    await user.type(
      within(settings).getByPlaceholderText("留空即使用内置搜索"),
      "https://search.example.com",
    );
    const searchKey = within(settings).getByLabelText("Search API Key");
    await user.type(searchKey, "session-key");
    await user.click(
      within(settings).getByRole("button", { name: "保存设置" }),
    );

    expect(apiMocks.saveProviderSettings).toHaveBeenCalledWith(
      {
        searchEngine: "aggregate",
        searchApiUrl: "https://search.example.com",
        summaryApiUrl: "",
        summaryModel: "",
        safetyApiUrl: "",
        resultsPerPage: 15,
        searchAssistantEnabled: false,
      researchEnabled: false,
      researchApiUrl: "",
      researchModel: "",
      },
      "session-key",
      undefined,
      undefined,
    );
    expect(await screen.findByText("设置已保存")).toBeInTheDocument();
  });

  it("keeps credential removal busy until it finishes and preserves settings edits", async () => {
    const clear = pendingRequest<SettingsView>();
    const initial = await apiMocks.getSettings() as SettingsView;
    apiMocks.getSettings.mockResolvedValue({ ...initial, searchKeyConfigured: true });
    apiMocks.isTauriRuntime.mockReturnValue(true);
    apiMocks.clearApiKey.mockReturnValueOnce(clear.promise);
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.click(screen.getByRole("button", { name: "打开设置" }));
    const clearButton = await screen.findByRole("button", { name: "清除 Search Key" });
    const save = screen.getByRole("button", { name: "保存设置" });
    const pageSize = screen.getByLabelText("每页搜索结果数量");
    await user.selectOptions(pageSize, "15");
    await user.click(clearButton);

    expect(clearButton).toBeDisabled();
    expect(clearButton).toHaveAttribute("aria-busy", "true");
    expect(save).toBeDisabled();
    await user.click(clearButton);
    expect(apiMocks.clearApiKey).toHaveBeenCalledExactlyOnceWith("search");
    await act(async () => clear.resolve(initial));
    expect(await screen.findByText("已清除密钥")).toBeVisible();
    expect(clearButton).not.toBeInTheDocument();
    expect(save).toBeEnabled();
    expect(pageSize).toHaveValue("15");
  });

  it("saves the selected engine and reruns the current query from page one", async () => {
    apiMocks.search.mockImplementation(async (_query, page, pageSize) => ({
      results: [result],
      page,
      pageSize,
      hasMore: true,
    }));
    apiMocks.saveProviderSettings.mockImplementation(async (settings) => ({
      settings,
      searchKeyConfigured: false,
      summaryKeyConfigured: false,
      safetyKeyConfigured: false,
    }));

    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.type(screen.getByRole("combobox", { name: "搜索关键词" }), "tauri{Enter}");
    await user.click(await screen.findByRole("button", { name: "下一页" }));
    await waitFor(() => expect(apiMocks.search).toHaveBeenLastCalledWith("tauri", 2, 8));
    await user.click(screen.getByRole("button", { name: "打开设置" }));

    const engine = screen.getByRole("combobox", { name: "内置搜索引擎" });
    expect(engine).toHaveValue("aggregate");
    await user.selectOptions(engine, "google");
    await user.click(screen.getByRole("button", { name: "保存设置" }));
    expect(await screen.findByText("设置已保存")).toBeInTheDocument();
    expect(apiMocks.saveProviderSettings).toHaveBeenCalledWith(
      expect.objectContaining({ searchEngine: "google" }),
      undefined,
      undefined,
      undefined,
    );

    await user.click(screen.getByRole("button", { name: "返回搜索" }));
    await waitFor(() => expect(apiMocks.search).toHaveBeenLastCalledWith("tauri", 1, 8));
    expect(screen.getByRole("combobox", { name: "搜索关键词" })).toHaveValue("tauri");
  });

  it("saves the safety endpoint and key for reputation lookups", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(screen.getByRole("button", { name: "打开 OrbSearch" }));
    await user.click(screen.getByRole("button", { name: "打开设置" }));

    const settings = screen.getByRole("region", {
      name: "OrbSearch 搜索面板",
    });
    await user.type(
      within(settings).getByPlaceholderText(
        "https://safebrowsing.googleapis.com/v4/threatMatches:find",
      ),
      "https://safebrowsing.googleapis.com/v4/threatMatches:find",
    );
    await user.type(
      within(settings).getByLabelText("Safety API Key"),
      "safety-key",
    );
    await user.click(
      within(settings).getByRole("button", { name: "保存设置" }),
    );

    expect(apiMocks.saveProviderSettings).toHaveBeenCalledWith(
      {
        searchEngine: "aggregate",
        searchApiUrl: "",
        summaryApiUrl: "",
        summaryModel: "",
        safetyApiUrl: "https://safebrowsing.googleapis.com/v4/threatMatches:find",
        resultsPerPage: 8,
        searchAssistantEnabled: true,
      researchEnabled: false,
      researchApiUrl: "",
      researchModel: "",
      },
      undefined,
      undefined,
      "safety-key",
    );
  });
});
