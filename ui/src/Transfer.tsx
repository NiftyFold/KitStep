import { createContext, useContext, useState, type MouseEvent } from "react";
import { Pause, Play, X } from "lucide-react";
import { api, type DownloadAction, type Progress, type InstallChoice } from "./api";
import { size } from "./state";
import { stages } from "./zh";

export const TransferContext = createContext({
  notify: (_text: string, _warning?: boolean) => {},
  interactive: false,
  dismissed: "",
  dismiss: (_transfer: string) => {},
  networkSettings: () => {},
});

export function InstallGuide({ name, event, disabled, onChoose }: {
  name: string;
  event: Progress;
  disabled: boolean;
  onChoose: (choice: InstallChoice) => void;
}) {
  return (
    <div className="install-guide" role="status">
      <div>
        检测到 {name} 正在运行，请先退出再安装。
        <small>
          {event.retained
            ? "已保留" + (event.new_version ? " " + event.new_version + " " : "") + "安装包，无需重新下载。"
            : "如果软件已最小化，请从任务栏托盘退出。"}
        </small>
      </div>
      <div className="actions">
        <button className="small primary" disabled={disabled} onClick={() => onChoose("Silent")}>
          继续无感安装
        </button>
        <button className="small" disabled={disabled} onClick={() => onChoose("Interactive")}>
          仅此次改用普通安装
        </button>
        <button className="small ghost" disabled={disabled} onClick={() => onChoose(null)}>
          取消
        </button>
      </div>
    </div>
  );
}

export function Transfer({
  event,
  name,
  speed,
  interactive,
  canNavigate = false,
}: {
  event: Progress;
  name: string;
  speed?: string;
  interactive?: boolean;
  canNavigate?: boolean;
}) {
  const settings = useContext(TransferContext);
  const [pending, wait] = useState(false);
  const { stage, downloaded_bytes: bytes = 0, total_bytes: total } = event;
  const paused = stage === "Paused";
  const downloading = stage === "Downloading";
  const controls = paused || downloading;
  const pct = controls && total ? Math.round((100 * bytes) / total) : null;
  const saved = size(bytes);
  const amount = total
    ? saved.replace(/ (B|KB|MB)$/, (unit) =>
        size(total).endsWith(unit) ? "" : unit,
      ) +
      " / " +
      size(total)
    : saved;
  const detail = controls
    ? (downloading ? (speed || "—") + " · " : "") +
      (paused || !total ? "已下载 " : "") +
      amount
    : stage === "Installing"
      ? (interactive ?? settings.interactive)
        ? "请按照安装向导完成安装…"
        : "正在无感安装，请稍候…"
      : null;

  const control = (action: DownloadAction) => async (e: MouseEvent) => {
    e.stopPropagation();
    if (pending || !event.transfer) return;
    wait(true);
    try {
      const count = await api.control(event.transfer, action);
      if (action === "pause") settings.notify("已暂停，已下载 " + size(count));
      if (action === "cancel")
        settings.notify(
          "已取消 " +
            name +
            " 更新，并清除临时下载缓存" +
            (count ? "（释放 " + size(count) + "）" : ""),
        );
    } catch (error) {
      settings.notify(String(error), true);
    } finally {
      wait(false);
    }
  };

  const toggle = paused ? "继续下载" : "暂停下载";
  return (
    <div className={"transfer tabular-nums" + (paused ? " paused" : "")}>
      <div className="transfer-line">
        <div className="transfer-info">
          <span>
            {stages[stage]}
            {pct != null && " · " + (pct === 0 && bytes ? "<1" : pct) + "%"}
          </span>
          {detail && <div className="transfer-detail">{detail}</div>}
          <div
            role="progressbar"
            aria-label={stages[stage]}
            aria-valuenow={pct ?? undefined}
            className="transfer-track"
          >
            <div
              className={pct == null && !paused ? "shimmer" : ""}
              style={
                pct == null
                  ? undefined
                  : { width: Math.max(bytes ? 1 : 0, pct) + "%" }
              }
            />
          </div>
        </div>
        {controls && (
          <div className="transfer-controls">
            <button
              type="button"
              title={toggle}
              aria-label={toggle}
              disabled={pending}
              onClick={control(paused ? "resume" : "pause")}
            >
              {paused ? (
                <Play fill="currentColor" />
              ) : (
                <Pause fill="currentColor" />
              )}
            </button>
            <button
              type="button"
              title="取消更新"
              aria-label="取消更新"
              disabled={pending}
              onClick={control("cancel")}
            >
              <X />
            </button>
          </div>
        )}
      </div>
      {downloading && event.proxy_change === "SlowDirect" && event.transfer &&
        settings.dismissed !== event.transfer && (
          <div className="proxy-hint slow-direct">
            <span>当前从 GitHub 下载较慢，如你本机有网络代理，开启后将自动加速</span>
            {canNavigate && (
              <button type="button" onClick={(e) => {
                e.stopPropagation();
                settings.networkSettings();
              }}>网络设置</button>
            )}
            <button type="button" aria-label="关闭下载提醒" onClick={(e) => {
              e.stopPropagation();
              settings.dismiss(event.transfer!);
            }}><X size={14} /></button>
          </div>
        )}
      {downloading && event.proxy_change && event.proxy_change !== "SlowDirect" && (
        <div className="proxy-hint">
          <span>
            {event.proxy_change === "Enabled"
              ? "检测到系统代理已开启，切换重连后下载速度可提升"
              : "检测到系统代理已变化，切换重连后下载速度可提升"}
          </span>
          <button
            type="button"
            disabled={pending}
            onClick={control("reconnect")}
          >
            切换重连
          </button>
        </div>
      )}
    </div>
  );
}
