import * as THREE from 'three'
import type { PlayPlayerView } from '../api'
import type { TableAssets } from './tableAssets'
import {
  FLAT_SCALE,
  MELD_SCALE,
  MELD_STEP,
  MELD_Z,
  discardSlot,
  layoutFlat,
} from './tableLayout'

/** 单个座位的副露与牌河：只在数据变化时重建 / 追加，不再跟随每次状态更新整块刷新 */
export class SeatPiles {
  private meldGroup = new THREE.Group()
  private discardGroup = new THREE.Group()
  private meldKey = ''
  private discardCount = 0
  /** 本家 / 各家最新打出的那张牌周围的冷白光圈，让“刚发生了什么”一眼可见 */
  private lastMark: THREE.Mesh | null = null

  constructor(
    private seatGroup: THREE.Group,
    private assets: TableAssets,
  ) {
    seatGroup.add(this.meldGroup, this.discardGroup)
  }

  sync(player: PlayPlayerView) {
    this.syncMelds(player)
    this.syncDiscards(player)
    this.markLatest(player)
  }

  private syncMelds(player: PlayPlayerView) {
    const key = player.melds.map((m) => `${m.tile.index}:${m.isGang ? 4 : 3}`).join(',')
    if (key === this.meldKey) return
    this.meldKey = key
    this.meldGroup.clear()
    if (!player.melds.length) return
    let totalCols = 0
    for (const m of player.melds) totalCols += m.isGang ? 4 : 3
    const startX = -((totalCols - 1) * MELD_STEP) / 2
    let col = 0
    for (const m of player.melds) {
      const n = m.isGang ? 4 : 3
      for (let j = 0; j < n; j++) {
        const tile = this.assets.makeTile(m.tile.index, false).group
        layoutFlat(tile, MELD_SCALE)
        tile.position.x = startX + col * MELD_STEP
        tile.position.z = MELD_Z
        this.meldGroup.add(tile)
        col += 1
      }
    }
  }

  private syncDiscards(player: PlayPlayerView) {
    const n = player.discards.length
    if (n < this.discardCount) {
      // 弃牌被碰杠拿走或新开一局：整条牌河重置
      this.discardGroup.clear()
      this.discardCount = 0
      this.lastMark = null
    }
    for (let idx = this.discardCount; idx < n; idx++) {
      const d = player.discards[idx]
      const tile = this.assets.makeTile(d.tile.index, false, false).group
      layoutFlat(tile, FLAT_SCALE)
      const pos = discardSlot(idx)
      tile.position.x = pos.x
      tile.position.z = pos.z
      this.discardGroup.add(tile)
    }
    this.discardCount = n
  }

  /** 把光圈挪到最新一张弃牌下面；牌河空则隐藏 */
  private markLatest(player: PlayPlayerView) {
    const n = player.discards.length
    if (!n) {
      if (this.lastMark) this.lastMark.visible = false
      return
    }
    if (!this.lastMark) {
      this.lastMark = new THREE.Mesh(this.assets.glowGeo, this.assets.glowNewMat)
      this.lastMark.rotation.x = -Math.PI / 2
      this.lastMark.scale.set(0.52, 0.86, 1)
      this.lastMark.renderOrder = 1
      this.discardGroup.add(this.lastMark)
    } else {
      this.lastMark.visible = true
    }
    const pos = discardSlot(n - 1)
    this.lastMark.position.set(pos.x, 0.014, pos.z)
  }

  dispose() {
    this.lastMark = null
    this.meldGroup.clear()
    this.discardGroup.clear()
  }
}
