import { computed, ref } from 'vue'
import { getRulesetDetail, listRulesets, type RuleDetailView, type RulesetMetaView } from '../api'

/**
 * 规则预设选择（全局单例）。
 *
 * - 预设清单来自引擎 `list_rulesets`（数据源是 data/rules/*.toml，前端不维护副本）；
 * - 选择持久化在 localStorage，未知 / 失效时回落到预设自带的 isDefault；
 * - 教学 / 练习 / 对局 / 分析拿到 `selectedRulesetId` 后传给 IPC，策略由引擎按所选预设计算。
 */
const STORAGE_KEY = 'mahjong.ruleset.v1'

const rulesets = ref<RulesetMetaView[]>([])
const selectedId = ref<string>('')
const detail = ref<RuleDetailView | null>(null)
let loaded = false
let loadingPromise: Promise<void> | null = null
let detailPromise: Promise<void> | null = null

function readStored(): string | null {
  try {
    return localStorage.getItem(STORAGE_KEY)
  } catch {
    return null
  }
}

function writeStored(id: string) {
  try {
    localStorage.setItem(STORAGE_KEY, id)
  } catch {
    // 隐私模式等不可写：保持会话内选择即可
  }
}

function resolveSelection() {
  if (!rulesets.value.length) return
  const ids = new Set(rulesets.value.map((r) => r.id))
  if (selectedId.value && ids.has(selectedId.value)) return
  const stored = readStored()
  if (stored && ids.has(stored)) {
    selectedId.value = stored
    return
  }
  selectedId.value = rulesets.value.find((r) => r.isDefault)?.id ?? rulesets.value[0].id
}

/** 拉取当前选中预设的详情（番值 / 门槛 / 鸡豆参数），组件只读这一份 */
export async function ensureRuleDetail(): Promise<void> {
  if (!selectedId.value) return
  if (detail.value?.id === selectedId.value) return
  if (detailPromise) {
    // 等上一次请求收尾；若期间又切了预设，收尾后继续拉新预设的详情
    await detailPromise
    if (detail.value?.id === selectedId.value) return
  }
  const id = selectedId.value
  const req = getRulesetDetail(id)
    .then((d) => {
      // 请求期间用户又切了预设：丢弃过期结果
      if (selectedId.value === id) detail.value = d
    })
    .catch(() => {
      if (selectedId.value === id) detail.value = null
    })
    .finally(() => {
      if (detailPromise === req) detailPromise = null
    })
  detailPromise = req
  await req
}

/** 拉取一次预设清单（幂等） */
export async function ensureRulesets(): Promise<void> {
  if (!loaded) {
    if (!loadingPromise) {
      loadingPromise = listRulesets()
        .then((list) => {
          rulesets.value = list
          loaded = true
          resolveSelection()
        })
        .finally(() => {
          loadingPromise = null
        })
    }
    await loadingPromise
  }
  await ensureRuleDetail()
}

export const availableRulesets = computed(() => rulesets.value)
export const selectedRulesetId = computed(() => selectedId.value)
export const selectedRuleset = computed(
  () => rulesets.value.find((r) => r.id === selectedId.value) ?? null,
)
/** 当前选中预设的完整规则详情（可能短暂为 null，组件需判空） */
export const selectedRulesetDetail = computed(() => detail.value)

export function setRuleset(id: string) {
  if (!rulesets.value.some((r) => r.id === id)) return
  selectedId.value = id
  detail.value = null
  writeStored(id)
  void ensureRuleDetail()
}
