import { after, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { act, createElement } from "react";
import { createServer } from "vite";
import { mockIPC, clearMocks } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import pkg from "../package.json" with { type: "json" };

const vite = await createServer({
  configFile: false,
  server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
  esbuild: { jsx: "automatic" },
});
after(() => vite.close());
const q = (s) => document.querySelector(s);
const click = (s) =>
  act(async () => {
    const el = q(s);
    assert.ok(el, s);
    el.click();
  });
const button = (text) =>
  act(async () => {
    const el = [...document.querySelectorAll("button")].find(
      (b) => b.textContent.trim() === text,
    );
    assert.ok(el, text);
    el.click();
  });

function fixture(enabled, version) {
  const settings = {
    installer_mode: "Silent",
    last_seen_app_version: version,
    scan_roots: [],
    exclude_patterns: [],
    proxy: "Direct",
    auto_clean_downloads: true,
  };
  const quota = { remaining: null, limit: null };
  const apps = ["CC Switch", "Cherry Studio"].map((name, i) => {
    const app = {
      name,
      executable: "D:\\Apps\\" + name + ".exe",
      mode: "UserInstaller",
      updater_hints: [],
      publisher: "Example",
    };
    const repository = "example/" + name.replace(" ", "-");
    return {
      binding: {
        ...app,
        repository,
        id: "app" + i,
        install_path: "D:\\Apps",
        include_prerelease: false,
        verified: true,
      },
      report: {
        app,
        repository,
        status: "UpdateAvailable",
        latest: "v2.2.0",
        local: { normalized: "2.0.0", source: "PE" },
        matched_asset: "setup.exe",
        evidence: [],
      },
      sources: [],
      check_state: "Checked",
      notes: "Improved update stability.",
    };
  });
  const candidates = ["LocalSend", "微信"].map((name) => ({
    report: {
      app: {
        name,
        executable: "D:\\Apps\\" + name + ".exe",
        publisher: "Demo",
        mode: "UserInstaller",
      },
    },
  }));
  const files = ["safe", "review"].map((tier, i) => ({
    id: tier,
    tier,
    app: ["Edge Drop", "PDFBox"][i],
    path: "C:\\Apps\\pending\\" + tier + ".exe",
    modified: 1750000000,
    bytes: 110000000,
    installation: "installed",
    kind: "package",
    relation: "older",
    package_version: "2.2.0",
    installed_version: "2.3.0",
    reason: "请确认是否需要留存",
    checks: ["安装包信息已核对"],
  }));
  const status = {
    config: {
      ai_enabled: enabled,
      ai_base_url: "http://127.0.0.1:11434/v1",
      ai_provider_preset: "ollama",
      ai_model: "qwen2.5:7b",
    },
    ready: enabled,
    has_key: false,
    cache_count: 0,
  };
  const answer = (r) =>
    r.kind === "repo"
      ? {
          kind: "repo",
          verified:
            r.name === "微信"
              ? []
              : [
                  {
                    repo: "localsend/localsend",
                    description: "局域网文件传输工具",
                    tag: "v1.17",
                  },
                ],
        }
      : r.kind === "release"
        ? {
            kind: "release",
            advice: "建议升级",
            bullets: [
              "修复更新时偶发的连接中断",
              "降低空闲内存占用",
              "优化托盘切换",
            ],
            compat: "现有配置可沿用。",
          }
        : {
            kind: "cleaner",
            software_guess: "这可能是软件更新安装包。",
            delete_impact: "移入回收站后可还原。",
          };
  const calls = [];
  function ipc(cmd, args) {
    calls.push([cmd, args]);
    switch (cmd) {
      case "get_bootstrap_state":
        return { apps, ignored: [], settings, quota };
      case "get_app_detail":
        return { history: [], rollback: null };
      case "get_download_cache_status":
        return { path: "downloads", size_bytes: 0, file_count: 0 };
      case "rollback_usage":
        return { app_count: 0, size_bytes: 0, items: [] };
      case "scan_local_apps":
        return { items: candidates, quota };
      case "scan_cleaner":
        return files;
      case "set_window_theme":
        return args.theme;
      case "ai_status":
        return { ...status };
      case "ai_save":
        Object.assign(status, {
          config: args.config,
          ready: args.config.ai_enabled,
        });
        return { ...status };
      case "ai_test":
        return 32;
      case "ai_run":
        return args.requests.map((r, index) => ({ index, answer: answer(r) }));
      case "ai_cached":
      case "cleaner_ignored":
      case "list_skills":
      case "list_skill_presets":
      case "cli_env_status":
        return [];
      default:
        return null;
    }
  }
  return { ipc, calls, status };
}

async function render(t, enabled = true) {
  const { window } = new JSDOM("<div id='root'></div>", {
    url: "https://kitstep.test",
  });
  const media = new window.EventTarget();
  media.matches = false;
  Object.assign(globalThis, {
    window,
    document: window.document,
    localStorage: window.localStorage,
    matchMedia: () => media,
    isTauri: true,
    IS_REACT_ACT_ENVIRONMENT: true,
    requestAnimationFrame: (fn) => setTimeout(fn, 1),
  });
  window.HTMLElement.prototype.scrollIntoView = () => {};
  const db = fixture(enabled, pkg.version);
  mockIPC((cmd, args) => db.override?.(cmd, args) ?? db.ipc(cmd, args), {
    shouldMockEvents: true,
  });
  const { createRoot } = await import("react-dom/client");
  const { App } = await vite.ssrLoadModule("/src/main.tsx");
  const root = createRoot(q("#root"));
  t.after(async () => {
    await act(async () => root.unmount());
    clearMocks();
    window.close();
  });
  await act(async () => root.render(createElement(App)));
  return db;
}
const jobs = (db) =>
  db.calls.filter(([cmd]) => cmd === "ai_run").map(([, args]) => args);
const scan = async () => {
  await click("nav button:nth-child(3)");
  await click(".clean-empty button");
};
test("off hides every list action and only the drawer links to settings", async (t) => {
  const db = await render(t, false);
  await button("扫描本机");
  await click(".unmatched summary");
  await click(".legend input");
  assert.equal(
    q("main .ai-button, .unmatched input[type=checkbox], main .ai-hint"),
    null,
  );
  await click(".item");
  assert.ok(q(".drawer .ai-hint"));
  await click(".ai-hint");
  assert.ok(q("#ai-settings"));
  await scan();
  assert.equal(q(".cleaner .ai-button, .cleaner .ai-hint"), null);
  await click(".clean-row");
  assert.ok(q(".clean-detail .ai-hint"));
  assert.equal(jobs(db).length, 0);
});
test("presets fill editable values, local test and save use an empty credential", async (t) => {
  const db = await render(t, false);
  await click("nav button:last-child");
  await click("#ai-settings [role=switch]");
  for (const [label, host, model] of [
    ["DeepSeek", "api.deepseek.com", "deepseek-chat"],
    ["OpenAI", "api.openai.com", "gpt-4o-mini"],
    ["硅基流动", "api.siliconflow.cn", "Qwen/Qwen2.5-7B-Instruct"],
    ["通义千问", "dashscope.aliyuncs.com", "qwen-plus"],
    ["本机 Ollama", "127.0.0.1", "qwen2.5:7b"],
  ]) {
    await button(label);
    assert.ok(q(".ai-endpoint input").value.includes(host));
    assert.equal(q(".ai-endpoint label:last-child input").value, model);
  }
  assert.match(q("#ai-settings").textContent, /绕过系统代理/);
  await button("测试连接");
  assert.match(q("#ai-settings").textContent, /32 ms/);
  await button("保存配置");
  assert.equal(db.calls.find(([c]) => c === "ai_save")[1].key, "");
  assert.equal(db.status.ready, true);
  await click("#ai-settings [role=switch]");
  assert.equal(db.status.ready, false);
});
test("single and selected identification preserve safety tiers and selections", async (t) => {
  const db = await render(t);
  await scan();
  await click(".review .clean-row .ai-button");
  assert.equal(q(".drawer"), null);
  assert.equal(q(".review .clean-row input").checked, false);
  assert.equal(q(".safe .clean-row input").checked, true);
  await click(".review .clean-row input");
  await button("AI 辨认已选（2）");
  assert.equal(jobs(db)[1].requests.length, 2);
  assert.match(q(".review .ai-result").textContent, /删除影响/);
  await click(".safe .clean-row");
  assert.match(q(".clean-detail").textContent, /这是什么/);
  await button("重新分析");
  assert.equal(jobs(db).at(-1).force, true);
  assert.equal(q(".review .clean-row input").checked, true);
});
test("single and selected summaries preserve original release notes and support regeneration", async (t) => {
  const db = await render(t);
  await click(".legend input");
  await button("AI 划重点（已选 2）");
  assert.equal(jobs(db)[0].requests.length, 2);
  assert.equal(document.querySelectorAll(".item .ai-result").length, 2);
  await click(".item");
  assert.match(
    q(".drawer .ai-original").textContent,
    /Improved update stability/,
  );
  await button("重新生成");
  assert.equal(jobs(db)[1].requests.length, 1);
  assert.equal(jobs(db)[1].force, true);
});
test("lookup uses only executable basename and requires explicit confirmation", async (t) => {
  const db = await render(t);
  await button("扫描本机");
  await click(".unmatched summary");
  await click(".candidate .ai-button");
  assert.equal(jobs(db)[0].requests[0].exe, "LocalSend.exe");
  await click('[aria-label="帮找 LocalSend"]');
  await click('[aria-label="帮找 微信"]');
  await button("批量帮找已选（2）");
  assert.equal(jobs(db)[1].requests.length, 2);
  assert.match(q(".unmatched").textContent, /未找到经核实的官方开源仓库/);
  assert.equal(
    db.calls.some(([c]) => c === "add_manual_app"),
    false,
  );
  await button("确认来源");
  assert.equal(
    db.calls.find(([c]) => c === "add_manual_app")[1].binding.repository,
    "localsend/localsend",
  );
});
test("progress is scoped to the active job and cancellation reaches the core", async (t) => {
  const db = await render(t);
  let job, finish;
  db.override = (cmd, args) => {
    if (cmd === "ai_run") {
      job = args.job;
      return new Promise((resolve) => (finish = resolve));
    }
    if (cmd === "ai_cancel") {
      assert.equal(args.job, job);
      finish([]);
      return true;
    }
  };
  await scan();
  await click(".clean-row .ai-button");
  await act(async () =>
    emit("kitstep://ai-progress", [
      job,
      { done: 0, total: 1, stage: "正在核对", results: [] },
    ]),
  );
  assert.match(q(".ai-progress").textContent, /正在核对/);
  await click(".ai-progress button");
  assert.equal(q(".ai-progress"), null);
});

test("cached results open without calling the model and clearing removes them", async (t) => {
  const db = await render(t);
  db.status.cache_count = 1;
  db.override = (cmd, args) => {
    if (cmd === "ai_cached" && args.requests[0]?.cleaner_id)
      return [
        {
          index: 0,
          answer: {
            kind: "cleaner",
            software_guess: "已缓存的安装包",
            delete_impact: "可重新下载",
          },
        },
      ];
    if (cmd === "ai_clear_cache") return { ...db.status, cache_count: 0 };
  };
  await scan();
  assert.match(q(".clean-row").textContent, /已缓存的安装包/);
  assert.equal(jobs(db).length, 0);
  assert.ok(
    db.calls.some(
      ([c, a]) => c === "ai_cached" && a.requests[0]?.kind === "release",
    ),
  );
  await click(".review .clean-row .ai-button");
  await click("nav button:last-child");
  await button("清空 AI 本地缓存（1 条）");
  await click("nav button:nth-child(3)");
  assert.equal(q(".clean-row .ai-result"), null);
});
