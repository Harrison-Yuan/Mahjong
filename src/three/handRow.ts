import * as THREE from 'three'
import type { TableAssets } from './tableAssets'
import { DRAWN_GAP, FACE_Z, HAND_Z, TILE_D, TILE_H, TILE_W, handSlotX } from './tableLayout'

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
  selectable: boolean
  pickTargets: THREE.Mesh[]
  shadow: THREE.Mesh | null
  shadowMat: THREE.MeshBasicMaterial | null
  glow: THREE.Mesh | null
  lift: number
  targetLift: number
  tilt: number
  targetTilt: number
  /** 推倒的错峰延迟（秒）：一张接一张倒下，而不是整排同时闪过去 */
  tiltDelay: number
  x: number
  targetX: number
  scale: number
  targetScale: number
  removing: boolean
  placed: boolean
}

const BASE_Y = TILE_H / 2 + 0.02
/** 推倒时整排向桌心推进的距离：倒下后的牌摊在原来立牌的位置之内，不越出画面 */
const FLAT_PUSH = 0.34
/**
 * 本家手牌后仰角（弧度）：俯视相机角度调高后，立正的牌只剩一片牌顶，
 * 后仰后牌面正对相机（与截图里手牌「立着但不被压扁」的观感一致）。
 */
const SELF_LEAN = 1.1
/** 本家手牌厚度缩放：薄牌更贴近真实手感，俯视时露出的牌顶窄条也不会显得笨重 */
const SELF_THICKNESS = 0.55

/**
 * 单个座位的手牌行。
 * 牌对象常驻：数量变化时只增删尾牌，其余牌平滑滑动到新位置，
 * 避免每次状态更新把整排手牌清空重建（视觉上“整排消失”）。
 */
