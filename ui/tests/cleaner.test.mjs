import { readFileSync } from "node:fs";
import { after, test } from "node:test";
import assert from "node:assert/strict";
import { JSDOM } from "jsdom";
import { act, createElement } from "react";
import { createServer } from "vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";

const vite = await createServer({
  configFile: false,
  server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
  esbuild: { jsx: "automatic" },
});
after(() => vite.close());
const q = (s) => document.querySelector(s);
const click = (s) => act(async () => q(s).click());
const rows = ["safe", "review", "locked"].map((tier, i) => ({
  id: tier,
  kind: "package",
  installation: "installed",
  app: ["Orca", "剪映", "Discord"][i],
  path: "D:\\Example\\" + tier + ".exe",
  bytes: (i + 1) * 10000000,
  modified: 123456,
  package_version: ["1.3.2", "1.4.1", null][i],
  installed_version: "1.4.0",
  relation: ["older", "newer", "unknown"][i],
  tier,
  checks: ["核对版本"],
  reason: "说明",
}));
async function render(t) {
  const { window } = new JSDOM("<div id='root'></div>", {
    url: "https://kitstep.test",
  });
  Object.assign(globalThis, {
    window,
    document: window.document,
    IS_REACT_ACT_ENVIRONMENT: true,
  });
  const calls = [];
  const db = { calls, ignored: [], scan: () => rows };
  mockIPC(
    (cmd, args) => {
      calls.push([cmd, args]);
      switch (cmd) {
        case "cleaner_ignored":
          return [...db.ignored];
        case "scan_cleaner":
          return db.scan();
        case "cancel_cleaner_scan":
          return db.cancel?.();
        case "ignore_cleaner":
          db.ignored.push({
            ...rows.find((r) => r.id === args.id),
            added_at: 12345,
          });
          break;
        case "restore_cleaner":
          db.ignored = db.ignored.filter((r) => r.path !== args.path);
          break;
        case "clean_selected":
          return {
            mode: args.mode,
            removed: ["safe"],
            bytes: 10000000,
            skipped: [{ path: rows[1].path, reason: "已占用" }],
          };
      }
    },
    { shouldMockEvents: true },
  );
  const { createRoot } = await import("react-dom/client");
  const { CleanerPage } = await vite.ssrLoadModule("/src/CleanerPage.tsx");
  const root = createRoot(q("#root"));
  await act(async () => root.render(createElement(CleanerPage)));
  t.after(async () => {
    await act(async () => root.unmount());
    clearMocks();
    window.close();
  });
  return db;
}
const start = ".clean-empty button";
const clean = ".clean-summary button";
const mode = ".clean-modes button:last-child";
const submit = ".clean-dialog .clean-actions button:last-child";
test("scan is manual, reports progress, cancels, and checks Downloads only on request", async (t) => {
  const db = await render(t);
  assert.deepEqual(
    db.calls.map((c) => c[0]),
    ["cleaner_ignored"],
  );
  assert.equal(q(".switch input").checked, false);
  db.scan = () =>
    new Promise((_, reject) => (db.cancel = () => reject("扫描已取消")));
  await click(start);
  assert.equal(db.calls.at(-1)[1].downloads, false);
  await act(async () =>
    emit("kitstep://cleaner-progress", {
      percent: 55,
      stage: "正在核对",
      current_path: "D:\\orca-updater\\pending",
      scanned_dirs: 142,
    }),
  );
  assert.equal(q('[role="progressbar"]').getAttribute("aria-valuenow"), "55");
  assert.match(q(".clean-empty").textContent, /正在核对/);
  assert.match(
    q(".clean-location").textContent,
    /已检查 142 个目录 · 当前：D:\\orca-updater\\pending/,
  );
  await click(start);
  assert.equal(q('[role="progressbar"]'), null);
  assert.match(q(".clean-error").textContent, /已取消/);
  db.scan = () => rows;
  await click(".switch input");
  await click(start);
  assert.equal(db.calls.at(-1)[1].downloads, true);
});
test("safe selection, totals, disabled locks, row click isolation, ignore and restore", async (t) => {
  const db = await render(t);
  await click(start);
  assert.equal(q(".safe .clean-row input").checked, true);
  assert.equal(q(".review .clean-row input").checked, false);
  assert.equal(q(".locked .clean-row input").disabled, true);
  assert.match(q(clean).textContent, /10.0 MB/);
  await click(".review .clean-row input");
  assert.equal(q(".drawer"), null);
  assert.match(q(clean).textContent, /30.0 MB/);
  await click(".safe .clean-row .clean-actions button");
  assert.equal(db.calls.at(-1)[0], "reveal_cleaner");
  assert.equal(q(".drawer"), null);
  await click(".review .clean-row");
  assert.match(q(".drawer").textContent, /核对版本/);
  assert.match(
    q(".clean-versions").textContent,
    /安装包版本1.4.1本机安装状态已安装（版本 1.4.0）版本核对结论安装包版本较新/,
  );
  await click(".drawer .dialoghead button");
  await click(".review .clean-row .clean-actions button:last-child");
  assert.equal(q(".drawer"), null);
  assert.equal(q(".review .clean-row"), null);
  assert.match(q(clean).textContent, /10.0 MB/);
  await click(".clean-bar button");
  assert.equal(db.ignored.length, 1);
  await click(".clean-ignore button");
  assert.equal(db.ignored.length, 0);
  assert.equal(q(".clean-ignore"), null);
});
test("rows compare versions, including unknown and same-version packages", async (t) => {
  const db = await render(t);
  db.scan = () => [
    ...rows,
    { ...rows[0], id: "same", package_version: "1.4.0", relation: "same" },
  ];
  await click(start);
  assert.match(
    q(".safe .clean-version").textContent,
    /安装包 1.3.2 · 本机已装 1.4.0（旧版残留）/,
  );
  assert.match(q(".safe.clean-group").textContent, /与当前版一致/);
  assert.match(
    q(".review .clean-version").textContent,
    /1.4.1 · 本机已装 1.4.0（安装包版本较新）/,
  );
  assert.match(q(".locked .clean-version").textContent, /本机已装 1.4.0/);
});
test("cancel never persists skip, every new dialog defaults to recycle and receipt retains skipped items", async (t) => {
  const db = await render(t);
  await click(start);
  await click(".review .clean-row input");
  await click(clean);
  assert.match(q(".clean-warning").textContent, /剪映/);
  await click(mode);
  assert.equal(q(".clean-consent"), null);
  await click(submit);
  assert.equal(q('[role="dialog"]').getAttribute("aria-label"), "确认彻底删除");
  assert.match(q(".clean-dialog").textContent, /所选 2 项（30.0 MB）/);
  await click(".clean-consent input");
  await click(".clean-dialog .clean-actions button");
  assert.equal(window.localStorage.length, 0);
  assert.ok(!db.calls.some((c) => c[0] === "clean_selected"));
  await click(clean);
  assert.equal(q(".clean-modes button").getAttribute("aria-pressed"), "true");
  await click(submit);
  assert.deepEqual(db.calls.at(-1), [
    "clean_selected",
    { ids: ["safe", "review"], mode: "recycle", confirmed: false },
  ]);
  assert.match(q(".clean-receipt").textContent, /打开回收站.*已占用/);
  assert.equal(q(".safe .clean-row"), null);
  assert.equal(document.querySelectorAll(".locked .clean-row").length, 2);
});
test("skip is saved only after second confirmation and never remembers permanent mode", async (t) => {
  const db = await render(t);
  await click(start);
  await click(clean);
  await click(mode);
  await click(submit);
  await click(".clean-consent input");
  assert.equal(window.localStorage.length, 0);
  await click(submit);
  assert.equal(window.localStorage.length, 1);
  assert.deepEqual(db.calls.at(-1), [
    "clean_selected",
    { ids: ["safe"], mode: "permanent", confirmed: true },
  ]);
  await click(".clean-bar button.primary");
  await click(clean);
  assert.equal(q(".clean-modes button").getAttribute("aria-pressed"), "true");
  await click(mode);
  await click(submit);
  assert.equal(q('[role="dialog"]'), null);
  assert.equal(db.calls.filter((c) => c[0] === "clean_selected").length, 2);
});

