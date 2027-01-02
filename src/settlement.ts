import type { ScoreLine, SettlementView, SettleLineView } from './api'

/** 结算流水的展示分类：把引擎内部 kind 翻译成玩家看得懂的词 */
const KIND_LABELS: Record<string, string> = {
  fan: '牌型分',
  gang: '豆分',
  chicken: '鸡分',
  chajiao: '查叫',
  penalty: '罚分',
}

export function settleKindLabel(kind: string): string {
  return KIND_LABELS[kind] ?? kind
}

/** 明细行的细分标签：把鸡分 / 豆分里的具体条目（冲锋鸡、责任鸡、闷豆……）点出来 */
const LINE_LABELS: Record<string, string> = {
  fan: '牌型',
  dian_dou: '点豆',
  men_dou: '闷豆',
  zhuanwan_dou: '转弯豆',
  chicken_hold: '鸡牌',
  chongfeng_yaoji: '冲锋鸡',
  chongfeng_wuguji: '冲锋鸡',
  zeren_yaoji: '责任鸡',
  zeren_wuguji: '责任鸡',
  baoji: '包鸡',
  chajiao: '查叫',
  sha_bao: '被杀报',
  quanshao: '全烧',
}

function settleLineLabel(l: SettleLineView): string {
  return LINE_LABELS[l.id] ?? settleKindLabel(l.kind)
}

const KIND_ORDER: Record<string, number> = {
  fan: 0,
  gang: 1,
  chicken: 2,
  chajiao: 3,
  penalty: 4,
}

/** 某一位玩家在当前结算里的单条明细 */
export interface SeatSettleItem {
  key: string
  /** 样式分类：fan / gang / chicken / chajiao / penalty */
  kind: string
  kindLabel: string
  label: string
  detail: string
  fan: number
  /** 相对本座位：正为收入，负为支出，0 为纯说明 */
  delta: number
  /** 同一笔向多家收付时的家数（如自摸三家各付记 3 家） */
  count: number
}

/** 四家结算明细卡：按座位聚合收支与听牌状态 */
export interface SeatSettleDetail {
  seat: number
  isWinner: boolean
  ting: boolean
  net: number
  items: SeatSettleItem[]
  /** 和牌者的牌型算番（其余座位为空） */
  fanLines: ScoreLine[]
}

/**
 * 把逐笔流水按座位拆成收支明细：同一条事件对同一座位只留一行（多付款方合并计家数），
 * 收入在前、纯说明居中、支出在后，同类按牌型 / 豆 / 鸡 / 查叫 / 罚分排序。
 */
export function buildSeatSettleDetails(s: SettlementView): SeatSettleDetail[] {
  return s.net.map((net, seat) => {
    const map = new Map<string, SeatSettleItem>()
    for (const l of s.lines) {
      const isIn = l.to === seat
      const isOut = l.from === seat
      if (!isIn && !isOut) continue
      const delta = isIn ? l.amount : -l.amount
      const key = [l.id, l.kind, l.label, l.detail, l.fan, delta > 0 ? '+' : delta < 0 ? '-' : '0'].join('|')
      const existing = map.get(key)
      if (existing) {
        existing.delta += delta
        existing.count += 1
        continue
      }
      map.set(key, {
        key,
        kind: l.kind,
        kindLabel: settleLineLabel(l),
        label: l.label,
        detail: l.detail,
        fan: l.fan,
        delta,
        count: 1,
      })
    }
    const rank = (d: number) => (d > 0 ? 0 : d === 0 ? 1 : 2)
    const items = Array.from(map.values()).sort(
      (a, b) =>
        rank(a.delta) - rank(b.delta) ||
        (KIND_ORDER[a.kind] ?? 9) - (KIND_ORDER[b.kind] ?? 9),
    )
    return {
      seat,
      isWinner: s.winner === seat,
      ting: s.ting[seat] ?? false,
      net,
      items,
      fanLines: s.winner === seat ? (s.fanSheet?.lines ?? []) : [],
    }
  })
}

export interface SettleLineGroup {
  key: string
  kind: string
  kindLabel: string
  label: string
  detail: string
  /** 付款方列表（多人为同一笔事件的各付一份） */
  payers: number[]
  /** 收款方 */
  to: number
  /** 每位付款方的分数；0 表示纯说明行 */
  perAmount: number
  /** 该事件总分（多付款方已累计） */
  totalAmount: number
  /** 是否涉及本家 */
  involvesSelf: boolean
}

/**
 * 把逐笔转移流水合并成「事件」：
 * 同一事件（自摸 / 持有鸡牌 / 暗杠 / 查叫等）向多家收钱只展示一行，
 * 列出付款方并给出单人金额与合计，避免同一条内容重复出现 3 次。
 */
export function groupSettleLines(lines: SettleLineView[]): SettleLineGroup[] {
  const map = new Map<string, SettleLineGroup>()
  for (const l of lines) {
    const key = [l.id, l.kind, l.label, l.detail, l.amount, l.to].join('|')
    let g = map.get(key)
    if (!g) {
      g = {
        key,
        kind: l.kind,
        kindLabel: settleKindLabel(l.kind),
        label: l.label,
        detail: l.detail,
        payers: [],
        to: l.to,
        perAmount: l.from === null ? 0 : l.amount,
        totalAmount: 0,
        involvesSelf: l.to === 0,
      }
      map.set(key, g)
    }
    if (l.from !== null && !g.payers.includes(l.from)) {
      g.payers.push(l.from)
      g.involvesSelf = true
    }
  }
  return Array.from(map.values()).map((g) => ({
    ...g,
    totalAmount: g.payers.length ? g.perAmount * g.payers.length : 0,
  }))
}
