import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Sparkles } from "lucide-react";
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

export function AiSettings() {
  const ai = useAi();
  const status = ai?.status ?? initial;
  const [form, set] = useState(status.config);
  const [key, secret] = useState("");
  const [busy, wait] = useState("");
  const [message, show] = useState("");
  const [failed, fail] = useState(false);
  useEffect(() => set(status.config), [status.config]);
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
        ai?.setStatus(next);
        if (command === "ai_clear_cache") {
          ai?.clear();
          show("已清空 AI 本地缓存");
        } else {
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
      <p>手动辨认更新文件、提炼发布说明，或为本机软件查找开源仓库。</p>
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
            <label>
              模型名称
              <input
                value={form.ai_model}
                placeholder="模型 ID"
                spellCheck={false}
                onChange={(e) => patch({ ai_model: e.target.value })}
              />
            </label>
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
