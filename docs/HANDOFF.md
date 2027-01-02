# 交接文档 · 段位天梯 + 算法校准（2027-01-01，2027-01-02 续作）

> 给新会话的起点文档。当前状态：**防守过度已解决（默认 `defense_scale = 0`）；段位判据改为「净分为主、和牌率辅助、放铳率降级为参考」并接入 v2 UI（星级 / 保级倒计时 / 历史最高 / 赛季归档 / percentile）；陈旧数字与教学文案已对齐。全部改动仍未 git 提交。**

---

## 0. 一分钟版（2027-01-02 续作后）

| 项 | 状态 |
| --- | --- |
| `cargo test --release -p mahjong-core --lib` | **161 passed / 0 failed** |
| `cargo check -p mahjong-app` | **通过**（dev profile，含新增的 `drill_profile` 命令） |
| `npx vue-tsc --noEmit` | **通过（无输出）** |
| `npx vite build` | **通过**（927 kB 主包，chunk 警告为既有问题） |
| git | 迁移已提交到 `aafd9d8`；本轮 §3.5~§3.9 的图鉴/教学文案改动**尚未提交**（12 个文件在工作区） |
| 本轮结论 | 防守权重扫描最优 = **0（完全关闭）**；默认已改 0.0，基线已重跑（§3、§4）；向听拆解补「富余块」说明（§3.3）+ 弃牌题打平时的次级判据解释（§3.4）；复合形图鉴按实测出现概率排序（§3.5）+ 标注有效进张强弱（§3.6）+ 折叠同档点位与推荐标识/留牌优先级（§3.7）+ 角色与优先级规则补实战含义（§3.8）+ 剩余未内化两条落进听牌章节与练习反馈（§3.9） |
| 仍未做 | 无：P0 / P1 / P2 已全部完成并推送（本轮未在本机真机上走查 UI） |

---

## 1. 项目坐标

- 仓库根：`/Volumes/ZHITI/myDocument/Mahjong`
- 引擎：`crates/mahjong-core`（Rust，纯逻辑，无 IO）
- 应用（Tauri 2 + Vue 3 + Three.js）已拍平到**仓库根**，不再有 `apps/desktop` 这层：
  - IPC 层（Rust crate `mahjong-app`）：`src-tauri/src/{drill,play,learn,lib}.rs`
  - 前端类型：`src/api/{drill,play,table,learn}.ts`，经 `src/api/index.ts` 汇聚（`views/` 里 `from '../api'`，`components/<feature>/` 里 `from '../../api'`）
  - 前端包与打包配置也在根：`package.json` / `index.html` / `vite.config.ts` / `tsconfig.json`
- 校准/实验脚本：`crates/mahjong-core/examples/{calibration,bot_arena,strength_probe}.rs`
- 设计文档（含 roadmap）：`docs/design.md`

### 验证命令（沙箱注意）

```bash
cargo test --release -p mahjong-core --lib
cargo check -p mahjong-app

# 以下全部在仓库根执行（前端包已拍平到根）
pnpm vue-tsc --noEmit
pnpm vite build
# 或合成一步：pnpm build
```

> **坑**：直接 `npx ...` 会因 npm 要写 `/Volumes/ZHITI/cache/npm/_logs` 触发 TRAE 沙箱 `hit restricted` 而假失败。用 `pnpm exec` 代替 `npx`，或加 `npm_config_cache=/tmp/npmcache`。

### 实测/校准命令

```bash
# 结构基线（4 档阵容 × N 局，便宜）
cargo run --release -q -p mahjong-core --example calibration -- 12000 struct
# 听牌真值表（校验 read.rs 打分表）
cargo run --release -q -p mahjong-core --example calibration -- 20000 ting
# 教练预测可靠性 / 危险度分箱（每决策点重算，贵；内部上限 8000 局）
cargo run --release -q -p mahjong-core --example calibration -- 8000 coach
cargo run --release -q -p mahjong-core --example calibration -- 8000 danger
# 组合数学对照（超几何真值）
cargo run --release -q -p mahjong-core --example calibration -- 12000 theory
# 复合形起手出现概率（喂给 shape.rs 的 SHAPE_OCCURRENCE 表，见 §3.5）
cargo run --release -q -p mahjong-core --example calibration -- 2000000 shape
# 复合形受入强弱（图鉴进张注释与整手 Δ受入/Δ向听，见 §3.6）
cargo run --release -q -p mahjong-core --example calibration -- 400000 uke
# 策略 A/B：同种子换座配对赛，现会输出 SE 与 t 值
cargo run --release -q -p mahjong-core --example bot_arena -- 30000 expert speed
# 民间口诀核验（先打孤张 / 拆搭不拆刻 / 生熟张危险度，10 万手）
cargo run --release -q -p mahjong-core --example mnemonic_stats -- 100000
# 出题强度探针（已删：2027-01-02，数据见 §2.1 表）
cargo run --release -q -p mahjong-core --example strength_probe -- all 10
```

---

## 2. 本轮已完成

### 2.1 引擎：出题强度打通到 8 类题型（原来只覆盖 6 类）

`crates/mahjong-core/src/drill.rs`

- `Strength` 新增 **`deep()`**（=7）。现有三档语义：`easy()` ≤2 / 中间 3–4 / `hard()` ≥5 / `deep()` =7。
- **补上 route / read 两类此前完全没有强度分级的题型**：
  - `generate_route_at(seed, s)`：低档只出 `平胡/七对` 且要求 `best_shanten ≤ 1`；第 7 档先用 12000 偏移专搜「目标 ≠ 改做」(`advice.action != advice.target`)，搜不到再退回常规 40000 偏移（**不允许**落到随机手牌兜底）。
  - `generate_read_at(seed, s)`：抽出 `ReadFilter` / `ReadCue{Any|MeldLead|RiverOnly}` / `cue_label()`（原 `read_pattern` 重写为可直接吃 state 数据的版本，避免为不合格局面白付蒙特卡洛）。低档只出「副露领先」，高档必须「牌河缺色/牌河线索」，第 7 档再加 `tight`（答案与次优**只差 1 向听**）。
- 其余四类的 deep 版：discard 只出多搭取舍；ukeire 只出复合形取舍（跳过放宽轮）；waits 池收到 `[5..]`（七对单钓/三面/四面）；fan 池收到 `HARD` 四种冷门番；defense 池收到「该不该收手」且**禁用 alt 兜底换子题型**（内部 `s` 变量改名 `mixed`，避免遮蔽 Strength）。
- 新增 **`profile_of(level) -> StrengthProfile{level,label,focus,skip}`**：档位「侧重什么 / 先不碰什么」的文案**放在引擎里**，与筛选条件同文件同注释块，避免前后端各写一套。

实测分布（`strength_probe`，10 题/档）—— 写文案前先看这个，别凭感觉：

| 档 | discard | ukeire | waits | fan | read | route |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 常规效率 10/10 | 好形一向听 10/10 | 基础五型 | 平胡/大对/七对/清一色 | 副露领先 10/10 | 平胡/七对 only |
| 3 = 4 | 多搭 5/10（轮换） | 复合形 9/10 | 全 8 型轮换 | 8 番轮换 | 混合 | 全 4 路线 |
| 5 = 6 | 多搭 10/10 | 复合形 10/10 | `[3..]` | 冷门优先 | 牌河 only | 同 3/4 |
| 7 | 多搭 10/10 | 复合形 10/10 | `[5..]` | HARD only | 牌河 + tight | 目标≠改做优先（~90% 命中，975ms/题） |

