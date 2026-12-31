import * as THREE from 'three'
import type { TableAssets } from './tableAssets'
import {
  DRAWN_GAP,
  HAND_Z,
  TILE_H,
  TILE_SPACING,
  TILE_W,
  handSlotX,
} from './tableLayout'

export interface HandHighlight {
  selectedTile: number | null
  clickableTiles: number[]
  recommendedTiles: number[]
  coachEnabled: boolean
}

export interface HandTileRecord {
  kindIndex: number | null
  group: THREE.Group
  face: THREE.Mesh | null
  baseY: number
  selectable: boolean
  pickTargets: THREE.Mesh[]
  shadow: THREE.Mesh | null
  shadowMat: THREE.MeshBasicMaterial | null
  glow: THREE.Mesh | null
  lift: number
  targetLift: number
  x: number
  targetX: number
  scale: number
  targetScale: number
  removing: boolean
  placed: boolean
}

const BASE_Y = TILE_H / 2 + 0.02

/**
 * 单个座位的手牌行。
 * 牌对象常驻：数量变化时只增删尾牌，其余牌平滑滑动到新位置，
 * 避免每次状态更新把整排手牌清空重建（视觉上“整排消失”）。
 */
export class HandRow {
  private records: HandTileRecord[] = []
  private spacing: number
  private separateLast = false
  private highlights: HandHighlight = {
    selectedTile: null,
    clickableTiles: [],
    recommendedTiles: [],
    coachEnabled: false,
  }

  constructor(
    private seatGroup: THREE.Group,
    private assets: TableAssets,
    private isSelf: boolean,
    private glowRecMat: THREE.MeshBasicMaterial,
    private glowSelMat: THREE.MeshBasicMaterial,
    private glowNewMat: THREE.MeshBasicMaterial,
  ) {
    // 对手立牌紧贴排列，不留明显缝隙
    this.spacing = isSelf ? TILE_SPACING : TILE_W - 0.018
  }

  /** 同步目标手牌：本家传各张牌种，对手传 handCount 个 null。
   * separateLast 为真时，最右一张（刚摸进的牌）与其余手牌之间留额外间距 */
  sync(kinds: Array<number | null>, separateLast = false) {
    this.separateLast = this.isSelf && separateLast
    const active = this.records.filter((r) => !r.removing)
    for (let i = 0; i < Math.min(active.length, kinds.length); i++) {
      const rec = active[i]
      const kind = kinds[i]
      if (kind !== rec.kindIndex) {
        rec.kindIndex = kind
        if (rec.face && kind !== null) rec.face.material = this.assets.getFaceMaterial(kind)
      }
    }
    if (active.length > kinds.length) {
      // 多余的牌原地缩小退出，其余牌向内收：视觉上是手牌变短
      for (let i = kinds.length; i < active.length; i++) {
        const rec = active[i]
        rec.removing = true
        rec.targetScale = 0
        rec.targetLift = 0
        if (rec.glow) rec.glow.visible = false
        if (rec.shadow) rec.shadow.visible = false
      }
    }
    for (let i = active.length; i < kinds.length; i++) {
      this.spawn(kinds[i])
    }
    this.relayout()
  }

  private spawn(kind: number | null) {
    const { group, face } = this.assets.makeTile(this.isSelf ? kind : null, true)
    group.position.set(0, BASE_Y, HAND_Z)
    this.seatGroup.add(group)
    const record: HandTileRecord = {
      kindIndex: kind,
      group,
      face,
      baseY: BASE_Y,
      selectable: false,
      pickTargets: [],
      shadow: null,
      shadowMat: null,
      glow: null,
      lift: 0,
      targetLift: 0,
      x: 0,
      targetX: 0,
      scale: 1,
      targetScale: 1,
      removing: false,
      placed: false,
    }
    if (this.isSelf) {
      const shadowMat = new THREE.MeshBasicMaterial({
        map: this.assets.contactShadowTex,
        transparent: true,
        opacity: 0.34,
        depthWrite: false,
      })
      const shadow = new THREE.Mesh(this.assets.shadowGeo, shadowMat)
      shadow.rotation.x = -Math.PI / 2
      shadow.position.set(0, 0.013, HAND_Z)
      shadow.renderOrder = 1
      this.seatGroup.add(shadow)
      const glow = new THREE.Mesh(this.assets.glowGeo, this.glowRecMat)
      glow.rotation.x = -Math.PI / 2
      glow.position.set(0, 0.018, HAND_Z)
      glow.renderOrder = 2
      glow.visible = false
      this.seatGroup.add(glow)
      const pickTargets: THREE.Mesh[] = []
      group.traverse((obj) => {
        if ((obj as THREE.Mesh).isMesh) pickTargets.push(obj as THREE.Mesh)
      })
      for (const m of pickTargets) m.userData.handRecord = record
      record.pickTargets = pickTargets
      record.shadow = shadow
      record.shadowMat = shadowMat
      record.glow = glow
    }
    this.records.push(record)
  }

