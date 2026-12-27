export const highlights = [
  "重新扫描时，已卸载的「新发现」软件会自动清理。已确认的软件和手动关联的技能会保留配置，找不到时可一键移除。",
  "小屏幕开了高缩放，启动时窗口会自动避开任务栏，标题栏和底部按钮都更容易够到。",
  "在 4K 和超宽屏上，软件列表、AI Skills 和设置页会居中显示，查看更新日志和技能改动时，详情面板也会随窗口调整宽度。",
  "窗口缩小时，筛选、搜索和列表操作更紧凑，新手引导的底部按钮也能正常使用。",
  "标题栏和任务栏图标会跟随屏幕缩放，软件列表也会优先使用清晰的图标。",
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
