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
        verified: i === 0,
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
      notes: i ? null : "Improved update stability.",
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
      case "list_managed_apps":
        return structuredClone(apps);
      case "github_quota":
        return quota;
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
      case "ai_list_models":
        return ["alpha-model", "beta-model"];
      case "ai_test":
        return 32;
      case "ai_run":
        return args.requests.map((r, index) => ({
          index,
          answer:
            r.kind === "release_translation"
              ? {
                  kind: "release_translation",
                  translation: "改进了更新稳定性。",
                }
              : answer(r),
        }));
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
  return { ipc, calls, status, apps, files, answer };
}

async function render(t, enabled = true, setup) {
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
  setup?.(db);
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
for (const enabled of [false, true]) {
  test(`app header and rows share the same grid with AI ${enabled ? "on" : "off"}`, async (t) => {
    await render(t, enabled);
    const list = q(".app-list");
    const header = list.querySelector(":scope > .legend.gridrow");
    const rows = [...list.querySelectorAll(":scope > .item > .gridrow")];
    assert.equal(header.children.length, 5);
    assert.equal(rows.length, 2);
    assert.equal(!!list.querySelector(".gridrow .ai-button"), enabled);
    for (const row of rows) {
      assert.equal(row.children.length, header.children.length + 1);
      assert.ok(row.children[1].matches(".identity"));
      assert.ok(row.children[2].matches(".version-cell"));
      assert.ok(row.children[2].querySelector(".versions"));
      assert.ok(row.children[3].matches(".status"));
      assert.ok(row.children[4].matches(".actions"));
      assert.ok(row.children[5].matches("button.icon[aria-label]"));
      assert.equal(row.children[4].querySelector(".icon"), null);
    }
  });
}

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
  assert.doesNotMatch(q(".drawer").textContent, /AI 翻译成中文|AI 更新速阅/);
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
    assert.equal(q("#model-id").value, model);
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
  assert.equal(q(".review .clean-row .ai-button").textContent, "AI 识别");
  await click(".review .clean-row .ai-button");
  assert.match(q(".review .ai-result").textContent, /AI 识别结果/);
  assert.equal(q(".drawer"), null);
  assert.equal(q(".review .clean-row input").checked, false);
  assert.equal(q(".safe .clean-row input").checked, true);
  await click(".review .clean-row input");
  await button("AI 识别已选（2）");
  assert.deepEqual(jobs(db)[1].requests, [{ cleaner_id: "safe" }]);
  assert.match(q(".review .ai-result").textContent, /删除影响/);
  await click(".safe .clean-row");
  assert.match(q(".clean-detail").textContent, /这是什么/);
  await button("重新识别");
  assert.equal(jobs(db).at(-1).force, true);
  assert.equal(q(".review .clean-row input").checked, true);
});
test("single and selected summaries preserve original release notes and support regeneration", async (t) => {
  const db = await render(t);
  await click(".legend input");
  await button("AI 更新速阅（2）");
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
  await click(".ai-verified button");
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
  const db = await render(t, true, (db) => {
    db.status.cache_count = 1;
  });
  db.override = (cmd, args) => {
    if (
      cmd === "ai_cached" &&
      db.status.cache_count &&
      args.requests[0]?.cleaner_id
    )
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
    if (cmd === "ai_clear_cache") {
      db.status.cache_count = 0;
      return { ...db.status };
    }
  };
  await scan();
  assert.match(q(".clean-row").textContent, /已缓存的安装包/);
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="false"]'));
  await click(".clean-row .ai-toggle strong");
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="true"]'));
  await act(async () =>
    q(".clean-row .ai-toggle svg").dispatchEvent(
      new window.MouseEvent("click", { bubbles: true }),
    ),
  );
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="false"]'));
  assert.ok(!q(".drawer") && q(".clean-row input").checked);
  await click(".clean-row .ai-button");
  await click("nav button:last-child");
  await click("nav button:nth-child(3)");
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="true"]'));
  await button("重新扫描");
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="false"]'));
  await click(".clean-row");
  assert.ok(q('.clean-detail .ai-toggle[aria-expanded="false"]'));
  await click(".clean-detail .ai-button");
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="true"]'));
  await click(".clean-detail .ai-toggle");
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="false"]'));
  await click('.drawer [aria-label="关闭"]');
  assert.equal(jobs(db).length, 0);
  assert.ok(
    db.calls.some(
      ([c, a]) => c === "ai_cached" && a.requests[0]?.kind === "release",
    ),
  );
  await click("nav button:last-child");
  await button("清空 AI 本地缓存（1 条）");
  await click("nav button:nth-child(3)");
  assert.equal(q(".clean-row .ai-result"), null);
});