> 3–4 与 5–6 各自同口径是**代码事实**，`profile_of` 的文案里已明写「与第 N 档同一筛选」，不要改成好像有区别。
> 单题耗时：read 8～212ms／10 题，route 第 7 档约 1s/题（strict 搜索），defense 仍是最贵的一类（18 seed 量级的测试才跑得动）。

新测试：`strength_levels_restrict_read_and_route`、`strength_profiles_are_distinct_and_match_gates`（后者断言文案里承诺的关键词真在筛选逻辑里）。

### 2.2 IPC 与前端：段位 ↔ 出题强度联动

- `src-tauri/src/drill.rs`：加 `StrengthProfileView` + `#[tauri::command] drill_profile(level)`；`next_drill(kind, seed, level)` 上一轮已加。
- `src-tauri/src/lib.rs`：注册 `drill::drill_profile`。
- `src/api/drill.ts`：`nextDrill(kind, seed?, level?)`、`drillProfile(level)`、`StrengthProfileView`。
- `src/composables/useRank.ts`：`DRILL_LEVELS=7`、`drillLevelOfRank(rankIndex)`、模块级 `drillLevel` computed（只依赖 `bestId`，不依赖判据重算，任何页面可直接 import）。
- `src/composables/useDrillProgress.ts`：`WrongItem.level?`（缺省按 4）+ `recordAnswer(..., level=4)`。
  - **关键决定**：错题本**沿用登记时的档位**，不用当前段位重出。因为引擎保证的是「同 seed **同强度**才同一题」，换档复习 = 换一副牌，就失去间隔重复的意义。
- `src/views/DrillView.vue`：新增 `.level-bar` 段位联动条（档位 chip + 引擎给的 focus/skip + 「看天梯 →」）；`fetchQuestion(kind, seed?, at?)`；`questionLevel` 单独记录用于入错题本；`watch(drillLevel)` 换档只影响下一题。
- `src/App.vue`：`<DrillView :initial-kind="drillKind" @goto="mode = $event" />`。
- `src/styles/drill/view.css`：`.level-bar/.level-bar-head/.level-chip/.level-link/.level-focus/.level-skip` + 窄屏去掉 `margin-left:auto`。

### 2.3 模型常量单一来源（防「校准脚本和模型各说一套」）

`src/read.rs` 顶部新增 pub 常量，`calibration.rs` 直接引用：

```rust
pub const TING_BASE: [i32; 5] = [0, 4, 27, 73, 88];
pub const TING_STEP: [i32; 5] = [54, 51, 41, 13, 0];   // 千分比/每张牌河
pub const TING_LATE_BONUS: i32 = 4;
pub const TING_CAP: i32 = 94;
pub const GENBUTSU_DISCOUNT: f32 = 0.45;
```

起因：`calibration.rs` 里硬写了「当前 read.rs 现物乘子 = 0.22」，而模型早改成 0.45 —— 这类陈旧文案比没写更有害。现在打印的是常量本身，并额外打印 `bot.gen_discount`，附带**内生性警告**（Bot 自己按折扣回避，实测值被模型行为塑造，只能当区间参照）。

### 2.4 Bot 防守消融开关 + 一个隐藏 bug

`crates/mahjong-core/src/bot.rs`

- `ExpertBot` 新增 **`defense_scale: f32`**（默认 `1.0`，行为与改动前完全一致）；`OppThreat` 同步加字段；新增 `threats_full(state, seat, scale, gen_discount, defense_scale)`，`threats / threats_scaled / threats_with` 都改成转调它并固定传 `1.0`（**公开签名未变**，`decision.rs:118`、`route_commit_stats.rs:242` 等调用点不用动）。
- `danger_of()` 末尾按 `min(defense_scale)` 整体缩放；`choose_discard_expert()` 在 `defense_scale == 0` 时**同时禁用 fold**（否则「关掉防守」还会因收手退向听，消融不干净）。
- 顺手把 `choose_discard_expert` 的两个位置参数（`seat_scale` / `gen_discount`）收成一个 `bot: &ExpertBot`——再加第 7 个位置参数就没法读了。
- **修掉一个真实隐藏 bug**：`danger_of()` 里原本有 `if ting_floor >= 100.0 { return 100 }` 的提前返回。它让「有人报听 → 直接 100」绕过末尾的消融缩放，`defense_scale = 0` 会失效（新测试 `defense_scale_zero_blanks_out_danger` 第一次跑就抓到它，返回 100 而不是 0）。删除该早退即可，末尾的 `.max(ting_floor).min(100.0)` 本来就能给出同样的 100。
  - 影响面：**这只影响消融路径**，`defense_scale = 1.0` 时两条路径结果一致（100 × 1.0 = 100），所以上一轮所有实测数字都不受它影响。

### 2.5 校准脚本本身的两处方法论修补

1. **危险度单调性判定加事件数门槛**（`MIN_EVENTS = 15`）：n=150、事件 10 个的档，95% 置信区间宽到盖住相邻档，拿它判「违例」等于读噪声。现在会打印 `事件` 列并把过薄档排除出单调链、单独列出。
2. **`bot_arena` 输出 SE / t / SD**：之前只有均值，导致上一轮「6 万对局未达显著」这种结论没法自我怀疑。现在明确 `|t| ≥ 2` 才算显著，并注明 `avg_net/pair` 是两局合计、除以 2 才是每局。

### 2.6 段位机制（数据层已完成，UI 未接）

`src/composables/useRank.ts` 存储升到 **v2**（`mahjong.rank.v2`，自动从 `mahjong.rank.v1` 迁移旧 `bestId` 成 peak）：

```ts
interface RankStorage { bestId; peakId; achievedAt; ladder; season; seasons; belowSince }
export const RANK_STARS = 5
export function seasonKey(at?): string            // "2027Q1"
progressOf(index)   // 本级→上级进度 = 上级所有判据 fill 的均值（0..1）
starsOf(index)      // 低于当前段满星 / 高于 0 星 / 当前段 floor(progress×5)
peakRank / demoteInDays / season / seasonHistory   // 新增导出
```

规则取舍（**这是设计决定，不是遗漏，UI 文案要照这个说**）：

- **升段一次只上一级**（连跳会让段位读不出差别）。
- **判据回落先进保级观察**，连续 `DEMOTE_GRACE_MS = 3 天`站不住才降一级；`peakId` 永久保留 = 历史最高。这是照 腾讯欢乐麻将 官方规则「保护段位：新锐不掉星，高手以下不掉段；达到保护段位以上，该赛季不会再跌落到保护段位以下」（https://huanle.qq.com/cp/a20171218imgtest/index_mj.html ）。
- **换季只归档、不清段位**：`rollSeason()` 把上季结束段位/分数压进 `seasons`，清空 `ladder` 走势。理由：互联网天梯是零和人群排位，必须周期性重分配；本机段位是**绝对能力判据**，按日历掉段会直接违背「让用户看到自己的进步」这个核心目的。
- `RANKS` 每级新增 **`percentile`** 字段（对齐公开分位：雀魂 雀豪以上 24.99% / 魂天 0.23%；天凤 四段以上 8.81% / 七段以上 1.31%），注释里已写明「只是结构参照，本机没有人群数据，不能当捉鸡玩家分布读」。

---

## 3. ✅ 已处理（2027-01-02）：防守过度 → 默认关闭防守权重

### 3.1 最优档扫描

