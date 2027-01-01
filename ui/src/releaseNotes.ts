export const highlights = [
  "从 GitHub 下载持续较慢时，会提醒你检查网络。跟随系统代理时，开启或切换代理后会自动重连，支持续传的下载会从原进度继续。",
  "上次下载遇到的网络错误会留在更新历史里，重启或重新检查后不再挂在列表上。本次错误提示也可以收起。",
  "小窗口里也能看清下载进度、速度和大小，暂停和取消按钮不再挤在一起。",
  "静默更新前会检查软件是否还在运行。遇到 BrimDeck 等驻留托盘的软件，可先退出再重试，或改用「弹出向导」。",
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
