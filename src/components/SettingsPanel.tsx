import {
  Check,
  KeyRound,
  LoaderCircle,
  Save,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { useEffect, useState } from "react";
import {
  clearApiKey,
  getSettings,
  isTauriRuntime,
  saveProviderSettings,
} from "../api";
import type {
  KeyKind,
  ProviderSettings,
  SettingsView,
} from "../types";
import { toUserMessage } from "../util";

const EMPTY_SETTINGS: ProviderSettings = {
  searchApiUrl: "",
  summaryApiUrl: "",
  summaryModel: "",
};

export function SettingsPanel() {
  const [settings, setSettings] = useState<ProviderSettings>(EMPTY_SETTINGS);
  const [keyStatus, setKeyStatus] = useState({
    search: false,
    summary: false,
  });
  const [searchKey, setSearchKey] = useState("");
  const [summaryKey, setSummaryKey] = useState("");
  const [isLoading, setIsLoading] = useState(true);
  const [isSaving, setIsSaving] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");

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
    setKeyStatus({
      search: view.searchKeyConfigured,
      summary: view.summaryKeyConfigured,
    });
  }

  async function handleSave(event: React.FormEvent) {
    event.preventDefault();
    setIsSaving(true);
    setError("");
    setNotice("");

    try {
      const view = await saveProviderSettings(
        settings,
        searchKey.trim() || undefined,
        summaryKey.trim() || undefined,
      );
      applyView(view);
      setSearchKey("");
      setSummaryKey("");
      setNotice("设置已保存");
    } catch (reason) {
      setError(toUserMessage(reason));
    } finally {
      setIsSaving(false);
    }
  }

  async function handleClearKey(kind: KeyKind) {
    setError("");
    setNotice("");
    try {
      applyView(await clearApiKey(kind));
      setNotice("已清除密钥");
    } catch (reason) {
      setError(toUserMessage(reason));
    }
  }

  return (
    <div className="settings-view">
      <div className="subview-title">
        <div>
          <h2>Provider 设置</h2>
          <p>连接你的公开搜索与摘要服务</p>
        </div>
      </div>

      {isLoading ? (
        <div className="settings-loading">
          <LoaderCircle className="spin" size={18} />
          <span>读取设置</span>
        </div>
      ) : (
        <form className="settings-form" onSubmit={handleSave}>
          <section className="settings-section">
            <div className="settings-section__heading">
              <span>搜索</span>
              <small>POST JSON</small>
            </div>
            <label className="field">
              <span>搜索 API 地址</span>
              <input
                autoComplete="off"
                placeholder="https://api.example.com/search"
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
            <label className="field">
              <span className="field__label">
                <KeyRound size={13} />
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
            {keyStatus.search ? (
              <button
                className="text-button text-button--danger"
                type="button"
                onClick={() => void handleClearKey("searchApi")}
              >
                <Trash2 size={13} />
                清除 Search Key
              </button>
            ) : null}
          </section>

          <section className="settings-section">
            <div className="settings-section__heading">
              <span>摘要</span>
              <small>OpenAI-compatible</small>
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
                <KeyRound size={13} />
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
            {keyStatus.summary ? (
              <button
                className="text-button text-button--danger"
                type="button"
                onClick={() => void handleClearKey("summaryApi")}
              >
                <Trash2 size={13} />
                清除 Summary Key
              </button>
            ) : null}
          </section>

          <div className="secret-note">
            <ShieldCheck size={15} />
            <span>API Key 不写入数据库、源码或日志。</span>
          </div>

          {error ? <div className="inline-error">{error}</div> : null}
          {notice ? <div className="inline-notice">{notice}</div> : null}

          <button className="primary-button" disabled={isSaving} type="submit">
            {isSaving ? (
              <LoaderCircle className="spin" size={16} />
            ) : (
              <Save size={16} />
            )}
            {isSaving ? "保存中" : "保存设置"}
          </button>
        </form>
      )}
    </div>
  );
}
