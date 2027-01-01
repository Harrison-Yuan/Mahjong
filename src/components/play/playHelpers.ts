import type { CoachOpponentReadView, DiscardView, PlayPlayerView, TileView } from '../../api'

export const SEAT_NAMES = ['本家', '下家', '对家', '上家']

/** 某家最新打出的牌（牌河最后一张），没有弃牌时为 null */
export function latestDiscard(player: PlayPlayerView): DiscardView | null {
  return player.discards.length ? player.discards[player.discards.length - 1] : null
}

/**
 * 本家手牌的显示顺序：理好的牌按原顺序在前，刚摸进的那张挪到最右手边。
 * 摸进的牌与手里同名牌同种，按位置只挪最后一张，不增删牌。
 */
export function handWithDrawnLast(
  hand: TileView[],
  drawn: TileView | null,
): TileView[] {
  if (!drawn) return hand
  for (let i = hand.length - 1; i >= 0; i--) {
    if (hand[i].index === drawn.index) {
      return [...hand.slice(0, i), ...hand.slice(i + 1), hand[i]]
    }
  }
  return hand
}

export function seatName(seat: number): string {
  return SEAT_NAMES[seat] ?? `座位${seat}`
}

export function dangerClass(score: number): string {
  if (score >= 75) return 'danger--high'
  if (score >= 50) return 'danger--mid'
  if (score >= 30) return 'danger--low'
  return 'danger--safe'
}

export function tenpaiClass(score: number): string {
  if (score >= 80) return 'danger--high'
  if (score >= 55) return 'danger--mid'
  return 'danger--safe'
}

/** 进度条宽度：留 4% 起头，空条也看得见 */
export function barWidth(score: number): string {
  return `${Math.max(4, Math.min(100, score))}%`
}

export function suitLabel(read: CoachOpponentReadView): string {
  const names = ['万', '筒', '条']
  let best = 0
  for (let i = 1; i < 3; i++) if (read.suitTension[i] > read.suitTension[best]) best = i
  return read.suitTension[best] >= 60 ? `${names[best]}子需求高` : '花色分散'
}

const MEMORY_KIND_NAMES: Record<string, string> = {
  genbutsu: '现物',
  avoid_suit: '缺色雷区',
  meld_watch: '听牌监听',
  pass: '有豆',
}

export function memoryKindName(kind: string): string {
  return MEMORY_KIND_NAMES[kind] ?? '注意'
}

const PURE_TILE_LABELS = Array.from({ length: 27 }, (_, i) => {
  const suits = ['万', '筒', '条']
  return `${(i % 9) + 1}${suits[Math.floor(i / 9)]}`
})

/** 单个对手约束采样里最可能被和的牌（按条件概率降序取前 3） */
export function topWaitTiles(pct: number[]): { index: number; label: string; pct: number }[] {
  const out: { index: number; label: string; pct: number }[] = []
  for (let i = 0; i < PURE_TILE_LABELS.length; i++) {
    const p = pct[i] ?? 0
    if (p > 0) out.push({ index: i, label: PURE_TILE_LABELS[i], pct: p })
  }
  out.sort((a, b) => b.pct - a.pct)
  return out.slice(0, 3)
}

export function actionLabel(action: string): string {
  switch (action) {
    case 'win':
      return '直接和牌'
    case 'discard':
      return '打出推荐牌'
    case 'gang':
      return '杠'
    case 'peng':
      return '碰'
    default:
      return '过'
  }
}
