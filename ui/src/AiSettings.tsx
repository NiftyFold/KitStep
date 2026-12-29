import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronDown, RefreshCw, Sparkles } from "lucide-react";
import { initial, presets, useAi, type AiStatus, type Config } from "./ai";

function localAddress(address: string) {
  try {
    return ["localhost", "127.0.0.1", "[::1]"].includes(
      new URL(address).hostname,
    );
  } catch {
    return false;
  }
}

function savedLabel({ config, ready, has_key }: AiStatus) {
  const {
    ai_base_url: url,
    ai_model: model,
    ai_provider_preset: preset,
  } = config;
  if (
    !model ||
    (!ready && (config.ai_enabled || (!has_key && !localAddress(url))))
  )
    return "尚未完成 AI 配置";
  const provider =
    preset === "custom" ||
    new URL(url).host !== new URL(presets[preset][1]).host
      ? "自定义（" + new URL(url).host + "）"
      : presets[preset][0];
  return ready
    ? "当前生效：" + provider + " · " + model
    : "已保存：" + provider + " · " + model + "（未启用）";
}

function ModelPicker({
  form,
  apiKey,
  change,
}: {
  form: Config;
  apiKey: string;
  change: (model: string) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const [models, setModels] = useState<string[]>([]);
  const [open, setOpen] = useState(false);
  const [query, filter] = useState("");
  const [active, select] = useState(-1);
  const [loading, setLoading] = useState(false);
  const [notice, notify] = useState("");
  const version = useRef(0);
  useEffect(() => {
    version.current++;
    setModels([]);
    notify("");
    setLoading(false);
    setOpen(false);
  }, [form.ai_base_url, form.ai_provider_preset, apiKey]);
  const fallback = presets[form.ai_provider_preset][2];
  const options = [...new Set([...models, fallback])].filter(
    (id) => id && id.toLowerCase().includes(query.toLowerCase()),
  );
  const expanded = open && options.length > 0;
  function expand(text = "") {
    filter(text);
    select(-1);
    setOpen(true);
  }
  function choose(id: string) {
    change(id);
    input.current?.focus();
    setOpen(false);
  }
  async function refresh() {
    const request = ++version.current;
    setLoading(true);
    notify("");
    setOpen(false);
    try {
      const ids = await invoke<string[]>("ai_list_models", {
        baseUrl: form.ai_base_url,
        key: apiKey,
      });
      if (request !== version.current) return;
      setModels(ids);
      notify("已获取 " + ids.length + " 个模型");
      input.current?.focus();
      expand();
    } catch (error) {
      if (request === version.current) notify(String(error));
    } finally {
      if (request === version.current) setLoading(false);
    }
  }
  return (
    <div className="ai-model">
      <label htmlFor="model-id">模型名称</label>
      <div
        className="ai-picker"
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false);
        }}
      >
        <input
          id="model-id"
          role="combobox"
          aria-autocomplete="list"
          aria-expanded={expanded}
          aria-controls={expanded ? "model-options" : undefined}
          aria-activedescendant={
            expanded && active >= 0 ? "model-" + active : undefined
          }
          ref={input}
          value={form.ai_model}
          placeholder="模型 ID"
          spellCheck={false}
          onClick={() => expand()}
          onChange={(e) => {
            change(e.target.value);
            expand(e.target.value);
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return;
            if (e.key === "Escape" && open) {
              e.preventDefault();
              e.stopPropagation();
              setOpen(false);
            } else if (e.key === "Enter" && expanded && active >= 0) {
              e.preventDefault();
              choose(options[active]);
            } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
              e.preventDefault();
              if (!expanded) {
                expand();
                return;
              }
              const next =
                e.key === "ArrowDown"
                  ? (active + 1) % options.length
                  : active <= 0
                    ? options.length - 1
                    : active - 1;
              select(next);
              document
                .getElementById("model-" + next)
                ?.scrollIntoView({ block: "nearest" });
            }
          }}
        />
        <button
          className="icon ghost model-toggle"
          aria-label="选择模型"
          disabled={!models.length && !fallback}
          onClick={() => {
            input.current?.focus();
            if (open) setOpen(false);
            else expand();
          }}
        >
          <ChevronDown size={15} />
        </button>
        <button
          className="icon"
          title="刷新模型列表"
          aria-label="刷新模型列表"
          aria-busy={loading}
          disabled={loading}
          onClick={refresh}
        >
          <RefreshCw size={16} className={loading ? "animate-spin" : ""} />
        </button>
        {expanded && (
          <div id="model-options" role="listbox" aria-label="模型列表">
            {options.map((id, i) => (
              <div
                role="option"
                key={id}
                id={"model-" + i}
                aria-selected={id === form.ai_model}
                data-active={i === active}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => choose(id)}
              >
                {id}
              </div>
            ))}
          </div>
        )}
      </div>
      {notice && <small role="status">{notice}</small>}
    </div>
  );
}

