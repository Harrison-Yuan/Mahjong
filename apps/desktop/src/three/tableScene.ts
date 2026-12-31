import * as THREE from 'three'
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js'
import type { PlayStateView } from '../api'
import { createTileFaceCanvas } from './tileFaceCanvas'

/** 单张麻将牌的物理尺寸（世界单位，薄牌比例更接近真实手感） */
const TILE_W = 0.72
const TILE_H = 0.96
const TILE_D = 0.3
const FACE_Z = TILE_D / 2 + 0.022
const TILE_SPACING = 0.78
const SEAT_RADIUS = 5.55
const TABLE_SIZE = 13.8
/** 小牌（牌河 / 副露）缩放比例 */
const FLAT_SCALE = 0.82
const DISCARD_COLS = 7
const DISCARD_COL_GAP = 0.64
const DISCARD_ROW_GAP = 0.88

/** 四家座位朝向：本地 +Z 指向该玩家（牌面朝向玩家自己） */
const SEAT_DEFS: Array<{ dir: [number, number, number]; yaw: number }> = [
  { dir: [0, 0, 1], yaw: 0 }, // 本家（下）
  { dir: [1, 0, 0], yaw: Math.PI / 2 }, // 下家（右）
  { dir: [0, 0, -1], yaw: Math.PI }, // 对家（上）
  { dir: [-1, 0, 0], yaw: -Math.PI / 2 }, // 上家（左）
]

export interface TableHighlightState {
  selectedTile: number | null
  clickableTiles: number[]
  recommendedTiles: number[]
  coachEnabled: boolean
  loading: boolean
}

interface HandTileRecord {
  kindIndex: number
  group: THREE.Group
  baseY: number
  selectable: boolean
  pickTargets: THREE.Mesh[]
  shadow: THREE.Mesh
  shadowMat: THREE.MeshBasicMaterial
  glow: THREE.Mesh
  lift: number
  targetLift: number
}

