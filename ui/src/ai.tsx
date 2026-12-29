import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ChevronDown, LoaderCircle, Sparkles } from "lucide-react";
import Markdown from "react-markdown";
import gfm from "remark-gfm";
import type { Report, Row } from "./api";

export const presets = {
  deepseek: ["DeepSeek", "https://api.deepseek.com/v1", "deepseek-chat"],
  openai: ["OpenAI", "https://api.openai.com/v1", "gpt-4o-mini"],
  siliconflow: [
    "硅基流动",
    "https://api.siliconflow.cn/v1",
    "Qwen/Qwen2.5-7B-Instruct",
  ],
  dashscope: [
    "通义千问",
    "https://dashscope.aliyuncs.com/compatible-mode/v1",
    "qwen-plus",
  ],
  ollama: ["本机 Ollama", "http://127.0.0.1:11434/v1", "qwen2.5:7b"],
  custom: ["自定义", "", ""],
} as const;
export type Config = {
  ai_enabled: boolean;
  ai_provider_preset: keyof typeof presets;
  ai_base_url: string;
  ai_model: string;
};
export type AiStatus = {
  ready: boolean;
  has_key: boolean;
  config: Config;
  cache_count: number;
};
export const initial: AiStatus = {
  ready: false,
  has_key: false,
  cache_count: 0,
  config: {
    ai_enabled: false,
    ai_provider_preset: "deepseek",
    ai_base_url: presets.deepseek[1],
    ai_model: presets.deepseek[2],
  },
};
export const cleaner = (i: { id: string }) => ({ cleaner_id: i.id });
export const repository = (r: Report) => ({
  kind: "repo" as const,
  name: r.app.name,
  publisher: r.app.publisher ?? "",
  exe: r.app.executable.split(/[\\/]/).pop() ?? "",
});
export const release = (r: Row) => ({
  kind: "release" as const,
  repo: r.binding.repository,
  tag: r.report.latest || r.binding.watch?.latest_version || "",
  notes: r.notes ?? r.binding.watch?.release_notes ?? "",
  pre: r.binding.include_prerelease,
});
export const eligible = (r: Row) =>
  r.binding.source_kind !== "npm" &&
  !!r.binding.repository &&
  !!release(r).tag &&
  (!!release(r).notes.trim() ||
    r.report.status === "UpdateAvailable" ||
    (r.report.status === "NeedsConfirmation" &&
      !r.binding.verified &&
      !!r.report.latest));
type Release = ReturnType<typeof release>;
type Translation = Omit<Release, "kind"> & { kind: "release_translation" };
type Request =
  Translation | ReturnType<typeof cleaner | typeof repository | typeof release>;
type Verified = { repo: string; description: string; tag: string };
type Answer =
  | {
      kind: "cleaner";
      software_guess: string;
      delete_impact: string;
      confidence_note: string;
    }
  | { kind: "release_translation"; translation: string }
  | { kind: "release"; advice: string; bullets: string[]; compat: string }
  | { kind: "repo"; verified: Verified[] };
type Outcome = { index: number; answer?: Answer; error?: string };
type Progress = {
  done: number;
  total: number;
  stage: string;
  results: Outcome[];
};