`bot_arena`，30000 配对（同种子换座 0/2），hero 一 seat 用 `expert_dNN` vs 其余三 seat 用旧口径 `expert`（defense_scale = 1.0）：

| 挑战者 `defense_scale` | avg_net/pair | SE | t |
| --- | --- | --- | --- |
| 0 | **+0.989** | 0.158 | **6.24** |
| 0.1 | +0.482 | 0.151 | 3.20 |
| 0.2 | +0.544 | 0.149 | 3.65 |
| 0.25 | +0.549 | 0.149 | 3.69 |
| 0.3 | +0.506 | 0.149 | 3.40 |
| 0.4 | +0.476 | 0.148 | 3.21 |
| 0.5 | +0.457 | 0.148 | 3.08 |

- 0.1～0.5 是一个平台（每对 +0.46～+0.55）；**0 显著高于平台**（差 ~0.5，t≈2.3）。
- 新增 `defense_ting_only` 消融档（`expert_tingdef` = 只在有人报听时防守）：vs 旧口径 **+0.369（t=2.37）**、反向实测 −0.119（t=−0.77）；**vs 完全关闭防守 −0.709（t=−4.82）** → 即使只在报听时防守，也不如完全关闭。
- 决策：`ExpertBot::default().defense_scale = 0.0`（`crates/mahjong-core/src/bot.rs`）。`phase::defense_lambda / fold_allowed` 只保留给 `defense_scale > 0` 的消融档；危险度模型（`read.rs`）原样保留给教学/读牌（其自身是验过的：分箱 0.03%→6.85%，204×）。
- 机理：捉鸡独胜制 + 平均 9.1 手终局 + 报听仅 0.03 次/局，危险度几乎不 bind；慢一巡丢掉的是先下叫权利，赔率结构不奖励重防守。

### 3.2 连锁改动

- 默认关闭防守后重跑 `calibration struct 12000`（新基线见 §4）；`calibration.rs` 阵容里保留 `expert_def1`（旧口径 scale=1.0）作对照，`bot_arena.rs` 用 `expert_d100` 等价复用。
- 段位门槛（`useRank.ts`）：删掉 `dealInRatePctAtMost` 判据与 `atMostFill`。钻石 = defense≥80 + read≥75 + 20 局 + 场均净分≥−1；巅峰 = 50 局 + 场均净分≥3 + 和牌率≥30% + 八类全掌握。放铳率在 RankView 的实测卡片标注「仅参考 · 不判级」，口径说明新增「放铳率为什么不作判据」一条。
- RankView 接入 v2：星级（`starsOf`）、历史最高（`peakRank`）、当前赛季 + 赛季归档（`season/seasonHistory`）、保级倒计时（`demoteInDays`）、每级 `percentile`；修正「段位只升不降」→ 保级观察 3 天。
- 教学文案对齐：`learn.rs`（现物非绝对安全 / 收手只在明确威胁下 / 旧 10 万局统计标注采集口径）、`phase.rs`（`Stage::focus`、`defense_lambda` 注释）、`meta.ts` defense 卡（听牌分常量 `0/4/27/73/88` + 每张 `5.4/5.1/4.1/1.3/0` + 末盘 4 + 封顶 94；现物按 0.45 折算；修正「点炮损失近自摸三倍」的错账——实际点胡只赔一家 ×1、别人自摸三家各赔 ×2）、`drill.rs:416` 注释、`RankView.vue` 口径说明（12000 局实测数字、`MAX_REPLAYS` 已 60）。

### 3.3 向听拆解补「富余块」说明（用户实测反馈）

用户做向听题时质疑「八九筒为什么没算」：手牌 `一二万 六七万 + 一四八九筒 + 幺鸡二三四五条`，
引擎答 3 向听**是对的**（1 面子 + 4 搭子候选，公式只算 4 块），但旧文案把八九筒列进
「未用牌 … 按浮牌处理，不参与公式」，读起来像它根本不算搭子——**是文案错，不是算法错**。
实测对照（`/tmp` 临时工程，未入库）：去掉一万二万或去掉八筒九筒，向听都仍是 3，证明两者同分互换。

- `shanten.rs`：新增 `pub const MAX_BLOCKS`（= `MAX_MELDS` = 4，公式能算的面子+搭子块数上限）；
  `StandardDecomposition` 新增 `surplus: Vec<Vec<Tile>>`，由 `surplus_groups()` 在**浮牌内部**
  做位掩码 DP，挑出不重叠、总质量最大的合格搭子组；只在 `melds + taatsu >= MAX_BLOCKS` 时非空
  （预算没满时浮牌里不可能还有搭子，这条兜住展示口径与公式一致）。
- `drill.rs::describe_decomposition`：新增「富余块」段并写明原因 ——
  `富余块：八筒九筒（边张，等七筒）——面子 + 搭子已算满 4 块，和牌只要 4 组 + 1 将，第 5 块起不再计入公式`；
  「未用牌」只剩真浮牌（一筒、四筒）。用词与 `plan_blocks::describe()` 的「富余」保持一致。
- 前端：`ShantenFeedbackView.surplusGroups`（IPC + `api/drill.ts`）→ `DrillShantenBreakdown.vue`
  新增「富余块」行（虚线框区分实算块）+ 原因文字；底部算法说明补第 ④ 条块数上限。
- 新测试：`surplus_block_reports_why_a_valid_taatsu_is_not_counted`、
  `no_surplus_block_when_budget_is_not_full`、`decomposition_names_surplus_block_and_its_reason`，
  并在 2000 seed 的守恒测试里断言富余块 ⊆ 未用牌且形状合格（库测试 149 → **152 passed**）。

### 3.4 弃牌题打平时的解释（同类问题，用户第二次反馈）

用户问「同样 1 向听、同样 8 张进张，为什么不推荐 一万/三万 而是 一条/二条」：
手牌 `一万三万六六万 + 一二三四五筒 + 幺鸡二条 + 六七八条`，实测四张打后都是 1 向听 / 8 张进张，
差别只在保留块质量 —— 打一条(二条) 留下 **嵌张 一万三万（2 分）**，打一万(三万) 只能留
**边张 一条二条（1 分）**，质量分 21 vs 20。

**这是个文案 bug**：`grade_discard` 的详细解释分支原先只在 `multi && tie`（多搭题）时触发，
常规效率题打平会落到最后一支，输出自相矛盾的
「打 一万 后同样保持 1 向听，但有效牌只有 8 张（最优 8 张）」——枚数相同却说「只有」。

- `drill.rs`：新增 `else if tie` 分支，先按出题排序的同一顺序（质量分 → 富余块 → 重叠等张）
  指认是哪条次级判据分出胜负，再用 `kept_block_gap()` 打出具体的块差；块差超过 2 块时退回数字版。
  `shanten::block_score` 改 `pub`，让文案与判分共用同一把尺（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）。
- 前端：`DrillFeedbackPanel.vue` 常规题的「怎么选」原写「还并列就留两面和连形」（覆盖不到嵌张 vs 边张），
  改成「还并列就比留下的搭子质量，拆掉最差的愚形（边张 < 嵌张 < 对子搭 < 两面）」；
  `meta.ts` 第五步去掉「搭子过剩时」这个错误前提，并举 13万 vs 12条 的同枚数例子。
- 测试：`discard_question_is_valid_and_grading_works` 现在优先挑打平的候选判分，断言
  ① 不再出现「但有效牌只有」，② 必须点出次级判据，③ 样本里至少出现一次常规题打平（`tie_count > 0`）。

---