const enter = (selector, value) =>
  act(async () => {
    const input = q(selector);
    const setter = Object.getOwnPropertyDescriptor(
      window.HTMLInputElement.prototype,
      "value",
    ).set;
    setter.call(input, value);
    input.dispatchEvent(new window.Event("input", { bubbles: true }));
  });
test("saved provider stays visible during edits and refresh uses the draft endpoint", async (t) => {
  const db = await render(t);
  await click("nav button:last-child");
  const saved = () => q(".ai-saved").textContent;
  assert.match(saved(), /当前生效：本机 Ollama · qwen2.5:7b/);
  await button("DeepSeek");
  assert.match(saved(), /当前生效：本机 Ollama.*有未保存更改/);
  await enter("#ai-settings [type=password]", "fixture-key");
  await click('[aria-label="刷新模型列表"]');
  assert.deepEqual(db.calls.find(([c]) => c === "ai_list_models")[1], {
    baseUrl: "https://api.deepseek.com/v1",
    key: "fixture-key",
  });
  assert.equal(document.querySelectorAll('[role="option"]').length, 3);
  await enter("#model-id", "BETA");
  assert.equal(document.querySelectorAll('[role="option"]').length, 1);
  await click('[role="option"]');
  assert.equal(q("#model-id").value, "beta-model");
  assert.equal(q('[role="listbox"]'), null);
  await button("保存配置");
  assert.equal(saved(), "当前生效：DeepSeek · beta-model");
  assert.equal(q("#ai-settings [type=password]").value, "");
  await click('[aria-label="刷新模型列表"]');
  assert.equal(
    db.calls.filter(([c]) => c === "ai_list_models").at(-1)[1].key,
    "",
  );
  db.status.has_key = true;
  await click("#ai-settings [role=switch]");
  assert.equal(saved(), "已保存：DeepSeek · beta-model（未启用）");
});
test("unsupported model discovery leaves custom model input and saving available", async (t) => {
  const db = await render(t);
  db.override = (cmd) =>
    cmd === "ai_list_models"
      ? Promise.reject("该接口暂不支持拉取模型列表，可直接手动输入模型名")
      : undefined;
  await click("nav button:last-child");
  await button("自定义");
  await enter(".ai-endpoint input", "https://ai.example.test/v1");
  await click('[aria-label="刷新模型列表"]');
  assert.match(q(".ai-model").textContent, /手动输入/);
  await enter("#model-id", "manual-choice");
  await enter("#ai-settings [type=password]", "fixture-key");
  await button("保存配置");
  assert.equal(
    q(".ai-saved").textContent,
    "当前生效：自定义（ai.example.test） · manual-choice",
  );
});
test("newly discovered software supports inline and batch summaries, independent folding and reuse", async (t) => {
  const db = await render(t);
  const rows = [...document.querySelectorAll(".item")];
  const fresh = rows.find((r) => r.querySelector(".fresh"));
  assert.match(fresh.textContent, /待确认软件/);
  await act(async () => fresh.querySelector(".ai-button").click());
  assert.equal(jobs(db)[0].requests[0].notes, "");
  assert.equal(q(".drawer"), null);
  await click('.item [aria-label="收起 AI 更新速阅"]');
  assert.equal(
    fresh.querySelector(".ai-fold").getAttribute("aria-hidden"),
    "true",
  );
  await act(async () => fresh.querySelector(".ai-button").click());
  assert.equal(jobs(db).length, 1);
  assert.equal(
    fresh.querySelector(".ai-fold").getAttribute("aria-hidden"),
    "false",
  );
  await click(".legend input");
  await button("AI 更新速阅（2）");
  await click('.item [aria-label="收起 AI 更新速阅"]');
  assert.equal(
    document.querySelectorAll('.item .ai-fold[aria-hidden="false"]').length,
    1,
  );
  await click('.item [aria-label="展开 AI 更新速阅"]');
  assert.equal(
    document.querySelectorAll('.item .ai-fold[aria-hidden="false"]').length,
    2,
  );
  assert.equal(q(".drawer"), null);
});
test("drawer folds the summary and switches between the full original and forced translation", async (t) => {
  const db = await render(t);
  await click(".item .ai-button");
  await click(".item");
  await click('.drawer [aria-label="收起 AI 更新速阅"]');
  assert.ok(q('.drawer [aria-label="展开 AI 更新速阅"]'));
  await click('.drawer [aria-label="展开 AI 更新速阅"]');
  assert.equal(q(".ai-languages"), null);
  await click(".ai-original summary");
  await act(async () => {
    q(".ai-original").dispatchEvent(new window.Event("toggle"));
  });
  await button("AI 翻译成中文");
  assert.equal(jobs(db).at(-1).requests[0].kind, "release_translation");
  assert.equal(jobs(db).at(-1).force, false);
  assert.match(q(".ai-original .markdown").textContent, /改进了更新稳定性/);
  await button("英文原文");
  assert.match(
    q(".ai-original .markdown").textContent,
    /Improved update stability/,
  );
  await button("中文译文");
  assert.equal(jobs(db).length, 2);
  await button("重新翻译");
  assert.equal(jobs(db).at(-1).force, true);
});

