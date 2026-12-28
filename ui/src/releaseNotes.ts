export const highlights = [
  "修复部分 Windows 代理配置下无法检查更新的问题。连接 GitHub 接口失败时，KitStep 会再试一次公开发布页。",
  "「更新清理」新增磁盘占用环形图。点击盘符就能只看、只清理这个盘，再点一次恢复全部。",
  "清理操作栏贴顶显示，滚动时不再露出下方的文字和复选框。",
  "改进安装包和本机版本的识别。即使只识别出一侧，列表里也能直接看到版本号。",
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