### 3.5 复合形策略图鉴改为按「起手出现概率」排序

系统教学 · 切牌决策章节的图鉴原来按家族生成顺序排，碰巧大体从常见到罕见，但尾部是错的：
五连形（1.93%）排在刻子挂邻张（0.52%）之后，面子+挂张（0.83%）落在最后。
现在改成**出现概率从高到低**，且概率是实测出来的，不是拍脑袋。

- 实测入口：`calibration.rs` 新增 `shape` 模式
  （`cargo run --release -p mahjong-core --example calibration -- 2000000 shape`），
  多线程扫随机起手 13 张，按「重复结构」统计某个形状在某一门里出现的比例。
- **关键结论**：出现概率只取决于「要几种点数、各要几张」，与具体点位无关
  （`134` 与 `679` 同概率、`223` 与 `556` 同概率）——200 万手实测里同结构各点位极差 ≤0.1pt。
  所以一张 8 行的结构表就够，不用给每个点位写数，也不会出现「中间点位比边张点位常见」这种伪规律。
- `shape.rs`：`SHAPE_OCCURRENCE` 结构表 + `ShapeGuide.occurrence_pct: Option<f64>`
  + `pub fn shape_profile / occurrence_pct`；`catalog()` 末尾**稳定**降序排，
  所以同概率的家族内部仍保持生成顺序、聚在一起。表里没有的结构给 `None`（前端不显示数字，不猜）。
- 实测表（单形均值，%）：`1+1+1` **16.76**（134/124/135 三张散形）｜`2+1` **7.53**（112/223）｜
  `1+1+1+1` **5.95**（四连形）｜`2+1+1` **2.60**（中膨形、对子+搭子）｜`1+1+1+1+1` **1.93**（五连形）｜
  `2+2` **1.13**（双对子）｜`2+1+1+1` **0.83**（面子+对子/搭子）｜`3+1` **0.52**（刻子挂邻张）。
  → 图鉴顺序：跳张两面形 / 镜像两面形 / 双嵌形（16.76）→ 对子挂邻张 → 四连形 → 中膨形 / 对子+搭子
  → 五连形 → 双对子 → 面子+挂张 → 刻子挂邻张（0.52）。
- 透传链路：`src-tauri/src/learn.rs` `ShapeGuideView.occurrence_pct` → `src/api/learn.ts` `occurrencePct`
  → `views/LearnView.vue` `shapeGroups`（组内降序、组间按组内最高概率降序，无数据的组垫底）
  → `learn/LearnDecisionChapter.vue`（组标题一个「起手出现约 X%」徽标，每张卡片跟在说明后面一个百分比；
  组内概率不一致时自动退化为区间写法）。样式加在 `styles/learn/view-3.css` 的 `.shape-occ`。
- 测试：`shape.rs` 新增 3 个 —— `shape_profile` 只看重复结构、
  `occurrence_pct` 点位无关 + 未知结构返回 `None`、`catalog` 全程降序且头尾家族正确。
  共 **155 passed**（+3）。`calibration.rs` 的局部 `shape_profile` 改为直接调 `shape::shape_profile`，
  免得实测口径和查表口径各写一遍慢慢漂移。

---

### 3.6 复合形图鉴补「进张强弱」注释（谁进张多、谁真的更容易胡）

§3.5 只管了「哪个形状常见」，这轮回答「哪个形状更值钱」。两处数字，口径不同，别混：

**① 局部有效进张（精确枚举，不是抽样）**
`shape::shape_uke` 把 1..9 每张都试一遍，只有让 `plan_blocks` 的**块数或保留块质量真的变好**才算，
用的就是教学文案那把尺（面子 6 / 两面 4 / 对子搭 3 / 嵌张 2 / 边张 1）。
比 note 里的「理论剩 X 张」严：账面等着的牌，摸进来只是多一个死搭子的不计。

| 张数 | 家族均值（枚） | 极值点位 |
|---|---|---|
| 3 | 双嵌形 **28.2** > 跳张两面 = 镜像两面 **25.0** > 对子挂邻张 **18.0** | `357` **33** 枚最多；`134` 21 枚 |
| 4 | 四连形 **24.0** > 对子+搭子 **16.3** > 中膨形 **14.9** > 刻子挂邻张 **14.0** > 双对子 **12.3** | `3456` 28 枚（28 枚全是一步成面子）vs `1234` 20 枚（一步成面子 **0**）；`8899` 双对子 8 枚最少 |
| 5 | 五连形 **17.8** ≈ 面子+对子/搭子形 **17.7** | `23456` 23 枚 vs `12345` 10 枚 |

→ 点位差得比家族名差得还多，教学上「同形状不同点位」必须分开说（`shape.rs` 的
`shape_uke_counts_only_draws_that_really_upgrade_the_group` 把这些数写死成断言）。

**② 整手受入 / 向听（同种子配对实测，`calibration uke`，40 万组）**
形状固定在万门，其余 13−n 张从**另外两门**抽（同一种子两边共用同一批填充牌），
对照组换成「同样张数的随机万门牌 + 同一批填充」——差值才是这个摆法本身的贡献。
对照基线：随机万门 3/4/5 张 → 受入 **42.64 / 44.03 / 42.43** 枚，向听 **2.688 / 2.760 / 2.717**。

| 张数 | 家族 | Δ受入（枚） | Δ向听（步） |
|---|---|---|---|
| 3 | 双嵌形 | +2.51 | **+0.017**（不降） |
| 3 | 跳张/镜像两面 | +0.98 | +0.017 |
| 3 | 对子挂邻张 | −0.42 | −0.093 |
| 4 | 四连形 | **+4.24** | **−0.524** |
| 4 | 刻子挂邻张 | −0.38 | −0.524 |
| 4 | 中膨形 | −1.84 | −0.524 |
| 4 | 对子+搭子形 | −4.41 | −0.465 |
| 4 | 双对子 | −16.66 | −0.325 |
| 5 | 五连形 | −6.37 | −0.663 |
| 5 | 面子+对子/搭子形 | −12.15 | **−0.768** |

样本量自检：4 万组 vs 40 万组的家族汇总差 ≤0.25 枚（图鉴文案取 40 万组），
所以这些数够写进 UI，但别当成精确到小数点后两位的真值。

**结论（写进图鉴 block-note 的就是这三条）**：
- **四连形是唯一「既涨受入又降向听」的家族**；`3456` 这种中张四连 +6.47 枚、−0.52 步，是图鉴里最值钱的形状。
- **3 张的复合形不降向听**（+0.017 步，和随机 3 张持平）——它本来就只占一块，价值全在后续升级空间；
  别跟学员说 134 比三张散牌「更快」。
- **含成品面子的形状向听降得最多，但整手受入反而更低**（面子+挂张 30.3 枚 / 五连形 36.1 枚 vs 对照 42.4 枚；
  单点最狠的是 `11234`：向听 −0.873 步、受入 −14.73 枚）：
  「面子+搭子」4 块预算用满后，多出来的进张换不来向听。这与 §3.3 富余块、§3.4 打平判据是同一件事——
  **先数块数，再比进张**。
- 自检：局部枚数排序 vs 整手 Δ受入 排序 **Spearman ρ = +0.625**（同向；第一版我把排名方向写反得到 −0.614，别重犯）。

