import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import {
  AlertCircle,
  ArrowLeft,
  ArrowRight,
  BookOpenText,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  FileCode2,
  FileText,
  Globe,
  LoaderCircle,
  type LucideIcon,
  Minimize2,
  Search,
  Settings2,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  checkUrlSafety,
  chooseExportPath,
  clearRecentSearches,
  confirmDangerousOpen,
  deleteRecentSearch,
  fetchArticle,
  getAutostartEnabled,
  getRecentSearches,
  getSettings,
  isTauriRuntime,
  openOriginal,
  openWebsite,
  recordSearch,
  saveArticle,
  search,
  setAutostartEnabled as updateAutostart,
  setWindowShape,
  summarizeArticle,
} from "./api";
import { MarkdownReader } from "./components/MarkdownReader";
import { SearchBar } from "./components/SearchBar";
import { SettingsPanel } from "./components/SettingsPanel";
import {
  applyFindHighlights,
  clearFindHighlights,
  findTextRanges,
  revealFindRange,
} from "./findInPage";
import type {
  Article,
  ExportFormat,
  ProviderSettings,
  SafetyReport,
  SearchPage,
  SearchResult,
} from "./types";
import {
  fileNameForTitle,
  hostForUrl,
  searchRegionForUrl,
  toUserMessage,
} from "./util";

const COLLAPSED_SIZE = { width: 54, height: 54 };
const EXPANDED_SIZE = { width: 440, height: 620 };
const LIVE_RESULT_CONFIRMATION_MS = 2000;
const SEARCH_PAGE_LINKS = [
  { label: "百度搜索", endpoint: "https://www.baidu.com/s", parameter: "wd" },
  { label: "必应搜索", endpoint: "https://www.bing.com/search", parameter: "q" },
  { label: "Google 搜索", endpoint: "https://www.google.com/search", parameter: "q" },
];

type View = "search" | "reader" | "settings";
type PageDestination = "app" | "browser";

function ActionIcon({ busy, icon, size = 15 }: { busy: boolean; icon: LucideIcon; size?: number }) {
  const Icon = busy ? LoaderCircle : icon;
  return <Icon aria-hidden="true" className={busy ? "spin" : undefined} size={size} />;
}

type SearchSettings = Pick<
  ProviderSettings,
  "resultsPerPage" | "searchEngine" | "searchApiUrl" | "searchAssistantEnabled"
>;

function searchSettingsFor(settings: ProviderSettings): SearchSettings {
  return {
    resultsPerPage: settings.resultsPerPage,
    searchEngine: settings.searchEngine,
    searchApiUrl: settings.searchApiUrl,
    searchAssistantEnabled: settings.searchAssistantEnabled,
  };
}

type SearchRequest = {
  id: number;
  query: string;
  page: number;
  pageSize: number;
  saveToHistory: boolean;
  historyRequested: boolean;
  completedAt?: number;
};

type DisplayedPage = {
  data: SearchPage;
  safetyCheck?: Promise<Record<string, SafetyReport>>;
  safetyStatus: "idle" | "checking" | "done" | "failed";
  reports: Record<string, SafetyReport>;
};