  private relayout() {
    const gap = this.separateLast ? DRAWN_GAP : 0
    const active = this.records.filter((r) => !r.removing)
    const count = active.length
    active.forEach((r, i) => {
      r.targetX = handSlotX(i, count, this.spacing, gap)
      this.placeNew(r)
    })
    this.records
      .filter((r) => r.removing)
      .forEach((r, j) => {
        r.targetX = handSlotX(count + j, count, this.spacing, gap)
        this.placeNew(r)
      })
  }

  /** 新生成的牌直接落到目标槽位，避免从桌心飞入；已有牌则平滑滑动 */
  private placeNew(rec: HandTileRecord) {
    if (rec.placed) return
    rec.placed = true
    rec.x = rec.targetX
    rec.group.position.x = rec.targetX
    if (rec.shadow) rec.shadow.position.x = rec.targetX
    if (rec.glow) rec.glow.position.x = rec.targetX
  }

  applyHighlights(next: HandHighlight) {
    this.highlights = {
      selectedTile: next.selectedTile,
      clickableTiles: [...next.clickableTiles],
      recommendedTiles: [...next.recommendedTiles],
      coachEnabled: next.coachEnabled,
    }
    const clickable = new Set(this.highlights.clickableTiles)
    const recommended = new Set(this.highlights.coachEnabled ? this.highlights.recommendedTiles : [])
    const active = this.records.filter((r) => !r.removing)
    const drawnIdx = this.separateLast ? active.length - 1 : -1
    active.forEach((r, i) => {
      r.selectable = this.isSelf && r.kindIndex !== null && clickable.has(r.kindIndex)
      const selected = this.isSelf && this.highlights.selectedTile === r.kindIndex
      const rec = this.isSelf && r.kindIndex !== null && recommended.has(r.kindIndex)
      // 刚摸进的那张：略微抬起 + 冷白光圈，即使没有任何标记也一眼能认出
      const drawn = i === drawnIdx
      r.targetLift = selected ? 0.15 : drawn ? 0.075 : rec ? 0.04 : 0
      if (r.glow) {
        r.glow.visible = selected || rec || drawn
        r.glow.material = selected ? this.glowSelMat : drawn ? this.glowNewMat : this.glowRecMat
        const gs = selected ? 1.08 : drawn ? 0.96 : 0.86
        r.glow.scale.set(gs, gs, 1)
      }
    })
  }

  /** 可拾取的本家手牌网格 */
  selectableTargets(): THREE.Mesh[] {
    const out: THREE.Mesh[] = []
    for (const r of this.records) {
      if (!r.removing && r.selectable) out.push(...r.pickTargets)
    }
    return out
  }

  /** 每帧更新滑动 / 抬起 / 退出过渡，返回是否有可见变化 */
  update(dt: number): boolean {
    const k = 1 - Math.exp(-15 * dt)
    let changed = false
    for (const r of this.records) {
      if (Math.abs(r.targetX - r.x) > 0.0008) {
        r.x += (r.targetX - r.x) * k
        if (Math.abs(r.targetX - r.x) <= 0.0008) r.x = r.targetX
        r.group.position.x = r.x
        if (r.shadow) r.shadow.position.x = r.x
        if (r.glow) r.glow.position.x = r.x
        changed = true
      }
      if (Math.abs(r.targetLift - r.lift) > 0.0004) {
        r.lift += (r.targetLift - r.lift) * k
        if (Math.abs(r.targetLift - r.lift) <= 0.0004) r.lift = r.targetLift
        r.group.position.y = r.baseY + r.lift
        if (r.shadowMat) {
          const t = Math.min(1, r.lift / 0.15)
          r.shadowMat.opacity = 0.34 * (1 - t * 0.62)
          if (r.shadow) {
            const ss = 1 + t * 0.14
            r.shadow.scale.set(ss, ss, 1)
          }
        }
        changed = true
      }
      if (Math.abs(r.targetScale - r.scale) > 0.002) {
        r.scale += (r.targetScale - r.scale) * k
        if (Math.abs(r.targetScale - r.scale) <= 0.002) r.scale = r.targetScale
        r.group.scale.setScalar(Math.max(0.001, r.scale))
        changed = true
      }
    }
    this.reap()
    return changed
  }

  private reap() {
    const keep: HandTileRecord[] = []
    for (const r of this.records) {
      if (r.removing && r.scale <= 0.021) {
        this.seatGroup.remove(r.group)
        if (r.shadow) this.seatGroup.remove(r.shadow)
        if (r.glow) this.seatGroup.remove(r.glow)
        r.shadowMat?.dispose()
        continue
      }
      keep.push(r)
    }
    this.records = keep
  }

  dispose() {
    for (const r of this.records) {
      this.seatGroup.remove(r.group)
      if (r.shadow) this.seatGroup.remove(r.shadow)
      if (r.glow) this.seatGroup.remove(r.glow)
      r.shadowMat?.dispose()
    }
    this.records = []
  }
}
