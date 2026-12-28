import { size } from "./state";

export const format = (bytes: number) =>
  bytes >= 1e9 ? (bytes / 1e9).toFixed(2) + " GB" : size(bytes);

type Drive = {
  name: string;
  bytes: number;
  count: number;
  safe: number;
  review: number;
  locked: number;
};

export function driveOf(path: string) {
  const letter = /^(?:\\\\\?\\)?([a-z]):[\\/]/i.exec(path)?.[1];
  return letter ? letter.toUpperCase() + " 盘" : "其他位置";
}

export function distribution(
  items: { path: string; bytes: number; tier: "safe" | "review" | "locked" }[],
) {
  const groups = new Map<string, Drive>();
  let total = 0;
  for (const item of items) {
    const name = driveOf(item.path);
    const drive = groups.get(name) ?? {
      name,
      bytes: 0,
      count: 0,
      safe: 0,
      review: 0,
      locked: 0,
    };
    drive.bytes += item.bytes;
    drive[item.tier] += item.bytes;
    drive.count++;
    groups.set(name, drive);
    total += item.bytes;
  }
  const drives = [...groups.values()].sort(
    (a, b) => b.bytes - a.bytes || a.name.localeCompare(b.name),
  );
  let offset = 0;
  const segments = drives.map((drive, index) => {
    const share = total ? (drive.bytes / total) * 100 : 0;
    const color =
      [
        "var(--drive-blue)",
        "var(--drive-teal)",
        "var(--drive-gold)",
        "var(--drive-purple)",
      ][index] ?? "hsl(" + ((index * 137.5) % 360) + " 58% 56%)";
    const segment = {
      ...drive,
      share,
      percent: Math.floor(share),
      color,
      offset,
    };
    offset += share;
    return segment;
  });
  // Allocate rounding remainders so the displayed percentages add up to 100.
  const remainder = total
    ? 100 - segments.reduce((sum, s) => sum + s.percent, 0)
    : 0;
  const ranked = [...segments].sort(
    (a, b) => b.share - b.percent - (a.share - a.percent),
  );
  for (const segment of ranked.slice(0, remainder)) segment.percent++;
  return { total, segments };
}

export function DriveChart({
  data,
  active,
  choose,
  disabled,
}: {
  data: ReturnType<typeof distribution>;
  active: string;
  choose: (drive: string) => void;
  disabled: boolean;
}) {
  const { total, segments } = data;
  return (
    <section className="panel clean-drives" aria-label="各磁盘残留占用">
      <div className="drive-ring">
        <svg viewBox="0 0 100 100" aria-hidden="true">
          <circle cx="50" cy="50" r="45" stroke="var(--line)" />
          {segments.map(
            ({ name, share, offset, color }) =>
              share > 0 && (
                <circle
                  key={name}
                  cx="50"
                  cy="50"
                  r="45"
                  stroke={color}
                  pathLength="100"
                  strokeDasharray={share < 100 ? share + " 100" : undefined}
                  strokeDashoffset={-offset}
                  opacity={!active || active === name ? 1 : 0.32}
                />
              ),
          )}
        </svg>
        <strong>{format(total)}</strong>
        <small>总残留</small>
      </div>
      <div className="drive-overview">
        <div className="between">
          <b>磁盘占用分布</b>
          <button
            className="ghost"
            disabled={disabled}
            aria-pressed={!active}
            onClick={() => choose("")}
          >
            全部磁盘
          </button>
        </div>
        <div className="drive-list">
          {segments.map(
            ({
              name,
              bytes,
              count,
              safe,
              review,
              locked,
              share,
              percent,
              color,
            }) => (
              <button
                key={name}
                disabled={disabled}
                aria-pressed={active === name}
                title={
                  "可安心清理 " +
                  format(safe) +
                  " · 需确认留存 " +
                  format(review) +
                  " · 使用中 " +
                  format(locked)
                }
                onClick={() => choose(active === name ? "" : name)}
              >
                <i style={{ background: color }} />
                <b>{name}</b>
                <span>
                  {format(bytes)} (
                  {share > 0 && percent === 0
                    ? "<1"
                    : share < 100 && percent === 100
                      ? ">99"
                      : percent}
                  %)
                </span>
                <small>{count} 项</small>
              </button>
            ),
          )}
        </div>
      </div>
    </section>
  );
}
