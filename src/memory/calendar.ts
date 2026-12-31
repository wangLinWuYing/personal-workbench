export const scenes = {
  auto: '跟随时间',
  mist: '晨雾',
  lake: '晴湖',
  glow: '晚霞',
  stars: '星夜',
}
export type Scene = keyof typeof scenes

export function phase(hour: number) {
  return hour < 5 || hour >= 20
    ? 'stars'
    : hour < 10
      ? 'mist'
      : hour < 17
        ? 'lake'
        : 'glow'
}

export function localDate(d: Date) {
  const pair = (n: number) => String(n).padStart(2, '0')
  return [d.getFullYear(), pair(d.getMonth() + 1), pair(d.getDate())].join('-')
}

// Each local day has twelve wall-clock slots. A DST jump can change their duration.
export function weekEnding(today: Date) {
  const at = (day: number, hour: number) =>
    new Date(
      today.getFullYear(),
      today.getMonth(),
      today.getDate() - 6 + day,
      hour,
    )
  const days = Array.from({ length: 7 }, (_, i) => at(i, 0))
  const edges = Array.from(
    { length: 85 },
    (_, i) => at(Math.floor(i / 12), (i % 12) * 2).getTime() / 1000,
  )
  return { days, edges }
}

export function nextChange(now: Date) {
  const next = new Date(now)
  next.setHours(
    [5, 10, 17, 20, 24].find((h) => h > now.getHours())!,
    0,
    0,
    0,
  )
  return next.getTime() - now.getTime()
}
