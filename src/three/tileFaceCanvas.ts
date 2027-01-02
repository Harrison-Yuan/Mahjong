/**
 * 把牌面画到 Canvas 上，供 Three.js 当纹理使用。
 * 画布坐标沿用 TileFace.vue 的 60×84 设计坐标系，视觉口径保持一致。
 */

const DESIGN_W = 60
const DESIGN_H = 84
const CANVAS_W = 640
const CANVAS_H = Math.round((CANVAS_W * DESIGN_H) / DESIGN_W)

const INK = '#141d24'
const RED = '#b32b24'
const BEAK = '#9c6a2e'
const BRANCH = '#7a6a53'

const STICK_JADE = { body: '#1c5a46', dark: '#123c30', light: '#85b8a1' }
const STICK_RED = { body: '#b02c25', dark: '#7d1e19', light: '#e0a69f' }

const NUMERALS = ['一', '二', '三', '四', '五', '六', '七', '八', '九'] as const
const KAI_FONT = '"Kaiti SC", "STKaiti", "KaiTi", "Songti SC", "Noto Serif SC", serif'

type Dot = { x: number; y: number; r: number; color: string }
type Stick = { x: number; y: number; w: number; h: number; tone: { body: string; dark: string; light: string }; rot?: number }

function roundRect(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  const rr = Math.min(r, w / 2, h / 2)
  ctx.beginPath()
  ctx.moveTo(x + rr, y)
  ctx.lineTo(x + w - rr, y)
  ctx.quadraticCurveTo(x + w, y, x + w, y + rr)
  ctx.lineTo(x + w, y + h - rr)
  ctx.quadraticCurveTo(x + w, y + h, x + w - rr, y + h)
  ctx.lineTo(x + rr, y + h)
  ctx.quadraticCurveTo(x, y + h, x, y + h - rr)
  ctx.lineTo(x, y + rr)
  ctx.quadraticCurveTo(x, y, x + rr, y)
  ctx.closePath()
}

function tongDots(rank: number): Dot[] {
  const K = INK
  const R = RED
  if (rank === 2) {
    return [
      { x: 30, y: 25, r: 8.2, color: K },
      { x: 30, y: 59, r: 8.2, color: K },
    ]
  }
  if (rank === 3) {
    return [
      { x: 16, y: 18, r: 7.4, color: K },
      { x: 30, y: 42, r: 7.4, color: R },
      { x: 44, y: 66, r: 7.4, color: K },
    ]
  }
  if (rank === 4) {
    return [
      { x: 19, y: 24, r: 7.4, color: K },
      { x: 41, y: 24, r: 7.4, color: K },
      { x: 19, y: 60, r: 7.4, color: K },
      { x: 41, y: 60, r: 7.4, color: K },
    ]
  }
  if (rank === 5) {
    return [
      { x: 18, y: 20, r: 7.0, color: K },
      { x: 42, y: 20, r: 7.0, color: K },
      { x: 30, y: 42, r: 8.0, color: R },
      { x: 18, y: 64, r: 7.0, color: K },
      { x: 42, y: 64, r: 7.0, color: K },
    ]
  }
  if (rank === 6) {
    const out: Dot[] = []
    for (const [y, color] of [
      [16, K],
      [42, R],
      [68, K],
    ] as const) {
      out.push({ x: 19.5, y, r: 6.4, color }, { x: 40.5, y, r: 6.4, color })
    }
    return out
  }
  if (rank === 7) {
    return [
      { x: 13.5, y: 14, r: 6.6, color: K },
      { x: 30, y: 22, r: 6.6, color: K },
      { x: 46.5, y: 30, r: 6.6, color: K },
      { x: 18, y: 49, r: 7.2, color: R },
      { x: 42, y: 49, r: 7.2, color: R },
      { x: 18, y: 69, r: 7.2, color: R },
      { x: 42, y: 69, r: 7.2, color: R },
    ]
  }
  if (rank === 8) {
    const out: Dot[] = []
    for (let row = 0; row < 4; row++) {
      for (let col = 0; col < 2; col++) {
        out.push({ x: col === 0 ? 19.5 : 40.5, y: 13 + row * 19, r: 5.8, color: K })
      }
    }
    return out
  }
  const out: Dot[] = []
  for (let row = 0; row < 3; row++) {
    for (let col = 0; col < 3; col++) {
      out.push({ x: 14 + col * 16, y: 17 + row * 25, r: 5.6, color: row === 1 ? R : K })
    }
  }
  return out
}

