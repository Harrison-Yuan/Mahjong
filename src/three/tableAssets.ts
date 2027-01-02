import * as THREE from 'three'
import {
  FACE_Z,
  TILE_D,
  TILE_H,
  TILE_W,
  roundedRectShape,
} from './tableLayout'
import { createTileFaceCanvas } from './tileFaceCanvas'
import {
  createBackTexture,
  createContactShadowTexture,
  createFeltTexture,
  createGlowTexture,
} from './tableTextures'

export interface TileBuild {
  group: THREE.Group
  face: THREE.Mesh | null
}

/** 牌体四边倒圆角：倒角沿轮廓向外鼓出 bevelSize、向两端深入 bevelThickness */
const BEVEL_SIZE = 0.034
const BEVEL_THICKNESS = 0.05
const BEVEL_SEGMENTS = 6
/** 端面平区与圆角边缘之间留的一圈余量，牌面贴图不压到圆角上 */
const FACE_MARGIN = 0.01

/** 圆角矩形牌面几何：UV 归一化到 0..1，贴图与原来的平面矩形一一对应 */
function roundedFaceGeometry(w: number, h: number, r: number): THREE.BufferGeometry {
  const geo = new THREE.ShapeGeometry(roundedRectShape(w, h, r), 8)
  const uv = geo.attributes.uv as THREE.BufferAttribute
  const pos = geo.attributes.position as THREE.BufferAttribute
  for (let i = 0; i < uv.count; i++) {
    uv.setXY(i, pos.getX(i) / w + 0.5, pos.getY(i) / h + 0.5)
  }
  uv.needsUpdate = true
  return geo
}

/** 共享几何 / 材质 / 纹理：整张牌桌只创建一次，增量更新时复用 */
export class TableAssets {
  readonly tileBodyGeo: THREE.ExtrudeGeometry
  readonly faceGeo: THREE.BufferGeometry
  readonly glowGeo: THREE.PlaneGeometry
  readonly shadowGeo: THREE.PlaneGeometry
  readonly ivoryMat: THREE.MeshPhysicalMaterial
  readonly greenMat: THREE.MeshPhysicalMaterial
  readonly backMat: THREE.MeshPhysicalMaterial
  readonly glowRecMat: THREE.MeshBasicMaterial
  readonly glowSelMat: THREE.MeshBasicMaterial
  readonly glowNewMat: THREE.MeshBasicMaterial
  readonly contactShadowTex: THREE.CanvasTexture
  readonly feltTex: THREE.CanvasTexture
  readonly sharedGeometries: Set<THREE.BufferGeometry>

  private faceMatCache = new Map<number, THREE.MeshStandardMaterial>()
  private textures: THREE.Texture[] = []

  constructor(private renderer: THREE.WebGLRenderer) {
    // 轮廓取在牌身腰线上，倒角向外鼓出后，端面正好是 TILE_W × TILE_H 的圆角矩形；
    // 挤出深度扣掉两端倒角厚度，整张牌的总厚度保持 TILE_D + 0.024 不变
    const halfDepth = (TILE_D + 0.024) / 2
    this.tileBodyGeo = new THREE.ExtrudeGeometry(
      roundedRectShape(
        TILE_W - BEVEL_SIZE * 2,
        TILE_H - BEVEL_SIZE * 2,
        0.085 - BEVEL_SIZE,
      ),
      {
        depth: halfDepth - BEVEL_THICKNESS,
        bevelEnabled: true,
        bevelThickness: BEVEL_THICKNESS,
        bevelSize: BEVEL_SIZE,
        bevelSegments: BEVEL_SEGMENTS,
        curveSegments: 8,
      },
    )
    this.tileBodyGeo.translate(0, 0, -TILE_D / 4)
    this.tileBodyGeo.computeVertexNormals()
    this.faceGeo = roundedFaceGeometry(
      TILE_W - FACE_MARGIN * 2,
      TILE_H - FACE_MARGIN * 2,
      0.085 - FACE_MARGIN,
    )
    this.glowGeo = new THREE.PlaneGeometry(TILE_W + 0.62, TILE_D + 0.7)
    this.shadowGeo = new THREE.PlaneGeometry(TILE_W + 0.2, TILE_D + 0.34)
    this.sharedGeometries = new Set([
      this.tileBodyGeo,
      this.faceGeo,
      this.glowGeo,
      this.shadowGeo,
    ])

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
    // “最新一张”用冷白描边，与金色的推荐 / 选中提示区分开
    this.glowNewMat = new THREE.MeshBasicMaterial({
      map: glowTex,
      color: 0xd8f0ff,
      transparent: true,
      opacity: 0.78,
      depthWrite: false,
    })
    this.contactShadowTex = createContactShadowTexture()
    this.textures.push(this.contactShadowTex)
    this.feltTex = createFeltTexture()
    this.textures.push(this.feltTex)
  }

  getFaceMaterial(kindIndex: number): THREE.MeshStandardMaterial {
    const cached = this.faceMatCache.get(kindIndex)
    if (cached) return cached
    const canvas = createTileFaceCanvas(kindIndex)
    const tex = new THREE.CanvasTexture(canvas)
    tex.colorSpace = THREE.SRGBColorSpace
    tex.anisotropy = this.renderer.capabilities.getMaxAnisotropy()
    tex.minFilter = THREE.LinearMipmapLinearFilter
    tex.magFilter = THREE.LinearFilter
    this.textures.push(tex)
    // 牌面不用清漆/自发光，避免高光把字面洗白；只保留柔和漫反射
    const mat = new THREE.MeshStandardMaterial({
      map: tex,
      roughness: 0.72,
      metalness: 0,
      envMapIntensity: 0.18,
    })
    this.faceMatCache.set(kindIndex, mat)
    return mat
  }

  /** kindIndex 为 null 时只生成牌背（对手暗手 / 牌背牌） */
  makeTile(kindIndex: number | null, withBack = true, castShadow = true): TileBuild {
    const group = new THREE.Group()
    const front = new THREE.Mesh(this.tileBodyGeo, this.ivoryMat)
    front.position.z = TILE_D / 4
    front.castShadow = castShadow
    front.receiveShadow = true
    const back = new THREE.Mesh(this.tileBodyGeo, this.greenMat)
    back.position.z = -TILE_D / 4
    back.castShadow = castShadow
    back.receiveShadow = true
    group.add(front, back)
    let face: THREE.Mesh | null = null
    if (kindIndex !== null) {
      face = new THREE.Mesh(this.faceGeo, this.getFaceMaterial(kindIndex))
      face.position.z = FACE_Z
      group.add(face)
    }
    if (withBack) {
      const b = new THREE.Mesh(this.faceGeo, this.backMat)
      b.rotation.y = Math.PI
      b.position.z = -FACE_Z
      group.add(b)
    }
    return { group, face }
  }

  dispose() {
    this.tileBodyGeo.dispose()
    this.faceGeo.dispose()
    this.glowGeo.dispose()
    this.shadowGeo.dispose()
    this.ivoryMat.dispose()
    this.greenMat.dispose()
    this.backMat.dispose()
    this.glowRecMat.dispose()
    this.glowSelMat.dispose()
    this.glowNewMat.dispose()
    for (const m of this.faceMatCache.values()) m.dispose()
    for (const t of this.textures) t.dispose()
    this.faceMatCache.clear()
    this.textures = []
  }
}
