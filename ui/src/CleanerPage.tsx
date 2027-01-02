import {
  confirmPermanentDelete,
  setPermanentReminder,
} from "./cleanerPreference";
import { useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Archive,
  BrushCleaning,
  Check,
  CircleCheck,
  Copy,
  FolderOpen,
  LoaderCircle,
  Recycle,
  ScanLine,
  ShieldCheck,
  Trash2,
} from "lucide-react";
import { Overlay } from "./overlays";
import { DriveChart, distribution, driveOf, format } from "./cleanerDrives";

import {AiDetail,AiResult,AiButton,cleaner,useAi,useAiCache} from "./ai";
const labels = {
  safe: "可安心清理",
  review: "需确认留存",
  locked: "使用中，暂不可清理",
};
type Tier = keyof typeof labels;
type ScanProgress = {
  percent: number;
  stage: string;
  current_path: string;
  scanned_dirs: number;
};
const relations = {
  older: "旧版残留",
  same: "与当前版一致",
  newer: "安装包版本较新",
  unknown: "版本信息不足，无法比较",
};
type Item = {
  installation: "installed" | "missing" | "uncertain";
  kind: "old" | "squirrel" | "package" | "fragment" | "possible" | "download";
  product_name: string | null;
  file_description: string | null;
  company_name: string | null;
  package_version: string | null;
  installed_version: string | null;
  relation: keyof typeof relations;
  id: string;
  app: string;
  path: string;
  icon: string | null;
  bytes: number;
  modified: number;
  tier: Tier;
  reason: string;
  checks: string[];
};
type Ignored = { path: string; app: string; added_at: number };
type Mode = "recycle" | "permanent";
type Receipt = {
  mode: Mode;
  removed: string[];
  bytes: number;
  skipped: { path: string; reason: string }[];
};
const sum = (items: Item[]) =>
  format(items.reduce((total, item) => total + item.bytes, 0));
const date = (seconds: number) =>
  seconds ? new Date(seconds * 1000).toLocaleDateString("zh-CN") : "时间未知";
const file = (item: Item) => item.path.split(/[\\/]/).pop();
const listIgnored = () => invoke<Ignored[]>("cleaner_ignored");

function status(item: Item) {
  if (item.installed_version)
    return "已安装（版本 " + item.installed_version + "）";
  if (item.installation === "installed") return "已安装（版本未识别）";
  if (item.installation === "missing")
    return "未在本机找到该软件（可能已卸载）";
  return "未能确认安装状态";
}

function comparison(item: Item) {
  const pkg = item.package_version
    ? (item.kind === "old" ? "历史版本 " : "安装包 ") + item.package_version
    : "";
  const installed = item.installed_version
    ? "本机已装 " + item.installed_version
    : "";
  if (
    item.tier === "safe" &&
    (item.kind === "fragment" || item.relation === "unknown")
  ) {
    return [pkg, installed, item.reason].filter(Boolean).join(" · ");
  }
  const conclusion =
    item.relation && item.relation !== "unknown"
      ? "（" + relations[item.relation] + "）"
      : "";
  return (
    [
      pkg,
      installed ||
        (item.installation === "installed" ? "本机已装，版本未识别" : ""),
    ]
      .filter(Boolean)
      .join(" · ") + conclusion
  );
}

function FileDetails({ item }: { item: Item }) {
  const old = item.kind === "old";
  const product = item.product_name || item.file_description;
  const tentative = /\.(?:zip|7z|cab)$/i.test(item.path);
  return (
    <>
      <dl className="clean-versions">
        <dt>{old ? "历史版本" : "安装包版本"}</dt>
        <dd>{item.package_version || "未识别"}</dd>
        <dt>本机安装状态</dt>
        <dd>{status(item)}</dd>
        {item.relation !== "unknown" && (
          <>
            <dt>版本核对结论</dt>
            <dd>{relations[item.relation]}</dd>
          </>
        )}
        {item.company_name && (
          <>
            <dt>开发商</dt>
            <dd>{item.company_name}</dd>
          </>
        )}
        {product && (
          <>
            <dt>产品信息</dt>
            <dd>{product}</dd>
          </>
        )}
      </dl>
      <p className="clean-guidance">
        {old
          ? "这是保留的历史旧版程序文件夹，请确认软件当前版本运行正常后再清理。"
          : tentative
            ? "请先核对文件内容和用途，确认不再需要后再清理。"
            : "这是独立安装文件，不是软件本体；删除不会让软件打不开，默认移入回收站随时可还原。"}
      </p>
    </>
  );
}

