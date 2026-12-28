export const highlights = [
  "新增「更新清理」，按需查找剪映、网易云音乐、Orca 等软件留下的安装包和旧版本。检查软件更新时也能扫描，随时查看当前目录和进度。",
  "列表直接对比安装包与本机版本。可能待安装的新包、近期下载且看不出版本的文件，默认都不勾选。",
  "每次清理默认移入回收站。选择彻底删除时会再次确认，可以选择不再提醒，也能在「设置」里重新开启。",
  "「下载」文件夹默认不扫描。开启后，只列出超过 7 天、至少 10 MB 的安装程序。想保留的文件可以随时忽略。",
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