function tiaoSticks(rank: number): Stick[] {
  const J = STICK_JADE
  const R = STICK_RED
  const mk = (x: number, y: number, w: number, h: number, tone: Stick['tone'], rot?: number): Stick => ({
    x,
    y,
    w,
    h,
    tone,
    rot,
  })
  if (rank === 2) return [mk(30, 23, 7.4, 30, J), mk(30, 61, 7.4, 30, J)]
  if (rank === 3) return [mk(30, 19, 6.6, 24, J), mk(18, 62, 6.6, 26, J), mk(42, 62, 6.6, 26, J)]
  if (rank === 4) {
    return [
      mk(19, 25, 6.4, 25, J),
      mk(41, 25, 6.4, 25, J),
      mk(19, 59, 6.4, 25, J),
      mk(41, 59, 6.4, 25, J),
    ]
  }
  if (rank === 5) {
    return [
      mk(17, 21, 6.2, 21, J),
      mk(43, 21, 6.2, 21, J),
      mk(30, 42, 7.4, 27, R),
      mk(17, 63, 6.2, 21, J),
      mk(43, 63, 6.2, 21, J),
    ]
  }
  if (rank === 6) {
    const out: Stick[] = []
    for (let row = 0; row < 2; row++) {
      for (const x of [12.5, 30, 47.5]) out.push(mk(x, 22 + row * 40, 6.4, 30, J))
    }
    return out
  }
  if (rank === 7) {
    const out: Stick[] = [mk(30, 12, 6.6, 15, R)]
    for (let row = 0; row < 2; row++) {
      for (let col = 0; col < 3; col++) out.push(mk(14 + col * 16, 35 + row * 27, 5.4, 18.5, J))
    }
    return out
  }
  if (rank === 8) {
    return [
      mk(11, 24, 6.4, 27, J),
      mk(20.5, 24, 5.8, 33, J, 35),
      mk(39.5, 24, 5.8, 33, J, -35),
      mk(49, 24, 6.4, 27, J),
      mk(11, 60, 6.4, 27, J),
      mk(20.5, 60, 5.8, 33, J, -35),
      mk(39.5, 60, 5.8, 33, J, 35),
      mk(49, 60, 6.4, 27, J),
    ]
  }
  const out: Stick[] = []
  for (let row = 0; row < 3; row++) {
    for (let col = 0; col < 3; col++) {
      out.push(mk(14 + col * 16, 16 + row * 26, 5.4, 17.5, col === 1 ? R : J))
    }
  }
  return out
}

function drawTong(ctx: CanvasRenderingContext2D, rank: number) {
  if (rank === 1) {
    ctx.save()
    ctx.fillStyle = '#fbf8ef'
    ctx.strokeStyle = INK
    ctx.lineWidth = 2.4
    ctx.beginPath()
    ctx.arc(30, 42, 13.2, 0, Math.PI * 2)
    ctx.fill()
    ctx.stroke()
    // 外圈珠点
    ctx.fillStyle = INK
    ctx.globalAlpha = 0.55
    for (let i = 0; i < 8; i++) {
      const a = (Math.PI / 4) * i + Math.PI / 8
      ctx.beginPath()
      ctx.arc(30 + Math.cos(a) * 11.6, 42 + Math.sin(a) * 11.6, 0.8, 0, Math.PI * 2)
      ctx.fill()
    }
    ctx.globalAlpha = 1
    ctx.strokeStyle = RED
    ctx.lineWidth = 1.8
    ctx.beginPath()
    ctx.arc(30, 42, 8.4, 0, Math.PI * 2)
    ctx.stroke()
    ctx.strokeStyle = INK
    ctx.lineWidth = 1.1
    ctx.globalAlpha = 0.85
    ctx.beginPath()
    ctx.arc(30, 42, 4.6, 0, Math.PI * 2)
    ctx.stroke()
    ctx.globalAlpha = 1
    ctx.fillStyle = RED
    ctx.beginPath()
    ctx.arc(30, 42, 1.9, 0, Math.PI * 2)
    ctx.fill()
    ctx.restore()
    return
  }
  for (const d of tongDots(rank)) {
    ctx.fillStyle = '#f5edda'
    ctx.strokeStyle = d.color
    ctx.lineWidth = 2.7
    ctx.beginPath()
    ctx.arc(d.x, d.y, d.r, 0, Math.PI * 2)
    ctx.fill()
    ctx.stroke()
    ctx.lineWidth = 1.4
    ctx.globalAlpha = 0.85
    ctx.beginPath()
    ctx.arc(d.x, d.y, d.r * 0.6, 0, Math.PI * 2)
    ctx.stroke()
    ctx.globalAlpha = 1
    ctx.fillStyle = d.color
    ctx.beginPath()
    ctx.arc(d.x, d.y, d.r * 0.28, 0, Math.PI * 2)
    ctx.fill()
  }
}