export function useAiController(open: () => void) {
  const [status, setStatus] = useState(initial);
  const [answers, setAnswers] = useState<Record<string, Outcome>>({});
  const [progress, report] = useState<Progress>();
  const active = useRef("");
  const cancelled = useRef("");
  const refresh = () =>
    invoke<AiStatus>("ai_status")
      .then((s) => {
        if (s) setStatus(s);
      })
      .catch(() => {});
  useEffect(() => {
    if (isTauri()) void refresh();
  }, []);
  const merge = useCallback(
    (requests: Request[], rows: Outcome[], cache = false) => {
      setAnswers((old) => {
        const next = { ...old };
        for (const row of rows) {
          const key = JSON.stringify(requests[row.index]);
          if (!cache || !next[key]) next[key] = row;
        }
        return next;
      });
    },
    [],
  );
  const preload = useCallback(
    (requests: Request[]) => {
      let live = true;
      if (requests.length)
        void invoke<Outcome[]>("ai_cached", { requests })
          .then((rows) => {
            if (live && rows?.length) merge(requests, rows, true);
          })
          .catch(() => {});
      return () => {
        live = false;
      };
    },
    [merge],
  );
  async function run(requests: Request[], force = false) {
    if (!status.ready || !requests.length || active.current) return;
    if (
      !force &&
      requests.every(
        (r) =>
          "kind" in r &&
          r.kind === "release" &&
          answers[JSON.stringify(r)]?.answer,
      )
    ) {
      merge(
        requests,
        requests.map((r, index) => ({ ...answers[JSON.stringify(r)], index })),
      );
      return;
    }
    const job = crypto.randomUUID();
    active.current = job;
    report({ stage: "正在准备", done: 0, total: requests.length, results: [] });
    const received = new Set<number>();
    let stop: (() => void) | undefined;
    try {
      stop = await listen<[string, Progress]>(
        "kitstep://ai-progress",
        ({ payload: [id, p] }) => {
          if (job === id && active.current === id) {
            for (const row of p.results) received.add(row.index);
            report(p);
            merge(requests, p.results);
          }
        },
      );
      if (cancelled.current === job) return;
      const rows = await invoke<Outcome[]>("ai_run", { job, requests, force });
      // Keep a card folded if its result arrived before the batch completed.
      merge(
        requests,
        rows.filter((row) => !received.has(row.index)),
      );
    } catch (e) {
      merge(
        requests,
        requests.map((_, index) => ({ index, error: String(e) })),
      );
    } finally {
      stop?.();
      active.current = "";
      report(undefined);
      void refresh();
    }
  }
  return {
    status,
    setStatus,
    open,
    run,
    preload,
    progress,
    cancel: () => {
      cancelled.current = active.current;
      return invoke("ai_cancel", { job: active.current });
    },
    clear: () => setAnswers({}),
    ignore: (request: Request) =>
      setAnswers((old) => ({
        ...old,
        [JSON.stringify(request)]: { index: 0 },
      })),
    result: (request: Request) =>
      status.ready ? answers[JSON.stringify(request)] : undefined,
  };
}
export const AiContext = createContext<ReturnType<
  typeof useAiController
