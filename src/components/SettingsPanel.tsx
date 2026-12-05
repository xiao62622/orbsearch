import {
  Check,
  LoaderCircle,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import {
  clearApiKey,
  getSettings,
  isTauriRuntime,
  saveProviderSettings,
} from "../api";
import type {
  KeyKind,
  ProviderSettings,
  SearchEngine,
  SettingsView,
} from "../types";
import { toUserMessage } from "../util";
import { VpnPanel } from "./VpnPanel";

const EMPTY_SETTINGS: ProviderSettings = {
  searchEngine: "aggregate",
  searchApiUrl: "",
  summaryApiUrl: "",
  summaryModel: "",
  safetyApiUrl: "",
  resultsPerPage: 8,
  searchAssistantEnabled: true,
  researchEnabled: false,
  researchApiUrl: "",
  researchModel: "",
};

const RESULTS_PER_PAGE_OPTIONS = [8, 12, 15, 20];
const KEY_LABELS: Record<KeyKind, string> = {
  search: "Search Key",
  summary: "Summary Key",
  safety: "Safety Key",
};
const SEARCH_ENGINE_LABELS: Record<SearchEngine, string> = {
  aggregate: "综合搜索",
  google: "Google",
  bing: "必应",
  baidu: "百度",
  duckduckgo: "DuckDuckGo",
  mojeek: "Mojeek",
  sogou: "搜狗",
};

interface SettingsPanelProps {
  autostartControl?: ReactNode;
  onSettingsSaved?: (settings: ProviderSettings) => void;
}

export function SettingsPanel({
  autostartControl,
  onSettingsSaved,
}: SettingsPanelProps) {
  const [settings, setSettings] = useState<ProviderSettings>(EMPTY_SETTINGS);
  const [keyStatus, setKeyStatus] = useState({
    search: false,
    summary: false,
    safety: false,
  });
  const [searchKey, setSearchKey] = useState("");
  const [summaryKey, setSummaryKey] = useState("");
  const [safetyKey, setSafetyKey] = useState("");
  const [isLoading, setIsLoading] = useState(true);
  const [isSaving, setIsSaving] = useState(false);
  const [clearingKey, setClearingKey] = useState<KeyKind | null>(null);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const isUpdating = isSaving || clearingKey !== null;

  useEffect(() => {
    if (!isTauriRuntime()) {
      setIsLoading(false);
      return;
    }

    let isActive = true;
    getSettings()
      .then((view) => {
        if (isActive) {
          applyView(view);
        }
      })
      .catch((reason: unknown) => {
        if (isActive) {
          setError(toUserMessage(reason));
        }
      })
      .finally(() => {
        if (isActive) {
          setIsLoading(false);
        }
      });

    return () => {
      isActive = false;
    };
  }, []);

  function applyView(view: SettingsView) {
    setSettings(view.settings);
    applyKeyStatus(view);
  }

  function applyKeyStatus(view: SettingsView) {
    setKeyStatus({
      search: view.searchKeyConfigured,
      summary: view.summaryKeyConfigured,
      safety: view.safetyKeyConfigured,
    });
  }

  async function handleSave(event: React.FormEvent) {
    event.preventDefault();
    if (isUpdating) return;
    setIsSaving(true);
    setError("");
    setNotice("");

    try {
      const view = await saveProviderSettings(
        settings,
        searchKey.trim() || undefined,
        summaryKey.trim() || undefined,
        safetyKey.trim() || undefined,
      );
      applyView(view);
      onSettingsSaved?.(view.settings);
      setSearchKey("");
      setSummaryKey("");
      setSafetyKey("");
      setNotice("设置已保存");
    } catch (reason) {
      setError(toUserMessage(reason));
    } finally {
      setIsSaving(false);
    }
  }

  async function handleClearKey(kind: KeyKind) {
    if (isUpdating) return;
    setError("");
    setNotice("");
    setClearingKey(kind);
    try {
      // Refresh only the key status so unsaved field edits remain intact.
      applyKeyStatus(await clearApiKey(kind));
      setNotice("已清除密钥");
    } catch (reason) {
      setError(toUserMessage(reason));
    } finally {
      setClearingKey(null);
    }
  }

  function renderClearKeyButton(kind: KeyKind) {
    if (!keyStatus[kind]) return null;
    const isClearing = clearingKey === kind;
    return (
      <button
        className="text-button text-button--danger"
        type="button"
        aria-busy={isClearing}
        disabled={isUpdating}
        onClick={() => void handleClearKey(kind)}
      >
        {isClearing ? <LoaderCircle className="spin" size={13} /> : <Trash2 size={13} />}
        {isClearing ? `正在清除 ${KEY_LABELS[kind]}…` : `清除 ${KEY_LABELS[kind]}`}
      </button>
    );
  }

  return (
    <div className="settings-view">
      <div className="subview-title">
        <h2>Provider 设置</h2>
      </div>

      {isLoading ? (
        <div className="settings-loading">
          <LoaderCircle className="spin" size={18} />
          <span>读取设置</span>
        </div>
      ) : (
        <form className="settings-form" onSubmit={handleSave}>
          <div className="settings-scroll">
            <section className="settings-section">
              <h3>搜索</h3>
              <div className="settings-fields">
                <label className="field">
                  <span>内置搜索引擎</span>
                  <select
                    value={settings.searchEngine}
                    onChange={(event) => {
                      const searchEngine = event.target.value as SearchEngine;
                      setSettings((current) => ({ ...current, searchEngine }));
                    }}
                  >
                    {Object.entries(SEARCH_ENGINE_LABELS).map(([engine, label]) => (
                      <option key={engine} value={engine}>
                        {label}
                      </option>
                    ))}
                  </select>
                </label>
                <label className="field">
                  <span>每页搜索结果数量</span>
                  <select
                    aria-label="每页搜索结果数量"
                    value={settings.resultsPerPage}
                    onChange={(event) =>
                      setSettings((current) => ({
                        ...current,
                        resultsPerPage: Number(event.target.value),
                      }))
                    }
                  >
                    {RESULTS_PER_PAGE_OPTIONS.map((count) => (
                      <option key={count} value={count}>
                        {count} 条
                      </option>
                    ))}
                  </select>
                </label>
              </div>
              <label className="assistant-option">
                <input
                  type="checkbox"
                  checked={settings.searchAssistantEnabled}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      searchAssistantEnabled: event.target.checked,
                    }))
                  }
                />
                <span>
                  <strong>搜索辅助</strong>
                  <small>按技术、学术、新闻等意图优先排列结果</small>
                </span>
              </label>
            </section>

            {autostartControl ? (
              <section className="settings-section">
                <h3>应用</h3>
                {autostartControl}
              </section>
            ) : null}

            <section className="settings-section">
              <h3>自定义搜索 API</h3>
              <label className="field">
                <span>搜索 API 地址（可选）</span>
                <input
                  autoComplete="off"
                  placeholder="留空即使用内置搜索"
                  spellCheck={false}
                  type="url"
                  value={settings.searchApiUrl}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      searchApiUrl: event.target.value,
                    }))
                  }
                />
              </label>
              {settings.searchApiUrl.trim() ? (
                <p className="field-hint">自定义 API 优先，未返回可用结果时使用所选引擎。</p>
              ) : null}
              <label className="field">
                <span className="field__label">
                  Search API Key
                  {keyStatus.search ? (
                    <small className="key-saved">
                      <Check size={12} />
                      已保存
                    </small>
                  ) : null}
                </span>
                <input
                  aria-label="Search API Key"
                  autoComplete="new-password"
                  placeholder={
                    keyStatus.search ? "留空保持不变" : "可选，仅保存到系统凭据库"
                  }
                  type="password"
                  value={searchKey}
                  onChange={(event) => setSearchKey(event.target.value)}
                />
              </label>
              {renderClearKeyButton("search")}
            </section>

            <section className="settings-section">
              <div className="settings-section__heading">
                <h3>摘要</h3>
                <small>兼容 OpenAI API</small>
              </div>
              <label className="field">
                <span>摘要 API 地址</span>
                <input
                  autoComplete="off"
                  placeholder="https://api.example.com/v1/chat/completions"
                  spellCheck={false}
                  type="url"
                  value={settings.summaryApiUrl}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      summaryApiUrl: event.target.value,
                    }))
                  }
                />
              </label>
              <label className="field">
                <span>模型</span>
                <input
                  autoComplete="off"
                  placeholder="model-name"
                  spellCheck={false}
                  type="text"
                  value={settings.summaryModel}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      summaryModel: event.target.value,
                    }))
                  }
                />
              </label>
              <label className="field">
                <span className="field__label">
                  Summary API Key
                  {keyStatus.summary ? (
                    <small className="key-saved">
                      <Check size={12} />
                      已保存
                    </small>
                  ) : null}
                </span>
                <input
                  aria-label="Summary API Key"
                  autoComplete="new-password"
                  placeholder={
                    keyStatus.summary ? "留空保持不变" : "可选，仅保存到系统凭据库"
                  }
                  type="password"
                  value={summaryKey}
                  onChange={(event) => setSummaryKey(event.target.value)}
                />
              </label>
              {renderClearKeyButton("summary")}
            </section>

            <section className="settings-section">
              <h3>AI 研究</h3>
              <label className="assistant-option">
                <input
                  type="checkbox"
                  checked={settings.researchEnabled}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      researchEnabled: event.target.checked,
                    }))
                  }
                />
                <span>
                  <strong>启用 AI 研究</strong>
                  <small>三项齐全才会加载研究 Skill，否则继续使用内置搜索</small>
                </span>
              </label>
              <label className="field">
                <span>研究 API 地址</span>
                <input
                  autoComplete="off"
                  placeholder="https://api.example.com/v1/chat/completions"
                  spellCheck={false}
                  type="url"
                  value={settings.researchApiUrl}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      researchApiUrl: event.target.value,
                    }))
                  }
                />
              </label>
              <label className="field">
                <span>研究模型</span>
                <input
                  autoComplete="off"
                  placeholder="model-name"
                  spellCheck={false}
                  type="text"
                  value={settings.researchModel}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      researchModel: event.target.value,
                    }))
                  }
                />
              </label>
              <p className="field-hint">
                仅 https 公网地址可用。关闭或未配置齐全时，软件不会注入该 Skill，也不会发送工具参数。
              </p>
            </section>

            <section className="settings-section">
              <div className="settings-section__heading">
                <h3>安全检测</h3>
                <small>
                  {settings.safetyApiUrl.trim() ? "含远程信誉库" : "仅本地规则"}
                </small>
              </div>
              <label className="field">
                <span>安全 API 地址（可选）</span>
                <input
                  autoComplete="off"
                  placeholder="https://safebrowsing.googleapis.com/v4/threatMatches:find"
                  spellCheck={false}
                  type="url"
                  value={settings.safetyApiUrl}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      safetyApiUrl: event.target.value,
                    }))
                  }
                />
              </label>
              <label className="field">
                <span className="field__label">
                  Safety API Key
                  {keyStatus.safety ? (
                    <small className="key-saved">
                      <Check size={12} />
                      已保存
                    </small>
                  ) : null}
                </span>
                <input
                  aria-label="Safety API Key"
                  autoComplete="new-password"
                  placeholder={
                    keyStatus.safety ? "留空保持不变" : "可选，仅保存到系统凭据库"
                  }
                  type="password"
                  value={safetyKey}
                  onChange={(event) => setSafetyKey(event.target.value)}
                />
              </label>
              {renderClearKeyButton("safety")}
              <p className="field-hint">
                本地规则始终生效。填入地址与密钥后，搜索结果网址还会发送到该服务查询信誉。
              </p>
            </section>

            <section className="settings-section" aria-label="OrbSearch 应用代理">
              <div className="settings-section__heading">
                <h3>应用代理</h3>
                <small>{settings.appProxyUrl?.trim() ? "已配置" : "直连"}</small>
              </div>
              <label className="field">
                <span>代理地址（可选）</span>
                <input
                  autoComplete="off"
                  placeholder="socks5h://127.0.0.1:1080"
                  spellCheck={false}
                  type="text"
                  value={settings.appProxyUrl ?? ""}
                  onChange={(event) =>
                    setSettings((current) => ({
                      ...current,
                      appProxyUrl: event.target.value,
                    }))
                  }
                />
              </label>
              <p className="field-hint">
                仅 OrbSearch 的搜索、抓取、摘要和安全检测请求使用此代理。支持 HTTP、HTTPS、SOCKS5 和 SOCKS5H，保存后立即生效。
              </p>
            </section>

            <VpnPanel />

            <div className="secret-note">
              <ShieldCheck size={15} />
              <span>API Key 不写入数据库、源码或日志。</span>
            </div>
          </div>
          <div className="settings-footer">
            <div className="settings-feedback">
              {error ? (
                <span className="settings-feedback__error" role="alert">
                  {error}
                </span>
              ) : null}
              {notice ? <span role="status">{notice}</span> : null}
            </div>
            <button
              className="primary-button"
              disabled={isUpdating}
              type="submit"
            >
              {isSaving ? <LoaderCircle className="spin" size={16} /> : null}
              {isSaving ? "保存中" : "保存设置"}
            </button>
          </div>
        </form>
      )}
    </div>
  );
}