export class HandRow {
  private records: HandTileRecord[] = []
  private spacing: number
  private separateLast = false
  /** 结算推倒亮牌：四家手牌全部翻到牌面朝上平躺 */
  private reveal = false
  /** 本家立牌的后仰角：牌面朝向相机，推倒时从该角度继续倒向桌面 */
  private readonly lean: number
  /** 牌身厚度缩放（本家薄牌，对手保持原厚度） */
  private readonly thickness: number
  /** 立着 / 推倒两个姿态，用 slerp 插值出倒下的过程 */
  private readonly qStand = new THREE.Quaternion()
  private readonly qFlat: THREE.Quaternion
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
    /** 推倒后再水平调转 180°：对家的牌摊向桌心时，本家才读得正 */
    flatYaw = 0,
  ) {
    // 四家立牌都紧贴排列，牌与牌之间不留缝隙
    this.spacing = TILE_W - 0.018
    this.lean = isSelf ? SELF_LEAN : 0
    this.thickness = isSelf ? SELF_THICKNESS : 1
    this.qStand.setFromEuler(new THREE.Euler(-this.lean, 0, 0))
    const qTip = new THREE.Quaternion().setFromEuler(new THREE.Euler(-Math.PI / 2, 0, 0))
    this.qFlat = flatYaw
      ? new THREE.Quaternion()
          .setFromAxisAngle(new THREE.Vector3(0, 1, 0), flatYaw)
          .multiply(qTip)
      : qTip
  }

  /** 推倒 / 立起：结算时把这一排牌翻成牌面朝上，开新局再立回去 */
  setReveal(on: boolean) {
    if (this.reveal === on) return
    this.reveal = on
    const active = this.records.filter((r) => !r.removing)
    active.forEach((r, i) => {
      r.targetTilt = on ? 1 : 0
      r.tiltDelay = on ? i * 0.05 : 0
      if (on) {
        r.targetLift = 0
        if (r.glow) r.glow.visible = false
      }
    })
    this.relayout()
  }

  /** 同步目标手牌：本家传各张牌种，对手传 handCount 个 null。
   * separateLast 为真时，最右一张（刚摸进的牌）与其余手牌之间留额外间距 */
  sync(kinds: Array<number | null>, separateLast = false) {
    this.separateLast = this.isSelf && separateLast
    const active = this.records.filter((r) => !r.removing)
    for (let i = 0; i < Math.min(active.length, kinds.length); i++) {
      this.applyKind(active[i], kinds[i])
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
    // 本家随时可见；结算亮牌时新开的对手牌也要直接带牌面
    const { group, face } = this.assets.makeTile(this.isSelf || this.reveal ? kind : null, true)
    group.position.set(0, BASE_Y, HAND_Z)
    group.scale.set(1, 1, this.thickness)
    this.seatGroup.add(group)
    const record: HandTileRecord = {
      kindIndex: kind,
      group,
      face,
      selectable: false,
      pickTargets: [],
      shadow: null,
      shadowMat: null,
      glow: null,
      lift: 0,
      targetLift: 0,
      tilt: 0,
      targetTilt: 0,
      tiltDelay: 0,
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
      shadow.scale.set(1, this.thickness, 1)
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
    record.tilt = record.targetTilt = this.reveal ? 1 : 0
    this.applyPose(record)
    this.records.push(record)
  }

  /** 换牌面：对手暗手只有牌背，本家随时可见，结算亮牌时才给对手补牌面 */
  private applyKind(rec: HandTileRecord, kind: number | null) {
    rec.kindIndex = kind
    if (!this.isSelf && !this.reveal) {
      if (rec.face) {
        rec.group.remove(rec.face)
        rec.face = null
      }
      return
    }
    if (kind === null) return
    const mat = this.assets.getFaceMaterial(kind)
    if (rec.face) {
      rec.face.material = mat
      return
    }
    const face = new THREE.Mesh(this.assets.faceGeo, mat)
    face.position.z = FACE_Z
    rec.group.add(face)
    rec.face = face
  }

  /** 立牌 → 推倒的姿态：绕牌底边向桌心倒下（同时被往前推一档），全程牌身不陷进桌布 */
  private applyPose(rec: HandTileRecord) {
    const th = this.lean + rec.tilt * (Math.PI / 2 - this.lean)
    const depth = TILE_D * this.thickness
    rec.group.quaternion.slerpQuaternions(this.qStand, this.qFlat, rec.tilt)
    rec.group.position.y =
      0.02 + (TILE_H / 2) * Math.cos(th) + (depth / 2) * Math.sin(th) + rec.lift
    rec.group.position.z = HAND_Z - FLAT_PUSH * rec.tilt
    if (rec.shadow) rec.shadow.position.z = rec.group.position.z
    if (rec.glow) rec.glow.position.z = rec.group.position.z
  }

  private relayout() {
    // 刚摸进的牌与理好的手牌之间留一段间隔（亮牌平摊时不需要）
    const gap = this.separateLast && !this.reveal ? DRAWN_GAP : 0
    // 推倒后牌是平躺的，间距略放宽，避免相邻牌面互相压边
    const spacing = this.reveal ? TILE_W + 0.03 : this.spacing
    const active = this.records.filter((r) => !r.removing)
    const count = active.length
    active.forEach((r, i) => {
      r.targetX = handSlotX(i, count, spacing, gap)
      this.placeNew(r)
    })
    this.records
      .filter((r) => r.removing)
      .forEach((r, j) => {
        r.targetX = handSlotX(count + j, count, spacing, gap)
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
      // 推倒亮牌后不再抬牌 / 打光，牌面自己说明一切
      if (this.reveal) {
        r.selectable = false
        r.targetLift = 0
        if (r.glow) r.glow.visible = false
        return
      }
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

  /** 每帧更新滑动 / 抬起 / 推倒 / 退出过渡，返回是否有可见变化 */
  update(dt: number): boolean {
    const k = 1 - Math.exp(-15 * dt)
    // 倒下比滑动慢一档，能看出是“推倒”而不是瞬间翻面
    const kt = 1 - Math.exp(-9 * dt)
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
        if (r.shadowMat) {
          const t = Math.min(1, r.lift / 0.15)
          r.shadowMat.opacity = 0.34 * (1 - t * 0.62)
          if (r.shadow) {
            const ss = 1 + t * 0.14
            r.shadow.scale.set(ss, ss * this.thickness, 1)
          }
        }
        this.applyPose(r)
        changed = true
      }
      if (r.tiltDelay > 0) {
        r.tiltDelay = Math.max(0, r.tiltDelay - dt)
        changed = true
      } else if (Math.abs(r.targetTilt - r.tilt) > 0.002) {
        r.tilt += (r.targetTilt - r.tilt) * kt
        if (Math.abs(r.targetTilt - r.tilt) <= 0.002) r.tilt = r.targetTilt
        this.applyPose(r)
        changed = true
      }
      if (Math.abs(r.targetScale - r.scale) > 0.002) {
        r.scale += (r.targetScale - r.scale) * k
        if (Math.abs(r.targetScale - r.scale) <= 0.002) r.scale = r.targetScale
        const sc = Math.max(0.001, r.scale)
        r.group.scale.set(sc, sc, sc * this.thickness)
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