**落点**：`shape.rs` `ShapeUke`/`shape_uke` + `ShapeGuide.uke` →
`src-tauri/src/learn.rs`（`ukeKinds/ukeTiles/ukeMeldTiles`）→ `src/api/learn.ts`（新增 `ShapeGroupView`，
带 `ukeAvg/size/rankInSize/sizeCount`）→ `views/LearnView.vue`（组内按概率降序、同概率按进张降序；
同张数内算名次）→ `learn/LearnDecisionChapter.vue`（组标题「进张均 N 枚 · 4 张家族里第 1」，
卡片「进张 28 枚（8 种）· 一步成面子 28 枚」）。
测试 +2（`shape_uke_…`、`catalog_marks_the_strongest_shape_per_family`），共 **157 passed**。

---

### 3.7 图鉴折叠同档点位 + 加「推荐标识 / 留牌优先级」（用户追问）

用户问：`3455` 和 `2344`、`112` 和 `223` 这种要不要区分？概率要不要区分？谁是推荐留的？

**答**：**概率不区分点位，进张必须区分点位；进张完全相同的点位折叠成一条代表。**

- 概率：`223` 与 `112` 同结构 `[2,1]`，实测同概率 7.53%（§3.5 已证同结构极差 ≤0.1pt）→ 按结构给一个数就够。
- 进张：`223` 是 17 枚 / 4 枚一步成面子，`112` 是 13 枚 / 2 枚 → **差 4 枚，必须分列**。
- 而 `2344 / 3345 / 3455 / 4456 / 4566 / 5567 / 5677 / 6678` 八个点位的（家族、块贡献、种/枚/一步成面子）
  三个数**完全相同**（6 种 / 20 枚 / 20 枚），只是整组平移 → 折叠成一条代表，其余写进 `also`。

**实现**（`shape.rs`）

- 折叠键 `same_class()` = `family + units + ShapeUke` 全等；**不含 occurrence_pct**
  （同结构本来就同概率，把概率放进键里等于没放；把进张放进去才正好是要区分的东西）。
- 代表项取**最靠中张**的点位（`centrality_sum` 最大，同分保持生成顺序），其余进 `also`（万子数字串），
  `variant_count` 记档内点位数。
- `catalog_all()` = 折叠前逐点位（覆盖性测试用它），`catalog()` = 折叠后图鉴，顺序：
  **出现概率降序 → 留牌优先级升序 → 进张枚数降序**。
- 实测折叠规模：**126 个点位 → 45 条代表项**（`variant_count` 求和 = 126，测试卡住不许丢内容）。

**推荐标识 `ShapeRole`（4 档，判据只用精确枚举量）**

| 角色 | 判据 | 含义 | 图鉴条数 |
|---|---|---|---|
| 定海形 | `units ≥ 3` | 已含成品面子还多带一块，拆掉直接向听倒退 | 10 |
| 主力形 | `units ≥ 2` 且进张 ≥ 16 枚 | 两块兼宽进张，主要弹性来源 | 9 |
| 潜力形 | `units ≤ 1` 且进张 ≥ 20 枚 | 只占一块但很宽，块数没满时才留 | 12 |
| 替补形 | 其余 | 边张点位、双对子、`1112` 一类，搭子过剩先拆它 | 14 |

阈值不是我拍的，是 §3.6 的实测档位断点：3 张形状的进张只有 13/17/21/25/29/33 六档（20 切在中张与边张之间），
4~5 张能拆两块的有 8/10/12/15/16/20/24/28 八档（16 切在「有重叠等张」的那一档）。
成员清单（`calibration uke` 的 ①b 段会打印）：主力形 = `3456(28) 2345(24) 1234(20) 3455(20) 4556(16) 2234(16) 6689(16) 3355(16) 4555(16)`。

**取舍顺序（写进 block-note）**：先数块数满没满 → 再比块贡献 `units` → 同贡献比进张枚数 → 再同进张比点位中张。
前半句来自 §3.3/§3.4/§3.6 的同一条实测结论：块数预算（面子+搭子 4 块）用满后，多出来的进张不再降向听。

**前端**：`learn.rs` 透传 `units/role/priority/roleHint/variantCount/also`；`learn.ts` 的 `ShapeGuideView` 同步，
`ShapeGroupView` 加 `priority/role/variants`；`LearnView.vue` 组内排序改为「概率 → 优先级 → 进张」；
`LearnDecisionChapter.vue` 加排序开关（按出现概率 / 按留牌优先级）、组标题角色徽标与「N 档 / M 个点位」、
卡片角色徽标 + `块贡献` + `同档点位 …` 一行。配色复用全局 `.tag--gold/green/pass`，新增中性 `.tag--flex`。
测试 +2（`catalog_folds_equivalent_positions_but_keeps_different_ones`、
`shape_roles_split_by_block_value_then_uke`），共 **159 passed**。

---

### 3.8 把「实战含义」写进教学：角色速查 + 优先级规则的第二段文案

用户问：§3.6/§3.7 这些结论通用吗、还有哪些同类结论、有没有内化进教学流程。
结论要能被学员用起来，光有数字不够——所以这轮补的是**教学文案**，不改算法。

- `shape.rs` 新增 `RoleGuide` / `role_guides()`：四个角色各给 6 段
  （引擎判据 `measure` / 实战含义 `meaning` / 怎么动它 `when_to_break` /
  常见错 `pitfall` / 做题口令 `cue` / 代表牌型 `anchors`）。
  口诀分别是「先占住，别拆」「保整体，切两端」「没满才留，满了先拆」「过剩时先拆它」。
  `anchors` 会被测试逐条重跑 `analyze_shape` 校验角色归属，文案不许和分档漂移。
- `learn.rs` `PriorityRule` 加 `play_meaning`（8 条全写）：与 `reason`（为什么排这个名次）分开，
  写「这型牌在桌上值什么 + 例外」（例：边张孤张的例外是 7 对以上 / 已现 3 张当安全牌 / 保持张数节奏）。
- `build_basics()` 的 `five_blocks` 与 `good_shape` 各补 2~3 条论据型要点：
  块数上限 4 → 富余块不进向听、取舍顺序四步、**进张多 ≠ 更快**（`11234` 向听 −0.87 步但进张 −14.7 枚）。
- 透传：`src-tauri/src/learn.rs`（`PriorityRuleView.play_meaning`、新增 `RoleGuideView` + `CurriculumView.role_guides`）
  → `src/api/learn.ts` → `views/LearnView.vue` → `components/learn/LearnDecisionChapter.vue`：
  - 优先级卡片在 `reason` 下多一段 `.play-meaning`；
  - 图鉴前新增「复合形四角色：图鉴上每个徽标的实战含义」区块（徽标 + #名次 + 口令 + 判据 +
    实战含义 / 怎么动它 / 常见错 + 代表牌型牌列）。
- 测试 +1（`role_guides_match_the_engine_role_and_cover_all_roles`，校验 4 角色齐全、anchors 归属、
  每个角色在图鉴里确有代表项）+ `priority_rules_and_shape_case_are_consistent` 加断言要求 `play_meaning` 非空。
  共 **160 passed**，`cargo check -p mahjong-app` 与 `pnpm build` 通过。

**关于「通用吗」的边界（写在这里免得以后当教条）**

- 「先数块数、再比进张」是**标准型 4 块预算的推论**（向听 = 8 − 2×面子 − 搭子 − 将，且面子+搭子 ≤ 4），
  这条硬约束不随局面变；但 Δ 受入 / Δ 向听的**具体数值**是在「形状固定 + 其余牌从另外两门随机」的
  孤立口径下测的，整手同花色多形状互相重叠时会变。