export function AiSettings() {
  const ai = useAi();
  const status = ai?.status ?? initial;
  const [form, set] = useState(status.config);
  const [key, secret] = useState("");
  const [busy, wait] = useState("");
  const [message, show] = useState("");
  const [failed, fail] = useState(false);
  const config = status.config;
  const dirty =
    !!key ||
    (Object.keys(config) as (keyof Config)[]).some(
      (k) => config[k] !== form[k],
    );
  useEffect(
    () => set(config),
    [
      config.ai_base_url,
      config.ai_model,
      config.ai_provider_preset,
      config.ai_enabled,
    ],
  );
  const local = localAddress(form.ai_base_url);
  const saved =
    status.has_key &&
    form.ai_base_url.trim().replace(/\/+$/, "") === status.config.ai_base_url;
  const disabled = !!busy || !!ai?.progress;
  const patch = (fields: Partial<Config>) => {
    set({ ...form, ...fields });
    show("");
  };
  async function action(command: string, config = form) {
    wait(command);
    show("");
    fail(false);
    try {
      if (command === "ai_test") {
        const ms = await invoke<number>(command, { config, key });
        show("连接成功 · " + ms + " ms");
      } else {
        const next = await invoke<AiStatus>(
          command,
          command === "ai_save" ? { config, key } : {},
        );
        if (
          !next.ready ||
          next.config.ai_model !== status.config.ai_model ||
          next.config.ai_base_url !== status.config.ai_base_url
        )
          ai?.clear();
        ai?.setStatus(next);
        if (command === "ai_clear_cache") {
          ai?.clear();
          show("已清空 AI 本地缓存");
        } else {
          if (command === "ai_save") {
            set(next.config);
          }
          secret("");
          show(
            command === "ai_clear_key"
              ? "已清除密钥"
              : config.ai_enabled
                ? "配置已保存"
                : "AI 辅助已关闭",
          );
        }
      }
    } catch (e) {
      fail(true);
      show(String(e));
    } finally {
      wait("");
    }
  }
  return (
    <section id="ai-settings" className="panel">
      <div className="between">
        <h3>
          <Sparkles />
          AI 辅助（可选）
        </h3>
        <label className="switch">
          <input
            type="checkbox"
            role="switch"
            disabled={disabled}
            checked={form.ai_enabled}
            onChange={(e) => {
              if (!e.target.checked && status.config.ai_enabled)
                void action("ai_save", { ...form, ai_enabled: false });
              else patch({ ai_enabled: e.target.checked });
            }}
          />
          启用 AI 辅助
        </label>
      </div>
      <div className="ai-saved" aria-live="polite">
        <span className={status.ready ? "ai-local" : undefined}>
          {savedLabel(status)}
        </span>
        {dirty && <small>有未保存更改</small>}
      </div>
      <p>
        用 AI 识别更新文件、速阅或翻译发布说明，也能为本机软件查找开源仓库。
      </p>
      {form.ai_enabled && (
        <fieldset disabled={disabled} className="ai-fields">
          <div className="ai-presets" role="group" aria-label="服务商预设">
            {(Object.keys(presets) as (keyof typeof presets)[]).map((id) => {
              const [label, url, model] = presets[id];
              return (
                <button
                  key={id}
                  className="small"
                  aria-pressed={form.ai_provider_preset === id}
                  onClick={() => {
                    secret("");
                    patch({
                      ai_provider_preset: id,
                      ai_base_url: url,
                      ai_model: model,
                    });
                  }}
                >
                  {label}
                </button>
              );
            })}
          </div>
          <div className="ai-endpoint">
            <label>
              服务地址（Base URL）
              <input
                value={form.ai_base_url}
                placeholder="https://api.example.com/v1"
                spellCheck={false}
                onChange={(e) => {
                  secret("");
                  patch({ ai_base_url: e.target.value });
                }}
              />
            </label>
            <ModelPicker
              form={form}
              apiKey={key}
              change={(ai_model) => patch({ ai_model })}
            />
          </div>
          <label>
            API 密钥{local ? "（可留空）" : ""}
            <input
              type="password"
              autoComplete="new-password"
              value={key}
              placeholder={
                saved
                  ? "已保存，留空沿用"
                  : local
                    ? "本机服务可留空"
                    : "请输入该服务的 API 密钥"
              }
              onChange={(e) => {
                secret(e.target.value);
                show("");
              }}
            />
          </label>
          {local && (
            <small className="ai-local">
              本机直连，自动绕过系统代理。无需认证时可留空密钥。
            </small>
          )}
          <div className="actions">
            <button className="primary" onClick={() => action("ai_save")}>
              保存配置
            </button>
            <button onClick={() => action("ai_test")}>
              {busy === "ai_test" ? "正在连接…" : "测试连接"}
            </button>
            {!status.ready && (
              <small>保存有效配置后，列表才会显示 AI 操作。</small>
            )}
          </div>
        </fieldset>
      )}
      <small>
        只在你主动请求时发送脱敏的软件信息或公开发布说明，不上传本地文件内容。密钥保存在
        Windows 凭据管理器，结果缓存在本机。云端服务可能计费。
      </small>
      {(form.ai_enabled || status.has_key || status.cache_count > 0) && (
        <div className="actions ai-maintenance">
          <button
            className="small ghost"
            disabled={disabled || !status.has_key}
            onClick={() => action("ai_clear_key")}
          >
            清除密钥
          </button>
          <button
            className="small ghost"
            disabled={disabled || !status.cache_count}
            onClick={() => action("ai_clear_cache")}
          >
            清空 AI 本地缓存（{status.cache_count} 条）
          </button>
        </div>
      )}
      {message && (
        <div className={failed ? "danger" : "ai-local"} role="status">
          {message}
        </div>
      )}
    </section>
  );
}
