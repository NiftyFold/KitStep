export const highlights = [
  "「我的软件」的版本、状态和操作按钮都和表头居中对齐，详情箭头单独靠右。小窗下载时，进度条仍横跨两列。",
  "AI Skills 的目录、来源、状态和操作也按列居中。更新清理的分组总量和每个文件的大小排在同一列。",
  "中英文使用说明和截图已更新，方便查找下载续传、回退和 AI 辅助的用法。",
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