- 成立前提三条：① 标准型（七对 / 大对子路线下双对子等角色要反过来）；② 目标是摸打效率
  （未计入放铳风险与番数收益——进张多但危险的牌要另外打折）；③ 越接近听牌，「进张」语义变成「和牌张」，
  此时进张数直接就是自摸概率，权重更高。
- 同类已落地结论（都带实测出处）：富余块不进公式（§3.3 / §2.x 之 152 测试）、
  弃牌打平按「块质量 → 富余块 → 重叠等张」定次级判据（§3.4）、
  进张多 ≠ 更快（§3.6，已进练习反馈 §3.9）、`waits.remaining` 含对手暗手 → 自摸真值 52.75% 对 52.95%，系数 0.58（§4 theory，已进听牌章节 §3.9）、
  bot 层面 `defense_scale = 0`（防守过度 −0.989/pair，教学里落成「按威胁定价」而非无条件保守）、
  现物非绝对安全（`learn.rs` 已改）。

---

### 3.9 把最后两条没内化的结论落进教学：听牌三口径 + 练习反馈角色徽标

用户要求：之前自查出「尚未内化」的两件事都要彻底教给学员——
① 听牌阶段「进张 = 和牌张、账面枚数 ×0.58 才是墙内真值」只在 HANDOFF 与校准数据里，听牌章节文案没引用；
② 「进张多 ≠ 更快」只在决策章节出现，练习反馈里没有提示。本轮不新造数字，全部复用 `calibration theory` 的实测。

**① 听牌章节：账面 4 张 ≠ 墙里 4 张（`LearnTenpaiChapter`）**

数据来源：`cargo run --release -q -p mahjong-core --example calibration -- 12000 theory`
（12000 手随机发牌恰好听牌；牌墙 55 张、看不见 95 张、本家可摸 14 次）：

| 口径 | 自摸率 | 实测 − 理论 |
| --- | --- | --- |
| 实测 | **52.98%** | — |
| A 天真（账面枚数全当在墙里） | 73.96% | −20.98pt（高估） |
| B 期望（账面 ×0.58） | 53.92% | −0.94pt |
| C 墙内真值（本局牌墙实际枚数） | 52.87% | +0.12pt |

- 平均等张：账面 **4.95** 张 → 墙内 **2.86** 张（系数 **0.58** = 55/95）。
- 分档（账面等张 → 天真 / 真值 / 实测）：1 张 25.5/17.0/16.7；2 张 44.8/27.1/31.9；
  3 张 59.4/38.1/37.2；4 张 70.3/47.6/48.2；5 张 78.5/55.2/58.5；6 张 84.5/61.6/59.6；7 张 88.9/68.7/67.6；
  8 张 92.2/73.7/74.7；9 张 94.5/77.1/72.6；10 张 96.2/81.9/81.8；11 张 97.4/84.6/82.6。
  （`t < 30` 的档被校准脚本滤掉，11 档合计 11979 手 ≤ 12000。）
- 引擎落点：`learn.rs` 新增 `WaitTruth` / `WaitTruthBucket`，挂成 `TenpaiStrategyStats.wait_truth`
  （`build_wait_truth()`），`conclusions` +2 条（现 9 条：「下叫后的每一张有效进张都是和牌张…×0.58」
  「按账面枚数直接算会高估近 21 个百分点…」）；规划中玩法占位包给全 0 空表。
- 透传与展示：`src-tauri/src/learn.rs` 新增 `WaitTruthView` / `WaitTruthBucketView` → `src/api/learn.ts`
  `WaitTruthView` → `LearnTenpaiChapter.vue`：
  - 听口列表上方 block-note 补「这里是账面枚数（4 − 自己已有），墙内真值平均只有账面 ×0.58」；
  - 新增**可见**（不折叠）的「账面 4 张 ≠ 墙里 4 张：下叫后的进张就是和牌张」区块：
    四张口径卡（天真 / ×0.58 / 墙内真值 / 实测 + 平均 4.95→2.86 张）→ 11 档分档表（含「天真高估」列）
    → 读法（拿「等 4 张」和「等 8 张」举例，数值取自 `waitTruth.buckets` 不写死）→ 口径说明与「记住三句话」。
- 测试：`tenpai_strategy_stats_are_internally_consistent` 增加断言——系数 = 墙内/账面、天真高估 >20pt、
  期望偏差 <1.5pt、真值偏差 <0.5pt、分档样本守恒、每档天真 > 真值且真值贴近实测（<5pt）、结论覆盖 `×0.58`。

**② 练习反馈：「进张多 ≠ 更快」+ 角色徽标（`drill` / `DrillFeedbackPanel`）**

- `drill/common.rs::compound_shape_notes`：每条提示改为 `【角色｜口诀】{原 note}{附带场景句}`：
  - 前置 `【定海形｜已含成品面子，别拆】`…（直接取 `ShapeGuide.role` 的 `name()/hint()`，与图鉴同源）；
  - 手牌块数已满（`plan_blocks(&counts, 0).surplus > 0`）时：潜力形追加「手牌块数已满 4 块：这一档的进张再多也不降向听——进张多 ≠ 更快，先拆它」；
    替补形追加「手牌搭子过剩：进张多 ≠ 更快，先数块数再比进张，从它拆起」；
  - 块数没满的潜力形追加「手牌块数没满：留着它开新块，宽进张能直接涨一块」；
  - 弃牌题与向听题（`DrillFeedbackPanel` / `DrillShantenBreakdown`）共用这条函数，两处自动带上角色与结论。
- `DrillFeedbackPanel.vue`：弃牌题「怎么选」两版都点出「块数满 4 块后，多出来的进张不再降向听——进张多 ≠ 更快，先数块数再比进张」；
  复合形区标题改「【角色｜口诀】+ 拆法：先看块数满没满，再比进张」；听口题答案后补一句
  「账面枚数 ×0.58 才是墙内真值（详见系统教学 → 听牌）」。
- 测试：新增 `compound_shape_notes_carry_role_and_block_full_lesson`（6 块题面里 357 必须带「块数已满 / 进张多 ≠ 更快」、
  双对子替补形带「从它拆起」；3 面子 + 245 未满时只提示「块数没满」）。既有 3 条 note 测试用 `contains` 不受前缀影响。
- 移动端自适应（`view-3.css` 的 `max-width: 720px`）：角色卡头可换行、图鉴分组头的徽标换行且「N 档 / M 个点位」独占一行、
  排序按钮加大触控面积并允许换行、图鉴卡片改为牌列在上 / 说明整行在下（`.shape-body` 满宽）、听牌三口径的口径卡收紧字号内边距、
  学习页数据表统一下调内边距与字号（长表继续靠 `.table-wrap` 横向滑动）；新增区块加 `.wait-truth` 类便于定点调整。
- 验证：`cargo test --release -p mahjong-core --lib` → **161 passed**；`cargo check -p mahjong-app` 通过；`pnpm build`（vue-tsc + vite）通过。

---

## 4. 实测基线速查（写门槛就抄这些数，别再凭印象）

### 结构基线（`calibration struct`，12000 局；默认 `expert` = defense_scale 0）

