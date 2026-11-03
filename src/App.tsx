import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";
import {
  AlertCircle,
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  BookOpenText,
  ChevronRight,
  Clock3,
  ExternalLink,
  FileCode2,
  FileText,
  LoaderCircle,
  Minimize2,
  Search,
  Settings2,
  Sparkles,
  X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import {
  chooseExportPath,
  fetchArticle,
  getRecentSearches,
  isTauriRuntime,
  openOriginal,
  saveArticle,
  search,
  setWindowShape,
  summarizeArticle,
} from "./api";
import { MarkdownReader } from "./components/MarkdownReader";
import { SettingsPanel } from "./components/SettingsPanel";
import type { Article, ExportFormat, SearchResult } from "./types";
import { fileNameForTitle, hostForUrl, toUserMessage } from "./util";

const COLLAPSED_SIZE = { width: 54, height: 54 };
const EXPANDED_SIZE = { width: 440, height: 620 };

type View = "search" | "reader" | "settings";

export default function App() {
  const [isOpen, setIsOpen] = useState(false);
  const [view, setView] = useState<View>("search");
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResult[]>([]);
  const [recentSearches, setRecentSearches] = useState<string[]>([]);
  const [isSearching, setIsSearching] = useState(false);
  const [searchError, setSearchError] = useState("");
  const [activeResult, setActiveResult] = useState<SearchResult | null>(null);
  const [article, setArticle] = useState<Article | null>(null);
  const [isReading, setIsReading] = useState(false);
  const [readerError, setReaderError] = useState("");
  const [summary, setSummary] = useState("");
  const [summaryError, setSummaryError] = useState("");
  const [isSummarizing, setIsSummarizing] = useState(false);
  const [feedback, setFeedback] = useState<{
    kind: "success" | "error";
    message: string;
  } | null>(null);
  const searchRequest = useRef(0);
  const readRequest = useRef(0);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }

    const size = isOpen ? EXPANDED_SIZE : COLLAPSED_SIZE;
    const appWindow = getCurrentWindow();
    let isActive = true;

    void (async () => {
      try {
        await appWindow.setSize(new LogicalSize(size.width, size.height));
        await setWindowShape(!isOpen);
      } finally {
        if (isActive) {
          await appWindow.show();
        }
      }
    })().catch(() => undefined);

    return () => {
      isActive = false;
    };
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen || !isTauriRuntime()) {
      return;
    }
    void refreshRecentSearches();
  }, [isOpen]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape") {
        return;
      }
      if (view === "reader" || view === "settings") {
        returnToSearch();
      } else if (isOpen) {
        setIsOpen(false);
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

  async function runSearch(term: string) {
    const cleanQuery = term.trim();
    if (!cleanQuery || isSearching) {
      return;
    }

    const requestId = ++searchRequest.current;
    setIsSearching(true);
    setSearchError("");
    setResults([]);
    setFeedback(null);

    try {
      const nextResults = await search(cleanQuery);
      if (requestId !== searchRequest.current) {
        return;
      }
      setResults(nextResults);
      setQuery(cleanQuery);
      if (isTauriRuntime()) {
        void refreshRecentSearches();
      }
    } catch (reason) {
      if (requestId === searchRequest.current) {
        setSearchError(toUserMessage(reason));
      }
    } finally {
      if (requestId === searchRequest.current) {
        setIsSearching(false);
      }
    }
  }

  async function openResult(result: SearchResult) {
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
    if (!article) {
      return;
    }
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
    }
  }

  async function handleOpenOriginal(url: string) {
    try {
      await openOriginal(url);
    } catch {
      setFeedback({ kind: "error", message: "无法打开原网页。" });
    }
  }

  function handleCollapse() {
    setFeedback(null);
    setIsOpen(false);
  }

  if (!isOpen) {
    return (
      <main className="orb-stage">
        <button
          className="orb"
          type="button"
          aria-label="打开 OrbSearch"
          title="打开 OrbSearch"
          onClick={() => setIsOpen(true)}
        >
          <span className="orb__glow" aria-hidden="true" />
          <Search aria-hidden="true" size={23} strokeWidth={2.2} />
        </button>
      </main>
    );
  }

  return (
    <main className="panel-stage">
      <section className="search-panel" aria-label="OrbSearch 搜索面板">
        <header className="panel-header">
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
            <span className="brand__orb" aria-hidden="true">
              <Sparkles size={13} strokeWidth={2.4} />
            </span>
            <span data-tauri-drag-region>OrbSearch</span>
          </div>
          <div className="panel-actions">
            {view !== "settings" ? (
              <button
                className="icon-button"
                type="button"
                aria-label="打开设置"
                title="Provider 设置"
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
          </div>
        </header>

        {view === "settings" ? (
          <SettingsPanel />
        ) : view === "reader" ? (
          <ReaderView
            activeResult={activeResult}
            article={article}
            isReading={isReading}
            isSummarizing={isSummarizing}
            readerError={readerError}
            summary={summary}
            summaryError={summaryError}
            onBack={returnToSearch}
            onOpenOriginal={handleOpenOriginal}
            onOpenSettings={() => setView("settings")}
            onRetry={() => activeResult && void openResult(activeResult)}
            onSave={handleSaveArticle}
            onSummarize={handleSummarize}
          />
        ) : (
          <div className="search-view">
            <form
              className="search-bar"
              role="search"
              onSubmit={(event) => {
                event.preventDefault();
                void runSearch(query);
              }}
            >
              <Search aria-hidden="true" size={18} />
              <input
                aria-label="搜索关键词"
                autoFocus
                placeholder="搜索公开网页"
                type="search"
                value={query}
                onChange={(event) => setQuery(event.target.value)}
              />
              {query ? (
                <button
                  className="search-clear"
                  type="button"
                  aria-label="清空关键词"
                  title="清空"
                  onClick={() => setQuery("")}
                >
                  <X size={14} />
                </button>
              ) : null}
              <button
                className="search-submit"
                type="submit"
                aria-label="开始搜索"
                title="搜索"
                disabled={!query.trim() || isSearching}
              >
                {isSearching ? (
                  <LoaderCircle className="spin" size={15} />
                ) : (
                  <ArrowRight size={15} />
                )}
              </button>
            </form>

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

            {isSearching ? (
              <SearchSkeleton />
            ) : results.length > 0 ? (
              <div className="results-view">
                <div className="section-label">
                  <span>搜索结果</span>
                  <small>{results.length}</small>
                </div>
                <div className="results-list">
                  {results.map((result) => (
                    <article className="result-item" key={result.id}>
                      <button
                        className="result-main"
                        type="button"
                        aria-label={`阅读 ${result.title}`}
                        onClick={() => void openResult(result)}
                      >
                        <span className="result-title">
                          {result.title}
                          <ChevronRight size={14} />
                        </span>
                        <span className="result-source">
                          {hostForUrl(result.url)}
                        </span>
                        {result.snippet ? (
                          <span className="result-snippet">
                            {result.snippet}
                          </span>
                        ) : null}
                      </button>
                      <button
                        className="icon-button result-external"
                        type="button"
                        aria-label={`打开 ${result.title} 原网页`}
                        title="打开原网页"
                        onClick={() => void handleOpenOriginal(result.url)}
                      >
                        <ArrowUpRight size={15} />
                      </button>
                    </article>
                  ))}
                </div>
              </div>
            ) : (
              <div className="empty-state">
                {recentSearches.length > 0 ? (
                  <div className="recent-searches">
                    <div className="section-label">
                      <span>最近搜索</span>
                      <Clock3 size={13} />
                    </div>
                    <div className="recent-list">
                      {recentSearches.map((recent) => (
                        <button
                          className="recent-chip"
                          type="button"
                          key={recent}
                          onClick={() => {
                            setQuery(recent);
                            void runSearch(recent);
                          }}
                        >
                          {recent}
                        </button>
                      ))}
                    </div>
                  </div>
                ) : (
                  <>
                    <div className="empty-state__mark" aria-hidden="true">
                      <BookOpenText size={20} />
                    </div>
                    <p>从一个问题开始</p>
                    <span>搜索、阅读并保存公开网页。</span>
                  </>
                )}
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

interface ReaderViewProps {
  activeResult: SearchResult | null;
  article: Article | null;
  isReading: boolean;
  isSummarizing: boolean;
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
          <button className="primary-button" type="button" onClick={onRetry}>
            <LoaderCircle size={15} />
            重试
          </button>
        </div>
      </div>
    );
  }

  if (!article) {
    return null;
  }

  return (
    <div className="reader-view">
      <div className="reader-scroll">
        <header className="article-header">
          <span className="article-site">{article.siteName}</span>
          <h1>{article.title}</h1>
          <span className="article-meta">
            {hostForUrl(article.url)} · {article.wordCount.toLocaleString()} 字/词
          </span>
        </header>

        <div className="reader-actions" aria-label="文章操作">
          <button
            className="action-button"
            type="button"
            aria-label="保存为 Markdown"
            title="保存为 Markdown"
            onClick={() => void onSave("markdown")}
          >
            <FileText size={15} />
            <span>MD</span>
          </button>
          <button
            className="action-button"
            type="button"
            aria-label="保存为 HTML"
            title="保存为 HTML"
            onClick={() => void onSave("html")}
          >
            <FileCode2 size={15} />
            <span>HTML</span>
          </button>
          <button
            className="action-button"
            type="button"
            aria-label="打开原网页"
            title="打开原网页"
            onClick={() => void onOpenOriginal(article.url)}
          >
            <ExternalLink size={15} />
            <span>原文</span>
          </button>
        </div>

        {summary ? (
          <section className="summary-card">
            <div className="summary-card__title">
              <Sparkles size={14} />
              <span>摘要</span>
            </div>
            <p>{summary}</p>
          </section>
        ) : (
          <div className="summary-row">
            <button
              className="summary-button"
              disabled={isSummarizing}
              type="button"
              onClick={() => void onSummarize()}
            >
              {isSummarizing ? (
                <LoaderCircle className="spin" size={15} />
              ) : (
                <Sparkles size={15} />
              )}
              {isSummarizing ? "正在生成摘要" : "生成摘要"}
            </button>
            {summaryError ? (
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
          </div>
        )}

        <article className="markdown-body" aria-label="文章正文">
          <MarkdownReader markdown={article.markdown} />
        </article>

        <footer className="article-footer">
          <button
            className="source-button"
            type="button"
            onClick={() => void onOpenOriginal(article.url)}
          >
            <ExternalLink size={15} />
            在原网页打开
          </button>
        </footer>
      </div>
    </div>
  );
}