test("batch progress preserves folded results on completion and exposes cancellation", async (t) => {
  const db = await render(t);
  let job, finish;
  db.override = (cmd, args) => {
    if (cmd === "ai_run") {
      job = args.job;
      return new Promise((resolve) => {
        finish = resolve;
      });
    }
  };
  await click(".legend input");
  await button("AI 更新速阅（2）");
  const row = {
    index: 0,
    answer: {
      kind: "release",
      advice: "建议升级",
      bullets: ["修复"],
      compat: "无",
    },
  };
  await act(async () =>
    emit("kitstep://ai-progress", [
      job,
      { stage: "正在提炼", done: 1, total: 2, results: [row] },
    ]),
  );
  assert.equal(
    q(".ai-progress [role=progressbar]").getAttribute("aria-valuenow"),
    "1",
  );
  assert.match(q(".ai-progress button").textContent, /取消/);
  await click(".ai-summary button");
  await act(async () => finish([structuredClone(row), { ...row, index: 1 }]));
  assert.equal(
    document.querySelectorAll(".ai-fold[aria-hidden=true]").length,
    1,
  );
  assert.equal(q(".ai-progress"), null);
});
test("stale model lists cannot replace a different provider's suggestions", async (t) => {
  const db = await render(t);
  let reply;
  db.override = (cmd) =>
    cmd === "ai_list_models"
      ? new Promise((resolve) => {
          reply = resolve;
        })
      : undefined;
  await click("nav button:last-child");
  await click('[aria-label="刷新模型列表"]');
  assert.equal(
    q('[aria-label="刷新模型列表"]').getAttribute("aria-busy"),
    "true",
  );
  await button("OpenAI");
  await act(async () => reply(["stale"]));
  await click("#model-id");
  assert.equal(q("#model-options").textContent, "gpt-4o-mini");
});

function ccSwitch(db, tag = "v4.0.64") {
  const row = db.apps[0];
  row.binding.verified = false;
  row.binding.mode = row.report.app.mode = "Portable";
  row.binding.repository = row.report.repository = "farion1231/cc-switch";
  row.report.latest = tag;
  row.report.status = "UpdateAvailable";
  row.report.local.normalized = "4.0.59";
  row.notes = "CC Switch v4.0.64\n\nImproved update stability.";
}