- 专家四家各自和牌率 **24.6 / 24.6 / 23.7 / 23.9%**（旧防守口径 `expert_def1`：24.3/24.0/23.8/24.2）｜零和四人理论 25.0%｜天凤凤皇卓参照每人每局 21.1%
- 有和牌局率 **96.74%**、荒庄 **3.26%**（旧口径 3.59%；参照：凤皇卓流局 16.2%）
- 座位偏置 **0.88pt**（阈值 1.5pt；旧口径 0.51pt，这是最接近阈值的一档，**要盯**）
- 和牌里自摸 **59.2%** / 点胡 40.8%；和牌平均 **5.04 番**；杠 **0.62 次/局**；报听 **0.03 次/局**
- 本家放铳 **1.15%／手**（105239 手）；本家平均 **9.1 手**后终局
- 决策时点阶段占比：**开局 58% / 中盘 34% / 末盘 8%**（与 `phase.rs` 的 55/37/19 三条盘线一致）
- 速度型阵容：荒庄 **7.72%**、自摸 **71.7%**、平均 **3.12 番**、放铳 **0.72%／手**
- 实力换算：**1 个水准档 ≈ 2.6 分／局**（`expert` vs `speed` 30000 对：+5.264/pair，t=33.02）
- 单局净分标准差约 20 分（由配对差 SD 27.6 折算）→ 50 局时场均净分标准误约 ±3 分／局，与巅峰门槛 3 分／局同量级（RankView 已如实写明）

### 洗牌与计数正确性（`theory`）

- 实测听牌后自摸率 **52.95%** vs **牌墙内真值口径 52.75%**（偏差 **+0.19pt**）；vs 天真账面口径 73.83%（−20.88pt）
  （12000 手复跑：实测 52.98% / 真值 52.87% / 天真 73.96%，§3.9 的 UI 文案用这一版，差异是抽样噪声）
- 账面平均 4.93 张 → 墙内实际 2.85 张，**系数 0.58**（复跑 4.95 → 2.86）
- **教训**：`waits.remaining` 是「4 − 自己手里已有」，含对手暗手；拿它当牌墙可摸张数去对理论值会假性发现「算法偏低 20 点」。三口径（天真/期望/真值）必须同时报。

### 教练模型可靠性（`coach`，53315 决策点）

- 总体偏差 **−0.6pt**；已听牌 MAE **1.6pt**；未听牌 MAE 2.2pt
- 最低档预测 5–9%、实际 0%（**−7.5pt，偏乐观**）——出题粗筛与教练文案别把低档当「有点希望」

### 危险度模型（`danger`，8000 局 / 70407 手，本轮新跑）

- 总体放铳 **1.10%／手**
- 分箱：10–19 → 0.03%（n=17916）｜20–29 → 0.14%｜30–39 → 0.84%｜40–49 → 1.69%｜50–59 → 3.60%｜60–69 → 4.79%｜70–79 → 4.83%｜80–89 → 6.85%｜90–99 → 6.67%（n=150，事件薄）｜100+ → 5.56%（n=54，事件薄）
- 有效档**单调**，最高/最低 **204.5×**
- 现物按家数：0 家 **1.34%** / 1 家 **0.81%** / 2 家 **0.44%** / 3 家 **0.00%**
- 赢家口径现物折扣 ≈ **0.28**，但只有 **40 例** → 区间极宽，模型取 0.45 是保守折中，**不要**回灌成 0.28

### 民间口诀核验（`mnemonic_stats`，10 万手 / 99998 手有效）

- 先打孤张：随机 14 张里 **74.6%** 的手牌最优弃牌集合含孤张；按牌次算孤张占 **51.3%**、搭子 42.6%、对子 5.8%、刻子 0.2%。
- 拆搭不拆刻：刻子与搭子都能拆的 **16582** 手里，**92.9%** 拆搭子更优、5.2% 拆刻子更优、1.9% 平；均值 拆搭 向听 2.02 / 进张 36.35，拆刻 向听 2.59 / 进张 40.10（拆刻进张多但慢半手）。
- 生张 vs 熟张（此处「熟」= 牌桌已出现过的同张，不是对家现物；`ShantenBot` 自对弈、不防守）：**同阶段同牌类内生张一律更高** —— 后期中张 2.44% vs 1.46%、后期幺九 1.91% vs 0.79%、中期中张 0.45% vs 0.26%。
  **别引用跨阶段合并值**（0.94× 看似熟张更危险）：熟张集中在后期被打出，是阶段混杂的辛普森悖论。
- 搭子满额（引擎核）：两面 23 听 8 张；嵌张 13、边张 12 各听 4 张。

### 副露 → 听牌真值（`ting`，上轮 15000 局）

- 0 组副露 + 牌河 12–17 张：实测已听 **72.9%**（旧估计 46 → 低估 26.9pt）→ 才有的 `TING_BASE/TING_STEP` 重定，重定后残留最大偏差 ±8.6pt

---

## 5. 待办（按优先级）

| # | 事项 | 说明 |
| --- | --- | --- |
| 已完成（2027-01-02） | P0 防守最优档扫描 + 默认关闭防守权重 | §3，`ExpertBot::default().defense_scale = 0.0` |
| 已完成（2027-01-02） | P0 段位门槛重定 + 放铳率降级为参考 | §3.2 |
| 已完成（2027-01-02） | P1 RankView 接 v2 / 过时文案 / `1.55%` 等陈旧数字 / `meta.ts` 常数 / `learn.rs` 与 `phase.rs` 文案 | §3.2（原 §5.1 清单已全部清理） |
| 已完成（2027-01-02） | P1 三玩法分标准 | 新建 `src/composables/variantStandards.ts`（`gate.source ∈ measured｜public｜unset`）：捉鸡各级从 `RANKS` 反推为 `measured`；川麻/国标 7 级全部 `unset` + 指标口径对照 / 为什么测不出 / 缺什么模块 / 公开参照；在 RankView 底部渲染对照矩阵与两张详情卡。不写任何编造阈值 |
| 已完成（2027-01-02） | P2 删临时探针 | 已删 `crates/mahjong-core/examples/strength_probe.rs` |
| 已完成（2027-01-02） | 提交推送 | 已提交并推送到 origin/main（45 files），工作区干净 |

> 另：`crates/mahjong-core/src/advisor.rs:1151` 的「200 局随机发牌」是**测试注释**，与基线统计无关，别误改。

### 推送超时的原因（2027-01-02 排查，别再当成仓库问题）

`git push` 报 `Failed to connect to github.com port 443` / `Recv failure: Operation timed out` /
`Error in the HTTP2 framing layer`，是**同一个原因的三种表现**：终端里的 git/curl 没走代理。

- macOS 系统代理是开的（`127.0.0.1:7897`），但 shell 没有 `http_proxy` / `HTTPS_PROXY`，git 也没配 proxy → 直连。
- 直连时 `github.com` 解析到的地址不可用：`~/.gitconfig` 原先有
  `http.curloptResolve = github.com:443:20.205.243.166` 把域名钉死在一个连不通的 IP 上
  （**2027-01-02 已删除**，备份在 `~/.gitconfig.bak-20270102`）。删掉后 DNS 给的是 `20.6.7.17`，
  TCP 能连上但 HTTPS 请求仍被拖死 —— 说明钉 IP 只是让故障更稳定，根因是这条直连路径本身不通。
- 对照：`baidu` 200、`api.github.com` 200（另一个 IP）——不是全网不通，只有 github.com 这条直连路径不通。
- 走代理立刻通：`curl -x http://127.0.0.1:7897 https://github.com` → 200。
- 临时推送（不改任何配置）：
  `git -c http.proxy=http://127.0.0.1:7897 -c https.proxy=http://127.0.0.1:7897 push`
- 长期方案（尚未落地，需要时再做）：给 shell 设 `HTTPS_PROXY=http://127.0.0.1:7897`，或
  `git config --global http.https://github.com.proxy http://127.0.0.1:7897`。