function Confirm({
  items,
  close,
  clean,
}: {
  items: Item[];
  close: () => void;
  clean: (mode: Mode, confirmed: boolean) => void;
}) {
  // Local to this dialog. Closing it discards both destructive choices.
  const [mode, setMode] = useState<Mode>("recycle");
  const [second, askAgain] = useState(false);
  const [skip, setSkip] = useState(false);
  const [saveError, setSaveError] = useState(false);
  const permanent = mode === "permanent";
  const review = [
    ...new Set(items.filter((i) => i.tier === "review").map((i) => i.app)),
  ];
  if (second)
    return (
      <Overlay key="second" title="确认彻底删除" onClose={close}>
        <div className="clean-dialog">
          <p>
            所选 {items.length} 项（{sum(items)}
            ）将跳过回收站直接删除，删除后无法从回收站恢复。
          </p>
          <label className="clean-consent">
            <input
              type="checkbox"
              checked={skip}
              onChange={(e) => setSkip(e.target.checked)}
            />
            以后直接彻底删除时不再弹出此确认
          </label>
          {saveError && <p>无法保存偏好，请取消勾选后重试。</p>}
          <div className="clean-actions">
            <button onClick={close}>取消</button>
            <button
              className="primary"
              onClick={() => {
                if (skip) {
                  try {
                    setPermanentReminder(false);
                  } catch {
                    setSaveError(true);
                    return;
                  }
                }
                clean("permanent", true);
              }}
            >
              确认彻底删除
            </button>
          </div>
        </div>
      </Overlay>
    );
  return (
    <Overlay key="first" title="确认清理" onClose={close}>
      <div className="clean-dialog">
        <strong>
          已选 {items.length} 项 · {sum(items)}
        </strong>
        {!!review.length && (
          <div className="clean-warning">
            请再核对这些软件的文件是否还要保留
            <br />
            {review.join("、")}
          </div>
        )}
        <div className="clean-modes">
          <button
            aria-pressed={!permanent}
            onClick={() => {
              setMode("recycle");
            }}
          >
            <b>
              <Recycle />
              移入回收站 <small>推荐</small>
            </b>
            <span>可以从回收站恢复。清空回收站后释放空间。</span>
          </button>
          <button aria-pressed={permanent} onClick={() => setMode("permanent")}>
            <b>
              <Trash2 />
              直接彻底删除
            </b>
            <span>立即腾出空间，删除后无法从回收站恢复。</span>
          </button>
        </div>
        <div className="clean-actions">
          <button onClick={close}>取消</button>
          <button
            className="primary"
            disabled={!items.length}
            onClick={() =>
              permanent && confirmPermanentDelete()
                ? askAgain(true)
                : clean(mode, permanent)
            }
          >
            {permanent ? "确认清理" : "确认移入回收站"}
          </button>
        </div>
      </div>
    </Overlay>
  );
}