function roundedRectShape(w: number, h: number, r: number): THREE.Shape {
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

function createBackTexture(): THREE.CanvasTexture {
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
  // 顶部高光
  const hi = ctx.createLinearGradient(0, 0, 0, H * 0.45)
  hi.addColorStop(0, 'rgba(255,255,255,0.22)')
  hi.addColorStop(1, 'rgba(255,255,255,0)')
  ctx.fillStyle = hi
  ctx.fillRect(0, 0, W, H * 0.45)
  // 细纹防滑纹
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
  // 中央菱形暗纹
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

function createFeltTexture(): THREE.CanvasTexture {
  const S = 256
  const c = document.createElement('canvas')
  c.width = S
  c.height = S
  const ctx = c.getContext('2d')!
  ctx.fillStyle = '#3f765d'
  ctx.fillRect(0, 0, S, S)
  // 细微绒面颗粒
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
function createGlowTexture(): THREE.CanvasTexture {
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
function createContactShadowTexture(): THREE.CanvasTexture {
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
  const tex = new THREE.CanvasTexture(c)
  return tex
}

export class MahjongTableScene {
  private renderer: THREE.WebGLRenderer
  private scene: THREE.Scene
  private camera: THREE.PerspectiveCamera
  private root = new THREE.Group()
  private dynamic = new THREE.Group()
  private raycaster = new THREE.Raycaster()
  private pointer = new THREE.Vector2()
  private resizeObserver: ResizeObserver
  private disposed = false
  private frame = 0
  private dirty = true

  // 共享几何 / 材质
  private tileBodyGeo: THREE.ExtrudeGeometry
  private faceGeo: THREE.PlaneGeometry
  private glowGeo: THREE.PlaneGeometry
  private shadowGeo: THREE.PlaneGeometry
  private ivoryMat: THREE.MeshStandardMaterial
  private greenMat: THREE.MeshStandardMaterial
  private backMat: THREE.MeshStandardMaterial
  private faceMatCache = new Map<number, THREE.MeshStandardMaterial>()
  private faceTexCache = new Map<number, THREE.CanvasTexture>()
  private glowRecMat: THREE.MeshBasicMaterial
  private glowSelMat: THREE.MeshBasicMaterial
  private contactShadowTex: THREE.CanvasTexture
  private textures: THREE.Texture[] = []
  private envRT: THREE.WebGLRenderTarget

  private handRecords: HandTileRecord[] = []
  private highlights: TableHighlightState = {
    selectedTile: null,
    clickableTiles: [],
    recommendedTiles: [],
    coachEnabled: false,
    loading: false,
  }
  private downPoint: { x: number; y: number } | null = null
  private lastTime = 0
  onContextLost?: () => void

  constructor(
    private container: HTMLElement,
    private onPick: (kindIndex: number) => void,
    private onDeselect?: () => void,
  ) {
    this.renderer = new THREE.WebGLRenderer({ antialias: true, alpha: false, powerPreference: 'high-performance' })
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2.5))
    this.renderer.shadowMap.enabled = true
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap
    this.renderer.toneMapping = THREE.NeutralToneMapping
    this.renderer.toneMappingExposure = 1.0
    const canvas = this.renderer.domElement
    canvas.style.display = 'block'
    canvas.style.width = '100%'
    canvas.style.height = '100%'
    canvas.style.touchAction = 'manipulation'
    canvas.setAttribute('aria-hidden', 'true')
    container.appendChild(canvas)

    this.scene = new THREE.Scene()
    this.scene.background = new THREE.Color(0x1c2b23)
    this.camera = new THREE.PerspectiveCamera(42, 1, 0.1, 120)
    this.scene.add(this.root)
    this.root.add(this.dynamic)

    // 环境反射：让牌面和桌布有柔和高光，而不是塑料平涂
    const pmrem = new THREE.PMREMGenerator(this.renderer)
    this.envRT = pmrem.fromScene(new RoomEnvironment(), 0.04)
    this.scene.environment = this.envRT.texture
    this.scene.environmentIntensity = 0.32
    pmrem.dispose()

    // 共享几何
    this.tileBodyGeo = new THREE.ExtrudeGeometry(roundedRectShape(TILE_W, TILE_H, 0.085), {
      depth: TILE_D / 2,
      bevelEnabled: true,
      bevelThickness: 0.012,
      bevelSize: 0.012,
      bevelSegments: 3,
      curveSegments: 6,
    })
    this.tileBodyGeo.translate(0, 0, -TILE_D / 4)
    this.tileBodyGeo.computeVertexNormals()
    this.faceGeo = new THREE.PlaneGeometry(TILE_W - 0.02, TILE_H - 0.02)
    this.glowGeo = new THREE.PlaneGeometry(TILE_W + 0.62, TILE_D + 0.7)
    this.shadowGeo = new THREE.PlaneGeometry(TILE_W + 0.2, TILE_D + 0.34)

    this.ivoryMat = new THREE.MeshPhysicalMaterial({
      color: 0xf5edda,
      roughness: 0.42,
      metalness: 0,
      clearcoat: 0.42,
      clearcoatRoughness: 0.32,
    })
    this.greenMat = new THREE.MeshPhysicalMaterial({
      color: 0x2e6a52,
      roughness: 0.34,
      metalness: 0,
      clearcoat: 0.4,
      clearcoatRoughness: 0.3,
    })
    const backTex = createBackTexture()
    this.textures.push(backTex)
    this.backMat = new THREE.MeshPhysicalMaterial({
      map: backTex,
      roughness: 0.34,
      metalness: 0,
      clearcoat: 0.45,
      clearcoatRoughness: 0.25,
    })
    const glowTex = createGlowTexture()
    this.textures.push(glowTex)
    this.glowRecMat = new THREE.MeshBasicMaterial({
      map: glowTex,
      transparent: true,
      opacity: 0.42,
      depthWrite: false,
    })
    this.glowSelMat = new THREE.MeshBasicMaterial({
      map: glowTex,
      transparent: true,
      opacity: 0.92,
      depthWrite: false,
    })
    this.contactShadowTex = createContactShadowTexture()
    this.textures.push(this.contactShadowTex)

    this.buildStaticScene()
    this.renderer.domElement.addEventListener('pointerdown', this.onPointerDown)
    this.renderer.domElement.addEventListener('pointerup', this.onPointerUp)
    this.renderer.domElement.addEventListener('webglcontextlost', this.onWebglLost)
    this.resizeObserver = new ResizeObserver(() => this.resize())
    this.resizeObserver.observe(container)
    this.resize()
    this.loop()
  }

  private buildStaticScene() {
    // 环境光 + 主光 + 补光，亮度压到牌面白底不过曝
    this.scene.add(new THREE.AmbientLight(0xffffff, 0.32))
    const hemi = new THREE.HemisphereLight(0xfff6e6, 0x2b3a30, 0.24)
    this.scene.add(hemi)
    const key = new THREE.DirectionalLight(0xfff1dc, 1.45)
    key.position.set(3.5, 12, 5.5)
    key.castShadow = true
    key.shadow.mapSize.set(2048, 2048)
    key.shadow.camera.left = -8
    key.shadow.camera.right = 8
    key.shadow.camera.top = 8
    key.shadow.camera.bottom = -8
    key.shadow.camera.near = 1
    key.shadow.camera.far = 32
    key.shadow.bias = -0.0003
    key.shadow.radius = 2.5
    this.scene.add(key)
    const fill = new THREE.DirectionalLight(0xbfd8ff, 0.28)
    fill.position.set(-6, 7, -4)
    this.scene.add(fill)

    // 桌面：绒布纹理 + 木框（略提亮底色，配合压低后的灯光）
    const feltTex = createFeltTexture()
    this.textures.push(feltTex)
    const tableMat = new THREE.MeshStandardMaterial({
      map: feltTex,
      color: 0xd6e6dc,
      roughness: 0.94,
      metalness: 0,
    })
    const tableTop = new THREE.Mesh(new THREE.BoxGeometry(TABLE_SIZE, 0.32, TABLE_SIZE), tableMat)
    tableTop.position.y = -0.16
    tableTop.receiveShadow = true
    this.root.add(tableTop)

    const frameMat = new THREE.MeshStandardMaterial({ color: 0x6b4a2b, roughness: 0.72 })
    const frameThick = 0.55
    const frameH = 0.42
    const half = TABLE_SIZE / 2
    const frames: Array<[number, number, number, number]> = [
      [0, half + frameThick / 2 - 0.1, TABLE_SIZE + frameThick * 2, frameThick],
      [0, -(half + frameThick / 2 - 0.1), TABLE_SIZE + frameThick * 2, frameThick],
      [half + frameThick / 2 - 0.1, 0, frameThick, TABLE_SIZE],
      [-(half + frameThick / 2 - 0.1), 0, frameThick, TABLE_SIZE],
    ]
    for (const [x, z, w, d] of frames) {
      const m = new THREE.Mesh(new THREE.BoxGeometry(w, frameH, d), frameMat)
      m.position.set(x, -frameH / 2 + 0.06, z)
      m.castShadow = false
      m.receiveShadow = true
      this.root.add(m)
    }

    // 桌心标志盘
    const centerDisc = new THREE.Mesh(
      new THREE.CylinderGeometry(1.12, 1.12, 0.06, 48),
      new THREE.MeshStandardMaterial({ color: 0x2a4c3f, roughness: 0.82 }),
    )
    centerDisc.position.y = 0.03
    centerDisc.receiveShadow = true
    this.root.add(centerDisc)
    const ring = new THREE.Mesh(
      new THREE.TorusGeometry(1.1, 0.035, 8, 48),
      new THREE.MeshStandardMaterial({ color: 0xb4925a, roughness: 0.45, metalness: 0.3 }),
    )
    ring.rotation.x = Math.PI / 2
    ring.position.y = 0.065
    this.root.add(ring)
  }

  private getFaceMaterial(kindIndex: number): THREE.MeshStandardMaterial {
    let mat = this.faceMatCache.get(kindIndex)
    if (mat) return mat
    const canvas = createTileFaceCanvas(kindIndex)
    const tex = new THREE.CanvasTexture(canvas)
    tex.colorSpace = THREE.SRGBColorSpace
    tex.anisotropy = this.renderer.capabilities.getMaxAnisotropy()
    tex.minFilter = THREE.LinearMipmapLinearFilter
    tex.magFilter = THREE.LinearFilter
    this.textures.push(tex)
    this.faceTexCache.set(kindIndex, tex)
    // 牌面不用清漆/自发光，避免高光把字面洗白；只保留柔和漫反射
    mat = new THREE.MeshStandardMaterial({
      map: tex,
      roughness: 0.72,
      metalness: 0,
      envMapIntensity: 0.18,
    })
    this.faceMatCache.set(kindIndex, mat)
    return mat
  }

  private makeTile(kindIndex: number | null, withBack = true, castShadow = true): THREE.Group {
    const g = new THREE.Group()
    const front = new THREE.Mesh(this.tileBodyGeo, this.ivoryMat)
    front.position.z = TILE_D / 4
    front.castShadow = castShadow
    front.receiveShadow = true
    const back = new THREE.Mesh(this.tileBodyGeo, this.greenMat)
    back.position.z = -TILE_D / 4
    back.castShadow = castShadow
    back.receiveShadow = true
    g.add(front, back)
    if (kindIndex !== null) {
      const face = new THREE.Mesh(this.faceGeo, this.getFaceMaterial(kindIndex))
      face.position.z = FACE_Z
      g.add(face)
    }
    if (withBack) {
      const b = new THREE.Mesh(this.faceGeo, this.backMat)
      b.rotation.y = Math.PI
      b.position.z = -FACE_Z
      g.add(b)
    }
    return g
  }

  /** 把平放的牌转到桌面（牌面朝上，牌头指向玩家对面/桌心方向） */
  private asFlat(g: THREE.Group, scale: number) {
    g.rotation.x = -Math.PI / 2
    g.scale.setScalar(scale)
    g.position.y = (TILE_D / 2) * scale + 0.02
  }

  updateState(state: PlayStateView) {
    if (this.disposed) return
    this.dynamic.clear()
    for (const r of this.handRecords) r.shadowMat.dispose()
    this.handRecords = []
    const bySeat = new Map<number, PlayStateView['players'][number]>()
    for (const p of state.players) bySeat.set(p.seat, p)
    const self = bySeat.get(0)

    for (let seat = 0; seat < 4; seat++) {
      const p = bySeat.get(seat)
      if (!p) continue
      const def = SEAT_DEFS[seat]
      const seatGroup = new THREE.Group()
      seatGroup.position.set(def.dir[0] * SEAT_RADIUS, 0, def.dir[2] * SEAT_RADIUS)
      seatGroup.rotation.y = def.yaw
      this.dynamic.add(seatGroup)

      // 1) 手牌：本家正面可点，三家只显示牌背（真实立牌）
      const isSelf = seat === 0
      const count = isSelf ? (self?.hand.length ?? 0) : p.handCount
      // 对手立牌紧贴排列，不留明显缝隙
      const handSpacing = isSelf ? TILE_SPACING : TILE_W - 0.018
      for (let i = 0; i < count; i++) {
        const kindIndex = isSelf ? (self?.hand[i]?.index ?? null) : null
        const tile = this.makeTile(kindIndex, true)
        tile.position.set((i - (count - 1) / 2) * handSpacing, TILE_H / 2 + 0.02, 0.55)
        seatGroup.add(tile)

        if (isSelf && kindIndex !== null) {
          // 牌底接触阴影
          const shadowMat = new THREE.MeshBasicMaterial({
            map: this.contactShadowTex,
            transparent: true,
            opacity: 0.34,
            depthWrite: false,
          })
          const shadow = new THREE.Mesh(this.shadowGeo, shadowMat)
          shadow.rotation.x = -Math.PI / 2
          shadow.position.set(tile.position.x, 0.013, 0.55)
          shadow.renderOrder = 1
          seatGroup.add(shadow)
          // 选中/推荐光晕
          const glow = new THREE.Mesh(this.glowGeo, this.glowRecMat)
          glow.rotation.x = -Math.PI / 2
          glow.position.set(tile.position.x, 0.018, 0.55)
          glow.renderOrder = 2
          glow.visible = false
          seatGroup.add(glow)
          const pickTargets: THREE.Mesh[] = []
          tile.traverse((obj) => {
            if ((obj as THREE.Mesh).isMesh) pickTargets.push(obj as THREE.Mesh)
          })
          const record: HandTileRecord = {
            kindIndex,
            group: tile,
            baseY: tile.position.y,
            selectable: false,
            pickTargets,
            shadow,
            shadowMat,
            glow,
            lift: 0,
            targetLift: 0,
          }
          for (const m of pickTargets) m.userData.handRecord = record
          this.handRecords.push(record)
        }
      }

      // 2) 副露：平放在手牌前方桌边
      const meldStep = 0.68
      const meldScale = FLAT_SCALE * 0.96
      let totalCols = 0
      for (const m of p.melds) totalCols += m.isGang ? 4 : 3
      if (totalCols > 0) {
        const meldGroup = new THREE.Group()
        const startX = -((totalCols - 1) * meldStep) / 2
        let col = 0
        for (const m of p.melds) {
          const n = m.isGang ? 4 : 3
          for (let j = 0; j < n; j++) {
            const tile = this.makeTile(m.tile.index, false)
            this.asFlat(tile, meldScale)
            tile.position.x = startX + col * meldStep
            tile.position.z = -0.95
            meldGroup.add(tile)
            col += 1
          }
        }
        seatGroup.add(meldGroup)
      }

      // 3) 牌河：平铺在桌心与副露之间
      p.discards.forEach((d, idx) => {
        const tile = this.makeTile(d.tile.index, false, false)
        this.asFlat(tile, FLAT_SCALE)
        const col = idx % DISCARD_COLS
        const row = Math.floor(idx / DISCARD_COLS)
        tile.position.x = (col - (DISCARD_COLS - 1) / 2) * DISCARD_COL_GAP
        tile.position.z = -(1.98 + row * DISCARD_ROW_GAP)
        seatGroup.add(tile)
      })
    }

    this.applyHighlights()
    this.requestRender()
  }

  setHighlights(next: TableHighlightState) {
    this.highlights = {
      selectedTile: next.selectedTile,
      clickableTiles: [...next.clickableTiles],
      recommendedTiles: [...next.recommendedTiles],
      coachEnabled: next.coachEnabled,
      loading: next.loading,
    }
    this.applyHighlights()
    this.requestRender()
  }

  private applyHighlights() {
    const clickable = new Set(this.highlights.clickableTiles)
    const recommended = new Set(this.highlights.coachEnabled ? this.highlights.recommendedTiles : [])
    for (const r of this.handRecords) {
      r.selectable = clickable.has(r.kindIndex)
      const selected = this.highlights.selectedTile === r.kindIndex
      const rec = recommended.has(r.kindIndex)
      r.targetLift = selected ? 0.15 : rec ? 0.04 : 0
      r.glow.visible = selected || rec
      r.glow.material = selected ? this.glowSelMat : this.glowRecMat
      const gs = selected ? 1.08 : 0.86
      r.glow.scale.set(gs, gs, 1)
    }
    this.requestRender()
  }

  private onPointerDown = (e: PointerEvent) => {
    this.downPoint = { x: e.clientX, y: e.clientY }
  }

  private onPointerUp = (e: PointerEvent) => {
    if (this.highlights.loading) return
    if (this.downPoint) {
      const dx = e.clientX - this.downPoint.x
      const dy = e.clientY - this.downPoint.y
      this.downPoint = null
      if (Math.hypot(dx, dy) > 12) return
    }
    const rect = this.renderer.domElement.getBoundingClientRect()
    if (!rect.width || !rect.height) return
    this.pointer.x = ((e.clientX - rect.left) / rect.width) * 2 - 1
    this.pointer.y = -((e.clientY - rect.top) / rect.height) * 2 + 1
    this.raycaster.setFromCamera(this.pointer, this.camera)
    const targets: THREE.Mesh[] = []
    for (const r of this.handRecords) {
      if (r.selectable) targets.push(...r.pickTargets)
    }
    const hits = targets.length ? this.raycaster.intersectObjects(targets, false) : []
    if (!hits.length) {
      this.onDeselect?.()
      return
    }
    const rec = hits[0].object.userData.handRecord as HandTileRecord | undefined
    if (rec) this.onPick(rec.kindIndex)
  }

  private onWebglLost = (e: Event) => {
    e.preventDefault()
    this.onContextLost?.()
  }

  private requestRender() {
    this.dirty = true
  }

  private loop = () => {
    if (this.disposed) return
    this.frame = requestAnimationFrame(this.loop)
    const now = performance.now()
    const dt = Math.min(0.05, this.lastTime ? (now - this.lastTime) / 1000 : 0.016)
    this.lastTime = now

    // 手牌抬起/放下的平滑过渡，同时带动接触阴影
    let changed = false
    for (const r of this.handRecords) {
      if (Math.abs(r.targetLift - r.lift) > 0.0004) {
        const k = 1 - Math.exp(-17 * dt)
        r.lift += (r.targetLift - r.lift) * k
        if (Math.abs(r.targetLift - r.lift) <= 0.0004) r.lift = r.targetLift
        r.group.position.y = r.baseY + r.lift
        const t = Math.min(1, r.lift / 0.15)
        r.shadowMat.opacity = 0.34 * (1 - t * 0.62)
        const ss = 1 + t * 0.14
        r.shadow.scale.set(ss, ss, 1)
        changed = true
      }
    }
    if (changed) this.dirty = true
    if (!this.dirty) return
    this.dirty = false
    this.renderer.render(this.scene, this.camera)
  }

  private resize() {
    if (this.disposed) return
    const w = this.container.clientWidth
    const h = this.container.clientHeight
    if (!w || !h) return
    this.renderer.setSize(w, h, false)
    const aspect = w / h
    this.camera.aspect = aspect
    this.fitCamera(aspect)
    this.requestRender()
  }

  /** 低俯角（接近平视）自动取景：保证本家手牌、对家手牌和桌面四角都在画面内 */
  private fitCamera(aspect: number) {
    const cam = this.camera
    const portrait = aspect < 0.8
    cam.fov = portrait ? 46 : 38
    const elevDeg = portrait ? 34 : 32
    const elev = THREE.MathUtils.degToRad(elevDeg)
    const dir = new THREE.Vector3(0, Math.sin(elev), Math.cos(elev))
    const target = new THREE.Vector3(0, 0.6, 0.3)
    let dist = 20

    // 取景采样点：两家手牌顶部 + 牌桌边缘，桌面四角允许略微出框以放大牌面
    const samples: THREE.Vector3[] = []
    for (const sx of [-5.45, 5.45]) {
      for (const sz of [-6.25, 6.25]) samples.push(new THREE.Vector3(sx, 1.15, sz))
    }
    for (const s of [-6.15, 6.15]) {
      samples.push(new THREE.Vector3(s, 0, 0))
      samples.push(new THREE.Vector3(0, 0, s))
    }

    const v = new THREE.Vector3()
    for (let i = 0; i < 6; i++) {
      cam.position.copy(target).addScaledVector(dir, dist)
      cam.lookAt(target)
      cam.updateProjectionMatrix()
      cam.updateMatrixWorld()
      let maxX = 0
      let maxY = -Infinity
      let minY = Infinity
      for (const s of samples) {
        v.copy(s).project(cam)
        maxX = Math.max(maxX, Math.abs(v.x))
        maxY = Math.max(maxY, v.y)
        minY = Math.min(minY, v.y)
      }
      const need = Math.max(maxX / 0.94, maxY / 0.9, -minY / 0.9)
      if (need > 0.001) dist *= need
      // 把画面上下居中，避免近端手牌被底边裁切
      const midY = (maxY + minY) / 2
      const visHalf = dist * Math.tan(THREE.MathUtils.degToRad(cam.fov) / 2)
      const camUp = new THREE.Vector3(0, 1, 0).applyQuaternion(cam.quaternion)
      target.addScaledVector(camUp, midY * visHalf * 0.9)
    }
    cam.position.copy(target).addScaledVector(dir, dist)
    cam.lookAt(target)
    cam.updateMatrixWorld()
  }

  dispose() {
    if (this.disposed) return
    this.disposed = true
    cancelAnimationFrame(this.frame)
    this.resizeObserver.disconnect()
    this.renderer.domElement.removeEventListener('pointerdown', this.onPointerDown)
    this.renderer.domElement.removeEventListener('pointerup', this.onPointerUp)
    this.renderer.domElement.removeEventListener('webglcontextlost', this.onWebglLost)
    this.tileBodyGeo.dispose()
    this.faceGeo.dispose()
    this.glowGeo.dispose()
    this.shadowGeo.dispose()
    this.ivoryMat.dispose()
    this.greenMat.dispose()
    this.backMat.dispose()
    this.glowRecMat.dispose()
    this.glowSelMat.dispose()
    for (const r of this.handRecords) r.shadowMat.dispose()
    for (const m of this.faceMatCache.values()) m.dispose()
    for (const t of this.textures) t.dispose()
    this.faceMatCache.clear()
    this.faceTexCache.clear()
    this.textures = []
    const shared = new Set<THREE.BufferGeometry>([
      this.tileBodyGeo,
      this.faceGeo,
      this.glowGeo,
      this.shadowGeo,
    ])
    this.scene.traverse((obj) => {
      const mesh = obj as THREE.Mesh
      if (mesh.isMesh && mesh.geometry && !shared.has(mesh.geometry)) {
        mesh.geometry.dispose()
      }
    })
    this.envRT.dispose()
    this.renderer.dispose()
    this.renderer.domElement.remove()
  }
}
