import type { SettleLineView } from './api'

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
