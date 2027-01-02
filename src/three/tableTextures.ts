import * as THREE from 'three'

/** 牌背贴图：墨绿渐层 + 高光 + 防滑纹 + 菱形暗纹 */
export function createBackTexture(): THREE.CanvasTexture {
  const W = 256
  const H = 358
  const c = document.createElement('canvas')
  c.width = W
  c.height = H
  const ctx = c.getContext('2d')!
  const grad = ctx.createLinearGradient(0, 0, W, H)
  grad.addColorStop(0, '#4f987d')
  grad.addColorStop(0.4, '#2f7259')
  grad.addColorStop(1, '#173d30')
  ctx.fillStyle = grad
  ctx.fillRect(0, 0, W, H)
  const hi = ctx.createLinearGradient(0, 0, 0, H * 0.45)
  hi.addColorStop(0, 'rgba(255,255,255,0.22)')
  hi.addColorStop(1, 'rgba(255,255,255,0)')
  ctx.fillStyle = hi
  ctx.fillRect(0, 0, W, H * 0.45)
  ctx.strokeStyle = 'rgba(255,255,255,0.07)'
  ctx.lineWidth = 4
  for (let i = -H; i < W; i += 22) {
    ctx.beginPath()
    ctx.moveTo(i, 0)
    ctx.lineTo(i + H, H)
    ctx.stroke()
  }
  ctx.strokeStyle = 'rgba(255,255,255,0.3)'
  ctx.lineWidth = 5
  ctx.strokeRect(16, 16, W - 32, H - 32)
  ctx.strokeStyle = 'rgba(255,255,255,0.12)'
  ctx.lineWidth = 2
  ctx.strokeRect(26, 26, W - 52, H - 52)
  ctx.strokeStyle = 'rgba(255,255,255,0.18)'
  ctx.lineWidth = 6
  ctx.beginPath()
  ctx.moveTo(W / 2, H * 0.3)
  ctx.lineTo(W * 0.76, H / 2)
  ctx.lineTo(W / 2, H * 0.7)
  ctx.lineTo(W * 0.24, H / 2)
  ctx.closePath()
  ctx.stroke()
  const tex = new THREE.CanvasTexture(c)
  tex.colorSpace = THREE.SRGBColorSpace
  tex.anisotropy = 8
  return tex
}

/** 绒布桌垫贴图 */
export function createFeltTexture(): THREE.CanvasTexture {
  const S = 256
  const c = document.createElement('canvas')
  c.width = S
  c.height = S
  const ctx = c.getContext('2d')!
  ctx.fillStyle = '#3f765d'
  ctx.fillRect(0, 0, S, S)
  for (let i = 0; i < 9000; i++) {
    const x = Math.random() * S
    const y = Math.random() * S
    const a = Math.random() * 0.06
    ctx.fillStyle = Math.random() > 0.5 ? `rgba(255,255,255,${a})` : `rgba(0,0,0,${a})`
    ctx.fillRect(x, y, 1.4, 1.4)
  }
  const tex = new THREE.CanvasTexture(c)
  tex.wrapS = THREE.RepeatWrapping
  tex.wrapT = THREE.RepeatWrapping
  tex.repeat.set(4, 4)
  tex.colorSpace = THREE.SRGBColorSpace
  tex.anisotropy = 8
  return tex
}

/** 选中/推荐牌的柔和光晕贴图 */
export function createGlowTexture(): THREE.CanvasTexture {
  const S = 128
  const c = document.createElement('canvas')
  c.width = S
  c.height = S
  const ctx = c.getContext('2d')!
  const g = ctx.createRadialGradient(S / 2, S / 2, 4, S / 2, S / 2, S / 2)
  g.addColorStop(0, 'rgba(255, 228, 158, 0.95)')
  g.addColorStop(0.38, 'rgba(255, 208, 112, 0.5)')
  g.addColorStop(0.72, 'rgba(255, 196, 86, 0.16)')
  g.addColorStop(1, 'rgba(255, 190, 70, 0)')
  ctx.fillStyle = g
  ctx.fillRect(0, 0, S, S)
  const tex = new THREE.CanvasTexture(c)
  tex.colorSpace = THREE.SRGBColorSpace
  return tex
}

/** 牌底接触阴影贴图：比实时阴影更柔和，抬起时随牌变淡变大 */
export function createContactShadowTexture(): THREE.CanvasTexture {
  const S = 128
  const c = document.createElement('canvas')
  c.width = S
  c.height = S
  const ctx = c.getContext('2d')!
  const g = ctx.createRadialGradient(S / 2, S / 2, 2, S / 2, S / 2, S / 2)
  g.addColorStop(0, 'rgba(0, 0, 0, 0.62)')
  g.addColorStop(0.45, 'rgba(0, 0, 0, 0.32)')
  g.addColorStop(0.78, 'rgba(0, 0, 0, 0.08)')
  g.addColorStop(1, 'rgba(0, 0, 0, 0)')
  ctx.fillStyle = g
  ctx.fillRect(0, 0, S, S)
  return new THREE.CanvasTexture(c)
}

