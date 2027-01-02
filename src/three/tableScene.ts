import * as THREE from 'three'
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js'
import type { PlayPlayerView, PlayStateView } from '../api'
import { handWithDrawnLast } from '../components/play/playHelpers'
import { TableAssets } from './tableAssets'
import { HandRow } from './handRow'
import { SeatPiles } from './seatPiles'
import { SEAT_DEFS, SEAT_RADIUS, TABLE_SIZE, HAND_Z, TILE_W, discardSlot } from './tableLayout'
import {
  createEmblemTexture,
  createGlowTexture,
  createWallCountTexture,
  type EmblemTone,
} from './tableTextures'

export interface TableHighlightState {
  selectedTile: number | null
  clickableTiles: number[]
  recommendedTiles: number[]
  coachEnabled: boolean
  loading: boolean
}

/** 双指最大放大倍率：牌面纹理 640×896，放大到 2.6× 仍有约 1.3× 余量，再大就要吃纹理分辨率了 */
const ZOOM_MAX = 2.6
/** 推近后的最近相机距离，防止贴到桌面上 */
const MIN_DIST = 7.5
/** 最新弃牌浮标的悬停高度与上下浮动幅度 */
const MARKER_BASE_Y = 1.0
const MARKER_BOB = 0.06
/** 座位状态文字（报听 / 庄 / 有豆 / 过水）：竖排文字贴图尺寸与摆放位置 */
const EMBLEM_W = 0.46
const EMBLEM_H = 0.69
const EMBLEM_GAP = 0.14
/** 上家 / 下家：悬在各自牌排外侧的高度 */
const EMBLEM_Y = 1.5
/** 对家：与手牌同一横带，贴在牌排左侧（本家视角），不占纵向空间 */
const EMBLEM_TOP_Y = 0.78
/** 桌心圆盘内的牌墙剩余张数：贴地平面边长与高度（盘面 y=0.06，金环 y=0.065） */
const WALL_COUNT_PLANE = 1.5
const WALL_COUNT_Y = 0.075
/** 徽记类型：顺序即手牌上方从左到右的排列 */
const EMBLEM_SLOTS: Array<{ key: 'declaredTing' | 'isDealer' | 'hasPass' | 'passedWin'; text: string; tone: EmblemTone }> = [
  { key: 'declaredTing', text: '报听', tone: 'gold' },
  { key: 'isDealer', text: '庄', tone: 'red' },
  { key: 'hasPass', text: '有豆', tone: 'jade' },
  { key: 'passedWin', text: '过水', tone: 'slate' },
]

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
  private isMobile = false
  private lastTime = 0
  private downPoint: { x: number; y: number } | null = null
  /** 单指拖动＝平移牌桌，双指捏合＝缩放：相机按几何拉近后重新渲染，不做位图放大（放大也不会糊） */
  private pointers = new Map<number, { x: number; y: number }>()
  private pinchBase = 0
  private pinchMid = { x: 0, y: 0 }
  private pinchZoom = 1
  private pinchPan = { x: 0, y: 0 }
  private gesturing = false
  /** 单指拖动牌桌：起点、起始平移量、是否已进入拖动状态 */
  private dragStart: { x: number; y: number } | null = null
  private dragPan = { x: 0, y: 0 }
  private dragging = false
  private lastTapAt = 0
  private lastTap: { x: number; y: number } | null = null
  private zoom = 1
  private panPx = { x: 0, y: 0 }
  onZoomChange?: (zoom: number) => void
  private envRT: THREE.WebGLRenderTarget
  private assets: TableAssets
  private rows = new Map<number, HandRow>()
  private piles = new Map<number, SeatPiles>()
  /** 浮在最新一张弃牌上方的金色浮标：让玩家一眼找到“当前打出的牌” */
  private discardMarker: THREE.Group
  private markerGem!: THREE.Mesh
  private markerRing!: THREE.Mesh
  private markerHalo!: THREE.Sprite
  private markerHaloMat!: THREE.SpriteMaterial
  private markerBob = 0
  private markerMats: THREE.Material[] = []
  private markerTextures: THREE.Texture[] = []
  /** 三家手牌上方的状态徽记（报听 / 庄 / 有豆 / 过水） */
  private emblemGroups = new Map<number, THREE.Group>()
  private emblemKeys = new Map<number, string>()
  private emblemMats = new Map<string, THREE.SpriteMaterial>()
  private emblemTextures: THREE.Texture[] = []
  private emblemBob = 0
  private emblemActive = false
  /** 桌心牌墙数字：平铺在桌心圆盘内的贴图平面 */
  private wallCountPlane!: THREE.Mesh
  private wallCountMat!: THREE.MeshBasicMaterial
  private wallCountTex: THREE.Texture | null = null
  private wallCountShown = -1
  private staticMats: THREE.Material[] = []
  private highlights: TableHighlightState = {
    selectedTile: null,
    clickableTiles: [],
    recommendedTiles: [],
    coachEnabled: false,
    loading: false,
  }
  onContextLost?: () => void

  constructor(
    private container: HTMLElement,
    private onPick: (kindIndex: number) => void,
    private onDeselect?: () => void,
  ) {
    this.isMobile =
      (window.matchMedia?.('(pointer: coarse)').matches ?? false) || window.innerWidth < 820
    this.renderer = new THREE.WebGLRenderer({
      antialias: true,
      alpha: false,
      powerPreference: 'high-performance',
    })
    // 高 DPR 手机保留 3 倍像素比，否则牌面纹理被降采样后发糊；桌面封顶 2.5 控制填充率
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, this.isMobile ? 3 : 2.5))
    this.renderer.shadowMap.enabled = true
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap
    this.renderer.toneMapping = THREE.NeutralToneMapping
    this.renderer.toneMappingExposure = 1.0
    const canvas = this.renderer.domElement
    canvas.style.display = 'block'
    canvas.style.width = '100%'
    canvas.style.height = '100%'
    canvas.style.touchAction = this.isMobile ? 'none' : 'manipulation'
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

    this.assets = new TableAssets(this.renderer)
    this.discardMarker = this.buildDiscardMarker()
    this.buildStaticScene()
    const canvasEl = this.renderer.domElement
    canvasEl.addEventListener('pointerdown', this.onPointerDown)
    canvasEl.addEventListener('pointermove', this.onPointerMove)
    canvasEl.addEventListener('pointerup', this.onPointerUp)
    canvasEl.addEventListener('pointercancel', this.onPointerCancel)
    // 触控板双指捏合在桌面浏览器里是 ctrl + wheel，接管后自己缩放
    canvasEl.addEventListener('wheel', this.onWheel, { passive: false })
    // iOS WKWebView 的独立缩放手势
    canvasEl.addEventListener('gesturestart', this.onGesture)
    canvasEl.addEventListener('gesturechange', this.onGesture)
    canvasEl.addEventListener('webglcontextlost', this.onWebglLost)
    this.resizeObserver = new ResizeObserver(() => this.resize())
    this.resizeObserver.observe(container)
    this.resize()
    this.loop()
  }

  private buildStaticScene() {
    // 环境光 + 主光 + 补光，亮度压到牌面白底不过曝
    this.scene.add(new THREE.AmbientLight(0xffffff, 0.32))
    this.scene.add(new THREE.HemisphereLight(0xfff6e6, 0x2b3a30, 0.24))
    const key = new THREE.DirectionalLight(0xfff1dc, 1.45)
    key.position.set(3.5, 12, 5.5)
    key.castShadow = true
    const shadowSize = this.isMobile ? 1024 : 2048
    key.shadow.mapSize.set(shadowSize, shadowSize)
    key.shadow.camera.left = -8
    key.shadow.camera.right = 8
    key.shadow.camera.top = 8
    key.shadow.camera.bottom = -8
    key.shadow.camera.near = 1
    key.shadow.camera.far = 32
    key.shadow.bias = -0.0003
    key.shadow.radius = this.isMobile ? 1.6 : 2.5
    this.scene.add(key)
    const fill = new THREE.DirectionalLight(0xbfd8ff, 0.28)
    fill.position.set(-6, 7, -4)
    this.scene.add(fill)

    // 桌面：绒布纹理铺满取景区域（不画木框，把空间让给牌面）
    // 贴图重复次数随桌面尺寸放大，保持每单位面积的绒布颗粒密度不变
    this.assets.feltTex.repeat.set(TABLE_SIZE / 3.45, TABLE_SIZE / 3.45)
    const tableMat = new THREE.MeshStandardMaterial({
      map: this.assets.feltTex,
      color: 0xd6e6dc,
      roughness: 0.94,
      metalness: 0,
    })
    this.staticMats.push(tableMat)
    const tableTop = new THREE.Mesh(new THREE.BoxGeometry(TABLE_SIZE, 0.32, TABLE_SIZE), tableMat)
    tableTop.position.y = -0.16
    tableTop.receiveShadow = true
    this.root.add(tableTop)

    // 桌心标志盘
    const discMat = new THREE.MeshStandardMaterial({ color: 0x2a4c3f, roughness: 0.82 })
    const ringMat = new THREE.MeshStandardMaterial({
      color: 0xb4925a,
      roughness: 0.45,
      metalness: 0.3,
    })
    this.staticMats.push(discMat, ringMat)
    const centerDisc = new THREE.Mesh(new THREE.CylinderGeometry(1.12, 1.12, 0.06, 48), discMat)
    centerDisc.position.y = 0.03
    centerDisc.receiveShadow = true
    this.root.add(centerDisc)
    const ring = new THREE.Mesh(new THREE.TorusGeometry(1.1, 0.035, 8, 48), ringMat)
    ring.rotation.x = Math.PI / 2
    ring.position.y = 0.065
    this.root.add(ring)

    // 牌墙剩余张数直接印在桌心圆盘里（不再用 DOM 提示条）
    this.wallCountMat = new THREE.MeshBasicMaterial({
      transparent: true,
      depthWrite: false,
      toneMapped: false,
    })
    this.wallCountPlane = new THREE.Mesh(
      new THREE.PlaneGeometry(WALL_COUNT_PLANE, WALL_COUNT_PLANE),
      this.wallCountMat,
    )
    this.wallCountPlane.rotation.x = -Math.PI / 2
    this.wallCountPlane.position.y = WALL_COUNT_Y
    this.wallCountPlane.renderOrder = 2
    this.root.add(this.wallCountPlane)
  }

  /** 牌墙张数变化时重绘桌心数字贴图 */
  private updateWallCount(remaining: number) {
    if (this.wallCountShown === remaining) return
    this.wallCountShown = remaining
    const tex = createWallCountTexture(remaining)
    this.wallCountTex?.dispose()
    this.wallCountTex = tex
    this.wallCountMat.map = tex
    this.wallCountMat.needsUpdate = true
  }

  /** 最新弃牌浮标：悬浮的金色菱形宝石 + 柔和光晕 + 细环，轻浮动自转，只标识位置不挡牌面 */
  private buildDiscardMarker(): THREE.Group {
    const group = new THREE.Group()
    const goldMat = new THREE.MeshStandardMaterial({
      color: 0xffe6a6,
      emissive: 0xd4922a,
      emissiveIntensity: 0.7,
      roughness: 0.18,
      metalness: 0.5,
      flatShading: true,
    })
    this.markerMats.push(goldMat)
    const gem = new THREE.Mesh(new THREE.OctahedronGeometry(0.13, 0), goldMat)
    gem.scale.set(1, 1.7, 1)
    this.markerGem = gem
    group.add(gem)

    const haloMat = new THREE.SpriteMaterial({
      map: createGlowTexture(),
      color: 0xffdf9a,
      transparent: true,
      opacity: 0.5,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    })
    this.markerTextures.push(haloMat.map!)
    this.markerMats.push(haloMat)
    this.markerHaloMat = haloMat
    const halo = new THREE.Sprite(haloMat)
    halo.scale.set(0.95, 0.95, 1)
    this.markerHalo = halo
    group.add(halo)

    const ring = new THREE.Mesh(new THREE.TorusGeometry(0.25, 0.018, 8, 36), goldMat)
    ring.rotation.x = Math.PI / 2
    this.markerRing = ring
    group.add(ring)

    group.visible = false
    this.root.add(group)
    return group
  }

  /** 取一张状态徽记的 Sprite 材质（同文案同色调复用贴图） */
  private emblemMaterial(text: string, tone: EmblemTone): THREE.SpriteMaterial {
    const key = `${text}:${tone}`
    const cached = this.emblemMats.get(key)
    if (cached) return cached
    const tex = createEmblemTexture(text, tone)
    this.emblemTextures.push(tex)
    const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false })
    this.emblemMats.set(key, mat)
    return mat
  }

  /** 刷新三家手牌上方的状态徽记：悬在牌排上方，不遮牌面也不占屏幕角落 */
  private updateEmblems(state: PlayStateView) {
    this.emblemActive = false
    for (let seat = 1; seat < 4; seat++) {
      const p = state.players.find((x) => x.seat === seat)
      const badges = p && state.phase !== 'settled' ? EMBLEM_SLOTS.filter((slot) => p[slot.key]) : []
      const existing = this.emblemGroups.get(seat)
      if (!badges.length) {
        if (existing) existing.visible = false
        this.emblemKeys.delete(seat)
        continue
      }
      const topSeat = seat === 2
      // 对家的位置跟手牌张数有关（手牌越短、留给副露的位置越多），手牌数变了也要重排
      const key = `${topSeat ? p?.handCount ?? 0 : ''}|${badges.map((b) => b.text).join(',')}`
      if (existing && existing.visible && this.emblemKeys.get(seat) === key) {
        this.emblemActive = true
        continue
      }
      let group = existing
      if (!group) {
        const def = SEAT_DEFS[seat]
        group = new THREE.Group()
        // 与座位同朝向：本地 x 就是手牌排的横向，z 轴指向玩家自己
        group.position.set(def.dir[0] * SEAT_RADIUS, 0, def.dir[2] * SEAT_RADIUS)
        group.rotation.y = def.yaw
        this.root.add(group)
        this.emblemGroups.set(seat, group)
      }
      group.clear()
      const n = badges.length
      if (topSeat) {
        // 对家：紧贴手牌排左端（本家视角）横排，落在同一横带里，不占纵向空间；
        // 对家本地 +x 经 180° 朝向对应本家视角左侧
        const count = Math.max(1, p?.handCount ?? 1)
        const handHalf = ((count - 1) / 2) * (TILE_W - 0.018) + TILE_W / 2
        badges.forEach((slot, i) => {
          const sprite = new THREE.Sprite(this.emblemMaterial(slot.text, slot.tone))
          sprite.scale.set(EMBLEM_W, EMBLEM_H, 1)
          sprite.position.set(
            handHalf + 0.34 + EMBLEM_W / 2 + i * (EMBLEM_W + EMBLEM_GAP),
            EMBLEM_TOP_Y,
            HAND_Z + 0.05,
          )
          group.add(sprite)
        })
      } else {
        badges.forEach((slot, i) => {
          const sprite = new THREE.Sprite(this.emblemMaterial(slot.text, slot.tone))
          sprite.scale.set(EMBLEM_W, EMBLEM_H, 1)
          sprite.position.set(
            (i - (n - 1) / 2) * (EMBLEM_W + EMBLEM_GAP),
            EMBLEM_Y,
            HAND_Z + 0.2,
          )
          group.add(sprite)
        })
      }
      group.visible = true
      this.emblemKeys.set(seat, key)
      this.emblemActive = true
    }
  }

  /** 把浮标挪到最新一张弃牌上方；最新弃牌已被碰 / 杠取走或已结算时隐藏 */
  private updateDiscardMarker(state: PlayStateView) {
    const marker = this.discardMarker
    const last = state.recentDiscards[state.recentDiscards.length - 1]
    if (!last || state.phase === 'settled') {
      marker.visible = false
      return
    }
    const player = state.players.find((p) => p.seat === last.seat)
    const discards = player?.discards ?? []
    const top = discards[discards.length - 1]
    if (!player || !top || top.tile.index !== last.tile.index) {
      marker.visible = false
      return
    }
    const slot = discardSlot(discards.length - 1)
    const def = SEAT_DEFS[last.seat]
    const pos = new THREE.Vector3(slot.x, 0, slot.z)
      .applyAxisAngle(new THREE.Vector3(0, 1, 0), def.yaw)
      .add(new THREE.Vector3(def.dir[0] * SEAT_RADIUS, 0, def.dir[2] * SEAT_RADIUS))
    marker.position.set(pos.x, MARKER_BASE_Y, pos.z)
    marker.visible = true
  }

  /** 增量更新：座位组与手牌对象常驻，只同步手牌张数 / 副露 / 牌河差异 */
  updateState(state: PlayStateView) {
    if (this.disposed) return
    // 胡牌 / 荒庄都要推倒亮牌：结算视图已带上四家牌面
    const settled = state.phase === 'settled'
    const bySeat = new Map<number, PlayPlayerView>()
    for (const p of state.players) bySeat.set(p.seat, p)
    for (let seat = 0; seat < 4; seat++) {
      const p = bySeat.get(seat)
      if (!p) continue
      this.ensureSeat(seat)
      const isSelf = seat === 0
      const drawn = isSelf ? state.drawnTile : null
      const kinds: Array<number | null> = isSelf
        ? handWithDrawnLast(p.hand, drawn).map((t) => t.index)
        : settled
          ? p.hand.map((t) => t.index)
          : Array.from({ length: p.handCount }, () => null)
      const row = this.rows.get(seat)!
      row.setReveal(settled)
      row.sync(kinds, isSelf && drawn !== null)
      this.piles.get(seat)!.sync(p)
    }
    this.updateDiscardMarker(state)
    this.updateEmblems(state)
    this.updateWallCount(state.wallRemaining)
    this.applyHighlights()
    this.requestRender()
  }

  private ensureSeat(seat: number) {
    if (this.rows.has(seat)) return
    const def = SEAT_DEFS[seat]
    const seatGroup = new THREE.Group()
    seatGroup.position.set(def.dir[0] * SEAT_RADIUS, 0, def.dir[2] * SEAT_RADIUS)
    seatGroup.rotation.y = def.yaw
    this.dynamic.add(seatGroup)
    const assets = this.assets
    this.rows.set(
      seat,
      new HandRow(
        seatGroup,
        assets,
        seat === 0,
        assets.glowRecMat,
        assets.glowSelMat,
        assets.glowNewMat,
        // 对家推倒的牌摊向桌心，再水平转 180° 才在我们这边读得正
        seat === 2 ? Math.PI : 0,
      ),
    )
    // 对家的牌河与副露也水平调转 180°：牌面朝向本家，方便本家看牌；
    // 对家副露改为摆在手牌侧边（与手牌同一横带），不占纵向空间
    this.piles.set(seat, new SeatPiles(seatGroup, assets, seat === 2 ? Math.PI : 0, seat === 2))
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
    for (const row of this.rows.values()) {
      row.applyHighlights({
        selectedTile: this.highlights.selectedTile,
        clickableTiles: this.highlights.clickableTiles,
        recommendedTiles: this.highlights.recommendedTiles,
        coachEnabled: this.highlights.coachEnabled,
      })
    }
  }

  private onPointerDown = (e: PointerEvent) => {
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (this.pointers.size === 2) {
      const [a, b] = [...this.pointers.values()]
      this.pinchBase = Math.hypot(a.x - b.x, a.y - b.y) || 1
      this.pinchMid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
      this.pinchZoom = this.zoom
      this.pinchPan = { ...this.panPx }
      this.gesturing = true
      this.dragStart = null
      this.dragging = false
      this.downPoint = null
      return
    }
    if (this.pointers.size === 1) {
      this.dragStart = { x: e.clientX, y: e.clientY }
      this.dragPan = { ...this.panPx }
      this.dragging = false
    }
    this.downPoint = { x: e.clientX, y: e.clientY }
  }

  /** 单指拖动＝平移牌桌（放大后才有效果）；双指＝距离比换算放大倍率、中点位移换算平移 */
  private onPointerMove = (e: PointerEvent) => {
    if (!this.pointers.has(e.pointerId)) return
    this.pointers.set(e.pointerId, { x: e.clientX, y: e.clientY })
    if (this.pointers.size === 1 && this.dragStart) {
      const dx = e.clientX - this.dragStart.x
      const dy = e.clientY - this.dragStart.y
      if (!this.dragging && Math.hypot(dx, dy) < 10) return
      this.dragging = true
      this.setZoom(this.zoom, { x: this.dragPan.x + dx, y: this.dragPan.y + dy })
      return
    }
    if (this.pointers.size < 2 || !this.pinchBase) return
    const pts = [...this.pointers.values()]
    const a = pts[0]
    const b = pts[1]
    const span = Math.hypot(a.x - b.x, a.y - b.y)
    if (span < 10) return
    this.gesturing = true
    const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
    this.setZoom(this.pinchZoom * (span / this.pinchBase), {
      x: this.pinchPan.x + (mid.x - this.pinchMid.x),
      y: this.pinchPan.y + (mid.y - this.pinchMid.y),
    })
  }

  private onPointerCancel = (e: PointerEvent) => {
    this.pointers.delete(e.pointerId)
    if (this.pointers.size < 2) this.pinchBase = 0
    if (!this.pointers.size) {
      this.gesturing = false
      this.dragStart = null
      this.dragging = false
    }
  }

  private onPointerUp = (e: PointerEvent) => {
    const multi = this.pointers.size > 1 || this.gesturing
    this.pointers.delete(e.pointerId)
    if (this.pointers.size < 2) this.pinchBase = 0
    if (!this.pointers.size) {
      this.gesturing = false
      this.dragStart = null
    }
    const wasDrag = this.dragging
    if (!this.pointers.size) this.dragging = false
    // 双指手势或单指拖动结束时不误判成点牌
    if (multi || wasDrag) {
      this.downPoint = null
      return
    }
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
    for (const row of this.rows.values()) targets.push(...row.selectableTargets())
    const hits = targets.length ? this.raycaster.intersectObjects(targets, false) : []
    if (!hits.length) {
      // 放大状态下双击空桌布 = 回到默认取景
      const now = performance.now()
      const nearLast =
        !!this.lastTap && Math.hypot(e.clientX - this.lastTap.x, e.clientY - this.lastTap.y) < 28
      if (now - this.lastTapAt < 320 && nearLast && this.zoom > 1) {
        this.lastTapAt = 0
        this.lastTap = null
        this.setZoom(1)
        return
      }
      this.lastTapAt = now
      this.lastTap = { x: e.clientX, y: e.clientY }
      this.onDeselect?.()
      return
    }
    const rec = hits[0].object.userData.handRecord as { kindIndex: number | null } | undefined
    if (rec && rec.kindIndex !== null) this.onPick(rec.kindIndex)
  }

  /** 触控板双指捏合（ctrl + wheel）：同样走相机缩放 */
  private onWheel = (e: WheelEvent) => {
    if (!e.ctrlKey) return
    e.preventDefault()
    this.setZoom(this.zoom * (1 - e.deltaY * 0.01))
  }

  private onGesture = (e: Event) => {
    e.preventDefault()
  }

  /** 放大倍率 1~ZOOM_MAX；回到 1 倍时顺手把平移归位 */
  setZoom(next: number, pan?: { x: number; y: number }) {
    const z = Math.min(ZOOM_MAX, Math.max(1, next))
    let px = this.panPx.x
    let py = this.panPx.y
    if (pan) {
      // 允许拖动的范围随放大倍率打开，没放大时不许把牌桌拖出画面
      const limit = (z - 1) * 0.62
      px = THREE.MathUtils.clamp(pan.x, -this.container.clientWidth * limit, this.container.clientWidth * limit)
      py = THREE.MathUtils.clamp(pan.y, -this.container.clientHeight * limit, this.container.clientHeight * limit)
    }
    if (z === 1) {
      px = 0
      py = 0
    }
    const moved = Math.abs(z - this.zoom) > 0.002 || px !== this.panPx.x || py !== this.panPx.y
    this.zoom = z
    this.panPx = { x: px, y: py }
    if (!moved) return
    this.fitCamera(this.camera.aspect)
    this.onZoomChange?.(z)
    this.requestRender()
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

    // 手牌滑动 / 抬起 / 退出过渡
    let changed = false
    for (const row of this.rows.values()) {
      if (row.update(dt)) changed = true
    }
    if (changed) this.dirty = true
    // 最新弃牌浮标：上下轻浮 + 宝石自转 + 光晕呼吸
    if (this.discardMarker.visible) {
      this.markerBob += dt
      this.discardMarker.position.y = MARKER_BASE_Y + Math.sin(this.markerBob * 3.1) * MARKER_BOB
      this.markerGem.rotation.y += dt * 1.8
      const pulse = 0.5 + 0.5 * Math.sin(this.markerBob * 2.4)
      const ringScale = 0.94 + pulse * 0.12
      this.markerRing.scale.set(ringScale, ringScale, 1)
      const haloScale = 0.78 + pulse * 0.3
      this.markerHalo.scale.set(haloScale, haloScale, 1)
      this.markerHaloMat.opacity = 0.3 + pulse * 0.3
      this.dirty = true
    }
    // 状态文字：整排轻浮 + 逐个呼吸缩放
    if (this.emblemActive) {
      this.emblemBob += dt
      for (const [seat, group] of this.emblemGroups) {
        if (!group.visible) continue
        group.position.y = Math.sin(this.emblemBob * 2.2 + seat * 1.3) * 0.045
        group.children.forEach((child, idx) => {
          const pulse = 1 + 0.05 * Math.sin(this.emblemBob * 2.6 + seat * 1.1 + idx * 0.9)
          child.scale.set(EMBLEM_W * pulse, EMBLEM_H * pulse, 1)
        })
      }
      this.dirty = true
    }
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

  /** 高角度俯视自动取景（对齐实战牌桌截图视角）：本家后仰手牌贴底、对家手牌贴顶、左右立牌沿两侧，桌布铺满整屏 */
  private fitCamera(aspect: number) {
    const cam = this.camera
    const portrait = aspect < 1
    cam.fov = portrait ? 46 : 56
    const elevDeg = portrait ? 34 : 55
    const elev = THREE.MathUtils.degToRad(elevDeg)
    const dir = new THREE.Vector3(0, Math.sin(elev), Math.cos(elev))
    const target = new THREE.Vector3(0, 0.6, 0.3)
    let dist = 20

    // 取景采样点：近端手牌前缘（后仰后最靠近相机、画面最低点）、远端手牌顶边与左右立牌外沿；
    // 桌面四角不再入框，桌布铺满整屏（贴近实战牌桌的取景）
    const samples: THREE.Vector3[] = [
      new THREE.Vector3(-5.1, 0.17, 6.57),
      new THREE.Vector3(5.1, 0.17, 6.57),
      new THREE.Vector3(-4.6, 0.98, -6.25),
      new THREE.Vector3(4.6, 0.98, -6.25),
      new THREE.Vector3(-6.28, 0.98, -4.5),
      new THREE.Vector3(-6.28, 0.98, 4.5),
      new THREE.Vector3(6.28, 0.98, -4.5),
      new THREE.Vector3(6.28, 0.98, 4.5),
    ]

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
      const need = Math.max(maxX / 0.96, maxY / 0.93, -minY / 0.93)
      if (need > 0.001) dist *= need
      // 把画面上下居中，避免近端手牌被底边裁切
      const midY = (maxY + minY) / 2
      const visHalf = dist * Math.tan(THREE.MathUtils.degToRad(cam.fov) / 2)
      const camUp = new THREE.Vector3(0, 1, 0).applyQuaternion(cam.quaternion)
      target.addScaledVector(camUp, midY * visHalf * 0.9)
    }
    // 放大＝沿视线把相机推近重新取景：牌是按原生分辨率重画的，不是位图拉伸
    dist = Math.max(MIN_DIST, dist / this.zoom)
    cam.position.copy(target).addScaledVector(dir, dist)
    cam.lookAt(target)
    if (this.panPx.x || this.panPx.y) {
      const h = this.container.clientHeight || 1
      const worldPerPx =
        (2 * dist * Math.tan(THREE.MathUtils.degToRad(cam.fov) / 2)) / h
      const right = new THREE.Vector3(1, 0, 0)
      const up = new THREE.Vector3(0, 1, 0).applyQuaternion(cam.quaternion)
      // 牌桌跟着手指走：手指往右上，相机就朝左下平移
      const shift = new THREE.Vector3()
        .addScaledVector(right, -this.panPx.x * worldPerPx)
        .addScaledVector(up, this.panPx.y * worldPerPx)
      cam.position.add(shift)
      target.add(shift)
      cam.lookAt(target)
    }
    cam.updateMatrixWorld()
  }

  dispose() {
    if (this.disposed) return
    this.disposed = true
    cancelAnimationFrame(this.frame)
    this.resizeObserver.disconnect()
    const canvas = this.renderer.domElement
    canvas.removeEventListener('pointerdown', this.onPointerDown)
    canvas.removeEventListener('pointermove', this.onPointerMove)
    canvas.removeEventListener('pointerup', this.onPointerUp)
    canvas.removeEventListener('pointercancel', this.onPointerCancel)
    canvas.removeEventListener('wheel', this.onWheel)
    canvas.removeEventListener('gesturestart', this.onGesture)
    canvas.removeEventListener('gesturechange', this.onGesture)
    canvas.removeEventListener('webglcontextlost', this.onWebglLost)
    for (const row of this.rows.values()) row.dispose()
    for (const pile of this.piles.values()) pile.dispose()
    this.rows.clear()
    this.piles.clear()
    this.scene.traverse((obj) => {
      const mesh = obj as THREE.Mesh
      if (mesh.isMesh && mesh.geometry && !this.assets.sharedGeometries.has(mesh.geometry)) {
        mesh.geometry.dispose()
      }
    })
    this.assets.dispose()
    for (const m of this.staticMats) m.dispose()
    for (const m of this.markerMats) m.dispose()
    for (const t of this.markerTextures) t.dispose()
    for (const m of this.emblemMats.values()) m.dispose()
    for (const t of this.emblemTextures) t.dispose()
    this.wallCountMat.dispose()
    this.wallCountTex?.dispose()
    this.envRT.dispose()
    this.renderer.dispose()
    canvas.remove()
  }
}