- 会话早期有一次推送成功，是因为当时 DNS 恰好给了可用地址 —— 所以表现为时好时坏。

---

## 6. 三玩法分标准的硬事实（已调研，带证据）

`crates/mahjong-core/src/variant.rs` 有三个 profile，但只有一个能跑：

| 玩法 | `ruleset_id` | `status` | 可玩度 | 决定性证据 |
| --- | --- | --- | --- | --- |
| 贵州捉鸡 | `Some("zhuaji_guiyang")` | Implemented | **可玩** | `variant.rs:132-133` + `data/rules/zhuaji_guiyang.toml` |
| 四川麻将（血战） | **`None`** | Planned | **只有文案** | `variant.rs:170-171`；`variant.rs:303` 测试**主动断言** `ruleset_id.is_none()` |
| 国标 MCR | **`None`** | Planned | **只有文案** | `variant.rs:206-207`；`learn.rs:1790` 断言 `sample_hands == 0` |

要点（新会话别再重新发现一遍）：

- `WinMode::BloodBattle` / `MissingSuitMode::DeclareAtStart` / `multi_win_policy` / `allow_chi` 在 `rules/config.rs:15-17,35-45` **声明了但零消费者**——没有任何 `match rules.win_mode`。写个 `win_mode="blood_battle"` 的 toml，引擎行为不变。
- `state.rs:173-181` 的 `Phase` 只有 `Discard / Claim / Settled`，`settle_win` 直接把相位打成 `Settled`（`settle.rs:237-238`）→ **一家和牌即终局**，血战要多赢家得改状态机（`PlayerState` 无 `is_winner`、`Settlement.winner` 是单数）。
- 牌墙恒为 108 张：`wall.rs:16-25` 的 `build_wall()` 走 `0..SUITED_KINDS`（27），`wall.rs:109` 测试**禁止字牌出现**；`TileCounts` 是 `[u8; 34]`（`tile.rs:125`）→ 国标 8 张花牌（`Tile(34..41)`）会**越界 panic**。
- **好消息**：字牌桶的向听已经实现（`shanten.rs:62-70` `honors_mask`、`244-249`），国标的 4+1 含字向听不用重写；`fan.rs:362-514` 的 `resolve_main_fans`（回溯求最大权独立集）就是为国标「不计原则」预留的，可直接复用。
- `fan.rs:252-313` 的 15 个主番是**字符串 match 写死**，`rules/mod.rs:4` 那句「接入新规则只新增预设与检测器，不改共享算法」只对「改番值」成立。
- `start_hand` 收到未知 ruleset id 会**静默回落 default**（`state.rs:333-337`）→ 现在给 calibration 传 `"sichuan"` 会跑出**标着川麻实为捉鸡的假基线**。要接新玩法，**第一件事是把这个静默回落改成显式报错**。
- 指标口径不可互比（血战最多 3 家和牌 → 「和牌率」定义就不同；国标 8 番硬门槛 + 144 张 + 流局口径不同；日麻有振听、有字牌、17 巡）。天凤实测 表筋 4.3–4.8% vs 无筋 11.9–12.2%（折扣 0.38）**不能直接套**到捉鸡，因为捉鸡无振听。

---

## 7. 前端 / CSS 的既有坑（都会咬人）

- 样式分两类：`src/styles/global.css`（`main.ts` import）、`src/styles/play/*.css` 与 `src/styles/learn/view-*.css`（view 里 `import '../styles/...'`）都是**非 scoped 全局 CSS**，里面写 `:deep()` 是死代码；只有 `src/styles/{drill,replay,analyze}/*.css` 是 `<style scoped src>`。
- `src/components/drill/DrillProblemCard.vue` **没有 style 块** → 父组件的 scoped 样式命不中它内部元素，它的样式必须放 `src/styles/global.css`（`.defense*` 已在那儿）。
- `src/views/DrillView.vue` 用的是 `<style scoped src="../styles/drill/view.css">` → 改 DrillView 自己模板的样式就加到这个文件末尾（`.level-bar` 已在）。
- 练习页键盘选牌是 **← / →**，不是上下。
- `DefenseFeedbackView` 没有 `chosen` 字段，「你选的那张」靠前端 `lastAnswer` 传进去。
- 上一轮修过的真 bug：窄视口横屏 `.center-hud` 缺 `bottom:auto` 会被拉成竖带（`src/styles/play/responsive.css`）。

---

## 8. 代码风格 / 工作方式（延续既有约定）

- 阈值、系数、教学文案里的**任何数字都要有来源**：要么指向 `examples/*.rs` 的某段测量，要么给公开链接。没测过就明写「未实测」，不要造一个看起来合理的数。上一轮就是因为把账面枚数当牌墙枚数，差点得出「算法偏低 20 点」的错误结论。
- 判据/门槛类改动，优先做成**可复现的脚本**而不是手改常量；模型常量一定 `pub` 出来让脚本引用（见 §2.3）。
- 出题类改动必须保持「**同 seed 同强度必然同一题**」，强度只筛形状、不改判分口径。
- 教学文案与筛选条件放同一文件（`profile_of` 与 `generate_*_at` 紧邻），改一边必须改另一边——`strength_profiles_are_distinct_and_match_gates` 会挡一部分，但挡不住全部。
- 贵价测试（defense / read 单题要跑整局自对弈 + 蒙特卡洛采样）样本压到 6～18 个 seed 并在注释里写明原因，不要为了覆盖率拉高。

---

## 9. 公开参照的来源（写进 UI 的每个外部数字都要留链接）

| 用途 | 数值 | 来源 |
| --- | --- | --- |
| 保级 / 掉段保护规则 | 「新锐段位不掉星，高手以下不掉段；达到保护段位以上，该赛季不会再跌落到保护段位以下」 | 腾讯《欢乐麻将》官方奖励说明 https://huanle.qq.com/cp/a20171218imgtest/index_mj.html |
| 段位 × 星级结构 | 新锐 / 高手 / 精英 / 大师 / 行家 / 王者 / 雀神，每段内多颗星（如「新锐 1 星」） | 同上 + 第三方整理 https://www.mydown.com/jc/340/725852340.shtml |
| 血战到底的「和牌率」口径不可比 | 血战是**三家胡牌或摸完牌才结束**，核心为打缺门 / 刮风下雨 / 查花猪 / 查大叫 | https://www.mydown.com/game/470/564276470.shtml |
| 段位分位锚点 | 雀魂 雀豪及以上 24.99%、魂天 0.23% | 上一轮调研（官方/公开统计页快照，需重新核对时效） |
| 段位分位锚点 | 天凤 四段及以上 8.81%、七段及以上 1.31% | 上一轮调研（天凤公开用户段位分布） |
| 结构量级参照 | 凤皇卓 168,778 半荘：和了率 21.1%／局、流局 16.2%、立直率 18.4% | 上一轮调研 |
| 现物折扣外部参照 | 表筋 4.3–4.8% vs 无筋 11.9–12.2%（折扣 0.38），**日麻有振听，捉鸡无振听 → 只能当量级参照** | 上一轮调研 |

> **不要用**：`kaiyuanqipai.net` 那类「九大段位从草民到雀神、黄金需 300 场胜率 60%」的内容——与官方口径矛盾，是 AI 生成的站群文。
> 上表标「上一轮调研」的几条建议在新会话里**重新打开来源确认时效**，再写进 UI。
