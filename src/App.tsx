import { Search, Sparkles } from "lucide-react";
import { useEffect, useState } from "react";
import { LogicalSize, getCurrentWindow } from "@tauri-apps/api/window";

const COLLAPSED_SIZE = { width: 72, height: 72 };
const EXPANDED_SIZE = { width: 440, height: 620 };

function isTauriRuntime() {
  return "__TAURI_INTERNALS__" in window;
}

export default function App() {
  const [isOpen, setIsOpen] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) {
      return;
    }

    const size = isOpen ? EXPANDED_SIZE : COLLAPSED_SIZE;
    void getCurrentWindow().setSize(new LogicalSize(size.width, size.height));
  }, [isOpen]);

  if (!isOpen) {
    return (
      <main className="orb-stage">
        <button
          className="orb"
          type="button"
          aria-label="打开 OrbSearch"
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
        <header className="panel-header" data-tauri-drag-region>
          <div className="brand">
            <span className="brand__orb" aria-hidden="true">
              <Sparkles size={13} strokeWidth={2.4} />
            </span>
            <span>OrbSearch</span>
          </div>
          <button
            className="icon-button"
            type="button"
            aria-label="收起搜索面板"
            onClick={() => setIsOpen(false)}
          >
            <Search size={16} />
          </button>
        </header>

        <div className="search-bar">
          <Search aria-hidden="true" size={18} />
          <input
            aria-label="搜索关键词"
            autoFocus
            placeholder="搜索公开网页"
            type="search"
          />
        </div>

        <div className="empty-state">
          <div className="empty-state__mark" aria-hidden="true">
            <Sparkles size={20} />
          </div>
          <p>从一个问题开始</p>
          <span>结果、正文与摘要会在这里展开。</span>
        </div>
      </section>
    </main>
  );
}