export function CleanerPage({ active = true }: { active?: boolean }) {
  const [downloads, setDownloads] = useState(false);
  const [items, setItems] = useState<Item[] | null>(null);
  const [ignored, setIgnored] = useState<Ignored[]>([]);
  const [picked, pick] = useState<string[]>([]);
  const [dialog, show] = useState<Item | "ignored" | "confirm" | null>(null);
  const [progress, report] = useState<ScanProgress | null>(null);
  const [receipt, setReceipt] = useState<Receipt | null>(null);
  const [error, fail] = useState("");
  const [busy, setBusy] = useState(false);
  const [copied, copy] = useState(false);
  const scanning = useRef(false);
  const [drive, chooseDrive] = useState("");
  const data = useMemo(() => distribution(items ?? []), [items]);
  const activeDrive = data.segments.some((d) => d.name === drive) ? drive : "";
  const visible = (items ?? []).filter(
    (i) => !activeDrive || driveOf(i.path) === activeDrive,
  );
  // A disk filter also scopes the confirmation dialog and the cleanup request.
  const selected = visible.filter(
    (i) => i.tier !== "locked" && picked.includes(i.id),
  );
  const ai = useAi();
  useAiCache(active && items ? items.map(cleaner) : []);
  const disabled = busy || !!progress;
  const close = () => {
    show(null);
    copy(false);
    fail("");
  };
  const update = (group: Item[], on: boolean) => {
    const ids = group.filter((i) => i.tier !== "locked").map((i) => i.id);
    pick((old) =>
      on
        ? [...new Set([...old, ...ids])]
        : old.filter((id) => !ids.includes(id)),
    );
  };
  useEffect(() => {
    if (!active) return;
    listIgnored()
      .then(setIgnored)
      .catch((e) => fail(String(e)));
  }, [active]);
  useEffect(() => {
    return () => {
      if (scanning.current) {
        scanning.current = false;
        void invoke("cancel_cleaner_scan").catch(() => {});
      }
    };
  }, []);
  async function run(job: () => Promise<unknown>) {
    fail("");
    setBusy(true);
    try {
      await job();
    } catch (e) {
      fail(String(e));
    } finally {
      setBusy(false);
    }
  }
  async function scan() {
    if (items) ai?.clear(items.map(cleaner));
    chooseDrive("");
    setItems(null);
    pick([]);
    setReceipt(null);
    scanning.current = true;
    report({
      percent: 0,
      stage: "正在准备扫描",
      current_path: "",
      scanned_dirs: 0,
    });
    let stop: (() => void) | undefined;
    try {
      stop = await listen<ScanProgress>("kitstep://cleaner-progress", (e) =>
        report(e.payload),
      );
      if (!scanning.current) return;
      const rows = await invoke<Item[]>("scan_cleaner", { downloads });
      if (!scanning.current) return;
      setItems(rows);
      pick(rows.filter((i) => i.tier === "safe").map((i) => i.id));
    } finally {
      stop?.();
      scanning.current = false;
      report(null);
    }
  }
  function ignore(item: Item) {
    void run(async () => {
      await invoke("ignore_cleaner", { id: item.id });
      setItems((old) => old?.filter((i) => i.id !== item.id) ?? null);
      update([item], false);
      close();
      setIgnored(await listIgnored());
    });
  }
  function clean(mode: Mode, confirmed: boolean) {
    close();
    void run(async () => {
      const result = await invoke<Receipt>("clean_selected", {
        ids: selected.map((i) => i.id),
        mode,
        confirmed,
      });
      setReceipt(result);
      setItems(
        (old) =>
          old
            ?.filter((i) => !result.removed.includes(i.id))
            .map((i) => {
              const skip = result.skipped.find((s) => s.path === i.path);
              return skip
                ? {
                    ...i,
                    tier: "locked" as const,
                    reason: skip.reason,
                    checks: [...i.checks, skip.reason],
                  }
                : i;
            }) ?? null,
      );
      pick([]);
    });
  }
  const actions = (item: Item, inline=false) => (
    <div className="clean-actions" onClick={(e) => e.stopPropagation()}>
      {inline&&<AiButton requests={[cleaner(item)]}>AI 识别</AiButton>}
      <button
        className="ghost"
        disabled={disabled}
        onClick={() => run(() => invoke("reveal_cleaner", { id: item.id }))}
      >
        <FolderOpen />
        打开位置
      </button>
      <button
        className="ghost"
        disabled={disabled}
        onClick={() => ignore(item)}
      >
        忽略
      </button>
    </div>
  );
  if (!active) return null;
  const alert = error && (
    <p className="clean-error" role="alert">
      {error}
    </p>
  );
  return (
    <div className="cleaner">
      <div className="between cache clean-bar">
        <label className="switch">
          <input
            type="checkbox"
            checked={downloads}
            disabled={disabled}
            onChange={(e) => {
              setDownloads(e.target.checked);
              setItems(null);
              pick([]);
              setReceipt(null);
            }}
          />
          包含“下载”文件夹中的旧安装包
        </label>
        <div className="clean-actions">
          <button disabled={disabled} onClick={() => show("ignored")}>
            已忽略 ({ignored.length})
          </button>
          <button
            className="primary"
            disabled={disabled}
            onClick={() => run(scan)}
          >
            {progress ? (
              <LoaderCircle className="animate-spin" />
            ) : (
              <ScanLine />
            )}
            {progress ? "正在扫描" : items ? "重新扫描" : "扫描更新残留"}
          </button>
        </div>
      </div>
      {downloads && (
        <p>
          仅检查下载文件夹和下一层目录中超过 7 天、至少 10 MB
          的安装程序，默认不勾选。
        </p>
      )}
      {!dialog && alert}
      {receipt && (
        <div className="panel clean-receipt" role="status">
          <div className="between">
            <strong>
              {receipt.mode === "recycle" ? "已移入回收站" : "已彻底删除"}{" "}
              {receipt.removed.length} 项 · {format(receipt.bytes)}
            </strong>
            {receipt.mode === "recycle" && (
              <button onClick={() => run(() => invoke("open_recycle_bin"))}>
                打开回收站
              </button>
            )}
          </div>
          {!!receipt.skipped.length && (
            <details open>
              <summary>已跳过 {receipt.skipped.length} 项</summary>
              {receipt.skipped.map((s) => (
                <p key={s.path}>
                  {s.path} · {s.reason}
                </p>
              ))}
            </details>
          )}
        </div>
      )}
      {!items?.length ? (
        <div className="panel clean-empty">
          <div className="clean-symbol">
            {progress ? (
              <LoaderCircle className="animate-spin" />
            ) : items ? (
              <CircleCheck />
            ) : (
              <BrushCleaning />
            )}
          </div>
          <h2>
            {progress
              ? "正在扫描更新残留"
              : items
                ? "暂无可清理的更新残留"
                : "找出软件更新留下的文件"}
          </h2>
          {progress ? (
            <>
              <div
                className="ob-progress-track"
                role="progressbar"
                aria-label="扫描进度"
                aria-valuenow={progress.percent}
              >
                <div style={{ width: progress.percent + "%" }} />
              </div>
              <p role="status">{progress.stage}</p>
              <div className="clean-location" title={progress.current_path}>
                已检查 {progress.scanned_dirs} 个目录 · 当前：
                {progress.current_path || "正在定位软件目录"}
              </div>
              <button
                onClick={() => {
                  scanning.current = false;
                  void invoke("cancel_cleaner_scan").catch((e) =>
                    fail(String(e)),
                  );
                }}
              >
                取消扫描
              </button>
            </>
          ) : items ? (
            <p>本次扫描范围内没有更多项目。</p>
          ) : (
            <>
              <p>
                仅在你点击时扫描，不在后台运行。
                <br />
                先核对剪映、网易云音乐、Orca
                等软件的安装包和旧版本，再决定是否清理。
              </p>
              <button
                className="primary"
                disabled={disabled}
                onClick={() => run(scan)}
              >
                开始扫描
              </button>
            </>
          )}
        </div>
      ) : (
        <>
          <DriveChart
            data={data}
            active={activeDrive}
            choose={chooseDrive}
            disabled={disabled}
          />
          <div className="clean-sticky">
            <div className="clean-summary">
              {(["safe", "review"] as Tier[]).map((t) => {
                const group = visible.filter((i) => i.tier === t);
                return (
                  <div className={t} key={t}>
                    <span>{labels[t]}</span>
                    <strong>
                      {sum(group)} <small>· {group.length} 项</small>
                    </strong>
                  </div>
                );
              })}
              <AiButton requests={selected.map(cleaner)}>AI 识别已选（{selected.length}）</AiButton>
              <button
                className="primary"
                disabled={disabled || !selected.length}
                onClick={() => show("confirm")}
              >
                <BrushCleaning />
                {busy
                  ? "正在处理"
                  : (activeDrive ? activeDrive + " · " : "") +
                    "清理已选 · " +
                    sum(selected)}
              </button>
            </div>
          </div>
          {(Object.keys(labels) as Tier[]).map((t) => {
            const group = visible
              .filter((i) => i.tier === t)
              .sort((a, b) => b.bytes - a.bytes);
            if (!group.length) return null;
            const locked = t === "locked";
            return (
              <section className={"panel clean-group " + t} key={t}>
                <div className="clean-heading">
                  {!locked && (
                    <input
                      aria-label={"全选" + labels[t]}
                      type="checkbox"
                      disabled={disabled}
                      checked={group.every((i) => picked.includes(i.id))}
                      onChange={(e) => update(group, e.target.checked)}
                    />
                  )}
                  <div className="clean-title">
                    <h3>
                      {labels[t]} ({group.length})
                    </h3>
                    <small>
                      {locked
                        ? "请稍后重新扫描"
                        : t === "safe"
                          ? "已默认选中"
                          : "请先核对再选择"}
                    </small>
                  </div>
                  <b>{sum(group)}</b>
                </div>
                {group.map((item) => (
                  <div
                    className="clean-row"
                    key={item.id}
                    onClick={() => show(item)}
                  >
                    <input
                      type="checkbox"
                      aria-label={"选择 " + file(item)}
                      disabled={disabled || locked}
                      checked={picked.includes(item.id)}
                      onClick={(e) => e.stopPropagation()}
                      onChange={(e) => update([item], e.target.checked)}
                    />
                    {item.icon ? <img alt="" src={item.icon} /> : <Archive />}
                    <div className="clean-desc">
                      <button
                        className="ghost"
                        onClick={(e) => {
                          e.stopPropagation();
                          show(item);
                        }}
                      >
                        <b>{item.app}</b>
                        <span>{file(item)}</span>
                      </button>
                      <div className="clean-version">{comparison(item)}</div>
                      {item.tier !== "safe" && (
                        <div className="clean-reason" title={item.reason}>
                          {item.reason}
                        </div>
                      )}
                      <small title={item.path}>{item.path}</small>
                    </div>
                    <div className="clean-bytes">
                      {format(item.bytes)}
                      <small>{date(item.modified)}</small>
                    </div>
                    {actions(item,true)}
                    <AiResult request={cleaner(item)}/>
                  </div>
                ))}
              </section>
            );
          })}
        </>
      )}
      <div className="clean-foot">
        <ShieldCheck />
        <p>
          不清理草稿、聊天记录和个人数据。KitStep 自身的下载缓存与 14
          天回退快照，请在「设置」中管理。
        </p>
      </div>
      {dialog &&
        createPortal(
          dialog === "confirm" ? (
            <Confirm items={selected} close={close} clean={clean} />
          ) : dialog === "ignored" ? (
            <Overlay
              title={"已忽略的路径 (" + ignored.length + ")"}
              onClose={close}
            >
              <div className="clean-dialog">
                <p>
                  {ignored.length
                    ? "恢复后，下次扫描会重新检查这个位置。"
                    : "还没有忽略任何文件。"}
                </p>
                {ignored.map((i) => (
                  <div className="between clean-ignore" key={i.path}>
                    <div>
                      <b>{i.app}</b> · {date(i.added_at)}
                      <p>{i.path}</p>
                    </div>
                    <button
                      disabled={busy}
                      onClick={() =>
                        run(async () => {
                          await invoke("restore_cleaner", { path: i.path });
                          setIgnored(await listIgnored());
                        })
                      }
                    >
                      恢复
                    </button>
                  </div>
                ))}
                {alert}
                <div className="clean-actions">
                  <button className="primary" onClick={close}>
                    完成
                  </button>
                </div>
              </div>
            </Overlay>
          ) : (
            <Overlay drawer title="文件详情" onClose={close}>
              <div className="drawerbody clean-detail">
                <h2>{dialog.app}</h2>
                <p>{file(dialog)}</p>
                <div className="between">
                  <strong>{format(dialog.bytes)}</strong>
                  <small>修改于 {date(dialog.modified)}</small>
                </div>
                <FileDetails item={dialog} />
                <section>
                  <div className="between">
                    <h3>完整路径</h3>
                    <button
                      className="ghost"
                      onClick={() =>
                        run(async () => {
                          await navigator.clipboard.writeText(dialog.path);
                          copy(true);
                        })
                      }
                    >
                      {copied ? <Check /> : <Copy />}
                      {copied ? "已复制" : "复制"}
                    </button>
                  </div>
                  <p>{dialog.path}</p>
                </section>
                <section>
                  <h3>安全检查 · {labels[dialog.tier]}</h3>
                  {dialog.checks.map((c, i) => (
                    <p key={i}>· {c}</p>
                  ))}
                </section>
                <AiDetail request={cleaner(dialog)} close={close}/>
                {alert}
              </div>
              {actions(dialog)}
            </Overlay>
          ),
          document.body,
        )}
    </div>
  );
}