function drawStick(ctx: CanvasRenderingContext2D, s: Stick) {
  ctx.save()
  ctx.translate(s.x, s.y)
  if (s.rot) ctx.rotate((s.rot * Math.PI) / 180)
  const { w, h, tone } = s
  // 中段细腰
  ctx.fillStyle = tone.body
  roundRect(ctx, -w * 0.33, -h / 2 + h * 0.12, w * 0.66, h * 0.76, w * 0.3)
  ctx.fill()
  // 两端鼓头
  roundRect(ctx, -w / 2, -h / 2, w, h * 0.3, w * 0.5)
  ctx.fill()
  roundRect(ctx, -w / 2, h / 2 - h * 0.3, w, h * 0.3, w * 0.5)
  ctx.fill()
  // 竹节环
  ctx.strokeStyle = tone.light
  ctx.lineWidth = 1.15
  ctx.lineCap = 'round'
  ctx.globalAlpha = 0.9
  for (const dy of [-h * 0.055, h * 0.055]) {
    ctx.beginPath()
    ctx.moveTo(-w * 0.28, dy)
    ctx.lineTo(w * 0.28, dy)
    ctx.stroke()
  }
  ctx.globalAlpha = 0.3
  ctx.fillStyle = tone.light
  roundRect(ctx, -w * 0.24, -h * 0.3, w * 0.14, h * 0.6, w * 0.07)
  ctx.fill()
  ctx.restore()
}

function drawBird(ctx: CanvasRenderingContext2D) {
  // 花枝
  ctx.strokeStyle = BRANCH
  ctx.lineWidth = 2
  ctx.lineCap = 'round'
  ctx.beginPath()
  ctx.moveTo(8, 72)
  ctx.bezierCurveTo(20, 68, 38, 70, 52, 65)
  ctx.stroke()
  // 爪（每条折线点数不定，按相邻点连线绘制）
  ctx.strokeStyle = BEAK
  ctx.lineWidth = 1.6
  for (const legs of [
    [
      [26, 58],
      [24.5, 68.5],
      [20.5, 71],
    ],
    [
      [24.5, 68.5],
      [28.5, 71.5],
    ],
    [
      [31, 59],
      [31, 68.5],
      [27.5, 71.5],
    ],
    [
      [31, 68.5],
      [35, 72],
    ],
  ]) {
    ctx.beginPath()
    ctx.moveTo(legs[0][0], legs[0][1])
    for (let i = 1; i < legs.length; i++) ctx.lineTo(legs[i][0], legs[i][1])
    ctx.stroke()
  }
  // 尾羽
  ctx.fillStyle = '#1c5a46'
  ctx.beginPath()
  ctx.moveTo(32, 53)
  ctx.bezierCurveTo(38, 61, 42, 70, 43, 79)
  ctx.bezierCurveTo(37, 74, 32, 66, 29, 58)
  ctx.closePath()
  ctx.fill()
  ctx.fillStyle = '#1b2b36'
  ctx.beginPath()
  ctx.moveTo(34, 51)
  ctx.bezierCurveTo(42, 55, 48, 63, 51, 74)
  ctx.bezierCurveTo(45, 70, 39, 63, 32, 56)
  ctx.closePath()
  ctx.fill()
  // 身体
  ctx.save()
  ctx.translate(30, 45)
  ctx.rotate((16 * Math.PI) / 180)
  ctx.fillStyle = '#1c5a46'
  ctx.beginPath()
  ctx.ellipse(0, 0, 11, 14.5, 0, 0, Math.PI * 2)
  ctx.fill()
  ctx.fillStyle = '#d9c9a6'
  ctx.globalAlpha = 0.9
  ctx.beginPath()
  ctx.ellipse(-2.5, 3.5, 5.6, 8.4, 0, 0, Math.PI * 2)
  ctx.fill()
  ctx.globalAlpha = 1
  ctx.restore()
  // 翅膀
  ctx.fillStyle = RED
  ctx.beginPath()
  ctx.moveTo(26, 40)
  ctx.bezierCurveTo(33, 37.5, 40, 41, 41, 47.5)
  ctx.bezierCurveTo(37, 53, 30, 53.5, 25.5, 50)
  ctx.bezierCurveTo(23, 46, 23.8, 42, 26, 40)
  ctx.closePath()
  ctx.fill()
  // 头
  ctx.fillStyle = '#1c5a46'
  ctx.beginPath()
  ctx.arc(20.5, 27, 6.8, 0, Math.PI * 2)
  ctx.fill()
  // 冠
  ctx.fillStyle = RED
  ctx.beginPath()
  ctx.moveTo(16.5, 21)
  ctx.quadraticCurveTo(16, 15.5, 19, 18)
  ctx.quadraticCurveTo(21, 13.5, 23.5, 17)
  ctx.quadraticCurveTo(26, 14.5, 25.5, 21)
  ctx.closePath()
  ctx.fill()
  // 喙
  ctx.fillStyle = BEAK
  ctx.beginPath()
  ctx.moveTo(14.5, 26.5)
  ctx.lineTo(7.5, 29.5)
  ctx.lineTo(14.8, 32.2)
  ctx.closePath()
  ctx.fill()
  // 眼
  ctx.fillStyle = '#26323a'
  ctx.beginPath()
  ctx.arc(19, 26.3, 1.9, 0, Math.PI * 2)
  ctx.fill()
  ctx.fillStyle = '#fbf8ef'
  ctx.beginPath()
  ctx.arc(18.3, 25.6, 0.6, 0, Math.PI * 2)
  ctx.fill()
  ctx.fillStyle = RED
  ctx.globalAlpha = 0.85
  ctx.beginPath()
  ctx.arc(16.2, 31.5, 1.6, 0, Math.PI * 2)
  ctx.fill()
  ctx.globalAlpha = 1
}

