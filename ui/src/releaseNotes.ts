export const highlights = [
  "大安装包下载更快了。下载时可以暂停，稍后继续，也可以直接取消并清除临时缓存。",
  "下载较慢时，如果你刚开启或切换了系统代理，可以一键重新连接。",
  "下载中或已暂停时，关闭 KitStep 可以选择取消下载并退出。安装或回退过程中仍会提醒你等待完成。",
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
