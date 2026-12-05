import { useEffect, useState } from "react";
import { getVpnStatus, isTauriRuntime, setVpnConnection } from "../api";
import type { VpnStatus } from "../types";

export function VpnPanel() {
  const [state, setState] = useState<VpnStatus | null>(null);
  const [server, setServer] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!isTauriRuntime() || busy) return;
    let active = true;
    let pending = false;
    async function refresh() {
      if (pending) return;
      pending = true;
      try {
        const next = await getVpnStatus();
        if (active) setState(next);
      } catch (reason) {
        if (active) setError(String(reason));
      } finally {
        pending = false;
      }
    }
    void refresh();
    const timer = window.setInterval(refresh, 10000);
    return () => { active = false; window.clearInterval(timer); };
  }, [busy]);

  async function change(connect: boolean) {
    setBusy(true);
    setError("");
    try {
      setState(await setVpnConnection(connect, server.trim()));
    } catch (reason) {
      setError(String(reason));
    } finally {
      setBusy(false);
    }
  }

  if (!isTauriRuntime() || state?.available === false) return null;
  return (
    <section className="settings-section" aria-label="VPN 分流">
      <div className="settings-section__heading">
        <h3>VPN 分流</h3>
        <small role="status">{busy ? "正在处理…" : state?.ready ? "分流已启用" :
          state?.connected ? "已连接，分流未就绪" : state ? "未连接" : "读取中…"}</small>
      </div>
      {!state?.connected && (
        <label className="field">
          <span>IKEv2 服务器</span>
          <input value={server} onChange={e => setServer(e.target.value)} disabled={busy}
            placeholder="首次连接填写服务商提供的域名或 IP" autoComplete="off" spellCheck={false} />
        </label>
      )}
      <p className="field-hint">
        使用自己的 IKEv2 服务，仅分流 OrbSearch 的流量。首次连接由 Windows 验证身份并保存配置。
      </p>
      <div className="vpn-actions">
        {!state?.ready && <button className="pagination-button" type="button"
          disabled={busy || !state} onClick={() => void change(true)}>
          {state?.connected ? "重新应用分流" : "连接并启用分流"}
        </button>}
        {state?.connected && <button className="pagination-button" type="button"
          disabled={busy} onClick={() => void change(false)}>断开 VPN</button>}
      </div>
      {error && <div className="inline-error" role="alert">{error}</div>}
    </section>
  );
}
