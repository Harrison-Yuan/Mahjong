import * as THREE from 'three'

/** 单张麻将牌的物理尺寸（世界单位，薄牌比例更接近真实手感） */
export const TILE_W = 0.72
export const TILE_H = 0.96
export const TILE_D = 0.3
export const FACE_Z = TILE_D / 2 + 0.022
export const SEAT_RADIUS = 5.55
/** 桌面铺满取景范围：俯视取景 + 超宽横屏时四周也只看到桌布，不露出背景底色 */
export const TABLE_SIZE = 80
/** 小牌（牌河 / 副露）缩放比例 */
export const FLAT_SCALE = 0.82
export const DISCARD_COLS = 7
export const DISCARD_COL_GAP = 0.64
export const DISCARD_ROW_GAP = 0.88
/** 手牌 / 副露 / 牌河相对座位圆心的局部 z 位置 */
export const HAND_Z = 0.55
export const MELD_Z = -0.95
export const MELD_SCALE = FLAT_SCALE * 0.96
/** 副露平铺间距＝一张牌的宽度：碰杠的牌紧挨成一组，中间不留缝 */
export const MELD_STEP = TILE_W * MELD_SCALE
export const DISCARD_Z0 = 1.98

/** 四家座位朝向：本地 +Z 指向该玩家（牌面朝向玩家自己） */
export const SEAT_DEFS: Array<{ dir: [number, number, number]; yaw: number }> = [
  { dir: [0, 0, 1], yaw: 0 }, // 本家（下）
  { dir: [1, 0, 0], yaw: Math.PI / 2 }, // 下家（右）
  { dir: [0, 0, -1], yaw: Math.PI }, // 对家（上）
  { dir: [-1, 0, 0], yaw: -Math.PI / 2 }, // 上家（左）
]

export function roundedRectShape(w: number, h: number, r: number): THREE.Shape {
  const s = new THREE.Shape()
  const x = -w / 2
  const y = -h / 2
  s.moveTo(x + r, y)
  s.lineTo(x + w - r, y)
  s.quadraticCurveTo(x + w, y, x + w, y + r)
  s.lineTo(x + w, y + h - r)
  s.quadraticCurveTo(x + w, y + h, x + w - r, y + h)
  s.lineTo(x + r, y + h)
  s.quadraticCurveTo(x, y + h, x, y + h - r)
  s.lineTo(x, y + r)
  s.quadraticCurveTo(x, y, x + r, y)
  return s
}

/** 把平放的牌转到桌面（牌面朝上，牌头指向对面/桌心方向） */
export function layoutFlat(group: THREE.Group, scale: number) {
  group.rotation.x = -Math.PI / 2
  group.scale.setScalar(scale)
  group.position.y = (TILE_D / 2) * scale + 0.02
}

/** 手牌在座位局部坐标里的横向位置：整体居中，数量变化时各牌平滑向内收 */
export function handSlotX(index: number, count: number, spacing: number): number {
  return (index - (count - 1) / 2) * spacing
}

/** 牌河第 idx 张弃牌的座位局部坐标 */
export function discardSlot(index: number): { x: number; z: number } {
  const col = index % DISCARD_COLS
  const row = Math.floor(index / DISCARD_COLS)
  return {
    x: (col - (DISCARD_COLS - 1) / 2) * DISCARD_COL_GAP,
    z: -(DISCARD_Z0 + row * DISCARD_ROW_GAP),
  }
}
