export const highlights = [
  "在「我的软件」里扫描桌面开源软件，批量检查和更新。只想看新版本？选「仅关注」就好。",
  "用 npm、pnpm 或 bun 安装的 Agent CLI 可以直接从 npm 查更新，不占用 GitHub API 额度。",
  "AI Skills 更新前先看 Diff 预览。发现本地改动时，KitStep 会暂停更新，你可以先备份再覆盖，也可以跳过这次更新。",
  "安装前核对 SHA-256，校验不通过就停止安装。",
  "新版用不惯？有可用备份的软件和技能，14 天内可以一键回退。",
  "通过 GitHub OAuth 一键登录，按提示在浏览器里授权，无需手动复制令牌。",
];
export function shouldShowOnboarding(
  onboardingSeen: boolean | null | undefined,
  seenVersion: string | null | undefined,
  apps: number,
) {
  return !onboardingSeen && !seenVersion && apps === 0;
}
export function shouldShowNotes(
  seen: string | null | undefined,
  current: string,
  apps: number,
) {
  return seen !== current && (!!seen || apps > 0);
}