> | null>(null);
export const useAi = () => useContext(AiContext);
export function useAiCache(
  requests: Request[],
  controller?: ReturnType<typeof useAiController>,
) {
  const context = useAi();
  const ai = controller ?? context;
  const preload = ai?.status.ready ? ai.preload : undefined;
  const signature = preload ? JSON.stringify(requests) : "";
  useEffect(
    () => preload?.(JSON.parse(signature)),
    [preload, signature, ai?.status.config.ai_model],
  );
}
export function AiProgress() {
  const ai = useAi();
  const p = ai?.progress;
  if (!p) return null;
  return (
    <div className="ai-progress panel" role="status">
      <LoaderCircle className="animate-spin" />
      {p.stage} · {p.done}/{p.total}
      <div
        role="progressbar"
        aria-label="AI 任务进度"
        aria-valuenow={p.done}
        aria-valuemax={p.total}
      >
        <div style={{ width: (100 * p.done) / p.total + "%" }} />
      </div>
      <button className="small" onClick={ai.cancel}>
        取消
      </button>
    </div>
  );
}
export function AiButton({
  requests,
  children,
  force = false,
}: {
  requests: Request[];
  children: ReactNode;
  force?: boolean;
}) {
  const ai = useAi();
  if (!ai?.status.ready || !requests.length) return null;
  return (
    <button
      className="small ai-button"
      disabled={!!ai.progress}
      onClick={(e) => {
        e.stopPropagation();
        void ai.run(requests, force);
      }}
    >
      <Sparkles size={14} />
      {children}
    </button>
  );
}
export function AiResult({
  request,
  confirm,
  disabled,
}: {
  request: Request;
  confirm?: (repo: string) => void;
  disabled?: boolean;
}) {
  const ai = useAi();
  const row = ai?.result(request);
  const [folded, fold] = useState<Outcome>();
  if (row?.error)
    return (
      <div className="ai-result danger" role="alert">
        {row.error}
      </div>
    );
  const a = row?.answer;
  if (!a) return null;
  if (a.kind === "cleaner")
    return (
      <div className="ai-result">
        <div>
          <strong>AI 识别结果</strong>
        </div>
        <div>
          <b>这是什么</b>
          {a.software_guess}
        </div>
        <div>
          <b>删除影响</b>
          {a.delete_impact}
        </div>
        {a.confidence_note && <small>{a.confidence_note}</small>}
      </div>
    );
  if (a.kind === "release_translation") return null;
  if (a.kind === "release") {
    const expanded = folded !== row;
    return (
      <div
        className="ai-result ai-summary"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="between">
          <strong>AI 更新速阅</strong>
          <button
            className="icon ghost"
            aria-expanded={expanded}
            aria-label={expanded ? "收起 AI 更新速阅" : "展开 AI 更新速阅"}
            onClick={(e) => {
              e.stopPropagation();
              fold(expanded ? row : undefined);
            }}
          >
            <ChevronDown size={16} />
          </button>
        </div>
        <div className="ai-fold" aria-hidden={!expanded}>
          <div>
            <strong>{a.advice}</strong>
            <ul>
              {a.bullets.slice(0, 3).map((b, i) => (
                <li key={i}>{b}</li>
              ))}
            </ul>
            <div>
              <b>注意</b>
              {a.compat}
            </div>
          </div>
        </div>
      </div>
    );
  }
  return (
    <div className="ai-result">
      {a.verified.length
        ? a.verified.map((v) => (
            <div className="ai-verified" key={v.repo}>
              <div>
                <strong>本地已验真：{v.repo}</strong> · {v.tag}
                <div>{v.description}</div>
              </div>
              <button
                className="small tint"
                disabled={disabled}
                onClick={() => confirm?.(v.repo)}
              >
                确认来源
              </button>
              <button
                className="small ghost"
                onClick={() => ai?.ignore(request)}
              >
                忽略
              </button>
            </div>
          ))
        : "未找到经核实的官方开源仓库"}
    </div>
  );
}
function OriginalNotes({
  request,
  children,
  summarized,
}: {
  request: Release;
  children: ReactNode;
  summarized: boolean;
}) {
  const ai = useAi()!;
  const translation: Translation = { ...request, kind: "release_translation" };
  const result = ai.result(translation);
  const [original, showOriginal] = useState(true);
  const [open, toggle] = useState(!summarized);
  useAiCache(open ? [translation] : []);
  const answer = result?.answer;
  const chinese =
    answer?.kind === "release_translation" ? answer.translation : undefined;
  return (
    <details
      className="ai-original"
      open={open}
      onToggle={(e) => toggle(e.currentTarget.open)}
    >
      <summary>查看原始发布说明</summary>
      {open && (
        <>
          <div className="ai-languages">
            {chinese && (
              <>
                <button
                  className="small"
                  aria-pressed={!original}
                  onClick={() => showOriginal(false)}
                >
                  中文译文
                </button>
                <button
                  className="small"
                  aria-pressed={original}
                  onClick={() => showOriginal(true)}
                >
                  英文原文
                </button>
              </>
            )}
            <button
              className="small ai-button"
              disabled={!!ai.progress}
              onClick={() => {
                showOriginal(false);
                void ai.run([translation], !!chinese);
              }}
            >
              <Sparkles size={14} />
              {chinese ? "重新翻译" : "AI 翻译成中文"}
            </button>
          </div>
          {result?.error && (
            <div className="danger" role="alert">
              {result.error}
            </div>
          )}
        </>
      )}
      {chinese && !original ? (
        <div className="panel markdown">
          <Markdown
            skipHtml
            remarkPlugins={[gfm]}
            components={{
              img: ({ alt }) => <span>{alt}</span>,
              a: ({ children }) => <span>{children}</span>,
            }}
          >
            {chinese}
          </Markdown>
        </div>
      ) : (
        children
      )}
    </details>
  );
}

export function AiDetail({
  request,
  children,
  close,
  available = true,
}: {
  available?: boolean;
  request: Request;
  children?: ReactNode;
  close: () => void;
}) {
  const ai = useAi();
  const isFile = "cleaner_id" in request;
  const done = ai?.result(request)?.answer;
  if (!ai?.status.ready)
    return (
      <>
        {children}
        <button
          className="ghost ai-hint"
          onClick={() => {
            close();
            ai?.open();
          }}
        >
          {isFile ? "想了解这是什么软件？" : "想快速了解更新内容？"}
          去「设置」开启 AI 辅助 →
        </button>
      </>
    );
  if (!available) return <>{children}</>;
  return (
    <>
      <AiButton requests={[request]} force={!!done}>
        {isFile
          ? done
            ? "重新识别"
            : "AI 识别"
          : done
            ? "重新生成"
            : "AI 划重点"}
      </AiButton>
      <AiResult request={request} />
      {!isFile && request.kind === "release" && request.notes.trim() ? (
        <OriginalNotes
          key={JSON.stringify(request)}
          request={request}
          summarized={!!done}
        >
          {children}
        </OriginalNotes>
      ) : (
        children
      )}
    </>
  );
}
