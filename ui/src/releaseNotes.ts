export const highlights = [
  "设置里能看到当前生效的服务商和模型。点刷新可选取最新模型，也能直接输入模型名。",
  "在「我的软件」点「AI 更新速阅」，单款或多选都能看更新要点。看完可以收起，也能把原始发布说明翻译成中文。",
  "「更新清理」统一使用「AI 识别」，支持单个或批量查看文件用途和删除影响。",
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