test("single disk is a complete ring and sticky surface contains only actions and totals", async (t) => {
  await render(t);
  await click(start);
  const ring = q(".drive-ring");
  assert.equal(ring.querySelectorAll("circle").length, 2);
  assert.equal(
    ring.querySelector("circle:last-child").getAttribute("stroke-dasharray"),
    null,
  );
  assert.match(ring.textContent, /60.0 MB总残留/);
  assert.match(q(".drive-list").textContent, /D 盘60.0 MB \(100%\)3 项/);
  assert.match(
    q(".drive-list button").title,
    /可安心清理 10.0 MB · 需确认留存 20.0 MB · 使用中 30.0 MB/,
  );
  assert.ok(q(".cleaner > .clean-sticky > .clean-summary > button"));
  assert.equal(q(".clean-sticky .drive-ring"), null);
  const css = readFileSync(
    new URL("../src/cleaner.css", import.meta.url),
    "utf8",
  );
  const sticky = css.match(/\.clean-sticky\s*\{([^}]+)\}/)[1];
  assert.match(sticky, /position: sticky;/);
  assert.match(sticky, /top: 0;/);
  assert.match(sticky, /background: var\(--surface\);/);
  assert.match(
    css,
    /main:has\(> \.cleaner\)\s*\{\s*padding-top: 0;\s*padding-inline: 0;/,
  );
  assert.match(css, /main > \.cleaner\s*\{\s*width: 100%;/);
});

test("disk filters scope select-all, totals and cleanup, then recompute after cleanup and ignore", async (t) => {
  const db = await render(t);
  db.scan = () => [
    { ...rows[0], path: "c:\\Temp\\installer.exe", bytes: 3000000000 },
    { ...rows[0], id: "other", path: "D:/Temp/other.exe", bytes: 2000000000 },
    { ...rows[1], path: "\\\\?\\C:\\Temp\\review.exe", bytes: 1000000000 },
    { ...rows[2], path: "\\\\server\\share\\file.exe", bytes: 2000000000 },
  ];
  await click(start);
  const legend = ".drive-list button";
  assert.equal(document.querySelectorAll(legend).length, 3);
  assert.match(q(legend).textContent, /C 盘4.00 GB \(50%\)2 项/);
  assert.match(q(".drive-list").textContent, /其他位置/);
  assert.equal(
    q(".drive-ring circle:nth-child(2)").getAttribute("stroke-dasharray"),
    "50 100",
  );
  assert.equal(
    q(".drive-ring circle:nth-child(3)").getAttribute("stroke-dashoffset"),
    "-50",
  );
  await click(legend);
  assert.equal(document.querySelectorAll(".clean-row").length, 2);
  assert.match(q(clean).textContent, /C 盘 · 清理已选 · 3.00 GB/);
  await click(".safe .clean-heading input");
  assert.equal(q(clean).disabled, true);
  await click(legend);
  assert.equal(document.querySelectorAll(".clean-row").length, 4);
  assert.match(q(clean).textContent, /2.00 GB/);
  await click(legend);
  await click(".safe .clean-heading input");
  await click(".drive-overview .between button");
  assert.match(q(clean).textContent, /5.00 GB/);
  await click(legend);
  await click(clean);
  await click(submit);
  assert.deepEqual(db.calls.find(([cmd]) => cmd === "clean_selected")[1].ids, [
    "safe",
  ]);
  assert.match(q(".drive-ring").textContent, /5.00 GB/);
  assert.match(q(".drive-list").textContent, /C 盘1.00 GB \(20%\)1 项/);
  await click(".review .clean-actions button:last-child");
  assert.match(q(".drive-ring").textContent, /4.00 GB/);
  assert.doesNotMatch(q(".drive-list").textContent, /C 盘/);
  assert.equal(document.querySelectorAll(".clean-row").length, 2);
});

test("installer comparison keeps the known side in the row even without a matching version", async (t) => {
  const db = await render(t);
  db.scan = () => [
    {
      ...rows[0],
      path: "C:\\orca-updater\\installer.exe",
      package_version: null,
      relation: "unknown",
    },
    {
      ...rows[1],
      app: "Cherry Studio",
      path: "D:\\Cherry-Studio-1.9.13-x64-setup.exe",
      package_version: "1.9.13",
      installed_version: null,
      relation: "unknown",
    },
  ];
  await click(start);
  assert.match(q(".safe .clean-version").textContent, /本机已装 1.4.0/);
  assert.match(
    q(".review .clean-version").textContent,
    /安装包 1.9.13 · 本机已装，版本未识别/,
  );
});

test("drive totals use byte counts and allocate rounding without inventing space", async () => {
  const { distribution } = await vite.ssrLoadModule("/src/cleanerDrives.tsx");
  const result = distribution(
    ["C", "D", "E"].map((drive) => ({
      path: drive + ":/cache/setup.exe",
      bytes: 1,
      tier: "safe",
    })),
  );
  assert.equal(result.total, 3);
  assert.deepEqual(
    result.segments.map((s) => s.percent),
    [34, 33, 33],
  );
  assert.equal(
    distribution([{ path: "C:/temp/empty.exe", bytes: 0, tier: "locked" }])
      .segments[0].share,
    0,
  );
});

test("cleanup reasons, default selection and disk totals use the same scan result", async (t) => {
  const db = await render(t);
  const reasons = [
    "下载中断残片 · 可安心清理",
    "未在本机找到该软件（疑似已卸载）· 闲置 4 个月",
    "更新完成后的留底缓存（闲置 9 天）",
    "近期下载，可能尚未安装，删除后该软件可能重新下载",
    "已闲置 18 天 · 独立安装包，删除不影响软件使用",
  ];
  db.scan = () =>
    reasons.map((reason, i) => ({
      ...rows[0],
      id: String(i),
      kind: i === 0 ? "fragment" : "package",
      installation: "missing",
      tier: i < 3 ? "safe" : "review",
      app: "粉笔学生端",
      company_name: "粉笔科技",
      product_name: "粉笔学生端",
      path: "D:\\fenbi-student-updater\\" + i + ".exe",
      installed_version: null,
      relation: "unknown",
      reason,
      checks: [reason],
    }));
  await click(start);
  const items = [...document.querySelectorAll(".clean-row")];
  assert.equal(items.length, 5);
  items.forEach((item, i) => {
    assert.ok(item.textContent.includes(reasons[i]));
    assert.equal(item.querySelector("input").checked, i < 3);
    assert.equal(item.textContent.includes("可能尚未安装"), i === 3);
    assert.doesNotMatch(item.textContent, /本机版本未识别/);
  });
  assert.match(
    q(".safe .clean-row:nth-child(4)").textContent,
    /安装包 1.3.2 · 更新完成后的留底缓存/,
  );
  assert.match(q(".drive-ring").textContent, /50.0 MB/);
  assert.match(
    q(".drive-list button").title,
    /可安心清理 30.0 MB · 需确认留存 20.0 MB/,
  );
  assert.match(q(clean).textContent, /30.0 MB/);
  await click(".safe .clean-row");
  assert.match(
    q(".clean-versions").textContent,
    /本机安装状态未在本机找到该软件（可能已卸载）开发商粉笔科技产品信息粉笔学生端/,
  );
  assert.match(q(".drawer").textContent, /fenbi-student-updater/);
  assert.equal(
    q(".clean-guidance").textContent,
    "这是独立安装文件，不是软件本体；删除不会让软件打不开，默认移入回收站随时可还原。",
  );
});

test("old program folders have distinct advice and no installer reassurance", async (t) => {
  const db = await render(t);
  db.scan = () => [
    {
      ...rows[1],
      kind: "old",
      path: "D:\\剪映\\Apps\\1.2.0",
      package_version: "1.2.0",
      relation: "older",
    },
  ];
  await click(start);
  assert.equal(q(".review .clean-row input").checked, false);
  await click(".review .clean-row");
  assert.match(
    q(".clean-versions").textContent,
    /历史版本1.2.0本机安装状态已安装（版本 1.4.0）/,
  );
  assert.equal(
    q(".clean-guidance").textContent,
    "这是保留的历史旧版程序文件夹，请确认软件当前版本运行正常后再清理。",
  );
  assert.doesNotMatch(q(".drawer").textContent, /独立安装文件/);
});
