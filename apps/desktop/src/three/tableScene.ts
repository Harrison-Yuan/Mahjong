import * as THREE from 'three'
import { RoomEnvironment } from 'three/examples/jsm/environments/RoomEnvironment.js'
import type { PlayPlayerView, PlayStateView } from '../api'
import { handWithDrawnLast } from '../components/play/playHelpers'
import { TableAssets } from './tableAssets'
import { HandRow } from './handRow'
import { SeatPiles } from './seatPiles'
import { SEAT_DEFS, SEAT_RADIUS, TABLE_SIZE } from './tableLayout'

export interface TableHighlightState {
  selectedTile: number | null
  clickableTiles: number[]
  recommendedTiles: number[]
  coachEnabled: boolean
  loading: boolean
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
  private isMobile = false
  private lastTime = 0
  private downPoint: { x: number; y: number } | null = null
  private envRT: THREE.WebGLRenderTarget
  private assets: TableAssets
  private rows = new Map<number, HandRow>()
  private piles = new Map<number, SeatPiles>()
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

    this.assets = new TableAssets(this.renderer)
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
    this.piles.set(seat, new SeatPiles(seatGroup, assets))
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
    for (const row of this.rows.values()) targets.push(...row.selectableTargets())
    const hits = targets.length ? this.raycaster.intersectObjects(targets, false) : []
    if (!hits.length) {
      this.onDeselect?.()
      return
    }
    const rec = hits[0].object.userData.handRecord as { kindIndex: number | null } | undefined
    if (rec && rec.kindIndex !== null) this.onPick(rec.kindIndex)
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
    const portrait = aspect < 1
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
      const need = Math.max(maxX / 0.96, maxY / 0.93, -minY / 0.93)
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
    const canvas = this.renderer.domElement
    canvas.removeEventListener('pointerdown', this.onPointerDown)
    canvas.removeEventListener('pointerup', this.onPointerUp)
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
    this.envRT.dispose()
    this.renderer.dispose()
    canvas.remove()
  }
}
