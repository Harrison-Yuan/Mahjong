import { invoke } from '@tauri-apps/api/core'

export type TileSuit = 'wan' | 'tong' | 'tiao' | 'honor'

export interface TileView {
  index: number
  suit: TileSuit
  rank: number
  label: string
}

export interface PlayerView {
  seat: number
  isDealer: boolean
  hand: TileView[]
}

export interface TableView {
  seed: number
  dealer: number
  wallRemaining: number
  ruleset: string
  rulesetName: string
  players: PlayerView[]
}

/** 开一局新的随机发牌（不传 seed 则由引擎侧生成） */
export function newRound(seed?: number | null): Promise<TableView> {
  return invoke<TableView>('new_round', { seed: seed ?? null })
}

/** 获取当前牌局（无牌局时为 null） */
export function currentTable(): Promise<TableView | null> {
  return invoke<TableView | null>('current_table')
}