for (const tag of ["v4.0.64", "4.0.64"]) {
  test(
    "CC Switch pending source uses one body in list, drawer and translation " +
      tag,
    async (t) => {
      const db = await render(t, true, (db) => ccSwitch(db, tag));
      const expected = {
        kind: "release",
        tag,
        repo: "farion1231/cc-switch",
        notes: db.apps[0].notes,
        pre: false,
      };
      assert.match(
        q('.item:has([aria-label="选择 CC Switch"])').textContent,
        /待确认软件/,
      );
      await click('.item:has([aria-label="选择 CC Switch"]) .ai-button');
      assert.deepEqual(jobs(db)[0].requests, [expected]);
      await click(".item .ai-toggle");
      assert.ok(!q(".drawer"));
      await click('.item:has([aria-label="选择 CC Switch"])');
      assert.ok(q('.drawer .ai-toggle[aria-expanded="false"]'));
      assert.equal(q(".drawer .ai-button").textContent, "AI 更新速阅");
      await click(".drawer .ai-button");
      assert.ok(q('.item .ai-toggle[aria-expanded="true"]'));
      assert.equal(jobs(db).length, 1);
      await click(".ai-original summary");
      await act(async () =>
        q(".ai-original").dispatchEvent(new window.Event("toggle")),
      );
      assert.match(
        q(".ai-original .markdown").textContent,
        /CC Switch v4.0.64/,
      );
      await button("AI 翻译成中文");
      assert.deepEqual(jobs(db)[1].requests, [
        { ...expected, kind: "release_translation" },
      ]);
    },
  );
}

function preloadAll(db) {
  ccSwitch(db);
  db.status.cache_count = 4;
  db.override = (cmd, args) => {
    if (cmd === "ai_cached")
      return args.requests.map((r, index) => ({
        index,
        answer:
          r.kind === "release_translation"
            ? { kind: r.kind, translation: "本地译文" }
            : db.answer(r),
      }));
  };
}
test("startup restores collapsed summaries and translation with no AI jobs", async (t) => {
  const db = await render(t, true, preloadAll);
  assert.equal(
    document.querySelectorAll('.item .ai-toggle[aria-expanded="false"]').length,
    2,
  );
  await click('.item:has([aria-label="选择 CC Switch"]) .ai-button');
  await click("nav button:last-child");
  await click("nav button:first-child");
  assert.ok(q('.item .ai-toggle[aria-expanded="true"]'));
  await button("扫描本机");
  assert.equal(
    document.querySelectorAll('.item .ai-toggle[aria-expanded="false"]').length,
    2,
  );
  await click('.item:has([aria-label="选择 CC Switch"]) .ai-button');
  await click('.item:has([aria-label="选择 CC Switch"])');
  assert.ok(q('.drawer .ai-toggle[aria-expanded="true"]'));
  await click(".ai-original summary");
  await act(async () =>
    q(".ai-original").dispatchEvent(new window.Event("toggle")),
  );
  await button("中文译文");
  assert.match(q(".ai-original .markdown").textContent, /本地译文/);
  assert.equal(jobs(db).length, 0);
});
test("disabling AI hides all restored cards and reenabling starts folded", async (t) => {
  const db = await render(t, true, preloadAll);
  await click(".item .ai-toggle");
  await scan();
  await click(".clean-row .ai-toggle");
  await click("nav button:last-child");
  await click("#ai-settings [role=switch]");
  await click("nav button:first-child");
  assert.ok(!q(".ai-result, .ai-button"));
  await click("nav button:nth-child(3)");
  assert.ok(!q(".ai-result, .ai-button"));
  await click("nav button:last-child");
  await click("#ai-settings [role=switch]");
  await button("保存配置");
  await click("nav button:first-child");
  assert.ok(q('.item .ai-toggle[aria-expanded="false"]'));
  await click("nav button:nth-child(3)");
  assert.ok(q('.clean-row .ai-toggle[aria-expanded="false"]'));
  assert.equal(jobs(db).length, 0);
});
test("large batch reuses existing summaries and leaves selected cards folded", async (t) => {
  const db = await render(t, true, (db) => {
    const third = structuredClone(db.apps[0]);
    third.binding.id = "third";
    third.binding.repository = "example/third";
    db.apps.push(third);
  });
  await click(".item .ai-button");
  await click(".legend input");
  await button("AI 更新速阅（3）");
  assert.equal(jobs(db)[1].requests.length, 2);
  assert.equal(
    document.querySelectorAll('.item .ai-toggle[aria-expanded="false"]').length,
    3,
  );
  assert.match(q(".toast-stack").textContent, /已完成 3 项 AI 速阅/);
  await button("AI 更新速阅（3）");
  assert.equal(jobs(db).length, 2);
});

