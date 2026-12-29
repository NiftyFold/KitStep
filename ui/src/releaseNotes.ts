export const highlights = [
  "修复了部分软件明明能看到发布说明，AI 速阅和翻译却提示找不到的问题。待确认来源的软件、版本号带不带 v 都能识别。",
  "AI 更新速阅和 AI 识别会保留上次的本地结果。下次打开或重新扫描时默认收起，点标题就能展开或收起，查看缓存不消耗额度。",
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