export default function App() {
  const [isOpen, setIsOpen] = useState(false);
  const [windowReady, setWindowReady] = useState(false);
  const isDesktop = isTauriRuntime();
  const canPlayEntrance = !isDesktop || windowReady;
  const [view, setView] = useState<View>("search");
  const [query, setQuery] = useState("");
  const [isComposing, setIsComposing] = useState(false);
  const [displayedPage, setDisplayedPage] = useState<DisplayedPage | null>(null);
  const { results = [], page = 1, hasMore = false, assistant, notice: searchNotice } =
    displayedPage?.data ?? {};
  const { safetyCheck: resultSafetyCheck, safetyStatus = "idle", reports: safetyByUrl = {} } =
    displayedPage ?? {};
  const [openingPages, setOpeningPages] = useState(new Set<string>());
  const [recentSearches, setRecentSearches] = useState<string[]>([]);
  const [loadingPage, setLoadingPage] = useState<number | null>(null);
  const isSearching = loadingPage !== null;
  const [searchError, setSearchError] = useState("");
  const [searchSettings, setSearchSettings] = useState<SearchSettings>({
    resultsPerPage: 8,
    searchEngine: "aggregate",
    searchApiUrl: "",
    searchAssistantEnabled: true,
  });
  const { resultsPerPage: pageSize, searchEngine, searchApiUrl, searchAssistantEnabled } = searchSettings;
  const [activeResult, setActiveResult] = useState<SearchResult | null>(null);
  const [article, setArticle] = useState<Article | null>(null);
  const [isReading, setIsReading] = useState(false);
  const [readerError, setReaderError] = useState("");
  const [summary, setSummary] = useState("");
  const [summaryError, setSummaryError] = useState("");
  const [isSummarizing, setIsSummarizing] = useState(false);
  const [savingFormat, setSavingFormat] = useState<ExportFormat | null>(null);
  const [feedback, setFeedback] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);
  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [autostartLoading, setAutostartLoading] = useState(true);
  const searchRequest = useRef(0);
  const currentSearch = useRef<SearchRequest | null>(null);
  const searchTimer = useRef<number | null>(null);
  const historyTimer = useRef<number | null>(null);
  const submittedQuery = useRef<string | null>(null);
  const readRequest = useRef(0);
  const resultsList = useRef<HTMLDivElement>(null);
  const pendingPageOpens = useRef(new Set<string>());
  const orbDrag = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    started: boolean;
  } | null>(null);
  const orbWasDragged = useRef(false);
  const cleanQuery = query.trim();
  const domesticResultCount = results.filter(
    (result) => (result.region ?? searchRegionForUrl(result.url)) === "domestic",
  ).length;

  useEffect(() => {
    if (!isTauriRuntime()) {
      setAutostartLoading(false);
      return;
    }

    let isActive = true;
    getAutostartEnabled()
      .then((enabled) => {
        if (isActive) {
          setAutostartEnabled(enabled);
        }
      })
      .catch(() => undefined)
      .finally(() => {
        if (isActive) {
          setAutostartLoading(false);
        }
      });

    return () => {
      isActive = false;
    };
  }, []);

  useEffect(() => {
    if (!isDesktop) {
      return;
    }

    const size = isOpen ? EXPANDED_SIZE : COLLAPSED_SIZE;
    const appWindow = getCurrentWindow();
    let isActive = true;

    void (async () => {
      try {
        await appWindow.setSize(new LogicalSize(size.width, size.height));
        if (isActive) {
          await setWindowShape(!isOpen);
        }
      } finally {
        if (isActive) {
          await appWindow.show();
        }
      }
    })().catch(() => undefined).finally(() => {
      if (isActive) {
        setWindowReady(true);
      }
    });

    return () => {
      isActive = false;
    };
  }, [isDesktop, isOpen]);

  useEffect(() => {
    if (!isOpen || !isTauriRuntime()) {
      return;
    }
    let active = true;
    void refreshRecentSearches();
    void getSettings()
      .then(({ settings }) => {
        if (active) setSearchSettings(searchSettingsFor(settings));
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [isOpen]);

  useEffect(() => {
    if (resultsList.current) {
      resultsList.current.scrollTop = 0;
    }
  }, [displayedPage?.data]);

  useEffect(() => {
    if (isComposing) return;

    const submitted = submittedQuery.current === cleanQuery;
    submittedQuery.current = null;
    cancelPendingSearch();
    cancelPendingHistory();
    searchRequest.current += 1;
    currentSearch.current = null;
    setSearchError("");
    setDisplayedPage(null);

    if (!cleanQuery) {
      setLoadingPage(null);
      return;
    }

    if (submitted) {
      void runSearch(cleanQuery, "submit");
      return;
    }

    setLoadingPage(1);
    searchTimer.current = window.setTimeout(() => {
      searchTimer.current = null;
      void runSearch(cleanQuery, "live");
    }, 180);
    historyTimer.current = window.setTimeout(() => {
      historyTimer.current = null;
      const active = currentSearch.current;
      if (active?.id === searchRequest.current) {
        active.historyRequested = true;
      }
      void rememberSearch(cleanQuery);
    }, 1200);

    return () => {
      cancelPendingSearch();
      cancelPendingHistory();
    };
  }, [isComposing, pageSize, cleanQuery, searchEngine, searchApiUrl, searchAssistantEnabled]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented || event.isComposing) {
        return;
      }
      if (view === "reader" || view === "settings") {
        returnToSearch();
      } else if (isOpen) {
        setPanelOpen(false);
      }
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isOpen, view]);

  useEffect(() => {
    if (!feedback) {
      return;
    }
    const timer = window.setTimeout(() => setFeedback(null), 3200);
    return () => window.clearTimeout(timer);
  }, [feedback]);

  async function refreshRecentSearches() {
    try {
      setRecentSearches(await getRecentSearches());
    } catch {
      // Search history is optional and should not interrupt the primary flow.
    }
  }

  function cancelPendingSearch() {
    if (searchTimer.current !== null) {
      window.clearTimeout(searchTimer.current);
      searchTimer.current = null;
    }
  }

  function cancelPendingHistory() {
    if (historyTimer.current !== null) {
      window.clearTimeout(historyTimer.current);
      historyTimer.current = null;
    }
  }

  async function rememberSearch(term: string) {
    const cleanQuery = term.trim();
    if (!cleanQuery || !isTauriRuntime()) {
      return;
    }
    cancelPendingHistory();
    try {
      await recordSearch(cleanQuery);
      setRecentSearches(await getRecentSearches());
    } catch {
      // Search history must not interrupt searching or reading.
    }
  }

  async function handleDeleteRecentSearch(term: string) {
    const previous = recentSearches;
    setRecentSearches((current) => current.filter((item) => item !== term));
    if (!isTauriRuntime()) {
      return;
    }
    try {
      setRecentSearches(await deleteRecentSearch(term));
    } catch (reason) {
      setRecentSearches(previous);
      setFeedback({ kind: "error", message: toUserMessage(reason) });
    }
  }

  async function handleClearRecentSearches() {
    const previous = recentSearches;
    setRecentSearches([]);
    if (!isTauriRuntime()) {
      return;
    }
    try {
      setRecentSearches(await clearRecentSearches());
    } catch (reason) {
      setRecentSearches(previous);
      setFeedback({ kind: "error", message: toUserMessage(reason) });
    }
  }

  async function handleToggleAutostart() {
    if (autostartLoading || !isTauriRuntime()) {
      return;
    }

    const nextEnabled = !autostartEnabled;
    setAutostartLoading(true);
    setFeedback(null);
    try {
      await updateAutostart(nextEnabled);
      setAutostartEnabled(await getAutostartEnabled());
      setFeedback({
        kind: "success",
        message: nextEnabled ? "已开启开机自启动" : "已关闭开机自启动",
      });
    } catch (reason) {
      setFeedback({ kind: "error", message: toUserMessage(reason) });
    } finally {
      setAutostartLoading(false);
    }
  }

  async function handleCloseWindow() {
    if (!isTauriRuntime()) {
      return;
    }
    try {
      await getCurrentWindow().close();
    } catch (reason) {
      setFeedback({ kind: "error", message: toUserMessage(reason) });
    }
  }

  function handleOrbPointerDown(
    event: React.PointerEvent<HTMLButtonElement>,
  ) {
    orbWasDragged.current = false;
    if (event.button !== 0 || !isTauriRuntime()) {
      return;
    }
    orbDrag.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      started: false,
    };
    event.currentTarget.setPointerCapture?.(event.pointerId);
  }

  function handleOrbPointerMove(
    event: React.PointerEvent<HTMLButtonElement>,
  ) {
    const drag = orbDrag.current;
    if (
      !drag ||
      drag.started ||
      drag.pointerId !== event.pointerId
    ) {
      return;
    }
    if (
      Math.hypot(
        event.clientX - drag.startX,
        event.clientY - drag.startY,
      ) < 4
    ) {
      return;
    }

    drag.started = true;
    orbWasDragged.current = true;
    void getCurrentWindow()
      .startDragging()
      .catch(() => {
        drag.started = false;
        orbWasDragged.current = false;
      });
  }

  function handleOrbPointerEnd(
    event: React.PointerEvent<HTMLButtonElement>,
  ) {
    if (orbDrag.current?.pointerId !== event.pointerId) {
      return;
    }
    if (event.currentTarget.hasPointerCapture?.(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    orbDrag.current = null;
  }

  async function runSearch(
    term: string,
    trigger: "live" | "submit" | "page",
    targetPage = 1,
  ) {
    const cleanQuery = term.trim();
    if (!cleanQuery) {
      return;
    }

    cancelPendingSearch();
    const saveToHistory = trigger === "submit";
    if (saveToHistory) {
      cancelPendingHistory();
    }
    const active = currentSearch.current;
    if (
      active?.id === searchRequest.current &&
      active.query === cleanQuery &&
      active.page === targetPage &&
      active.pageSize === pageSize
    ) {
      if (active.completedAt === undefined) {
        active.saveToHistory ||= saveToHistory;
        return;
      }
      if (saveToHistory && performance.now() - active.completedAt <= LIVE_RESULT_CONFIRMATION_MS) {
        currentSearch.current = null;
        if (!active.historyRequested) void rememberSearch(cleanQuery);
        return;
      }
    }

    const request: SearchRequest = {
      id: ++searchRequest.current,
      query: cleanQuery,
      page: targetPage,
      pageSize,
      saveToHistory,
      historyRequested: false,
    };
    currentSearch.current = request;
    setLoadingPage(targetPage);
    setSearchError("");
    setFeedback(null);

    try {
      const nextPage = await search(cleanQuery, targetPage, pageSize);
      if (request.id !== searchRequest.current) {
        return;
      }
      const hasResults = nextPage.results.length > 0;
      setDisplayedPage({
        data: nextPage,
        reports: {},
        safetyStatus: hasResults ? "checking" : "idle",
        safetyCheck: hasResults ? checkSafety(nextPage) : undefined,
      });
      if (request.saveToHistory && !request.historyRequested) {
        void rememberSearch(cleanQuery);
      }
      if (trigger === "live" && !request.saveToHistory && hasResults) {
        request.completedAt = performance.now();
      }
    } catch (reason) {
      if (request.id === searchRequest.current) {
        setSearchError(toUserMessage(reason));
      }
    } finally {
      if (currentSearch.current === request && request.completedAt === undefined) {
        currentSearch.current = null;
      }
      if (request.id === searchRequest.current) {
        setLoadingPage(null);
      }
    }
  }

  function submitSearch(term: string) {
    if (term === cleanQuery) {
      setQuery(term);
      void runSearch(term, "submit");
      return;
    }

    submittedQuery.current = term;
    setQuery(term);
  }

  function goToSearchPage(nextPage: number) {
    if (
      nextPage < 1 ||
      (nextPage > page && !hasMore) ||
      isSearching
    ) {
      return;
    }
    void runSearch(query, "page", nextPage);
  }

  async function checkSafety(data: SearchPage) {
    const reports: Record<string, SafetyReport> = {};
    let safetyStatus: "done" | "failed" = "done";
    try {
      for (const report of await checkUrlSafety(data.results.map((item) => item.url))) {
        reports[report.url] = report;
      }
    } catch {
      safetyStatus = "failed";
    }
    setDisplayedPage((visible) => visible?.data === data ? { ...visible, reports, safetyStatus } : visible);
    return reports;
  }

  async function confirmIfDangerous(url: string, reports = safetyByUrl) {
    const report = reports[url];
    if (report?.level !== "dangerous") {
      return true;
    }
    try {
      return await confirmDangerousOpen(url, report.reasons);
    } catch {
      return false;
    }
  }

  async function openResult(result: SearchResult) {
    if (!(await confirmIfDangerous(result.url))) {
      return;
    }
    void rememberSearch(query);
    const requestId = ++readRequest.current;
    setActiveResult(result);
    setArticle(null);
    setReaderError("");
    setSummary("");
    setSummaryError("");
    setIsReading(true);
    setView("reader");
    setFeedback(null);

    try {
      const nextArticle = await fetchArticle(result.url);
      if (requestId === readRequest.current) {
        setArticle(nextArticle);
        setSummary(nextArticle.summary ?? "");
      }
    } catch (reason) {
      if (requestId === readRequest.current) {
        setReaderError(toUserMessage(reason));
      }
    } finally {
      if (requestId === readRequest.current) {
        setIsReading(false);
      }
    }
  }

  function returnToSearch() {
    readRequest.current += 1;
    setIsReading(false);
    setReaderError("");
    setView("search");
  }

  async function handleSummarize() {
    if (!article || isSummarizing) {
      return;
    }
    setIsSummarizing(true);
    setSummaryError("");
    try {
      setSummary(await summarizeArticle(article));
    } catch (reason) {
      setSummaryError(toUserMessage(reason));
    } finally {
      setIsSummarizing(false);
    }
  }

  async function handleSaveArticle(format: ExportFormat) {
    if (!article || savingFormat) {
      return;
    }
    setSavingFormat(format);
    setFeedback(null);
    try {
      const path = await chooseExportPath(
        fileNameForTitle(article.title),
        format,
      );
      if (!path) {
        return;
      }
      const savedPath = await saveArticle(path, article, format);
      const fileName = savedPath.split(/[\\/]/).pop() ?? savedPath;
      setFeedback({ kind: "success", message: `已保存 ${fileName}` });
    } catch (reason) {
      setFeedback({ kind: "error", message: toUserMessage(reason) });
    } finally {
      setSavingFormat(null);
    }
  }

  function isOpeningPage(url: string, destination: PageDestination = "app") {
    return openingPages.has(`${destination}:${url}`);
  }

  async function handleOpenPage(
    url: string,
    destination: PageDestination = "app",
    safetyCheck?: Promise<Record<string, SafetyReport>>,
  ) {
    const key = `${destination}:${url}`;
    const pending = pendingPageOpens.current;
    if (pending.has(key)) {
      return;
    }
    pending.add(key);
    setOpeningPages(new Set(pending));
    try {
      const reports = safetyCheck ? await safetyCheck : safetyByUrl;
      if (!(await confirmIfDangerous(url, reports))) return;
      const open = destination === "browser" ? openOriginal : openWebsite;
      await open(url);
    } catch (reason) {
      let message = "无法在浏览器中打开网页。";
      if (destination === "app") {
        message = typeof reason === "string" && reason.trim()
          ? reason
          : "无法在应用内打开网页。";
      }
      setFeedback({ kind: "error", message });
    } finally {
      pending.delete(key);
      setOpeningPages(new Set(pending));
    }
  }

  function handleOpenSearchResult(url: string, destination: PageDestination) {
    void rememberSearch(query);
    void handleOpenPage(url, destination, resultSafetyCheck);
  }

  function handleCollapse() {
    setFeedback(null);
    setPanelOpen(false);
  }

  function setPanelOpen(open: boolean) {
    setWindowReady(false);
    setIsOpen(open);
  }

  if (!isOpen) {
    return (
      <main className="orb-stage" data-window-ready={canPlayEntrance}>
        <button
          className="orb"
          type="button"
          aria-label="打开 OrbSearch"
          title="拖动移动，点击打开 OrbSearch"
          onClick={() => {
            if (orbWasDragged.current) {
              orbWasDragged.current = false;
              return;
            }
            setPanelOpen(true);
          }}
          onPointerCancel={handleOrbPointerEnd}
          onPointerDown={handleOrbPointerDown}
          onPointerMove={handleOrbPointerMove}
          onPointerUp={handleOrbPointerEnd}
        />
      </main>
    );
  }

  return (
    <main className="panel-stage" data-window-ready={canPlayEntrance}>
      <section className="search-panel" aria-label="OrbSearch 搜索面板">
        <header className="panel-header" data-tauri-drag-region>
          {view !== "search" ? (
            <button
              className="icon-button header-back"
              type="button"
              aria-label="返回搜索"
              title="返回"
              onClick={returnToSearch}
            >
              <ArrowLeft size={17} />
            </button>
          ) : null}
          <div className="brand" data-tauri-drag-region>
            {view === "reader" ? "阅读" : "OrbSearch"}
          </div>
          <div className="panel-actions">
            {view !== "settings" ? (
              <button
                className="icon-button"
                type="button"
                aria-label="打开设置"
                title="设置"
                onClick={() => setView("settings")}
              >
                <Settings2 size={16} />
              </button>
            ) : null}
            <button
              className="icon-button"
              type="button"
              aria-label="收起搜索面板"
              title="收起到浮动球"
              onClick={handleCollapse}
            >
              <Minimize2 size={16} />
            </button>
            <button
              className="icon-button icon-button--close"
              type="button"
              aria-label="关闭 OrbSearch"
              title="关闭"
              onClick={() => void handleCloseWindow()}
            >
              <X size={16} />
            </button>
          </div>
        </header>

        {view === "settings" ? (
          <SettingsPanel
            autostartControl={
              <button
                className="settings-toggle"
                type="button"
                aria-label={
                  autostartEnabled ? "关闭开机自启动" : "开启开机自启动"
                }
                aria-pressed={autostartEnabled}
                disabled={autostartLoading}
                onClick={() => void handleToggleAutostart()}
              >
                开机自启动
                <span aria-hidden="true">
                  {autostartLoading
                    ? "读取中"
                    : autostartEnabled ? "已开启" : "已关闭"}
                </span>
              </button>
            }
            onSettingsSaved={(nextSettings) => {
              setSearchSettings(searchSettingsFor(nextSettings));
            }}
          />
        ) : view === "reader" ? (
          <ReaderView
            activeResult={activeResult}
            article={article}
            isReading={isReading}
            isSummarizing={isSummarizing}
            isOpeningPage={isOpeningPage}
            savingFormat={savingFormat}
            readerError={readerError}
            summary={summary}
            summaryError={summaryError}
            onBack={returnToSearch}
            onOpenOriginal={handleOpenPage}
            onOpenSettings={() => setView("settings")}
            onRetry={() => activeResult && void openResult(activeResult)}
            onSave={handleSaveArticle}
            onSummarize={handleSummarize}
          />
        ) : (
          <div className="search-view">
            <SearchBar
              query={query}
              recentSearches={recentSearches}
              isSearching={isSearching}
              isComposing={isComposing}
              onQueryChange={setQuery}
              onCompositionChange={setIsComposing}
              onSearch={submitSearch}
            />

            {searchError ? (
              <div className="search-error" role="alert">
                <AlertCircle size={15} />
                <span>{searchError}</span>
                {searchError.includes("设置") ? (
                  <button
                    className="inline-link"
                    type="button"
                    onClick={() => setView("settings")}
                  >
                    打开设置
                  </button>
                ) : null}
              </div>
            ) : null}

            {isSearching && results.length === 0 ? (
              <SearchSkeleton />
            ) : results.length > 0 ? (
              <div className="results-view">
                <div className="section-label">
                  <span>
                    搜索结果 <small>{results.length}</small>
                  </span>
                  <small className="result-region-summary">
                    国内 {domesticResultCount} · 国外 {results.length - domesticResultCount}
                  </small>
                </div>
                {searchNotice ? (
                  <div className="search-notice" role="status">
                    <AlertCircle size={12} />
                    <span>{searchNotice}</span>
                  </div>
                ) : null}
                {assistant || safetyStatus !== "idle" ? (
                  <div className="result-status">
                    {assistant ? (
                      <span>
                        搜索辅助：{assistant.label}优先
                      </span>
                    ) : null}
                    {safetyStatus !== "idle" ? (
                      <SafetyStatus
                        reports={Object.values(safetyByUrl)}
                        status={safetyStatus}
                        total={results.length}
                      />
                    ) : null}
                  </div>
                ) : null}
                <div className="results-list" ref={resultsList}>
                  {results.map((result) => {
                    const region = result.region ?? searchRegionForUrl(result.url);
                    const isOpening = isOpeningPage(result.url);
                    const isOpeningInBrowser = isOpeningPage(result.url, "browser");
                    return (
                      <article
                        className={`result-item${
                          safetyByUrl[result.url]?.level === "dangerous"
                            ? " result-item--dangerous"
                            : ""
                        }`}
                        key={result.id}
                      >
                        <button
                          className="result-main"
                          type="button"
                          aria-label={`在应用内打开 ${result.title}`}
                          title="在应用内打开网页"
                          aria-busy={isOpening}
                          disabled={isOpening}
                          onClick={() => handleOpenSearchResult(result.url, "app")}
                        >
                          <span className="result-title">
                            {result.title}
                            {isOpening ? (
                              <LoaderCircle className="spin" size={14} />
                            ) : null}
                          </span>
                          <span className="result-source">
                            <span className="result-host">
                              {hostForUrl(result.url)}
                            </span>
                            <span className="result-region">
                              · {region === "domestic" ? "国内" : "国外"}
                            </span>
                            <SafetyBadge report={safetyByUrl[result.url]} />
                          </span>
                          {isOpening ? (
                            <span className="result-snippet" role="status">
                              {safetyStatus === "checking"
                                ? "正在检查链接安全性…"
                                : "正在打开网页…"}
                            </span>
                          ) : result.snippet ? (
                            <span className="result-snippet">
                              {result.snippet}
                            </span>
                          ) : null}
                        </button>
                        <div className="result-actions">
                          <button
                            className="icon-button"
                            type="button"
                            aria-label={`阅读 ${result.title}`}
                            title="阅读正文"
                            disabled={safetyStatus === "checking"}
                            onClick={() => void openResult(result)}
                          >
                            <BookOpenText size={15} />
                          </button>
                          <button
                            className="icon-button"
                            type="button"
                            aria-label={`在浏览器中打开 ${result.title}`}
                            title={isOpeningInBrowser ? "正在打开浏览器…" : "在浏览器中打开网页"}
                            aria-busy={isOpeningInBrowser}
                            disabled={isOpeningInBrowser || safetyStatus === "checking"}
                            onClick={() => handleOpenSearchResult(result.url, "browser")}
                          >
                            <ActionIcon busy={isOpeningInBrowser} icon={ExternalLink} />
                          </button>
                        </div>
                      </article>
                    );
                  })}
                </div>
                <nav className="pagination" aria-label="搜索结果分页">
                  <button
                    className="pagination-button"
                    type="button"
                    aria-label="上一页"
                    disabled={page <= 1 || isSearching}
                    onClick={() => goToSearchPage(page - 1)}
                  >
                    <ArrowLeft size={14} />
                    上一页
                  </button>
                  <span className="pagination-status" aria-live="polite">
                    {isSearching ? `正在加载第 ${loadingPage} 页…` : `第 ${page} 页`}
                  </span>
                  <button
                    className="pagination-button"
                    type="button"
                    aria-label="下一页"
                    disabled={!hasMore || isSearching}
                    onClick={() => goToSearchPage(page + 1)}
                  >
                    下一页
                    <ArrowRight size={14} />
                  </button>
                </nav>
              </div>
            ) : query.trim() ? (
              <div className="empty-state">
                <p>{searchError ? "换一个搜索引擎" : "没有找到相关网页"}</p>
                <div className="search-engine-actions">
                  {SEARCH_PAGE_LINKS.map(({ label, endpoint, parameter }) => {
                    const url = new URL(endpoint);
                    url.searchParams.set(parameter, cleanQuery);
                    const isOpening = isOpeningPage(url.href);
                    return (
                      <button
                        key={endpoint}
                        className="pagination-button"
                        type="button"
                        aria-busy={isOpening}
                        disabled={isOpening}
                        onClick={() => void handleOpenPage(url.href)}
                      >
                        {label}
                        <ActionIcon busy={isOpening} icon={ArrowRight} size={13} />
                      </button>
                    );
                  })}
                </div>
              </div>
            ) : recentSearches.length > 0 ? (
              <section className="recent-searches" aria-label="最近搜索">
                <div className="section-label">
                  <span>最近搜索</span>
                  <button
                    className="history-clear"
                    type="button"
                    aria-label="清空搜索历史"
                    onClick={() => void handleClearRecentSearches()}
                  >
                    清空
                  </button>
                </div>
                <div className="recent-list">
                  {recentSearches.map((recent) => (
                    <div className="recent-item" key={recent}>
                      <button
                        className="recent-query"
                        type="button"
                        title={recent}
                        onClick={() => submitSearch(recent)}
                      >
                        <span>{recent}</span>
                      </button>
                      <button
                        className="recent-delete icon-button"
                        type="button"
                        aria-label={`删除历史记录 ${recent}`}
                        title="删除此记录"
                        onClick={() => void handleDeleteRecentSearch(recent)}
                      >
                        <X size={13} />
                      </button>
                    </div>
                  ))}
                </div>
              </section>
            ) : (
              <div className="empty-state">
                <p>从一个问题开始</p>
              </div>
            )}
          </div>
        )}

        {feedback ? (
          <div
            className={`toast toast--${feedback.kind}`}
            role="status"
            aria-live="polite"
          >
            {feedback.kind === "success" ? (
              <FileText size={14} />
            ) : (
              <AlertCircle size={14} />
            )}
            <span>{feedback.message}</span>
            <button
              className="toast-close"
              type="button"
              aria-label="关闭提示"
              onClick={() => setFeedback(null)}
            >
              <X size={13} />
            </button>
          </div>
        ) : null}
      </section>
    </main>
  );
}

function SearchSkeleton() {
  return (
    <div className="search-skeleton" aria-label="搜索中">
      {[0, 1, 2, 3].map((item) => (
        <div className="skeleton-row" key={item}>
          <span className="skeleton-line skeleton-line--title" />
          <span className="skeleton-line skeleton-line--source" />
          <span className="skeleton-line skeleton-line--body" />
        </div>
      ))}
    </div>
  );
}

function SafetyStatus({
  reports,
  status,
  total,
}: {
  reports: SafetyReport[];
  status: "checking" | "done" | "failed";
  total: number;
}) {
  if (status === "checking") {
    return (
      <div className="safety-bar">
        <ShieldCheck size={12} />
        <span>正在检测 {total} 条结果的安全性…</span>
      </div>
    );
  }

  if (status === "failed") {
    return (
      <div className="safety-bar safety-bar--unavailable">
        <ShieldCheck size={12} />
        <span>安全检测暂不可用，结果未经信誉核对</span>
      </div>
    );
  }

  const flagged = reports.filter((report) => report.level !== "safe");
  return (
    <div className="safety-bar">
      <ShieldCheck size={12} />
      <span>已检测 {reports.length} 条</span>
      {flagged.length > 0 ? (
        <span className="safety-bar__flag">{flagged.length} 条需注意</span>
      ) : (
        <span>未发现风险</span>
      )}
    </div>
  );
}

function SafetyBadge({ report }: { report: SafetyReport | undefined }) {
  if (!report) {
    return null;
  }

  if (report.level === "safe") {
    return (
      <span className="safety-badge safety-badge--safe" title="未发现明显风险">
        <ShieldCheck size={11} />
      </span>
    );
  }

  return (
    <span
      className={`safety-badge safety-badge--${report.level}`}
      title={report.reasons.join("；")}
    >
      <ShieldAlert size={11} />
      {report.level === "dangerous" ? "高风险" : "可疑"}
    </span>
  );
}

interface ReaderViewProps {
  activeResult: SearchResult | null;
  article: Article | null;
  isReading: boolean;
  isSummarizing: boolean;
  isOpeningPage: (url: string) => boolean;
  savingFormat: ExportFormat | null;
  readerError: string;
  summary: string;
  summaryError: string;
  onBack: () => void;
  onOpenOriginal: (url: string) => Promise<void>;
  onOpenSettings: () => void;
  onRetry: () => void;
  onSave: (format: ExportFormat) => Promise<void>;
  onSummarize: () => Promise<void>;
}

function ReaderView({
  activeResult,
  article,
  isReading,
  isSummarizing,
  isOpeningPage,
  savingFormat,
  readerError,
  summary,
  summaryError,
  onBack,
  onOpenOriginal,
  onOpenSettings,
  onRetry,
  onSave,
  onSummarize,
}: ReaderViewProps) {
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [findMatchCount, setFindMatchCount] = useState(0);
  const [activeMatch, setActiveMatch] = useState(0);
  const findInput = useRef<HTMLInputElement>(null);
  const readerScroll = useRef<HTMLDivElement>(null);

  function openFind() {
    setFindOpen(true);
    window.requestAnimationFrame(() => {
      findInput.current?.focus();
      findInput.current?.select();
    });
  }

  function closeFind() {
    setFindOpen(false);
    setFindQuery("");
    setFindMatchCount(0);
    setActiveMatch(0);
  }

  function moveFind(direction: -1 | 1) {
    if (findMatchCount === 0) {
      return;
    }
    setActiveMatch(
      (current) =>
        (current + direction + findMatchCount) % findMatchCount,
    );
  }

  useEffect(() => {
    if (!findOpen) {
      return;
    }

    const frame = window.requestAnimationFrame(() => {
      findInput.current?.focus();
      findInput.current?.select();
    });
    return () => window.cancelAnimationFrame(frame);
  }, [findOpen]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (
        (event.ctrlKey || event.metaKey) &&
        !event.altKey &&
        event.key.toLowerCase() === "f" &&
        article
      ) {
        event.preventDefault();
        event.stopImmediatePropagation();
        openFind();
        return;
      }

      if (findOpen && event.key === "Escape") {
        event.preventDefault();
        event.stopImmediatePropagation();
        closeFind();
      }
    }

    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [article, findOpen]);

  useEffect(() => {
    const root = readerScroll.current;
    if (!findOpen || !findQuery || !root) {
      setFindMatchCount(0);
      setActiveMatch(0);
      clearFindHighlights();
      return;
    }

    const ranges = findTextRanges(root, findQuery);
    setFindMatchCount(ranges.length);
    const nextActive =
      ranges.length > 0 ? Math.min(activeMatch, ranges.length - 1) : 0;
    if (nextActive !== activeMatch) {
      setActiveMatch(nextActive);
    }

    applyFindHighlights(ranges, nextActive);
    if (ranges[nextActive]) {
      revealFindRange(ranges[nextActive], root);
    }

    return clearFindHighlights;
  }, [article?.markdown, activeMatch, findOpen, findQuery]);

  if (isReading) {
    return (
      <div className="reader-loading">
        <span className="reader-loading__icon">
          <LoaderCircle className="spin" size={21} />
        </span>
        <p>{activeResult?.title ?? "正在读取网页"}</p>
        <span>正在提取正文与来源信息</span>
        <div className="reader-loading__lines" aria-hidden="true">
          <i />
          <i />
          <i />
          <i />
        </div>
      </div>
    );
  }

  if (readerError) {
    const openingOriginal = !!activeResult && isOpeningPage(activeResult.url);
    return (
      <div className="reader-error">
        <span className="reader-error__icon">
          <AlertCircle size={21} />
        </span>
        <h2>无法读取此页面</h2>
        <p>{readerError}</p>
        <div className="reader-error__actions">
          <button className="secondary-button" type="button" onClick={onBack}>
            <ArrowLeft size={15} />
            返回结果
          </button>
          <button className="secondary-button" type="button" onClick={onRetry}>
            <LoaderCircle size={15} />
            重试
          </button>
          {activeResult ? (
            <button
              className="primary-button"
              type="button"
              aria-busy={openingOriginal}
              disabled={openingOriginal}
              onClick={() => void onOpenOriginal(activeResult.url)}
            >
              <ActionIcon busy={openingOriginal} icon={Globe} />
              {openingOriginal ? "正在打开…" : "打开原网页"}
            </button>
          ) : null}
        </div>
      </div>
    );
  }

  if (!article) {
    return null;
  }

  const sourceHost = hostForUrl(article.url);
  const openingOriginal = isOpeningPage(article.url);

  return (
    <div className="reader-view">
      {findOpen ? (
        <div className="find-bar" role="search" aria-label="在文章中查找">
          <Search aria-hidden="true" size={15} />
          <input
            ref={findInput}
            autoFocus
            aria-label="在文章中查找"
            placeholder="在文章中查找"
            type="search"
            value={findQuery}
            onChange={(event) => {
              setFindQuery(event.target.value);
              setActiveMatch(0);
            }}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                moveFind(event.shiftKey ? -1 : 1);
              }
            }}
          />
          <span
            className="find-count"
            aria-live="polite"
            aria-label="匹配数量"
          >
            {findQuery
              ? findMatchCount > 0
                ? `${activeMatch + 1}/${findMatchCount}`
                : "无匹配"
              : ""}
          </span>
          <button
            className="find-button"
            type="button"
            aria-label="上一个匹配"
            title="上一个匹配 (Shift+Enter)"
            disabled={findMatchCount === 0}
            onClick={() => moveFind(-1)}
          >
            <ChevronUp size={15} />
          </button>
          <button
            className="find-button"
            type="button"
            aria-label="下一个匹配"
            title="下一个匹配 (Enter)"
            disabled={findMatchCount === 0}
            onClick={() => moveFind(1)}
          >
            <ChevronDown size={15} />
          </button>
          <button
            className="find-button"
            type="button"
            aria-label="关闭文章查找"
            title="关闭"
            onClick={closeFind}
          >
            <X size={15} />
          </button>
        </div>
      ) : null}

      <div className="reader-scroll" ref={readerScroll}>
        <header className="article-header">
          <h1>{article.title}</h1>
          <span className="article-meta">
            {article.siteName && article.siteName !== sourceHost ? (
              <><span>{article.siteName}</span>{" · "}</>
            ) : null}
            {sourceHost} · {article.wordCount.toLocaleString()} 字/词
          </span>
        </header>

        <div className="reader-actions" aria-label="文章操作">
          <button
            className="action-button"
            type="button"
            aria-label="保存为 Markdown"
            title="保存为 Markdown"
            aria-busy={savingFormat === "markdown"}
            disabled={savingFormat !== null}
            onClick={() => void onSave("markdown")}
          >
            <ActionIcon busy={savingFormat === "markdown"} icon={FileText} />
            <span>MD</span>
          </button>
          <button
            className="action-button"
            type="button"
            aria-label="保存为 HTML"
            title="保存为 HTML"
            aria-busy={savingFormat === "html"}
            disabled={savingFormat !== null}
            onClick={() => void onSave("html")}
          >
            <ActionIcon busy={savingFormat === "html"} icon={FileCode2} />
            <span>HTML</span>
          </button>
          <button
            className="action-button"
            type="button"
            aria-label="打开原网页"
            title="在应用内打开原网页"
            aria-busy={openingOriginal}
            disabled={openingOriginal}
            onClick={() => void onOpenOriginal(article.url)}
          >
            <ActionIcon busy={openingOriginal} icon={Globe} />
            <span>原文</span>
          </button>
          <button
            className="action-button"
            type="button"
            aria-label="在文章中查找"
            title="在文章中查找 (Ctrl+F)"
            onClick={openFind}
          >
            <Search size={15} />
            <span>查找</span>
          </button>
          {!summary ? (
            <button
              className="action-button summary-button"
              disabled={isSummarizing}
              type="button"
              onClick={() => void onSummarize()}
            >
              {isSummarizing ? (
                <LoaderCircle className="spin" size={14} />
              ) : (
                <Sparkles size={14} />
              )}
              {isSummarizing ? "正在生成摘要" : "生成摘要"}
            </button>
          ) : null}
        </div>

        {summary ? (
          <section className="summary-card">
            <div className="summary-card__title">
              <Sparkles size={14} />
              <span>摘要</span>
            </div>
            <p>{summary}</p>
          </section>
        ) : summaryError ? (
          <div className="summary-error" role="alert">
            <span>{summaryError}</span>
            {summaryError.includes("设置") ? (
              <button
                className="inline-link"
                type="button"
                onClick={onOpenSettings}
              >
                设置
              </button>
            ) : null}
          </div>
        ) : null}

        <article className="markdown-body" aria-label="文章正文">
          <MarkdownReader
            baseUrl={article.url}
            markdown={article.markdown}
            isOpeningPage={isOpeningPage}
            onOpenOriginal={onOpenOriginal}
          />
        </article>
      </div>
    </div>
  );
}