export type EmblemTone = 'gold' | 'jade' | 'slate' | 'red'

const EMBLEM_TONES: Record<EmblemTone, { light: string; ink: string; glow: string }> = {
  gold: { light: '#fff4d2', ink: '#f4cd74', glow: 'rgba(255, 202, 96, 0.9)' },
  jade: { light: '#e4fff3', ink: '#9fe4c0', glow: 'rgba(112, 230, 172, 0.85)' },
  slate: { light: '#f0f7fc', ink: '#c4d3df', glow: 'rgba(168, 194, 218, 0.75)' },
  red: { light: '#fff1e9', ink: '#ff9f8a', glow: 'rgba(255, 142, 120, 0.85)' },
}

/** 桌心圆盘里的牌墙剩余张数：暖金数字 + 柔光，直接平铺在盘面正中 */
export function createWallCountTexture(remaining: number): THREE.CanvasTexture {
  const S = 256
  const c = document.createElement('canvas')
  c.width = S
  c.height = S
  const ctx = c.getContext('2d')!
  const label = String(Math.max(0, remaining))
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'
  const font = (size: number) =>
    `700 ${size}px "Songti SC", "STSong", "Noto Serif SC", Georgia, serif`
  // 两位 / 三位数自动缩到画布宽度的 78% 以内，保证不顶出圆盘
  let size = 172
  ctx.font = font(size)
  const maxW = S * 0.78
  const measured = ctx.measureText(label).width
  if (measured > maxW) {
    size = Math.floor((size * maxW) / measured)
    ctx.font = font(size)
  }
  const cx = S / 2
  const cy = S / 2 + 4
  const grad = ctx.createLinearGradient(0, cy - size * 0.45, 0, cy + size * 0.45)
  grad.addColorStop(0, '#fff6dc')
  grad.addColorStop(1, '#f0c46c')
  // 柔光两遍 + 字面渐变，与座位状态字的辉光风格一致
  ctx.shadowColor = 'rgba(255, 200, 96, 0.85)'
  ctx.shadowBlur = 24
  ctx.fillStyle = 'rgba(255, 206, 110, 0.9)'
  ctx.fillText(label, cx, cy)
  ctx.fillText(label, cx, cy)
  ctx.shadowBlur = 10
  ctx.fillStyle = grad
  ctx.fillText(label, cx, cy)
  ctx.shadowBlur = 0
  ctx.fillStyle = grad
  ctx.fillText(label, cx, cy)
  const tex = new THREE.CanvasTexture(c)
  tex.colorSpace = THREE.SRGBColorSpace
  tex.anisotropy = 4
  return tex
}

/** 徽记贴图尺寸：竖排文字用的 2:3 画布（无底框，纯文字 + 辉光特效） */
export const EMBLEM_TEX_W = 192
export const EMBLEM_TEX_H = 288

/**
 * 座位状态文字贴图：不带边框/底板，直接是带辉光的楷体字（报听 / 庄 / 有豆 / 过水）。
 * 悬在玩家手牌侧边，靠 3D 侧做呼吸浮动特效，不再是屏幕角落的提示栏。
 */
export function createEmblemTexture(label: string, tone: EmblemTone): THREE.CanvasTexture {
  const c = document.createElement('canvas')
  c.width = EMBLEM_TEX_W
  c.height = EMBLEM_TEX_H
  const ctx = c.getContext('2d')!
  const toneDef = EMBLEM_TONES[tone]
  const cx = EMBLEM_TEX_W / 2
  ctx.textAlign = 'center'
  ctx.textBaseline = 'middle'
  const grad = ctx.createLinearGradient(0, 30, 0, EMBLEM_TEX_H - 30)
  grad.addColorStop(0, toneDef.light)
  grad.addColorStop(1, toneDef.ink)

  const drawChar = (ch: string, y: number, size: number) => {
    ctx.font = `900 ${size}px "Kaiti SC", "STKaiti", "KaiTi", "Songti SC", serif`
    // 外发光两遍叠亮
    ctx.shadowColor = toneDef.glow
    ctx.shadowBlur = 30
    ctx.fillStyle = toneDef.glow
    ctx.fillText(ch, cx, y)
    ctx.fillText(ch, cx, y)
    // 字面渐变
    ctx.shadowBlur = 12
    ctx.fillStyle = grad
    ctx.fillText(ch, cx, y)
    // 收一道清晰的字边（无描边、纯亮度）
    ctx.shadowBlur = 0
    ctx.fillStyle = grad
    ctx.fillText(ch, cx, y)
  }

  const chars = [...label]
  if (chars.length <= 1) {
    drawChar(chars[0] ?? '', EMBLEM_TEX_H / 2 + 4, 146)
  } else {
    drawChar(chars[0] ?? '', 88, 104)
    drawChar(chars[1] ?? '', 200, 104)
  }

  const tex = new THREE.CanvasTexture(c)
  tex.colorSpace = THREE.SRGBColorSpace
  tex.anisotropy = 4
  return tex
}