for (const initial of [true, false]) {
  test("current rows keep cached summaries and translations only in details " + (initial ? "at startup" : "on completion"), async (t) => {
    const db = await render(t, true, (db) => {
      preloadAll(db);
      const row = db.apps[0];
      row.binding.verified = true;
      if (initial) {
        row.report.status = "Current";
        row.report.local.normalized = "4.0.64";
        row.check_state = "Cached";
      }
    });
    const item = '.item:has([aria-label="选择 CC Switch"])';
    if (!initial) {
      assert.ok(q(item + " .ai-toggle"));
      await act(() => emit("kitstep://update-progress", {
        id: "app0", stage: "Completed", new_version: "v4.0.64",
      }));
    }
    assert.equal(q(item + " .status.g2").textContent, "最新版");
    assert.ok(q(item + " .status.g2 svg"));
    assert.equal(q(item + " .ai-button"), null);
    assert.equal(q(item + " .ai-result"), null);
    assert.equal(q("header button.primary"), null);
    await click(".legend input");
    assert.equal(q("header .ai-button").textContent, "AI 更新速阅（1）");
    await click(item);
    await click(".drawer .ai-toggle");
    assert.match(q(".drawer").textContent, /建议升级/);
    await click(".ai-original summary");
    await act(async () => q(".ai-original").dispatchEvent(new window.Event("toggle")));
    assert.match(q(".ai-original .markdown").textContent, /Improved update stability/);
    await button("中文译文");
    assert.match(q(".ai-original .markdown").textContent, /本地译文/);
    assert.equal(jobs(db).length, 0);
  });
}

for (const choice of ["Silent", "Interactive", null]) {
  test("pending installer synchronizes list and drawer and resolves once " + choice, async (t) => {
    const db = await render(t);
    const calls = [];
    const waiting = { id: "app0", stage: "AwaitingExit", retained: true, new_version: "v2.2.0" };
    db.override = (cmd, args) => {
      if (cmd === "start_update") return [waiting];
      if (cmd === "resolve_install") {
        calls.push(args);
        if (choice === null) return { id: "app0", stage: "Cancelled", cleaned_bytes: 1200000 };
        if (choice === "Silent" && calls.length === 1) return waiting;
        return { id: "app0", stage: "Completed", new_version: "v2.2.0" };
      }
    };
    await button("更新");
    assert.ok(q(".item .install-guide"));
    assert.match(q(".item .install-guide").textContent, /CC Switch 正在运行.*无需重新下载/);
    assert.equal(q("header button.primary"), null);
    await click('[aria-label="查看 CC Switch 详情"]');
    const guide = ".drawer .install-guide";
    assert.equal(q(guide).textContent, q(".item .install-guide").textContent);
    const label = choice === null ? "取消" : choice === "Silent" ? "继续无感安装" : "仅此次改用普通安装";
    const choose = () => act(async () => {
      [...q(guide).querySelectorAll("button")].find((b) => b.textContent === label).click();
    });
    await choose();
    assert.deepEqual(calls, [{ id: "app0", mode: choice }]);
    if (choice === "Silent") {
      assert.match(q(".toast-stack").textContent, /仍在运行/);
      await choose();
    }
    assert.equal(q(".install-guide"), null);
    if (choice === null) assert.match(q(".toast-stack").textContent, /释放 1.2 MB/);
    else {
      assert.equal(q(".item .status.g2").textContent, "最新版");
      assert.match(q(".toast-stack").textContent, /CC Switch 已更新至 v2.2.0/);
    }
    assert.equal(db.calls.some(([cmd]) => cmd === "save_settings"), false);
  });
}
