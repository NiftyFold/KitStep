export const highlights = [
  "「更新清理」会从安装包里找出软件名称、开发商和图标，再核对本机安装记录。点开文件就能查看详情。",
  "下载中断超过 24 小时的残片、更新完成超过 7 天的留底缓存，以及闲置超过 30 天且本机未找到对应软件的更新包，可安心清理。",
  "近期下载的新包和历史旧版程序文件夹仍由你确认。清理默认移入回收站，方便还原。",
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
