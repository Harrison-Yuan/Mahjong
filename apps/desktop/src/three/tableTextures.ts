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
