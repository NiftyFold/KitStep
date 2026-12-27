import { test, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createServer } from "vite";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import {
  abnormal,
  checkSummary,
  lastEvent,
  matches,
  ready,
  scanSummary,
  selectableRow,
  selection,
  totals,
} from "../src/state.ts";
import { statuses } from "../src/zh.ts";

const server = await createServer({
  configFile: false,
  server: { middlewareMode: true, hmr: false, watch: null },
  optimizeDeps: { noDiscovery: true },
  esbuild: { jsx: "automatic" },
});
after(() => server.close());

const { Status } = await server.ssrLoadModule("/src/main.tsx");
const { Details } = await server.ssrLoadModule("/src/overlays.tsx");
const { SkillDrawer, SKILL_STATUS_LABELS } = await server.ssrLoadModule(
  "/src/SkillsPage.tsx",
);

const missingAppRow = {
  web_access: "ApiOnly",
  version_only: false,
  reviewed_digest: null,
  reviewed_manifest: null,
  checked_at: null,
  check_state: "Unchecked",
  binding: {
    id: "missing-1",
    name: "MovedTool",
    repository: "org/movedtool",
    mode: "Portable",
    asset_pattern: null,
    include_prerelease: false,
    skipped_tag: null,
    verified: true,
    executable: "\\\\?\\C:\\Tools/MovedTool\\MovedTool.exe",
    install_path: "C:\\Tools\\MovedTool",
    last_known_version: "1.2.0",
    asset_rule: null,
    source_kind: "github",
  },
  report: {
    app: {
      name: "MovedTool",
      executable: "C:\\Tools\\MovedTool\\MovedTool.exe",
      mode: "Portable",
      updater_hints: [],
    },
    local: null,
    repository: "org/movedtool",
    latest: null,
    matched_asset: null,
    status: "Missing",
    error: null,
    evidence: [],
  },
  notes: null,
  sources: [],
  last_failure: ["Failed", "old error"],
};

test("missing apps are non-abnormal, non-selectable, and excluded from batch updates and totals", () => {
  assert.equal(statuses.Missing, "未找到程序");
  assert.equal(abnormal(missingAppRow), false);
  assert.equal(lastEvent(missingAppRow), undefined);
  assert.equal(ready(missingAppRow), false);
  assert.equal(selectableRow(missingAppRow), false);

  assert.equal(matches(missingAppRow, undefined, 0), true); // 全部
  assert.equal(matches(missingAppRow, undefined, 1), false); // 可更新
  assert.equal(matches(missingAppRow, undefined, 2), false); // 待核对
  assert.equal(matches(missingAppRow, undefined, 3), false); // 已最新
  assert.equal(matches(missingAppRow, undefined, 4), false); // 异常
  assert.equal(matches(missingAppRow, undefined, 5), false); // 仅关注
  assert.equal(matches(missingAppRow, undefined, 7), true); // 桌面软件

  const picked = selection([missingAppRow], ["missing-1"], [missingAppRow]);
  assert.deepEqual(picked.picked, []);
  assert.deepEqual(picked.targets, []);

  assert.deepEqual(totals([missingAppRow]), {
    checked: 0,
    cached: 0,
    failed: 0,
    pending: 0,
    found: 0,
    updates: 0,
  });
  assert.equal(checkSummary([missingAppRow]), "");
});

test("Status and Details render gentle missing state without red failure labels", () => {
  const pillHtml = renderToStaticMarkup(
    createElement(Status, {
      row: missingAppRow,
      paused: false,
      reviewing: false,
    }),
  );
  assert.match(pillHtml, /class="status"/);
  assert.match(pillHtml, /未找到程序/);
  assert.doesNotMatch(pillHtml, /\bg3\b/);
  assert.doesNotMatch(pillHtml, /检查失败/);

  const drawerHtml = renderToStaticMarkup(
    createElement(Details, {
      row: missingAppRow,
      paused: false,
      checkBlocked: false,
      reviewing: false,
      disabled: false,
      run: async () => {},
      onClose: () => {},
      onSave: () => {},
      onEdit: () => {},
      onCheck: () => {},
      onReview: () => {},
      onPublicWeb: () => {},
      onVerify: () => {},
      onIgnore: () => {},
      onUpdate: () => {},
      onRollback: async () => {},
      onRemove: () => {},
      onWatch: () => {},
      onSeen: () => {},
      onInstall: () => {},
    }),
  );
  assert.match(drawerHtml, /未找到程序/);
  assert.match(drawerHtml, /重新指定路径/);
  assert.match(drawerHtml, /转为仅关注/);
  assert.match(drawerHtml, /从列表移除/);
  assert.match(drawerHtml, /C:\\Tools\\MovedTool\\MovedTool\.exe/);
  assert.doesNotMatch(drawerHtml, /检查失败/);

  const appSource = readFileSync(
    new URL("../src/main.tsx", import.meta.url),
    "utf8",
  );
  assert.match(
    appSource,
    /missing \? \(\s*<button[\s\S]*?stopPropagation\(\)[\s\S]*?removeApp\(r\)[\s\S]*?移除\s*<\/button>/,
  );
});

test("scanSummary reports automatic cleanup counts concisely", () => {
  assert.equal(scanSummary(0, 1, 0), "扫描完成，已自动清理 1 款已卸载项");
  assert.equal(
    scanSummary(2, 1, 0),
    "已添加 2 款软件，请核对 GitHub 仓库，已自动清理 1 款已卸载项",
  );
  assert.equal(scanSummary(0, 0, 0), "扫描完成，未发现新的匹配软件");
  assert.equal(
    scanSummary(0, 2, 1),
    "1 款候选软件暂时无法核对，请稍后重新扫描，已自动清理 2 款已卸载项",
  );
});

test("SkillDrawer renders gentle missing state for deleted skill directories", () => {
  assert.equal(SKILL_STATUS_LABELS.Missing, "目录已移除");
  const manualMissingSkill = {
    id: "skill-missing",
    name: "DemoSkill",
    description: "",
    canonical_path: "\\\\?\\C:\\Skills/demo-skill",
    entries: [],
    shared_symlink: false,
    source: {
      kind: "manual_github",
      github_repo: "org/skills",
      git_ref: "main",
      subpath: "demo-skill",
      tracked_ref: "abc1234",
    },
    status: "Missing",
    checked_at: null,
    remote_ref: null,
    remote_version: null,
    summary: null,
    changed_files: [],
    diff_preview: null,
    diff_truncated: false,
    local_modified: [],
    skipped_ref: null,
    error: null,
    rollback: null,
  };
  const html = renderToStaticMarkup(
    createElement(SkillDrawer, {
      skill: manualMissingSkill,
      disabled: false,
      run: async () => {},
      onClose: () => {},
      onUpdated: async () => {},
    }),
  );
  assert.match(html, /目录已移除/);
  assert.match(html, /已保留手动绑定的来源/);
  assert.match(html, /C:\\Skills\\demo-skill/);
  assert.match(html, /从列表移除/);
  assert.doesNotMatch(html, /\bg3\b/);
});
