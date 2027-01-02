export const highlights = [
  "软件还在运行时，可以退出后继续无感安装，也可以仅这一次改用普通安装。已校验的安装包会保留，取消后会自动清理。",
  "更新成功后，列表立即显示「最新版」。只有可更新的软件才显示 AI 更新速阅，之前的速阅和翻译仍可在详情中回看。",
  "安装方式统一叫「无感安装」和「普通安装」。新发现的软件标为「待确认软件」，核对后点「确认」即可。",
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