function drawTiao(ctx: CanvasRenderingContext2D, rank: number) {
  if (rank === 1) {
    drawBird(ctx)
    return
  }
  for (const s of tiaoSticks(rank)) drawStick(ctx, s)
}

function drawWan(ctx: CanvasRenderingContext2D, rank: number) {
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'
  ctx.lineJoin = 'round'
  ctx.fillStyle = INK
  ctx.font = `900 33px ${KAI_FONT}`
  ctx.fillText(NUMERALS[rank - 1] ?? String(rank), 30, 33)
  ctx.fillStyle = RED
  ctx.font = `900 28px ${KAI_FONT}`
  ctx.fillText('萬', 30, 65)
}

/** kindIndex：0..8 万，9..17 筒，18..26 条（与引擎 Tile 编码一致） */
export function createTileFaceCanvas(kindIndex: number): HTMLCanvasElement {
  const canvas = document.createElement('canvas')
  canvas.width = CANVAS_W
  canvas.height = CANVAS_H
  const ctx = canvas.getContext('2d')
  if (!ctx) return canvas
  ctx.scale(CANVAS_W / DESIGN_W, CANVAS_H / DESIGN_H)

  // 牌面底：暖象牙（与牌体同色，不画深色描边，避免正面出现黑框）
  ctx.fillStyle = '#f5edda'
  ctx.fillRect(0, 0, DESIGN_W, DESIGN_H)

  // 牌面左缘的内阴影：牌紧贴成排时在牌与牌之间压出一条界线（光从右上方来，保持很浅）
  const seam = ctx.createLinearGradient(0, 0, 7, 0)
  seam.addColorStop(0, 'rgba(30, 36, 30, 0.26)')
  seam.addColorStop(0.45, 'rgba(30, 36, 30, 0.1)')
  seam.addColorStop(1, 'rgba(30, 36, 30, 0)')
  ctx.fillStyle = seam
  ctx.fillRect(0, 0, 7, DESIGN_H)
  // 右缘同样压一点很浅的边，避免相邻两牌一侧过亮
  const seamR = ctx.createLinearGradient(DESIGN_W, 0, DESIGN_W - 3, 0)
  seamR.addColorStop(0, 'rgba(30, 36, 30, 0.1)')
  seamR.addColorStop(1, 'rgba(30, 36, 30, 0)')
  ctx.fillStyle = seamR
  ctx.fillRect(DESIGN_W - 3, 0, 3, DESIGN_H)

  const suit = Math.floor(kindIndex / 9)
  const rank = (kindIndex % 9) + 1
  if (suit === 0) drawWan(ctx, rank)
  else if (suit === 1) drawTong(ctx, rank)
  else drawTiao(ctx, rank)

  return canvas
}
