export const highlights = [
  "AI 辅助默认关闭。可在设置里选择服务商或本机 Ollama，只有你主动点击时才会发送脱敏信息。",
  "看不懂更新包？单独或批量辨认它的用途和删除影响，原有安全分级与勾选保持不变。",
  "「我的软件」可把公开发布说明提炼成中文重点。未匹配的软件也能帮找仓库，经 GitHub 核实后由你确认来源。",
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
