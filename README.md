<p align="center">
  <img src="docs/icon.png" width="128" height="128" alt="Air icon" />
</p>

# Air

轻量、好看的英雄联盟客户端助手，参考 LeagueAkari 的产品设计与能力方向，用 **Rust + GPUI（Zed 的 GPU 渲染 UI 框架）** 从零编写。

> 软件原名 Aria，现更名为 **Air**。GitHub 仓库：<https://github.com/zhengchalei/Air> · 当前版本 v0.1.0 已接入腾讯 SGP 数据源，支持**跨区 / 峡谷之巅 / 隐藏战绩**查询，并加入全新应用图标、移除旧版“我的战绩”页的“选人助手 · 我方阵容”卡片。

当前版本（v0.1.0）以“玩家主页”为核心重新组织了界面，侧栏按任务分为 **战绩（我的战绩 / 战绩查询）/ 助手（当前对局 / 对局小窗 / 领取工具）/ 系统（设置）** 三组，新增“当前对局”详情页、贴附在英雄联盟客户端右侧的对局小窗以及“领取工具”一键领取页：

- **我的战绩（首页）**：顶部是召唤师资料卡（头像、名称 #标签、等级、最近场数与单双 / 灵活段位卡，右侧为 `↻` 图标刷新按钮）。资料卡下方把“近期表现”与“筛选对局”合并为一张通栏卡片：依次展示胜率与胜负场、最近 10 场胜负点与胜率条、平均 KDA / 场均 K/D/A / 场均补刀、常用英雄（近 N 场）；主筛选区保留胜负（全部 / 胜利 / 失败）与模式（全部模式 / 各模式及场次）两组 chips 并直接展开，不常用的英雄筛选收在右侧“扩展筛选”折叠框内（全部英雄 + 最多 12 位英雄 chips，带图标与 ×N 场次，可与胜负 / 模式组合，右上角提供“重置筛选”）。最近对局卡片列表**铺满内容区主要宽度**（不再有左侧栏）。列表**按每页 10 场分页**：筛选结果超过 10 场时，内容区最右侧出现一列**固定竖排的分页栏**，无论左侧对局列表滚动到什么位置都固定在视口右侧居中显示。分页栏自上而下为 **纯图标的上一页 `▲` / 可编辑的当前页数字（下方显示 `/ N 页` 总页数）/ 纯图标的下一页 `▼`**（不再使用文字按钮，鼠标悬浮显示提示：可用时为「上一页 / 下一页」，首页的上一页为「已是第一页」、末页的下一页为「已是最后一页」，数字框为「点击输入页码，按回车跳转」）：第一页时 `▲` 为灰色禁用按钮、最后一页时 `▼` 为灰色禁用按钮，点击可用图标切页并自动回到新页顶部；每页只渲染当前页的对局（标题副文显示“第 x/y 页”），筛选变化会回到第 1 页并折叠已展开的卡片，筛选结果 ≤10 场时整栏自动隐藏。**点击任意对局卡片不跳转页面，直接在卡片下方展开十人记分板**（再次点击“收起 ▴”折叠；顶部资料卡、合并卡片与列表保持原位，滚动查看完整十人）。**每张对局卡片还显示段位信息**：卡片中部在 KDA / 补刀行下方新增一行「对面」——列出对方 5 名玩家的段位徽章（按段位配色，如 钻石 IV / 铂金 II / 翡翠 IV），后面是「对局平均」徽章，按双方十名玩家的段位用连续梯队分数（黑铁 IV = 0 … 钻石 I = 27，大师 28 / 宗师 32 / 王者 36，并计入胜点小数）求平均后映射回段位文案（如 翡翠 IV），方便一眼判断这一局的整体水平；未定级玩家不参与平均（全员未定级显示「未定级」）。连接客户端时后台会为全部参与者并发查询并缓存段位（4 个线程分块回传，同一 PUUID 只查一次），查询期间徽章显示占位「···」；演示模式使用确定性的演示段位。每张对局卡片右侧提供一个**随状态变化的单图标回放按钮**（取代原先并排的「下载回放」「回放」两个文字按钮，位置在「胜利 / 失败」与「详情 ▾」之前）：未下载 / 状态未知时显示 `↓`，点击调用客户端回放接口下载 `.rofl` 并轮询 metadata，下载完成图标变为强调色 `▶` 并在卡片下方提示「回放已下载，点击播放图标即可回放」；就绪后再次点击 `▶` 才启动客户端回放器（若 metadata 已是可回放状态则直接回放）；下载中显示 `…`、不可用显示 `⊘`、正在打开回放时显示「正在打开回放…」；演示 / 未连接时点击给出提示，同一时间只处理一个回放操作，点击图标不会触发展开卡片。
- **内嵌十人对局详情（分标签页）**：**展开后的详情顶部提供「对局详情 / 数据对比 / 时间线」三个标签页**（默认选中「对局详情」，展示十人记分板；点击其他标签只切换详情内部视图，不会折叠卡片，也不会重新请求已加载的详情；翻页、筛选或重新展开另一场时回到默认标签），避免把记分板、图表与时间线全部纵向展开导致详情过长。**对局详情**：按蓝方 / 红方分组展示 10 名玩家——英雄、名称、**横向并排的召唤师技能**、**放大后的装备图标（6 格 + 饰品，24px）**、KDA、补刀 / 经济、伤害数值 + 占比条、多杀徽章；伤害百分比按**本队伤害合计**计算（列标题标注“伤害 · 占本队”），并用最大余数法取整使每队 5 人的百分比合计恰好为 100%；伤害条只绘制实际占比的彩色部分，不画 100% 空轨道，避免“空位过长”的观感；**海克斯大乱斗对局**还会在每位玩家行下方显示其本局获得的**海克斯（强化符文）**——图标 + 中文名，按稀有度（棱彩 / 黄金 / 白银）着色（玩家名称下方不再重复显示英雄名文字，海克斯胶囊条前也不再显示“海克斯”文字标签）；队伍标题行汇总击杀与经济、总伤害、大龙 / 小龙 / 防御塔 / 水晶 / 首杀；**每位玩家名称旁显示其段位徽章（含对手 5 人）**，详情顶部汇总行显示「对局平均」段位徽章；战绩所有者所在行高亮并标注“本场玩家”。**鼠标悬浮在装备图标、召唤师技能或海克斯胶囊上会弹出详情浮层**——装备显示中文名称、总价金币与去掉游戏标记后的完整效果说明，召唤师技能显示名称、冷却秒数与说明，海克斯显示中文名、稀有度标签（棱彩 / 黄金 / 白银）与效果说明。**数据对比**：提供蓝方 / 红方队伍数据双向对比条（击杀、经济、补刀、对英雄伤害、承受伤害、推塔、小龙、大龙、视野得分，数值较大的一侧用队伍色高亮）、伤害类型构成（物理 / 魔法 / 真实伤害的双方对比）以及按对英雄伤害从高到低排列的十人伤害堆叠条形图（物理 / 魔法 / 真实分段着色，右侧显示总伤害与队内占比，本人名称用强调色标出），伤害为 0 的对局会安全显示空条。**时间线标签页（对局时间线与打野节奏）**：点击「时间线」标签后读取客户端时间线（`/lol-match-history/v1/game-timelines/{gameId}`），汇总关键事件数量并列出按时间排序的击杀（含助攻）、野区资源（巨龙 / 先锋 / 男爵等）、推塔 / 水晶事件（双列时间线）；本局没有时间线数据时该标签显示占位提示；若时间线中存在真实的野区数据，还会显示双方打野的**野区习惯**——10 分钟野怪数、参团率、前 10 分钟「我方野区 / 反野 / 河道 / 线上」分布以及 1–10 分钟区域条（`野 / 反 / 河 / 线 / 基`）。这些打野指标由每分钟位置与野怪数推算，标注为仅供参考；大乱斗等没有野区数据的对局不显示打野栏。**点击详情里的其他玩家直接跳到“战绩查询”查看他的主页**。
- **跨区 / 峡谷之巅 / 隐藏战绩查询（SGP）**：查询页新增“查询大区”选择（当前大区 / 全部大区 / 艾欧尼亚 / 黑色玫瑰 / 联盟一区~五区 / 峡谷之巅 / 体验服）。选择跨区或全部大区时，通过本地客户端令牌直连腾讯 SGP 网关搜索并加载玩家资料、战绩与详情；当前大区玩家也优先使用 SGP 战绩接口以支持隐藏战绩，不可用时自动回退 LCU。跨区玩家段位显示“跨区 / 段位数据暂不可用”。
- **战绩查询**：支持三种方式——`名称#标签`（Riot ID 精确查询）、只输入名称（模糊查找当前大区的匹配玩家）、直接粘贴完整的 PUUID；单结果自动打开玩家主页，多结果显示候选列表（点击任意一行或“查看战绩 →”后**隐藏候选列表与最近查询**，玩家主页直接显示在搜索框下方，顶部提供“← 返回查询结果（N 位）”按钮），查询到自己时回到“我的战绩”。查询到的玩家使用与首页相同的玩家主页（资料 + 段位卡 + 近期表现 + 筛选 + 可展开对局卡片）。**多标签页**：查询到的每位玩家都会在搜索框下方保留为一个标签页（胶囊显示“名称 #标签”，右侧 ✕ 可关闭），可同时保留 / 加载多位玩家并点击标签即时切换；每个标签独立缓存玩家资料、筛选 / 分页与展开状态，切换不会重新请求；在标签视图下保留“← 返回查询结果（N 位）”按钮可随时回到候选列表；关闭当前标签会切到相邻标签，全部关闭后自动回到候选列表与最近查询。“最近查询”以标签形式保留最多 8 位玩家，点击即可再次查看（已有标签则直接切换）。离线 / 演示模式下可搜索内置演示名册。
- **当前对局（房间 / 选人 / 对局中）**：侧栏“助手 → 当前对局”集中展示当前对局上下文——**房间**阶段同样使用竖卡网格列出房间成员（行头显示「房间平均胜率 / 平均 KDA」，不足 5 人补「等待玩家…」占位卡，自定义房间超过 5 人自动按每行 5 张分行），**英雄选择**阶段列出双方阵容（敌方在选人阶段由客户端隐藏，显示 5 个「对手 N」占位卡），**对局中**阶段列出双方十人。十人信息采用**上蓝下红 2 行 × 5 列竖卡**布局（上行蓝方 · 我方，下行红方 · 敌方，每行 5 张竖卡，1320×860 下完整一屏显示）：每行顶部为**队伍汇总**（队伍平均胜率 % 与平均 KDA，按非隐藏且含近期战绩的队员聚合），每张卡片自上而下依次为「头像 + 名称 + 本局英雄小图标 / 名称 / 等级（本人高亮「我」）」→ **段位徽章**（单双 / 灵活，按段位配色，未定级显示「未定级」）→ **常用英雄图标**（近 10 场最多 6 个，仅图标）→ **可纵向滚动的近期对局列表**（最多近 10 场，默认显示约 8 行，鼠标悬停在某张卡片的列表上滚轮即可查看其余对局）：每行依次为**英雄小头像**、队列简称（海克斯 / 极地 / 单双 / 灵活…）、日期时间（`MM-DD HH:MM`，UTC+8）、胜 / 负（重开显示为灰色「重开」）与 `K/D/A`，整行按胜负使用蓝 / 红底色。按需求卡片内不显示胜率% / 平均 KDA 大字行与统计标签胶囊。**页面自适应窗口大小**：内容区不再限制 1180px 固定宽度，而是随窗口宽度铺满；对局页按窗口宽高计算 1.0–1.55 倍缩放（`live_scale`），卡片、头像、段位徽章、常用英雄图标与近期对局行（行高、字号、英雄头像）等比放大，并按窗口剩余高度动态计算列表可视高度（`list_max_h`），窗口变大时不再出现“固定小卡片挤在左上角、右侧与底部大片空白”的情况，两行十人仍尽量保持在一屏内、其余对局在卡片列表内滚动查看。**点击任意玩家仍可直接跳到“战绩查询”查看完整主页**（点击自己回到“我的战绩”）。页面以及首页 / 查询页顶部都提供刷新操作（玩家资料卡右侧为 `↻` 图标按钮，点击后约 1.2 秒内变为强调色；“当前对局”页为“刷新”文字按钮，点击后短暂显示“刷新中…”）；对局结束进入结算阶段时后台服务会立即强制重拉最近对局与段位，不需要等待定时轮询。主页“选人助手 · 我方阵容”的队友行同样可点击查看战绩，并带“对局详情 →”入口。
- **对局小窗（贴附客户端右侧）**：独立的小窗窗口紧贴在英雄联盟客户端窗口右边（右侧空间不足时自动改贴左侧），宽度 340 逻辑像素、**高度上限 720 逻辑像素**（客户端较矮时取客户端高度，内容超出时小窗内部可滚动），作为紧凑侧栏随客户端移动，不会随客户端（或大屏最大化）拉成整屏高；客户端最小化时自动隐藏；只在有真实客户端且处于房间 / 匹配 / 确认对局 / 英雄选择阶段时出现，演示数据或未连接时不显示。选人阶段显示当前英雄、备战席英雄格（**点一次即可切换**，支持重随 / 重随并取回并显示剩余重随次数）以及当前英雄已拥有的皮肤与炫彩（**直接以预览格排列，点一次立即切换**，不再需要下拉框选两次）；**选用阶段**（海克斯大乱斗 / 极地大乱斗的“选择你的英雄”）显示客户端提供的候选英雄卡，**点击一次即可选用并锁定**；在极地大乱斗 / 海克斯大乱斗的选人阶段，当前英雄、备战席卡片与候选英雄还会显示该英雄的**增益 / 减益平衡调整**（如 造成伤害 -10%、承受伤害 +10%、治疗效果 +20%、技能急速 -20，绿色为增益、红色为减益），海克斯大乱斗同时显示 **RESG 梯度与胜率**（如 T1 · 51.9%）；备战席改为两列卡片展示英雄名、梯度徽标与紧凑调整胶囊，数据来源与版本标注在脚注，离线时使用本地缓存；确认对局阶段提供接受 / 拒绝按钮与响应状态，并在确认对局与房间 / 匹配面板内置“**自动接受对局**”开关。“对局小窗”页面集中说明功能、提供启用开关与当前贴附状态。
- **领取工具（一键领取）**：侧栏“助手 → 领取工具”汇总当前账号可领取的三类奖励——**活动 / 通行证**（`/lol-event-hub/v1/events` 中 `unclaimedRewardCount > 0` 的事件及 `reward-track/items` / `bonus-items` 中未选的奖励）、**任务奖励**（`/lol-missions/v1/missions` 中 `status = SELECT_REWARDS` 的任务）与**待选奖励**（`/lol-rewards/v1/grants?status=PENDING_SELECTION` 的赠礼，如图标、皮肤、宝箱、英雄引擎等）。页面列出每项标题、可选项与“将领取：…”默认选择，提供“**一键领取全部（N 项）**”与“刷新”按钮；领取后自动刷新列表并显示“已领取 N 项奖励”或失败原因。
- **一键自定义乱斗房间**：“对局小窗”页面提供“创建自定义乱斗房间 / 进入选人阶段 / 离开房间”按钮，直接调用客户端本地接口创建腾讯版自定义「海克斯大乱斗」房间（嚎哭深渊 · 全随机，queueId 3270 / gameMode KIWI / mapId 12，房间名默认“<你的游戏名>的对局”）；创建后可一键进入自定义选人（支持单人进入，自定义对局无需匹配），用于练习或配合对局小窗验证换英雄与皮肤。
- **设置**：外观主题（三张主题卡片实时切换并持久化）、自动化与系统行为（自动接受对局、关闭窗口时驻留托盘）、关于（版本、路线图、设置文件路径）；**仅在未连接客户端或演示数据时**才额外显示“连接诊断”卡片（客户端地址、进程 PID、发现方式、运行权限、当前阶段、发现顺序说明、重新连接 / 以管理员身份重启）。
- **主题**：默认改为 **浅白** 主题（LeagueAkari 风格的浅灰底 `#f3f3f4`、白色卡片、玫红 `#e61d4f` 强调色、胜利蓝 / 失败红），另有 **星籁夜场**（暗蓝紫 + 粉青霓虹）与 **海克斯科技**（深海蓝 + 鎏金）；运行时即时切换并持久化。
- **段位展示**：读取真实客户端 `/lol-ranked/v1/current-ranked-stats`，同时展示**单双排位**与**灵活组排**：段位与胜点（带进度条）、胜 / 负场与胜率、赛季最高段位；未定级与定级中状态各有对应文案（大师及以上不显示小段位与进度条）。查询任意玩家时通过 `/lol-ranked/v1/ranked-stats/{puuid}` 读取对方段位。
- **真实 LCU 连接 + WebSocket 事件**：自动发现 `LeagueClientUx.exe`。普通用户权限即可通过原生系统接口读取 WeGame 提权启动的客户端命令行参数（`NtQueryInformationProcess`，WMI 仅作回退）；用本机 HTTPS + Basic 认证读取数据，并订阅 LCU WebSocket（`OnJsonApiEvent`）实时感知阶段变化（匹配中 / 确认对局 / 英雄选择…），WebSocket 不可用时回退轮询；客户端未启动或未登录时自动回退演示数据并提示未连接。
- **Riot Client 别名查询**：模糊查找与 Riot ID 精确查询通过 Riot Client 的本地 `/player-account/aliases/v1/lookup` 接口把玩家名解析为 PUUID，再用 LCU 的 `/lol-summoner/v2/summoners/puuid/{puuid}` 确认账号在当前大区；Riot Client 不可用时，精确查询自动回退到 LCU 自带的 `/lol-summoner/v1/alias/lookup`。
- **真实头像、英雄、装备与技能图标**：LIVE 下优先读取 LCU 本地素材（`/lol-game-data/assets/v1/...` 小写映射），演示模式使用 CommunityDragon 公共素材，统一缓存到 `%LOCALAPPDATA%\Air\cache`（`champion-{id}.png`、`profile-{id}.jpg`、`item-{id}.png`、`spell-{id}.png`），缺失时回退渐变首字母；腾讯客户端对局数据缺少英雄名时，用 LCU 本地 `champion-summary.json` 补全中文英雄名。
- **自定义无边框窗口**：自绘标题栏、拖拽区、窗口控制按钮（走系统 hit-test，支持 Win11 贴靠布局）。默认窗口 1320×860，最小 1180×700。
- **选人阶段阵容**：“我的战绩”页的“选人助手 · 我方阵容”卡片已移除；选人阶段的双方阵容与近期战绩集中在“当前对局”页展示。
- **自动接受对局**（默认关闭，持久保存）：开关状态写入 `settings.json` 的 `auto_accept`，跨重启保留；每次启动时主窗口会把已保存的设置发送给后台服务（`SetAutoAccept`），设置页与对局小窗（确认对局面板 / 房间与匹配面板）共用同一设置。开启后在“确认对局（ReadyCheck）”阶段自动调用接受接口，每次确认只执行一次。
- **系统托盘常驻**：关闭按钮默认隐藏到通知区域（设置中可关闭该行为），左键 / 双击恢复窗口，右键菜单可显示或退出。
- **管理员权限（兜底）**：启动时检测是否提权；普通权限已可连接 WeGame 客户端，仅在原生接口与 lockfile 都失败时，未连接提示中才提供“以管理员身份重启”（触发 UAC）。

> 免责声明：本项目只读取英雄联盟客户端公开的本地 LCU 与 Riot Client 接口（不读内存、不改游戏文件），属于非官方第三方工具。装备 / 召唤师技能中文说明来自客户端本地素材（离线演示使用 CommunityDragon 的 zh_cn 镜像）；海克斯说明、海克斯大乱斗英雄梯度 / 胜率 / 平衡调整来自社区数据站 RESG（cdn.resg.top），极地大乱斗平衡调整来自 Meraki Analytics 静态 CDN——这些均为公开只读 GET，结果缓存在本地，属于第三方数据、非官方公告，仅供参考，请自行判断。自动化类功能（自动接受、后续的自动选人等）可能存在封号与违反服务条款的风险，请自行评估并自行承担。

## 界面预览

> 以下截图基于内置演示数据（部分为更名前的旧品牌截图，功能与布局基本一致）。

| 浅白（默认主题）· 我的战绩 | 浅白 · 展开十人详情 |
| --- | --- |
| ![浅白 · 我的战绩](docs/screenshots/home-light.png) | ![浅白 · 展开十人详情](docs/screenshots/home-light-detail.png) |
| **战绩查询 · 玩家主页** | **战绩查询 · 多个候选结果** |
| ![战绩查询 · 玩家主页](docs/screenshots/query-player.png) | ![战绩查询 · 候选结果](docs/screenshots/query-results.png) |
| **战绩查询 · 多标签页（演示数据）** | |
| ![战绩查询 · 多标签页](docs/screenshots/query-tabs.png) | |
| **星籁夜场 · 我的战绩** | **海克斯科技 · 我的战绩** |
| ![星籁夜场](docs/screenshots/home-starlight.png) | ![海克斯科技](docs/screenshots/home-hextech.png) |
| **设置页 · 未连接时（浅白）** | **选人助手（本地模拟 LCU · 浅白）** |
| ![设置页 · 未连接时](docs/screenshots/settings-light.png) | ![选人助手](docs/screenshots/champselect-light.png) |
| **对局小窗页面（本地模拟 LCU）** | **对局小窗 · 选人阶段（本地模拟 LCU）** |
| ![对局小窗页面](docs/screenshots/mini-page.png) | ![对局小窗 · 选人阶段](docs/screenshots/mini-champ-select.png) |
| **对局小窗 · 确认对局（本地模拟 LCU）** | **对局小窗 · 选用阶段（本地模拟 LCU）** |
| ![对局小窗 · 确认对局](docs/screenshots/mini-ready-check.png) | ![对局小窗 · 选用阶段](docs/screenshots/mini-pick-stage.png) |
| **当前对局 · 房间队友（本地模拟 LCU）** | **当前对局 · 选人阶段（本地模拟 LCU）** |
| ![当前对局 · 房间队友](docs/screenshots/live-lobby.png) | ![当前对局 · 选人阶段](docs/screenshots/live-champselect.png) |
| **当前对局 · 对局中双方十人（上蓝下红 2×5 竖卡 · 本地模拟 LCU）** | **海克斯大乱斗 · 卡片内展开十人详情与海克斯（演示数据）** |
| ![当前对局 · 对局中双方十人](docs/screenshots/live-game.png) | ![海克斯大乱斗 · 卡片内展开十人详情与海克斯](docs/screenshots/home-aram-augments.png) |
| **对局详情 · 数据对比标签页（演示数据）** | **对局详情 · 时间线标签页（演示数据）** |
| ![对局详情 · 数据对比标签页](docs/screenshots/detail-comparison.png) | ![对局详情 · 时间线标签页](docs/screenshots/detail-timeline.png) |
| **战绩分页 · 第 2 页与右侧固定分页栏（演示数据）** | **分页栏 · 纯图标按钮与悬浮提示（演示数据）** |
| ![战绩分页 · 第 2 页与右侧固定分页栏](docs/screenshots/match-pagination.png) | ![分页栏 · 纯图标按钮与悬浮提示](docs/screenshots/pager-tooltip.png) |
| **领取工具 · 奖励图标与一键领取（本地模拟 LCU）** | |
| ![领取工具](docs/screenshots/claim-tools.png) | |
| **对局详情 · 装备悬浮说明（演示数据）** | **对局详情 · 召唤师技能悬浮说明（演示数据）** |
| ![装备悬浮说明](docs/screenshots/detail-tooltip-item.png) | ![召唤师技能悬浮说明](docs/screenshots/detail-tooltip-spell.png) |
| **对局详情 · 海克斯悬浮说明（演示数据）** | **对局小窗 · 海克斯大乱斗选人平衡（本地模拟 LCU）** |
| ![海克斯悬浮说明](docs/screenshots/detail-tooltip-augment.png) | ![海克斯大乱斗选人平衡](docs/screenshots/mini-balance-hex.png) |
| **对局小窗 · 选用阶段候选胜率与增益（本地模拟 LCU）** | **对局小窗 · 极地大乱斗平衡调整（本地模拟 LCU）** |
| ![选用阶段候选胜率与增益](docs/screenshots/mini-balance-pick.png) | ![极地大乱斗平衡调整](docs/screenshots/mini-balance-aram.png) |

> 以上 28 张截图均不含真实账号数据：前 16 张（三套主题首页、卡片内展开并选中「对局详情」标签的经典十人详情、玩家主页、候选结果、查询多标签页、设置页、卡片内展开的海克斯大乱斗十人详情、装备 / 召唤师技能 / 海克斯三张悬浮说明截图、数据对比标签页截图、时间线标签页截图、战绩分页第 2 页截图，以及分页栏纯图标按钮的悬浮提示截图）在演示数据（`AIR_DEMO=1`）下截取，因此会显示“未连接客户端 / 演示数据”提示与设置页连接诊断卡片（连接真实客户端时这些内容全部隐藏）；其余 12 张（选人助手、“当前对局”的房间 / 选人 / 对局中三张、领取工具、对局小窗页面、对局小窗 · 选人阶段、对局小窗 · 选用阶段、对局小窗 · 确认对局，以及海克斯大乱斗选人 / 选用阶段候选与极地大乱斗平衡三张小窗截图）来自本地模拟 LCU 服务（自签 HTTPS + WebSocket，接口路径与 JSON 结构与真实客户端一致，玩家与战绩均为模拟数据）。小窗截图是小窗窗口本身的区域（只含小窗画面；当前停靠高度上限为 720 逻辑像素，更早的 340×900 / 340×820 截图为此前版本窗口尺寸）。

## 目录结构

```
crates/
  lcu/    air-lcu   不依赖 UI：客户端发现（原生命令行 / lockfile / 环境变量）、LCU HTTPS 客户端、Riot Client 别名查询、玩家搜索、WebSocket 事件订阅、模型映射、素材缓存、装备 / 技能中文元数据目录、模式平衡数据（RESG / Meraki）、对局时间线解析与打野节奏分析、回放接口、Mock 数据、后台服务
  ui/     air-ui    设计系统：Theme / ThemeId token、卡片 / 导航 / 按钮 / 徽章 / 图标头像 / 开关 / 进度条 / 主题预览组件
  app/    air-app   GPUI 应用：无边框窗口、标题栏、侧边栏、页面（我的战绩 / 战绩查询 / 当前对局 / 对局小窗 / 领取工具 / 设置）与状态管理、输入法文本输入、原生 Win32 托盘、管理员权限工具、对局小窗（独立窗口与贴附停靠）
scripts/
  dev.ps1            带 MSVC + Windows SDK 环境运行 cargo
```

依赖方向：`air-app → air-ui / air-lcu`，`air-ui` 不含任何业务逻辑，`air-lcu` 不依赖 GPUI。

## 运行

需要：Rust（stable 1.97+，edition 2024）、VS Build Tools C++ 工作负载、Windows 10/11。

```powershell
# 编译
.\scripts\dev.ps1 build -p air-app

# 运行（默认读取/保存设置到 %APPDATA%\Air\settings.json）
.\scripts\dev.ps1 run -p air-app

# 指定主题 / 页面 / 立即搜索（也用于截图）
.\scripts\dev.ps1 run -p air-app -- --theme light --page home
.\scripts\dev.ps1 run -p air-app -- --page query --search "星籁歌姬#AIR"

# 单元测试
.\scripts\dev.ps1 test -p air-lcu -p air-ui -p air-app
```

如果本机 cargo 已能在普通终端找到 MSVC 链接器与 Windows SDK，也可以直接 `cargo run -p air-app`。

命令行参数：

| 参数 | 取值 | 说明 |
| --- | --- | --- |
| `--theme <key>` | `light` / `starlight` / `hextech` | 本次运行覆盖主题（不写入设置） |
| `--page <key>` | `home` / `query` / `live` / `mini` / `claim` / `settings` | 启动时直接打开的页面；兼容旧键名 `overview` / `matches` / `detail` → `home`，`search` → `query`，`game` / `ongoing` / `current` → `live`，`assistant` / `helper` → `mini`，`claims` / `claim-tools` / `reward` / `rewards` → `claim` |
| `--search <text>` | 任意查询文本 | 打开“战绩查询”并立即搜索（`名称`、`名称#标签` 或 PUUID）；会等首个客户端快照到达后再执行，因此真实客户端与演示模式都能正确查询 |

设置文件 `%APPDATA%\Air\settings.json`：

```json
{
  "version": 1,
  "theme": null,
  "auto_accept": false,
  "tray_on_close": true,
  "mini_window": true,
  "recent_players": [
    { "puuid": "…", "label": "玩家 #12345", "icon_id": 29 }
  ]
}
```

- `theme` 为 `null` 时使用默认浅白；可选 `"starlight"` / `"hextech"`。旧版本设置（无 `version` 字段）加载时会自动迁移到 `version: 1` 并把主题重置为默认浅白（旧键名 `paper` 也映射为浅白）。
- `auto_accept` 持久保存“自动接受对局”开关：设置页与小窗的开关都会立即写回该字段；应用启动时把已保存的值发送给后台服务，因此重启后无需再次打开开关即可生效（设置迁移只处理主题，不会重置该字段）。
- `mini_window` 控制贴附客户端右侧的对局小窗，默认开启；旧设置文件缺少该字段时同样默认开启（不会触发主题迁移）。
- `recent_players` 记录最近成功查看过的玩家（最新在前，最多 8 条），`--search`、搜索结果、从对局详情点击玩家都会更新它。

## LCU 连接

发现顺序（`crates/lcu/src/discovery.rs`）：

1. 环境变量 `AIR_LCU_PORT` + `AIR_LCU_TOKEN`（自定义端口 / 测试）；
2. `AIR_LCU_LOCKFILE`，然后是常见安装目录下的 `lockfile`（Riot 默认路径、`C:\WeGameApps\英雄联盟\LeagueClient\lockfile` 等）；
3. Windows 进程命令行：先用 `CreateToolhelp32Snapshot` 找到 `LeagueClientUx.exe`，再对每个进程调用 `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` + `NtQueryInformationProcess(ProcessCommandLineInformation)` 读取完整命令行，解析 `--app-port`、`--remoting-auth-token`、`--app-pid`。这条原生路径对提权运行的客户端同样有效，**普通权限即可读取**，也不需要启动 PowerShell；读不到时再回退到 CIM/WMI 查询（同一权限级别时可用）。没有客户端进程时直接返回“未运行”，不再轮询 PowerShell。

> **权限说明**：WeGame 通常以管理员权限启动英雄联盟客户端，其 `lockfile` 常为空。旧方案用 WMI 查询命令行会被 Windows 拦截；现在 Air 通过原生接口读取命令行，普通权限即可连接（已在本机 WeGame 客户端实测）。只有当原生接口与 `lockfile` 都失败时，界面才会显示“未连接客户端”，并在设置页连接诊断里提供“以管理员身份重启”作为兜底。

连接使用 `https://127.0.0.1:{port}` + Basic `riot:{token}`，忽略本地自签证书，并显式禁用代理（`no_proxy`，避免 Clash 等系统代理拦截回环请求）。

Riot Client 连接（`crates/lcu/src/rc.rs`，仅用于按名称查找玩家）：读取 Riot Client 的 `lockfile`（`名称:pid:port:password:protocol`），候选路径依次为 `AIR_RC_LOCKFILE`、`C:\WeGameApps\英雄联盟\Riot Client Data\User Data\Config\lockfile`（以及 D:/E: 同名路径）、`C:\Program Files\Riot Games\Riot Client\Config\lockfile`、`C:\Riot Games\Riot Client\Config\lockfile`，最后从运行中的 `RiotClientServices.exe` 路径推导；也可用 `AIR_RC_PORT` + `AIR_RC_TOKEN` 直接指定。请求 `https://127.0.0.1:{port}`，Basic `riot:{password}`，忽略自签证书、禁用代理，连接超时 1.2 秒、总超时 2.5 秒。

当前使用的接口：

| 用途 | 接口 |
| --- | --- |
| 当前召唤师 | `GET /lol-summoner/v1/current-summoner` |
| 任意玩家资料（按 PUUID，跨区返回 404） | `GET /lol-summoner/v2/summoners/puuid/{puuid}` |
| 游戏阶段 | `GET /lol-gameflow/v1/gameflow-phase` |
| 最近对局（一次 30 场，客户端分页） | `GET /lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex=29` |
| 对局详情（10 人） | `GET /lol-match-history/v1/games/{gameId}`（含 `stats.playerAugment1..6` 海克斯 ID） |
| 海克斯大乱斗强化符文目录（名称 / 稀有度 / 图标） | `GET /lol-game-data/assets/v1/cherry-augments.json`（600 条，`nameTRA` 中文名、`rarity`、`augmentSmallIconPath`；进程内缓存） |
| 当前账号赛季段位（单双 / 灵活） | `GET /lol-ranked/v1/current-ranked-stats`（取 `queueMap` 中的 `RANKED_SOLO_5x5` 与 `RANKED_FLEX_SR`） |
| 任意玩家赛季段位 | `GET /lol-ranked/v1/ranked-stats/{puuid}` |
| 精确 Riot ID 回退查询 | `GET /lol-summoner/v1/alias/lookup?gameName={name}&tagLine={tag}` |
| 房间成员（当前对局 · 房间） | `GET /lol-lobby/v2/lobby`（`gameConfig.queueId` / `gameMode`、`members[]`：puuid、summonerId、gameName、tagLine、summonerIconId、summonerLevel、isSpectator） |
| 对局中双方十人（当前对局 · 对局中） | `GET /lol-gameflow/v1/session`（`gameData.queue`、`teamOne`、`teamTwo`、`playerChampionSelections`；按本地 PUUID 所在队伍区分我方 / 敌方） |
| 当前对局玩家资料 / 段位 / 近 10 场 | 复用 `GET /lol-summoner/v2/summoners/puuid/{puuid}`、`GET /lol-summoner/v1/summoners/{summonerId}`、`GET /lol-ranked/v1/ranked-stats/{puuid}`、`GET /lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex=9` |
| 选人会话（我方阵容 / 实时状态 / 选人阶段双方阵容） | `GET /lol-champ-select/v1/session`（myTeam、theirTeam、benchChampions、benchEnabled、allowRerolling、rerollsRemaining、allowSubsetChampionPicks、allowSkinSelection、timer.phase 等） |
| 选人皮肤与可换英雄 | `GET /lol-champ-select/v1/skin-carousel-skins`、`GET /lol-champ-select/v1/skin-selector-info`、`GET /lol-champ-select/v1/pickable-champion-ids` |
| 选用阶段候选英雄 | `GET /lol-lobby-team-builder/champ-select/v1/subset-champion-list`（海克斯大乱斗选用阶段的候选英雄 ID 列表） |
| 选用英雄并锁定 | `PATCH /lol-champ-select/v1/session/actions/{actionId}`（`{ "championId": id, "completed": true, "type": "pick" }`） |
| 备战席换英雄 / 重随 | `POST /lol-champ-select/v1/session/bench/swap/{championId}`、`POST /lol-champ-select/v1/session/my-selection/reroll` |
| 选择皮肤 | `PATCH /lol-champ-select/v1/session/my-selection`（`{ "selectedSkinId": id }`） |
| 确认对局状态 / 拒绝对局 | `GET /lol-matchmaking/v1/ready-check`、`POST /lol-matchmaking/v1/ready-check/decline` |
| 可领取奖励总览（领取工具） | `GET /lol-rewards/v1/grants?status=PENDING_SELECTION`、`GET /lol-missions/v1/missions`（筛选 `status = SELECT_REWARDS`）、`GET /lol-event-hub/v1/events`（`eventInfo.unclaimedRewardCount > 0`）以及 `GET /lol-event-hub/v1/events/{eventId}/reward-track/items`、`…/reward-track/bonus-items`（筛选 `state = Unselected`） |
| 一键领取奖励 | 活动 / 通行证：`POST /lol-event-hub/v1/events/{eventId}/reward-track/claim-all`；任务奖励：`PUT /lol-missions/v1/player/{missionId}`（`{ "rewardGroups": [...] }`）；待选赠礼：`POST /lol-rewards/v1/grants/{grantId}/select`（`{ "grantId", "rewardGroupId", "selections": [...] }`） |
| 创建自定义海克斯大乱斗房间 | `POST /lol-lobby/v2/lobby`（`customGameLobby.configuration`：`gameMode=KIWI`、`mapId=12`、`mutators.id=3270`、`spectatorPolicy=AllAllowed`、`spectatorDelayEnabled=true`、`teamSize=5`、`hidePublicly=false`、`aramMapMutator=NONE`；顶层还需 `queueId=3270` 与 `customGameLobby.hidePublicly=false`） |
| 自定义房间进入选人 / 离开 | `POST /lol-lobby/v1/lobby/custom/start-champ-select`、`DELETE /lol-lobby/v2/lobby`（取消自定义选人 `POST /lol-lobby/v1/lobby/custom/cancel-champ-select` 用于实测收尾） |
| 队友召唤师信息 | `GET /lol-summoner/v1/summoners/{summonerId}` |
| 队友最近 5 场 | `GET /lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex=4` |
| 英雄图标 / 头像 / 物品图标 / 召唤师技能图标 / 皮肤预览 | `GET /lol-game-data/assets/v1/champion-icons/{id}.png`、`/profile-icons/{id}.jpg`、`/items/{id}.png`（按 `items.json` 映射）、`/summoner-spells/{id}.png`（按 `summoner-spells.json` 映射）、皮肤 / 炫彩预览使用轮播接口返回的 `tilePath` / `chromaPreviewPath`（`/champion-tiles/…`、`/champion-chroma-images/…`，缓存为 `skin-{id}.jpg/.png`） |
| 英雄中文名 / 物品与技能索引 | `GET /lol-game-data/assets/v1/champion-summary.json`、`/items.json`、`/summoner-spells.json`（进程内缓存） |
| 接受对局 | `POST /lol-matchmaking/v1/ready-check/accept` |
| 事件订阅 | WebSocket `wss://127.0.0.1:{port}`（Basic 认证） |

Riot Client 接口：

| 用途 | 接口 |
| --- | --- |
| Riot ID 查找（精确带 `tagLine`；模糊只带 `gameName`） | `GET /player-account/aliases/v1/lookup?gameName={name}[&tagLine={tag}]`，返回 `[{ "alias": { "game_name": "...", "tag_line": "..." }, "puuid": "..." }]` |

### WebSocket 事件（`crates/lcu/src/ws.rs`）

与 LeagueAkari 使用相同的 LCU 事件通道：TLS 握手（忽略自签证书、`riot:{token}` Basic 认证）后发送 WAMP 风格的 JSON 数组订阅，事件以同格式推送：

```text
# 客户端 → LCU：订阅全部事件
[5,"OnJsonApiEvent"]
# LCU → 客户端：示例（阶段变为英雄选择）
[8,"OnJsonApiEvent",{"data":"ChampSelect","eventType":"Update","uri":"/lol-gameflow/v1/gameflow-phase"}]
```

Air 只处理四类 URI：`/lol-gameflow/v1/gameflow-phase`、`/lol-gameflow/v1/session`、`/lol-champ-select/v1/session`、`/lol-matchmaking/v1/ready-check`。事件本身作为“唤醒信号”交给后台线程，再由后台线程通过 HTTPS 重新读取当前状态并生成新快照，避免把事件的增量数据直接当作完整状态。连接断开后监听线程每约 2 秒自动重连；客户端地址（端口 / 令牌）变化时会取消旧连接并重建。

后台线程行为（`crates/lcu/src/service.rs`）：

- **LIVE 且 WebSocket 已连接**：事件驱动，另有 20 秒兜底轮询；非对局阶段约每 20 秒刷新一次对局列表（30 场）与当前赛季段位；选人阶段按事件或每 8 tick 刷新选人会话。
- **对局结束立即刷新战绩 + 延迟重试**：服务记录上一轮阶段，当阶段从对局中（`InProgress` / `Reconnect` / `GameStart`）离开，或结算链推进（`WaitingForStats` → `PreEndOfGame` → `EndOfGame` → `None` / `Lobby` 等）时，下一轮立即强制重拉最近对局与段位，并开启每约 2 秒一次、最多 30 次（约 60 秒）的重试，直到最新对局 ID 变化才停止。`ServiceCmd::RefreshNow`（刷新按钮 / 重连 / 小窗动作完成后）也会把刷新计时清零、清空当前对局玩家缓存，并附带约 16 秒（8 次）的重试窗口。
- **LIVE 但 WebSocket 未连接**：每 2 秒轮询阶段 / 召唤师。
- **未连接客户端**：每 4 秒探测一次并持续展示演示数据。
- 界面上的“重新连接”与各页“刷新”按钮会跳过等待立即执行；图标每轮最多取 4 个，失败后退避 15 轮。

调试用环境变量：

- `AIR_DEMO=1`：强制使用演示数据（不探测客户端）。
- `AIR_LCU_PORT` + `AIR_LCU_TOKEN`：直接指定端口与令牌。
- `AIR_LCU_LOCKFILE`：指定 LCU lockfile 路径。
- `AIR_RC_PORT` + `AIR_RC_TOKEN` / `AIR_RC_LOCKFILE`：指定 Riot Client 地址或 lockfile 路径。

## 战绩查询实现

`crates/lcu/src/search.rs` 解析输入后分三条路径：

- **PUUID**（8-4-4-4-12 十六进制）：直接 `GET /lol-summoner/v2/summoners/puuid/{puuid}`；404 / 400 提示“未在当前大区找到该玩家”。
- **精确 `名称#标签`**：优先通过 Riot Client `aliases/v1/lookup?gameName=…&tagLine=…` 找到 PUUID，再用 LCU 确认账号在当前大区；返回了别名但 LCU 404（属于其他大区）时提示“未在当前大区找到该玩家：该 Riot ID 属于其他大区，或尚未在本区登录”。Riot Client 不可用或请求失败时，自动回退到 LCU `/lol-summoner/v1/alias/lookup`（返回空 puuid 视为不存在）。
- **模糊 `名称`**：通过 Riot Client `aliases/v1/lookup?gameName=…` 取得跨区候选（按相关度排序），再用 **6 个并发工作线程**逐个调用 LCU 确认是否在当前大区，404 / 400 静默跳过；最多检查前 200 条候选、最多收集 24 位本区玩家（界面显示前 16 位），结果保持 Riot 返回的顺序。Riot Client 不可用时模糊查找会给出明确提示，引导使用 `名称#标签` 或 PUUID。

**跨区 / 峡谷之巅 / 隐藏战绩（SGP）**：选择其他大区或“全部大区”时，`crates/lcu/src/sgp.rs` 从本地 LCU 读取 entitlements 与 league-session 令牌，直连腾讯 SGP 网关：`summoner-ledge` 校验账号所属大区，`match-history-query` 获取近 30 场摘要（含十人数据，隐藏战绩同样返回），`leagues-ledge` 读取本区段位，`DETAILS` 读取分钟级时间线；当前大区玩家查询也优先走 SGP 战绩接口以支持隐藏战绩，SGP 不可用时回退 LCU。跨区玩家段位因 SGP shard 校验限制显示“跨区 / 段位数据暂不可用”。

搜索线程独立于 UI 线程，通过 `seq` 丢弃过期结果：单结果自动打开玩家主页，多结果显示候选卡片，查询到自己（PUUID 等于本地账号）直接回到“我的战绩”；成功打开玩家后把 `名称 #标签` 与头像 ID 写入 `recent_players`。`--search` 或刚启动时快照尚未到达的查询会先挂起，等后台线程发出首个快照（LIVE 或演示）后再按对应数据源执行，避免真实客户端启动瞬间误查演示名册。

## 对局小窗（贴附客户端右侧）

`crates/app/src/mini.rs`（窗口与交互）、`crates/app/src/winutil.rs`（停靠线程）、`crates/lcu/src/service.rs`（实时状态）：

- **独立窗口**：第二个无边框 GPUI 窗口（标题 `Air 对局小窗`），通过 `raw-window-handle` 取得 HWND 后设置 `WS_EX_TOOLWINDOW`（不在任务栏与 Alt+Tab 出现）。启动时延迟创建并默认隐藏，主题跟随主窗口（切换主题时同步刷新）。
- **停靠逻辑**：后台线程 `air-mini-dock` 每 250ms 读取一次英雄联盟客户端窗口（窗口类 `RCLIENT`，`FindWindowW` + `GetWindowRect`）：小窗紧贴客户端**右边缘**、顶部与客户端对齐（按客户端 DPI 换算宽度与高度上限：宽 340、**最大高 720 逻辑像素**；`dock_rect` 取 `min(客户端高度, 720 × DPI)`，客户端更矮时跟随客户端高度，内容超出时由小窗内部滚动区域滚动，不再拉满客户端整高）；右侧空间不足时改贴左侧，再不行则贴到显示器工作区右缘；客户端最小化、隐藏或找不到窗口时自动隐藏；**置顶状态跟随客户端**：每 250ms 检查客户端窗口是否带 `WS_EX_TOPMOST`——客户端置顶时小窗也设为置顶（`HWND_TOPMOST`），客户端为普通窗口时清除小窗置顶（`HWND_NOTOPMOST`）并把小窗插到客户端正上方，随客户端 z-order 移动，不再始终悬浮在其他前台应用之上；显示/移动使用 `SW_SHOWNOACTIVATE` / `MoveWindow(..., 0)`，不抢焦点；停靠循环每轮都读取小窗**真实窗口矩形**与目标比对，若发现窗口被外部改大、被最大化（`IsZoomed`）或最小化，会立即 `ShowWindow(SW_RESTORE)` 并重新拉回 `340×720` 的紧凑侧栏尺寸（不再只依赖上次请求的矩形缓存）。**几何设置改用 `MoveWindow` 对自有窗口独立完成**，不把提权 LoL 客户端窗口句柄当作 `SetWindowPos` 的 insert-after 参数（普通权限 Air 对提权窗口的跨权限 z-order 调用可能失败）；只有几何设置成功后才 `ShowWindow`，z-order 置顶跟随 / 贴到客户端正上方作为 best-effort 单独处理；`register_mini_window` 创建隐藏窗口后立即把它缩到 `340×720`，避免 GPUI 隐藏窗口以 `CW_USEDEFAULT` 的 1920×1015 默认尺寸存在。
- **显示时机**：仅在真实客户端（LIVE）且阶段为 `Lobby` / `Matchmaking` / `ReadyCheck` / `ChampSelect`（非观战）时显示；演示数据、未连接、对局进行中或阶段不匹配时隐藏。小窗右上角 ✕ 只在当前阶段内收起，进入下一阶段会重新出现；“对局小窗”页面的“启用对局小窗”开关写入 `settings.json` 的 `mini_window`，关闭后不再显示。
- **选人阶段**：顶部卡片显示当前英雄、阶段（预选 / 选用 / 最终确认 / 即将开始）与剩余重随次数，“重随”调用 `POST /lol-champ-select/v1/session/my-selection/reroll`，“重随并取回”在重随后等待 80ms 再对原英雄调用备战席交换；备战席按 5 列英雄格显示（不可换时置灰），满足 `benchEnabled` + 阶段规则 + 可换英雄列表时**点击一次**即调用 `POST /lol-champ-select/v1/session/bench/swap/{championId}`；皮肤区把当前英雄已解锁且未禁用的皮肤与炫彩按 3 列预览格展示（预览图来自 `skin-carousel-skins` 的 `tilePath` / `chromaPreviewPath`，经 LCU `/lol-game-data/assets/` 缓存为 `skin-{id}.jpg/.png`），**点击一次**即调用 `PATCH /lol-champ-select/v1/session/my-selection` 切换 `selectedSkinId`，当前皮肤高亮并显示“使用中”样式，动作成功后在底部固定栏给出反馈（不挤压上方内容）。
- **选用阶段选择英雄**（海克斯大乱斗 / 极地大乱斗的“选择你的英雄”）：`champ_select_live` 在 `timer.phase == BAN_PICK`、当前尚无英雄且本地玩家存在未完成的 pick 动作时，读取 `/lol-lobby-team-builder/champ-select/v1/subset-champion-list` 并用客户端英雄名补全候选；小窗显示“选择英雄”卡片（2 列大卡，点击一次即调用 `PATCH /lol-champ-select/v1/session/actions/{actionId}` 提交 `{championId, completed:true, type:"pick"}` 选用并锁定）。此阶段皮肤区提示“选择英雄后可选”，不再显示“正在读取皮肤”的占位。
- **确认对局阶段**：显示“已找到对局 / 已接受对局 / 已拒绝对局”与说明，提供“接受对局 / 拒绝对局”按钮（`POST …/ready-check/accept` 与 `POST …/ready-check/decline`），状态来自 `GET /lol-matchmaking/v1/ready-check` 的 `playerResponse`；面板内提供“**自动接受对局**”开关（与设置页同一设置：切换后写入 `settings.json` 的 `auto_accept` 并发送 `SetAutoAccept`，服务在确认对局时自动接受，一次确认只执行一次）。房间 / 匹配面板同样提供该开关。
- **数据刷新**：后台服务在选人阶段每轮都读取轻量的 `champ_select_live`（会话 + 皮肤轮播 + 皮肤选择器 + 可换英雄列表），而队友近 5 场战绩只在队伍变化或每 8 轮刷新，再用人头最新选择同步英雄；小窗动作完成后发送 `RefreshNow` 立即刷新快照。小窗还会按需从 LCU 拉取当前英雄、备战席与队友的英雄方形图标并缓存（修复了此前选人阶段只显示“英”占位的问题）。
- **选人阶段平衡 / 梯度数据**（`crates/lcu/src/balance.rs`、`crates/app/src/mini.rs`）：按 `/lol-gameflow/v1/session` 的队伍队列区分模式（`海克斯大乱斗` → RESG；`极地大乱斗` → Meraki Analytics）。后台线程先取 LCU `champion-summary.json` 的中文名与 Riot 内部别名，再按需拉取并缓存后通知小窗重绘；当前英雄与选用阶段候选（`ChampSelectLive.subset_champions`）显示完整调整胶囊与梯度 / 胜率，备战席两列卡片显示英雄名、梯度徽标与紧凑胶囊（伤害 / 承伤 / 治疗 / 护盾 / 急速 / 韧性 / 攻速 / 回蓝），`无额外平衡调整` / `平衡数据暂不可用` 与数据源脚注均有明确状态。RESG 元数据（版本列表、173 位英雄梯度与胜率、240 条海克斯说明）缓存 24 小时，单英雄 `bb` 调整按版本逐英雄缓存；Meraki 每个英雄文件只提取 `stats.aram*` 字段并缓存 7 天，失败时回退旧缓存；离线且无缓存时只显示不可用提示，不阻塞小窗操作。
- **自定义乱斗房间**：“对局小窗”页面新增“自定义对局 · 海克斯大乱斗”卡片：
  - **创建自定义乱斗房间**：调用 `POST /lol-lobby/v2/lobby`，请求体与客户端自定义对局界面完全一致（`crates/lcu/src/client.rs::custom_lobby_body`）。这里的关键字段包括顶层 `queueId`、`customGameLobby.hidePublicly`、`configuration.spectatorDelayEnabled`、`aramMapMutator` 等——缺少这些字段客户端会返回 `INVALID_LOBBY`；`mutators.id` 与 `queueId` 同为 3270（海克斯大乱斗）。房间名取当前召唤师游戏名生成“<游戏名>的对局”。若当前已在房间（Lobby），会先离开旧房间再创建，保证操作幂等。
  - **进入选人阶段**：调用 `POST /lol-lobby/v1/lobby/custom/start-champ-select`；自定义对局无需匹配，单人即可进入选人，约 15 秒后打乱并分配英雄、进入 30 秒最终确认阶段（此时备战席与皮肤均可见）。
  - **离开房间**：调用 `DELETE /lol-lobby/v2/lobby`。

## 当前对局（房间 / 选人 / 对局中）

`crates/lcu/src/client.rs`（名单解析）、`crates/lcu/src/service.rs`（玩家资料缓存与快照）、`crates/app/src/app.rs`（“当前对局”页面）：

- **房间队友**：阶段为 `Lobby` / `Matchmaking` / `ReadyCheck` 时读取 `GET /lol-lobby/v2/lobby`，取 `gameConfig.queueId` / `gameMode` 与 `members[]`（跳过观战者，本地玩家排第一），显示房间内每位玩家的头像（按 `summonerIconId` 缓存）、名称 #标签、等级、段位与近 10 场战绩摘要。
- **选人阶段**：阶段为 `ChampSelect` 时读取 `/lol-champ-select/v1/session` 的 `myTeam` / `theirTeam`，并用 `/lol-gameflow/v1/session` 的 `gameData.queue` 补充模式名称；我方显示英雄、位置（上单 / 打野 / 中单 / 下路 / 辅助）、段位与近期战绩。客户端在选人阶段会隐藏对手（`theirTeam` 没有真实 PUUID），Air 不做去混淆，而是展示 5 个“对手 N · 选人阶段隐藏”占位并说明“进入对局后可查看对手战绩”。
- **对局中双方十人**：阶段为 `InProgress` / `Reconnect` / `GameStart` 时读取 `/lol-gameflow/v1/session` 的 `gameData.teamOne` / `teamTwo` / `playerChampionSelections`，按本地 PUUID 所在队伍判定我方 / 敌方（实测腾讯版海克斯大乱斗 `teamOne` 含本地玩家与 4 名队友、`teamTwo` 为 5 名敌方，英雄 ID 来自队伍成员或 `playerChampionSelections`），显示双方十人的英雄、名称、段位与胜点、等级、最近 10 场胜负 / 胜率 / 平均 KDA。
- **资料缓存**：后台服务按 PUUID（缺失 PUUID 时按 `summonerId`）缓存每位玩家的显示名、头像 ID、等级、段位与最近 10 场，仅在首次遇到该玩家时请求 `/lol-summoner/v2/summoners/puuid/{puuid}`（或 `v1/summoners/{summonerId}`）、`/lol-ranked/v1/ranked-stats/{puuid}`、`/lol-match-history/v1/products/lol/{puuid}/matches?begIndex=0&endIndex=9`，并顺带缓存头像与英雄图标；名单本身每轮轻量重读，离开房间 / 对局阶段或收到刷新指令时清空缓存。
- **当前对局 · 上蓝下红 2×5 竖卡**（`app.rs` 的 `live_team_row`、`live_grid_card`、`team_recent_summary`、`short_queue_name`、`format_datetime_short`）：对局中与选人阶段改为两行队伍（上行蓝方 · 我方 / 下行红方 · 敌方），每行 5 张 `flex_1` 竖卡（缺位补「等待玩家…」占位卡）；行头显示队伍色点、标题、人数与**队伍汇总**（`team_recent_summary` 汇总非隐藏且有近期战绩队员的近 10 场：总胜场 / 总场次 = 平均胜率，Σ(击杀+助攻)/Σ死亡 = 平均 KDA）。卡片内容：头像取 `profile_icon_id`（36px），名称 + 本局英雄小图标 / 名称 / `Lv.`，段位徽章 `live_rank_chip` 从 `LivePlayer.ranked` 取单双 / 灵活段位并用 `tier_color_hex` 配色（无定级显示 `live_unranked_chip`「未定级」）；常用英雄由 `LivePlayer::top_champions(6)` 取 6 个图标；近期对局列表用带 `id` 的 `overflow_y_scroll` 容器（`max_h = 173px`，约 8 行）包住最多 10 条 `MatchSummary`，每行左侧显示该场英雄头像（`existing_champion_icon` + 首字占位），队列用 `short_queue_name` 缩写，时间用 `format_datetime_short` 转为 UTC+8 的 `MM-DD HH:MM`（不引入时间库的 civil-from-days 换算），`duration_secs < 300` 识别为重开灰行，其余按 `result_tint` 胜 / 负着色并显示 K/D/A。卡片内不再展示胜率% / 平均 KDA 大字与统计标签胶囊；隐藏对手仅渲染占位卡且不发起资料请求。自适应：`render_content` 的 `scroll_body` 移除固定 `.max_w(px(1180.))`，内容随窗口宽度铺满；`page_live(window, cx)` 用 `window.viewport_size()` 读取窗口宽高，计算 `usable_w = win_w - 232 - 48`、`live_scale = ((usable_w / 1040) * 0.75 + (win_h / 860).max(0.8) * 0.25).clamp(1.0, 1.55)`，传给 `live_team_row` / `live_grid_card` / `live_rank_chip` / `live_unranked_chip` / `live_empty_card` 统一乘以 `scale` 缩放尺寸与字号（列表行高 22、字号 9.5、英雄头像 17 为 1.0 基准）；同时按窗口高度估算每行卡片预算 `list_max_h = (row_budget - 118 * scale).clamp(132 * scale, 197 * scale)`，让窗口变高时列表显示更多行、变矮时保持两行不裁切。
- **点击查看完整战绩**：任意可见玩家行（以及主页“选人助手”的队友行）复用 `open_query_puuid`：非本地玩家打开“战绩查询”的玩家主页（资料 + 段位 + 近 30 场 + 可展开十人详情），本地玩家回到“我的战绩”；隐藏占位不可点击。

## 刷新机制

- **自动刷新（含结算延迟重试）**：对局结束时服务在阶段切换进入 `WaitingForStats` 时立即重拉最近对局与段位，并进入**短周期重试窗口**：只要最新对局 ID 还没变化，就每约 2 秒重试一次、最多 30 次（约 60 秒），一旦出现新对局立即停止；`PreEndOfGame` / `EndOfGame` / 回到 `None` 或 `Lobby` 的每次阶段切换都会重新触发一次刷新与重试窗口。这样即使客户端的历史战绩接口比阶段切换晚十几秒才更新，界面也会在更新后数秒内自动出现新对局。
- **空闲定时刷新**：非对局阶段（`None` / `Lobby` 等）每约 20 秒自动重拉最近 30 场与段位，不再依赖 WebSocket 连接时 8 个 tick（约 160 秒）的旧节奏。
- **手动刷新按钮**：首页与查询页玩家资料卡右侧的刷新按钮为 `↻` 图标（34×34 方钮），点击首页图标发送 `RefreshNow`（立即重拉最近 30 场与段位，图标约 1.2 秒内变为强调色），并附带约 16 秒（8 次 × 约 2 秒）的重试窗口，若新对局尚未写入客户端历史会自动继续拉取；查询页图标重新加载当前标签内玩家的资料（显示加载状态）；“当前对局”页头部为“刷新”文字按钮，发送 `RefreshNow` 并清空玩家资料缓存，重新读取名单与每位玩家的段位 / 战绩（点击后短暂显示“刷新中…”）。
- **断线重连**：侧栏未连接卡片的“重新连接”与托盘恢复窗口同样发送 `RefreshNow`；WebSocket 事件到达时立即唤醒后台线程重新读取。

## 领取工具（一键领取）

`crates/lcu/src/client.rs`（`claim_overview` / `claim_reward` / `claim_all` 与 JSON 解析）、`crates/app/src/app.rs`（“领取工具”页面）：

- **总览（只读 GET）**：同时读取三处数据源，任一接口失败不影响其余来源（全部失败才报错）：
  - **活动与通行证**：`GET /lol-event-hub/v1/events` 取 `unclaimedRewardCount > 0` 的事件，再读取 `reward-track/items` 与 `reward-track/bonus-items` 中 `state = Unselected` 的可选奖励（按 `rewardGroupId` 去重）。
  - **任务奖励**：`GET /lol-missions/v1/missions`（响应较大，约 1.7 MB / 1300+ 条）仅保留 `status = SELECT_REWARDS` 的任务，展示 `rewards[].description` 与 `rewardStrategy.selectMaxGroupCount`。
  - **待选奖励**：`GET /lol-rewards/v1/grants?status=PENDING_SELECTION`，展示 `rewardGroup.localizations.title`、可选奖励标题/数量与 `selectionStrategyConfig.maxSelectionsAllowed`。
- **一键领取全部**：点击主按钮后按“活动 → 任务 → 待选”顺序逐项执行，每项间隔 120ms：
  - 活动 / 通行证：`POST /lol-event-hub/v1/events/{eventId}/reward-track/claim-all`（空请求体）。
  - 任务奖励：`PUT /lol-missions/v1/player/{missionId}`，请求体 `{ "rewardGroups": [...] }`（从选中的奖励取 `rewardGroup` 并去重）。
  - 待选奖励：`POST /lol-rewards/v1/grants/{grantId}/select`，请求体 `{ "grantId", "rewardGroupId", "selections": [奖励 id…] }`。
- **选择策略**：当可选项数量 ≤ 可选上限时全部选择（例如 `maxSelectionsAllowed = 2` 且正好 2 个奖励）；超过上限时默认选择接口返回顺序的前 N 项。页面在每项下方以高亮胶囊显示“将领取：…”的选项，未选项置灰，超出上限时提示“默认选前 N 项”，点击前可确认。
- **奖励图标**：读取真实图标路径——待选赠礼 `rewardGroup.rewards[].media.iconUrl`、任务 `rewards[].iconUrl`、活动选项 `rewardOptions[].thumbIconPath` 与 `eventInfo.eventIcon` / `navBarIcon`（仅接受 `.png/.jpg/.jpeg/.webp`）；打开领取页/刷新时后台线程先把所有图标通过 LCU 本地素材（或演示用 CommunityDragon）缓存为 `asset-{hash}.{ext}`，每项左侧显示 40px 主图标，每个奖励选项显示 18px 图标 + 名称（数量 > 1 显示 ×N）；图标缺失或 SVG/外链路径回退首字占位。
- **结果与刷新**：领取完成后等待 600ms 再重新读取总览，页面显示“已领取 N 项奖励”或列出失败原因；全部领完后显示“当前没有可领取的奖励”。
- **范围**：只领取任务选择奖励、通行证 / 活动奖励与待选赠礼，不打开宝箱、不分解或合成战利品；所有领取动作仅在点击“一键领取全部”时执行，不会自动领取。

## 界面状态显示

- **连接正常（LIVE）**：不显示 LIVE 徽标、客户端连接卡片、侧栏连接卡片或设置页连接诊断；界面只保留业务内容（召唤师、段位、近期表现、对局列表、选人助手、行为开关）。
- **对局小窗**：仅在 LIVE 且处于房间 / 匹配 / 确认对局 / 英雄选择阶段时出现，其余情况自动隐藏（见上一节）。
- **未连接 / 连接失败 / 演示数据**：侧栏底部显示“未连接客户端”卡片与“重新连接”按钮；查询页输入框右侧显示“演示模式：可搜索 星籁 / 雾雨 或 星籁歌姬#AIR”；设置页出现“连接诊断”卡片（客户端地址、进程 PID、发现方式、运行权限、当前阶段、说明、发现顺序、重新连接 / 以管理员身份重启）。
- **段位卡**在连接正常与断开 / 演示时都显示：LIVE 来自真实客户端，断开 / 演示时使用内置演示段位；查询他人时展示对方的段位数据。

## 自动化与系统集成

- **自动接受对局**（设置 → 行为 / 对局小窗开关，默认关闭，写入 `settings.json` 并持久保存）：应用启动时读取 `settings.json` 的 `auto_accept` 并立即发送 `ServiceCmd::SetAutoAccept` 给后台服务；在设置页或小窗切换开关都会保存设置、通知后台服务并同步到另一个窗口。仅在 LIVE 且阶段为 `ReadyCheck` 时调用一次 `POST /lol-matchmaking/v1/ready-check/accept`；同一次确认不重复提交，离开 `ReadyCheck` 后复位；成功 / 失败结果写入设置页行为卡片下方的状态文字（“已自动接受对局” / “自动接受失败：…”）。
- **系统托盘**（原生 Win32：`CreateWindowExW` 隐藏窗口 + `Shell_NotifyIconW` + 独立消息循环线程，未引入 `tray-icon` / `muda`）：托盘图标由程序内离屏绘制（32×32 粉青渐变圆 + 白色四角星）；关闭窗口默认隐藏到托盘并保持后台运行，左键 / 双击图标恢复窗口，右键菜单提供“显示主窗口 / 退出 Air”。关闭该开关后点击关闭按钮直接退出。退出只通过托盘菜单（或关闭“关闭窗口时驻留托盘”）触发，隐藏窗口不会停止 WS 监听与自动接受。
- **管理员权限（兜底）**（`crates/app/src/winutil.rs`）：启动时用 `OpenProcessToken` + `TokenElevation` 判断是否提权；仅当客户端未连接时，设置页连接诊断卡片才显示运行权限与“以管理员身份重启”（`ShellExecuteW("runas")` 带原命令行参数重新拉起自身并弹出 UAC 确认框）。正常连接时设置页不再出现管理员相关内容。
- **素材缓存与英雄名**（`crates/lcu/src/assets.rs`、`client.rs`）：缓存目录 `%LOCALAPPDATA%\Air\cache`（`champion-{id}.png`、`profile-{id}.jpg`、`item-{id}.png`、`spell-{id}.png`）。LIVE 下先从 LCU 的 `/lol-game-data/assets/v1/...` 读取（CDN 路径统一为 `{CDN_DATA_BASE}/{assets 或 data 路径}`，修复了早期重复拼接 `assets/` 的问题），演示模式下从 CommunityDragon（`raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/v1`）下载，连接超时 2 秒、总超时 4 秒；下载失败或离线时回退为渐变首字母头像。腾讯客户端对局 JSON 缺少 `championName` 时，用 `champion-summary.json` 把 `英雄 {id}` 替换为客户端当前语言的中文英雄名（如 136 → 铸星龙王）。
- **段位卡**（`crates/lcu/src/models.rs` 的 `RankedEntry` / `parse_ranked_stats`，`crates/app/src/app.rs` 的 `rank_card`）：玩家主页顶部右侧始终显示。从 `/lol-ranked/v1/current-ranked-stats`（自己）或 `/lol-ranked/v1/ranked-stats/{puuid}`（他人）的 `queueMap` 取 `RANKED_SOLO_5x5`（单双排位）与 `RANKED_FLEX_SR`（灵活组排），展示段位（黑铁 / 青铜 / 白银 / 黄金 / 铂金 / 翡翠 / 钻石 / 超凡大师 / 傲世宗师 / 最强王者）、胜点与进度条（大师及以上不显示小段位与进度条）、胜 / 负场与胜率、赛季最高段位；未定级显示“未定级”，定级赛进行中显示“定级赛进行中”。段位配色在三套主题下调校；某队列或整个接口缺失时回退为两条“未定级”，不阻塞其余数据展示。演示模式使用内置演示段位。
- **对局筛选与分页**：后台一次拉取最近 30 场，界面按**每页 10 场**分页（`ListState.page` 为 1 起始页码，`page_bounds` 负责页码夹取与起止下标），已移除底部“加载更多”。右侧固定分页栏（`pager_rail`）位于主滚动区之外、垂直居中，按「`▲` / 可编辑当前页 + `/ N 页` 总页数 / `▼`」竖排：首页禁用 `▲`、末页禁用 `▼`（`pager_step_button` 是 34px 高的纯图标按钮，禁用时置灰、降低透明度且不绑定点击，并通过 `HintTooltip` 紧凑提示组件显示「上一页 / 下一页」或禁用原因「已是第一页 / 已是最后一页」；页码数字框同样悬浮提示「点击输入页码，按回车跳转」），点击可用按钮调用 `set_match_page` 切换当前页、折叠展开卡片，并通过 `ScrollHandle::set_offset(0,0)` 让新页回到顶部。中间的数字框是真正可编辑的输入框（`page_input` / `page_input_focus`，通过 `canvas` + `window.handle_input` 注册文本输入处理器，`EntityInputHandler` 在它获得焦点时把数字路由到 `page_input`、最多 4 位且只接受 ASCII 数字）：回车调用 `commit_page_input`，用纯函数 `parse_page_input` 解析并用 `list_total_pages(lane)` 算出当前筛选结果的总页数后夹取到 `1..=total_pages`（超出总页数直接落到最后一页），随后清空输入框并跳页；Esc 清空输入，退格 / Delete 删除末位；切换页签或翻页时也会清空输入。筛选集中在顶部合并卡片：主筛选区直接展示胜负（全部 / 胜利 / 失败）与模式（全部模式 + 实际出现的队列标签及场次，如单双排位 / 灵活排位 / 极地大乱斗…），右侧“扩展筛选 ▾”展开框内放置英雄筛选（全部英雄 + 按当前模式下出场次数降序排列的最多 12 位英雄 chips，带图标，重复出场显示 ×N）；切换模式会重置英雄选择，切换任意筛选会调用 `reset_paging` 回到第 1 页并收起旧展开的对局卡片；筛选无结果时显示占位与“清除筛选”按钮，存在任意筛选时合并卡片右上角显示“重置筛选”；标题副文实时显示总数、胜负、符合场数与“第 x/y 页”，列表底部提示“第 x / y 页 · 每页 10 场 · 可在右侧翻页或输入页码”；结果 ≤10 场时不显示分页栏。首页每个玩家页与查询页每个标签各自维护独立的筛选 / 扩展框开合 / 页码 / 展开状态（`ListState.filters_open`、`ListState.page`）。
- **队列 / 模式名称映射**（`crates/lcu/src/models.rs::queue_label`）：常规队列 420 单双排位、440 灵活排位、450 / ARAM 极地大乱斗、430 匹配模式、400 普通模式、490 快速模式、900 无限火力、1700 斗魂竞技场、1020 克隆大作战；另按真实腾讯客户端实测补充 `queueId=2400 / gameMode=KIWI` → 极地大乱斗、`queueId=3270 / gameMode=KIWI` → 海克斯大乱斗、`queueId=3140 / gameMode=PRACTICETOOL` → 训练模式，未知队列回退为“其他模式”。
- **对局列表解析容错**（`crates/lcu/src/models.rs`）：真实客户端的对局列表接口里 `teams[].win` 是字符串 `"Win"` / `"Fail"`，而详情接口是布尔值；`RawTeam.win` 用 `deserialize_flex_bool` 同时接受布尔、字符串、`null` 与缺失，列表与详情都能正常解析。
- **对局详情悬浮说明**（`crates/lcu/src/catalogs.rs`、`crates/app/src/app.rs` 的 `InfoTooltip`）：`catalogs::enrich_detail` 只为该场用到的装备 / 召唤师技能 / 海克斯补全元数据；装备与召唤师技能优先读取 LIVE 客户端本地中文素材（`/lol-game-data/assets/v1/items.json`、`summoner-spells.json`），离线演示读取 CommunityDragon 的 zh_cn 镜像并清洗到缓存 `catalog-items-v1.json` / `catalog-spells-v1.json`；`plain_text` 会把 `<mainText>`、`<attention>`、`<br>`、`<li>` 等游戏标记转换成可读多行文本；海克斯说明由 RESG `augments.js` 补全（同样清洗 `<crit>` / `<br>`）。GPUI `.tooltip` 浮层显示名称、总价 / 冷却 / 稀有度标签与多行说明；数据尚未加载时给出明确占位文案，不拦截玩家行点击。
- **内嵌对局详情**：在首页或查询页点击任意对局卡片，**不进入单独页面**，十人详情直接在卡片下方原位向下展开，再次点击卡片头部 / “收起 ▴”折叠（同时只展开一场，`ListState.details` 缓存已加载的详情；列表与展开后的记分板都使用铺满内容区的宽度）；LIVE 调用 `/lol-match-history/v1/games/{gameId}`，演示模式使用内置 10 人数据；按蓝方 / 红方分组展示 10 名玩家的英雄、名称、横向并排的召唤师技能、24px 装备图标（含饰品）、KDA、补刀 / 经济、伤害与占比条、多杀徽章与队伍合计；**海克斯大乱斗（KIWI）对局**会读取 `stats.playerAugment1..6`，用客户端本地 `cherry-augments.json` 解析为「图标 + 中文名 + 稀有度配色」的海克斯标签条显示在每位玩家行下方（经典模式等无海克斯数据的对局不显示该行）；伤害占比为该玩家伤害占本队 5 人伤害合计的比例（列标题“伤害 · 占本队”），采用最大余数法取整，保证队内合计为 100%（各队分母不同，所以红方 46.0k 为 20% 而蓝方 45.4k 为 23%）；进度条只显示实际占比的彩色填充、不画空轨道（避免每行都留一大截空白）；战绩所有者行高亮并标注“本场玩家”（查询他人时指被查询的玩家）。详情中的其他玩家行可点击，跳到“战绩查询”并加载该玩家的主页。
- **详情标签页与数据对比**（`crates/app/src/app.rs` 的 `DetailTab`、`detail_tab_bar`、`comparison_section`）：`ListState.detail_tab` 保存当前页签（`Scoreboard` 对局详情 / `Comparison` 数据对比 / `Timeline` 时间线，默认 `Scoreboard`），在 `reset_paging()` 与展开另一场对局时重置为默认；已加载的详情顶部渲染胶囊标签栏，点击未选中标签只更新 `ListState.detail_tab` 并重绘内容，不折叠卡片、不重新请求详情。`comparison_section` 完全由已加载的 `MatchDetail` 推导：按 `team_id` 排序取蓝 / 红两队，计算击杀、经济、补刀、对英雄伤害、承受伤害、推塔、小龙、大龙、视野得分等双方对比条（`justify_between` 双向条 + 主题队伍色，较大一侧数值高亮），伤害类型构成按 `damage_physical / damage_magic / damage_true` 汇总双方对比，十人伤害图按 `damage` 降序并使用相对最高伤害的堆叠条（物理 `theme.warning`、魔法 `theme.secondary`、真实 `theme.success`，缺分项时回退单色条，`max(1)` 防止除零）。`timeline_section` 移入「时间线」标签，无时间线或事件为空时显示占位文案，不再与记分板纵向堆叠。
- **对手 / 全员段位与对局平均段位**（`crates/lcu/src/models.rs` 的 `PlayerRank`、`MatchSummary.opponent_puuids / participant_puuids`、`MatchPlayer.rank`；`crates/app/src/app.rs` 的 `request_ranks_for_matches`、`match_rank_row`、`rank_chip`）：对局列表解析时从 `participants` + `participantIdentities` 提取全部参与者 PUUID 与对手 5 人 PUUID（`MatchSummary` 新字段）。`PlayerRank::from_entries` 优先取单双排位、其次灵活组排的已定级段位，并按 `ladder_score`（黑铁 IV = 0、每小段 +1、钻石 I = 27、大师 28、宗师 32、王者 36，胜点 / 100 为小数）计算连续分；`PlayerRank::average` 忽略未定级者并对十人连续分求平均，再用 `from_ladder_score` 映射回段位 / 小段（如 铂金 I / 翡翠 IV / 超凡大师），无任何定级数据时返回 `None`。首页快照或查询标签加载后调用 `request_ranks_for_matches`：过滤缓存（`rank_cache`）与在途请求（`rank_pending`）后，由后台线程用 4 个并发 worker 调用 `/lol-ranked/v1/ranked-stats/{puuid}`，每 8 条结果作为一批 `RankBatch` 发回 UI 线程更新并重绘（失败的请求按未定级占位，避免无限重试；同一 PUUID 跨对局只查一次；切换账号时清空缓存）。展开对局详情时在后台线程为 10 名玩家补全 `rank`（演示模式由 `mock::demo_player_rank` 生成确定性段位）。UI 上战绩卡片显示对手 5 人段位徽章 + 「对局平均」徽章，记分板顶部显示「对局平均」、每个玩家行名称旁显示本人段位徽章，徽章按段位配色（`tier_color_hex`）。
- **对局时间线与打野节奏**（`crates/lcu/src/timeline.rs`、`client.rs::match_timeline`、`app.rs::timeline_section`）：LIVE 展开详情时额外只读调用 `GET /lol-match-history/v1/game-timelines/{gameId}`（失败时静默不显示时间线，不影响十人记分板）；解析每分钟 `frames[]` 的 `participantFrames`（位置、等级、经济、经验、补刀、野怪数）与 `events[]`（`CHAMPION_KILL` / `ELITE_MONSTER_KILL` / `BUILDING_KILL` / `DRAGON_SOUL_GIVEN` 等）。关键事件双列按时间显示：击杀含击杀者 / 受害者 / 助攻，资源按 `monsterType` / `monsterSubType` 映射为巨龙（火龙 / 水龙 / 土龙 / 风龙 / 海克斯龙 / 炼金龙 / 远古巨龙）/ 峡谷先锋 / 纳什男爵 / 虚空巢虫，推塔按 `buildingType` + `laneType` + `towerType` 映射为「上路外塔 / 中路召唤水晶」等；`BUILDING_KILL.teamId` 按客户端语义视为被摧毁建筑的所有者（用击杀者所属队伍或反向队伍得出摧毁方）。打野档案按队伍取 10 分钟帧中 `jungleMinionsKilled` 最高者（需 ≥10，否则视为无野区数据，ARAM 自动隐藏），用 Summoner's Rift 坐标把每分钟位置分类为 `own_jungle / enemy_jungle / river / lane / base`（阈值与联赛地图一致：基地半径 5000、边路/中路/河道/河道中线 x+y=14925 等，纯函数带单测），输出 10 分钟野怪数、参团率（击杀 + 助攻 / 队伍击杀）、区域占比与 1–10 分钟区域条；演示模式由 `mock::demo_timeline_for` 生成确定性时间线便于离线查看。
- **回放下载 / 回放**（`client.rs::replay_metadata/download_replay/watch_replay`、`app.rs::start_replay_action`）：调用 LCU 本地回放接口 `GET /lol-replays/v1/metadata/{gameId}`（状态 `checking / found / download / downloading / watch / incompatible`）、`POST /lol-replays/v1/rofls/{gameId}/download` 与 `POST .../watch`（JSON 体 `{"componentType":"replay-button_match-history"}`）。卡片上只保留一个 28×28 的状态感知图标按钮（`replay_action_button`，`AppView.replay_states` 记录每场已知状态）：`watch` 显示强调色 `▶`，`incompatible` 显示 `⊘`，其他 / 未知显示 `↓`，本卡片操作中显示 `…` 并禁用其他卡片。点击时先读 metadata：`watch` 直接调用 watch 回放；`download / found` 先调用 download 再轮询 metadata（首次 0.5 秒、之后每 1.5 秒，最多 100 次）直到进入 `watch`，成功后把状态写为 `watch` 并提示「回放已下载，点击播放图标即可回放」，用户再次点击 `▶` 才调用 watch；`downloading / checking` 直接轮询；`incompatible` 或超时给出明确错误。全部请求在后台线程执行，按钮点击调用 `cx.stop_propagation()` 不触发展开卡片；同一时间只允许一个回放操作，结果 / 进度显示在对应卡片按钮下方（未连接客户端 / 演示模式提示无法操作）。
- **选人阶段展示**：旧版主页的“选人助手 · 我方阵容”卡片已移除；选人阶段的双方阵容与队友近期战绩改在“当前对局”页统一展示。
- **输入框与中文输入**（`crates/app/src/app.rs`）：查询输入框基于 GPUI 的 `EntityInputHandler` 实现（`text_for_range` / `selected_text_range` / `marked_text_range` / `replace_text_in_range` / `replace_and_mark_text_in_range` / `bounds_for_range`），支持插入、预编辑（composing）文本高亮显示、删除、过滤零宽与控制字符、最长 80 字符；回车查询、Esc 清空、Ctrl+V 粘贴（读取系统剪贴板）、Ctrl+A 拦截、退格 / Delete 删除；输入变化会清除上一条错误 / 空结果提示。当前实现只支持末尾光标，不提供选区编辑。

## 主题系统

**字号基线**：最小字号不低于 11px（小标签 / 时间），辅助说明 11.5–12.5px，正文 13px，小标题 14.5–15px，卡片 / 页面标题 16.5–20px，大数字 21–30px；按钮 / 徽章 / 输入框高度相应 ≥24 / 34 / 44px，不再为了单屏硬塞内容而压缩到 8–10px 的小字。

主题集中在 `crates/ui/src/theme.rs`：

- `ThemeId` 枚举（`Light` / `Starlight` / `Hextech`，`ThemeId::ALL` 即设置页主题卡顺序）+ 每个主题完整的 `Theme` 调色板（背景、侧栏、卡片、边框、正文/次级/弱化文本、强调色、次强调色、成功/危险/警告、胜负色与对局结果行底色 / 边线色等）。
- 默认主题为 `Light`（浅灰底 `#f3f3f4`、白色卡片、玫红 `#e61d4f` 强调、胜利蓝 / 失败红结果行），旧设置里的 `paper` 键会解析为 `light`。
- 组件只读取语义 token（`theme.card()`、`theme.accent_soft()`、`theme.win_color()`、`theme.result_tint()` 等），不直接写颜色。
- 新增主题：在 `ThemeId` 增加一个变体与 `palette()` 分支，并加入 `ThemeId::ALL`；设置页会自动多出一张主题卡片。

## 路线图

- [x] WebSocket 事件订阅：订阅 `OnJsonApiEvent` 监听阶段 / 选人 / 确认对局，事件驱动 + 20 秒兜底轮询。
- [x] 普通权限发现 WeGame 提权客户端（原生命令行接口，WMI 回退）与中文英雄名补全。
- [x] 连接正常时隐藏所有连接 / 状态信息，仅在断开时提示。
- [x] 管理员权限：启动检测 + 断开时的“以管理员身份重启”兜底。
- [x] 系统托盘常驻：关闭到托盘、托盘显示 / 退出、设置可关闭。
- [x] 真实头像与英雄图标：LCU 本地素材 / CommunityDragon + 本地磁盘缓存。
- [x] 只读 BP 选人助手（队友最近 5 场战绩）。
- [x] 自动接受对局（默认关闭，每次 ReadyCheck 只接受一次）。
- [x] 战绩分页加载、按英雄 / 模式筛选。
- [x] 段位展示：单双排位 / 灵活组排段位卡（真实 `/lol-ranked/v1/current-ranked-stats`）。
- [x] 页面重构：玩家主页 + 左栏摘要 / 筛选 + 右栏可展开对局卡片 + 内嵌十人详情。
- [x] 战绩查询：Riot ID 精确 / 模糊、PUUID、最近查询、任意玩家主页与段位、详情点击玩家跳转。
- [x] 战绩查询多标签页：同时保留 / 切换多位被查询玩家，每个标签独立缓存资料与筛选分页状态。
- [x] 默认浅白主题（LeagueAkari 风格色调）与主题系统更新。
- [x] 菜单分组优化：侧栏按 战绩 / 助手 / 系统 分组，新增“对局小窗”页面（说明、启用开关、贴附状态与聚焦）。
- [x] 对局小窗：贴附客户端右侧的独立窗口，选用阶段候选英雄一键选用、一键换备战席英雄 / 重随 / 一键皮肤预览格，确认对局接受 / 拒绝与自动接受开关。
- [x] 一键创建自定义海克斯大乱斗房间（客户端真实请求体）、进入自定义选人、离开房间。
- [x] 当前对局详情页：房间查看队友战绩、选人阶段查看我方阵容（敌方隐藏占位）、对局中查看双方十人段位与近期战绩，点击任意玩家查看完整主页。
- [x] 对局结束后自动刷新战绩与段位，并在首页 / 查询页 / 当前对局页提供刷新按钮。
- [x] 自动接受对局设置持久保存，启动时自动同步到后台服务。
- [x] 领取工具：一键领取活动 / 通行证奖励、任务选择奖励与待选赠礼（只读总览 + 手动一键领取）。
- [x] 战绩详情展示海克斯大乱斗的海克斯（强化符文）：图标 + 中文名 + 稀有度配色。
- [x] 对局详情精简：玩家行不再显示英雄名文字，海克斯胶囊条去掉“海克斯”文字标签。
- [x] 玩家主页布局整理：近期表现与筛选合并为顶部通栏卡片，主筛选为胜负 + 模式，英雄筛选收进“扩展筛选”折叠框；对局列表铺满宽度，点击对局卡片在卡片内向下展开 / 收起十人详情；资料卡刷新按钮改为 `↻` 图标。
- [x] 对局详情悬浮说明：装备（中文名 / 总价 / 效果）、召唤师技能（冷却 / 说明）与海克斯（稀有度 / 效果）鼠标悬浮浮层。
- [x] 对局小窗选人平衡：极地大乱斗（Meraki）与海克斯大乱斗（RESG）英雄增益 / 减益胶囊、梯度与胜率，支持当前英雄、备战席与选用阶段候选。
- [x] 战绩与详情段位展示：战绩卡片列出对手 5 人段位与十人「对局平均」段位，记分板每个玩家行显示段位徽章与对局平均段位（后台并发查询并缓存）。
- [x] 战绩列表回放按钮合并为单图标状态按钮：未下载 `↓` 点击下载并轮询 metadata，就绪后变为 `▶`，再次点击才启动客户端回放器。
- [x] 对局详情标签页：展开的详情内切换「对局详情 / 数据对比 / 时间线」，数据对比提供队伍数据双向对比条、伤害类型构成与十人伤害堆叠条形图，时间线独立成页不再全量纵向展开。
- [x] 对局详情时间线与打野节奏：客户端时间线关键事件双列展示，基于每分钟位置与野怪数推算打野 10 分钟野怪数、参团率、区域占比与 1–10 分钟区域条。
- [x] 当前对局页上蓝下红 2×5 竖卡：每行队伍汇总（平均胜率 / 平均 KDA）、单双 / 灵活段位徽章、本局英雄与等级、常用英雄图标、可滚动近期对局列表（英雄小头像 + 队列简称 + 日期时间 + 胜 / 负 / 重开 + K/D/A）；去掉卡片内胜率% / 平均 KDA 大字行与统计标签。
- [x] 战绩历史分页：每页 10 场，右侧固定分页栏随滚动常驻——纯图标 `▲` 上一页 / 可编辑当前页码（显示总页数，回车跳转并夹取到最后一页）/ 纯图标 `▼` 下一页，首页与末页的禁用按钮置灰并带悬浮提示（取代底部“加载更多”）。
- [ ] 自动选人 / 自动禁用（按英雄与模式配置、延时锁定，参考 LeagueAkari 的自动化能力）。
- [ ] 自动点赞 / 自动回房 / 自动匹配 / 自动重连 / 房间邀请处理等对局流程自动化。
- [ ] 对局中实时数据（复活计时等）与 OP.GG 类符文 / 装备推荐。
- [ ] 海克斯、成就等扩展数据；更多对局筛选（位置、组队人数、时间段等）与工具集（房间 / 好友 / 客户端工具）。
- [ ] 全局快捷键、开机自启、窗口置顶 / 淡入动画 / 界面缩放。

## 已验证

- **本轮（房间阶段统一为竖卡网格）**：
  - 用户截图显示「当前对局 · 房间」阶段仍使用旧的横向卡片布局（与选人 / 对局中页不一致）。现新增 `live_room_section`，房间成员也使用同一套 `live_grid_card` 竖卡：行头显示「房间成员 N 人」与房间平均胜率 / 平均 KDA，成员按每行 5 张分块（自定义房间 >5 人自动分行），不足补「等待玩家…」占位卡，并沿用窗口宽高自适应缩放；删除不再使用的旧 `live_team_column` / `live_player_card` 横向卡片代码。模拟 LCU `lobby` 模式（3 人房间）截图验证：3 张竖卡 + 2 张占位卡，房间平均胜率 50% · 平均 KDA 6.98；文档截图 `live-lobby.png` 已重截。
  - **单元测试**：仍为 87 个通过（air-app 18；air-lcu 66；air-ui 3）。
- **上轮（全局字体、图标与控件尺寸回归正常桌面尺度）**：
  - **反思与问题定位**：统计 `app.rs` / `mini.rs` / `components.rs` 的全部 `text_size` 后发现：主窗口 247 处字号中约 60% 集中在 9.5–11.5px，辅助信息大量使用 8.5–10px、最小 8.5px；小窗 30 处集中在 9–12px；按钮高度 32px、徽章 22px、头像 30–38px、装备图标 24px、召唤师技能 20px。这明显低于正常桌面软件（正文 13–14px、辅助 11.5–12.5px、标题 16–20px、行高 1.5 左右）的尺度，根源是之前为了在 1320×860 内硬塞十人单屏而不断压字号和图标，形成了不健康的「小字密排」设计。
  - **统一调整**：对所有显式字号做两轮标准化放大（小字提升约 30–40%，正文 / 标题 10–15%）：最小字号从 8.5px 提到 11px，辅助说明 11.5–12.5px，正文 13px，小标题 14.5–15px，卡片 / 页面标题 16.5–20px，大数字与标题 23–30px；`air-ui` 组件同步放大（徽章高 24px / 圆角与内边距同步、导航行 44px、筛选 chip 32px、按钮 34px）；图标与头像同步放大（战绩卡英雄头像 52→56px，计分板英雄 30→36px，装备 24→28px，召唤师技能 20→24px，常用英雄 22→26px，小图标 14–20→17–24px），并加宽计分板固定列（技能 42→54、装备 174→208、KDA 72→82、补刀/经济 54→64、伤害 90→104）避免放大后挤压截断。
  - **尾部细节修复**：首页「常用英雄」胜率列宽 34→52 并禁止换行（修复「100%」折行）；战绩段位徽章（`rank_chip` calls）与「对局平均」徽章同步放大；当前对局页卡片字体（名称 14.5、英雄 11.5、段位 10.5、队列 11.5、日期 10、胜负 / KDA 11.5，行高 25、头像 42、英雄头像 19–22）与列表最大高度常量同步上调（`list_max_h` = `row_budget - 140·scale - 6` 夹取 `140–170·scale`，避免放大后底部裁切）；小窗状态行 / 提示行允许换行（`flex_wrap`）且说明文字 `nowrap` 缩到 12.3px、皮肤名 13px，修复放大后文字截断。
  - **验证**（演示数据与模拟 LCU + PrintWindow）：首页、查询页、设置页、展开的十人记分板 / 数据对比 / 时间线、当前对局（默认 1320×860 与 1668×985 / 2400×1300 宽窗口）、小窗选人页全部检查：文字明显更易读且无溢出 / 折行异常，默认窗口下当前对局页两行十人仍完整一屏，宽窗口继续按比例放大；文档截图 `home-light.png`、`home-light-detail.png`、`detail-comparison.png`、`detail-timeline.png`、`live-game.png`、`live-champselect.png`、`settings-light.png`、`match-pagination.png` 及三套主题首页均已按新字号重截。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 仍为 87 个通过（air-app 18；air-lcu 66；air-ui 3）。
- **更早（小窗再次变大的根因修复：跨权限几何调用 + 隐藏窗口默认尺寸）**：
  - **确认桌面版已替换**：排查时运行中的进程路径为 `C:\Users\xiaoshitou\Desktop\Air.exe`，桌面文件 SHA-256 `5654E2C6…`（上一轮自适应构建），并不是旧文件。真正问题在小窗停靠实现。
  - **根因**：① GPUI 以 `show: false` 创建窗口时内部用 `CW_USEDEFAULT` 创建系统窗口、把给定的 340×600 placement 暂存而不应用，隐藏状态下小窗实际是 `130,130 1920×1015`；② 停靠循环此前把**提权的 LoL 客户端窗口句柄**作为 `SetWindowPos(hwnd, insert_after, x, y, w, h, …)` 的 z-order 参数与移动/缩放一起调用：普通权限的 Air 对 WeGame 提权的客户端做跨权限 z-order 设置可能失败，旧代码却在调用后无条件 `ShowWindow`，于是把系统默认的 1920×1015 巨大窗口显示出来；后续每轮几何调用继续失败，且小窗 `is_resizable: false` 用户也无法手动缩小。模拟测试里伪客户端与 Air 同权限所以没有复现该失败路径。
  - **修复**：`register_mini_window` 创建隐藏窗口后立即 `MoveWindow(0, 0, 340, 720, 0)`，隐藏状态也保持侧栏尺寸；停靠循环改用 `MoveWindow(hwnd, x, y, w, h, 0)` 独立设置自有窗口的几何（不涉及跨进程 z-order 权限），仅在返回成功后 `ShowWindow`（失败则下一轮重试、不显示未定位的默认窗口）；置顶跟随与“插到客户端正上方”的 z-order 调整拆成独立的 best-effort `SetWindowPos`（只带 `SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE`，失败不影响尺寸与位置）。
  - **验证**：① 模拟 `RCLIENT` 1600×900（429,288）+ 新增 mock `delayed` 模式（先 `InProgress` 4 秒再切 `Lobby`，模拟真实「隐藏 → 进入可显示阶段」）：隐藏阶段窗口为 `0,0 340×720 visible=False`，切到 Lobby 后正确显示为 `2029,288 340×720 visible=True`；② 外部 `MoveWindow` 到 1920×1015、`SW_MAXIMIZE`、`SW_MINIMIZE` 后均自动恢复 `2029,288 340×720 visible=True zoomed=False`；③ 常规 `lobby` 启动初始即 `2029,288 340×720`。测试仍为 87 个通过（air-lcu 66；air-ui 3；air-app 18）。
- **上轮（当前对局页自适应窗口尺寸）**：
  - **自适应验证**（模拟 LCU `live` 模式 + PrintWindow，外部调整主窗口尺寸）：`render_content` 移除 1180px 固定最大宽度后，内容区随窗口铺满。窗口 `1668×985`（海克斯科技主题）下 `live_scale ≈ 1.27`：五列竖卡铺满内容区（不再右侧留白），头像 38→约 48px、段位徽章与常用英雄图标等比放大、近期对局行高 22→约 28px、英雄头像 17→约 21.6px、队列 / 日期 / 胜负 / KDA 字号 9.5→约 12px；`list_max_h` 按高度收缩到约 205px（约 6–7 行可见，其余列表内滚动），两行十人仍完整显示在一屏内（底部无裁切）。窗口 `2400×1300` 下缩放达到上限 `1.55`：卡片继续铺满宽度、列表显示约 9 行，仍保持两行布局与列表内部滚动。浅白 / 海克斯科技主题与默认 1320×860 下同样正常（默认 1320×860 缩放 1.0，列表约 8 行）。
  - **文档截图**：`live-game.png`、`live-champselect.png` 已按自适应后的当前对局页重截。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 87 个通过（air-app 18；air-lcu 66；air-ui 3）。
- **上轮（当前对局页 2×5 竖卡重构 · 小窗尺寸强制约束）**：
  - **当前对局页布局**（模拟 LCU `live` 模式 + PrintWindow 1336×868）：对局中页面重构为**上蓝下红 2 行 × 5 列竖卡**：上行「蓝方 · 我方队伍」5 人、下行「红方 · 敌方队伍」5 人，1320×860 客户区内完整一屏显示；行头显示队伍色点、标题、人数与队伍汇总（蓝方 队伍平均胜率 57% · 平均 KDA 7.23；红方 44% · 2.81）。每张卡片自上而下为头像 + 名称 + 本局英雄小图标 / 名称 / 等级（本人高亮「我」）→ 段位徽章（本人「单双 翡翠 I」「灵活 黄金 IV」，其他玩家如「单双 铂金 IV」，无定级显示「未定级」）→ 常用英雄图标（最多 6 个，仅图标）→ 近期对局列表；按用户要求已去掉卡片内的胜率% / 平均 KDA 整行与统计标签行（队伍汇总保留）。选人阶段同样使用该 2×5 布局，敌方显示 5 张「对手 N · 选人阶段隐藏」占位卡；房间阶段保留成员列表。
  - **近期对局列表（卡片内滚动 + 英雄头像）**：每行依次为**英雄小头像**（`existing_champion_icon`，缺失回退首字）、队列简称（单双 / 灵活 / 海克斯 / 极地…）、日期时间（UTC+8 `MM-DD HH:MM`）、胜 / 负（`duration_secs < 300` 显示灰色「重开」）与 `K/D/A`，整行按胜负使用结果底色；列表使用 `max_h = 173px` 的独立 `overflow_y_scroll` 容器（约显示 8 行，最多列出近 10 场）。实测：模拟 LCU「雾雨」卡片有 10 场近期对局，鼠标悬停其列表滚轮 6 格后，列表由 12-17~12-10 滚到 12-15~12-08（显示剩余对局），页面头部与两行队伍位置保持不变。文档截图 `live-game.png`、`live-champselect.png` 已按新布局重截。
  - **小窗强制拉回尺寸**：真实客户端下发现小窗被系统最大化 / 外部改大（1920×1015）后停靠线程不再恢复——原因是循环只比较「上次请求的矩形」而忽略窗口实际矩形。现改为每轮 `GetWindowRect` 读取实际矩形与目标 `340×720` 比对，并检测 `IsZoomed` / `IsIconic`，不一致或被最大化 / 最小化时先 `SW_RESTORE` 再 `SetWindowPos` 拉回目标位置与尺寸。实测（模拟 RCLIENT 1600×900 位于 429,288）：初始 `2029,288 340×720`；外部 `MoveWindow` 到 `-433,313 1920×1015`、`ShowWindow(SW_MAXIMIZE)`、`ShowWindow(SW_MINIMIZE)` 后均自动恢复为 `2029,288 340×720 visible=True zoomed=False`。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 87 个通过（air-app 18，新增 `live_grid_queue_names_and_team_summary` 覆盖队列简称、日期时间格式与队伍汇总计算（忽略隐藏对手与无战绩玩家）；air-lcu 66；air-ui 3）。
- **更早（对局小窗贴边限高）**：
  - **尺寸限制**：用户反馈对局小窗太大、没有作为 LoL 侧边栏限制尺寸。`winutil.rs` 新增 `MINI_MAX_HEIGHT = 720.0`（逻辑像素），`dock_rect` 改为：宽度仍为 340 逻辑像素（按客户端 DPI 缩放），高度取 `min(客户端高度, 720 × DPI)` 并继续受显示器工作区裁剪，顶部与客户端对齐、右侧贴边（无空间时左侧回退）。客户端最大化到 2560×1400 时小窗仍保持 340×720，不再被拉成整屏高的长条；客户端较矮（如 500 高）时仍跟随客户端高度；高 DPI（1.5×）时上限同步放大为 1080。小窗内容区本身带 `overflow_y_scroll`，限高后仍然完整可用。
  - **验证**：单测更新/新增 `dock_rect_attaches_to_the_right_edge`（800 高客户端 → 720）、`dock_rect_falls_back_to_the_left_or_clamps` 与 `dock_rect_caps_height_for_large_or_small_clients`（2560×1400 最大化客户端 → 340×720；500 高小客户端 → 500；1.5× DPI → 510×1080）。模拟 `RCLIENT` 窗口（1400×820，位于 420,300）实测：小窗窗口矩形为 `1820,300 340×720`（紧贴客户端右边缘、顶部对齐，高度被限制为 720 而非此前的 820），海克斯大乱斗选人内容在 340×720 内正常显示。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 86 个通过（air-app 17，新增 `dock_rect_caps_height_for_large_or_small_clients`；air-lcu 66；air-ui 3）。
- **更早（对手 / 全员段位与对局平均段位）**：
  - **战绩卡片段位行**（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、PrintWindow 1336×868）：每张对局卡片新增一行「对面 [5 个段位徽章] · 对局平均 [徽章]」，例如第 1 场显示「对面 钻石 IV 铂金 II 翡翠 IV 黄金 II 钻石 III · 对局平均 翡翠 IV」；对手从五名敌方玩家轮换，平均段位据此计算（演示十人段位：翡翠 I / 翡翠 II / 铂金 I / 翡翠 III / 黄金 I / 钻石 IV / 铂金 II / 翡翠 IV / 黄金 II / 钻石 III，平均约 20.6 分 → 翡翠 IV）。
  - **详情记分板段位**：展开首场对局后，顶部汇总行显示「对局平均 翡翠 IV」，每位玩家名称旁显示段位徽章（蓝方：星籁歌姬 翡翠 I、雾雨 翡翠 II、晚风 铂金 I、星屑 翡翠 III、青岚 黄金 I；红方：夜行者 钻石 IV、剑意 铂金 II、寒霜 翡翠 IV、晨曦 黄金 II、游星 钻石 III），与多杀徽章 / 本场玩家徽章并排显示且不改变行高。
  - **模拟 LCU 异步加载验证**（`lobby` 模式，4 场完整十人战绩）：主页快照到达后后台并发请求段位（同一 PUUID 跨 4 场对局去重，仅查 10 个唯一玩家），卡片从占位「···」更新为真实段位徽章（对面 翡翠 IV / 超凡大师 / 铂金 I / 黄金 IV / 钻石 I · 对局平均 翡翠 IV）；随后点击首张卡片展开详情，10 名玩家行均显示段位徽章（含对手）；`events.log` 统计到 23 次 `RANKED_STATS`（主页批量 10 + 详情 10 + 既有的开局资料查询 3）。
  - **数据口径与容错**：对局平均按双方 10 人连续梯队分（含胜点小数）求平均后向下映射到小段；无定级玩家被忽略，全员未定级显示「未定级」；请求失败按未定级占位并移出在途集合。单测覆盖 `PlayerRank::from_entries` 优先单双排、平均换算（翡翠 I + 黄金 I → 铂金 I）、大师 / 宗师 / 王者映射，以及 `parse_matches` 提取对手与全部参与者 PUUID。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 85 个通过（air-lcu 66，新增 `player_rank_prefers_solo_and_averages_ladder` 与 `match_summary_keeps_opponent_and_participant_puuids`；air-ui 3；air-app 16）。文档截图已按段位行重截：`home-light.png`、`home-starlight.png`、`home-hextech.png`、`home-light-detail.png`、`detail-comparison.png`、`detail-timeline.png`、`match-pagination.png`、`home-aram-augments.png`、`pager-tooltip.png`。
- **更早（分页按钮改为纯图标 + 悬浮提示）**：
  - **图标化与悬停提示**（演示数据、真实鼠标悬浮 + 屏幕截图，隔离 `APPDATA` / `LOCALAPPDATA`）：分页栏的上一页 / 下一页去掉文字，只保留 34px 高的 `▲` / `▼` 图标按钮（不再有多余的文字标签）；鼠标悬浮在首页灰置的 `▲` 上显示紧凑提示「已是第一页」（按钮仍为禁用、无点击响应），悬浮在可用的 `▼` 上按钮变为强调色描边并显示提示「下一页」，悬浮在中间的数字框上显示提示「点击输入页码，按回车跳转」。纯图标按钮的翻页行为不变（第 1 页点击 `▼` 切到第 2 页，第 2 页点击 `▲` 切回第 1 页）；新增紧凑提示组件 `HintTooltip`，文档截图新增 `pager-tooltip.png`，`home-light.png`、`home-starlight.png`、`home-hextech.png`、`match-pagination.png` 已按纯图标分页栏重截。
  - **单元测试**：本轮为界面图标化与悬浮提示改动，无新增逻辑，测试仍为 83 个通过（air-app 16；air-lcu 64；air-ui 3）。
- **上轮（分页栏改为上一页 / 可编辑页码 / 下一页）**：
  - **分页栏外观与禁用态**（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、PrintWindow 1336×868）：14 场演示战绩分为 2 页。第 1 页右侧分页栏显示「页码 / ▲ 上一页（灰置禁用）/ 当前页数字框 `1` / `/ 2 页` / ▼ 下一页（可点击）」；点击「下一页」切到第 2 页（列表显示卢锡安 / 劫 / 易 / 寒冰射手，标题副文与底部提示变为第 2/2 页），此时「上一页」变为可用、「下一页」变灰禁用；点击「上一页」回到第 1 页并重新禁用「上一页」。文档截图 `home-light.png`、`home-starlight.png`、`home-hextech.png`、`match-pagination.png` 已按新分页栏重截。
  - **可编辑当前页与越界夹取**（真实鼠标点击数字框 + 真实键盘 `SendInput` 输入）：点击数字框后边框变为强调色并显示输入光标，键入 `99` 时框内显示 `99`；按回车后自动夹取到最后一页（第 2 页），框内恢复显示当前页 `2`、`/ 2 页`、列表切到第 2 页且「下一页」禁用；再从第 2 页点击数字框输入 `1` 并回车，直接跳回第 1 页且「上一页」禁用。输入框只接受 ASCII 数字（最多 4 位），Esc 清空，退格删除；越界值一律落到有效页（`parse_page_input` 单测覆盖 0 → 1、超出总页 → 最后一页、空 / 非数字不跳转、超长数字不溢出）。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 83 个通过（air-app 16，新增 `page_input_parses_and_clamps_to_total_pages`；air-lcu 64；air-ui 3）。
- **更早（单图标回放按钮 · 详情标签页与数据对比）**：
  - **单图标回放按钮**（本地模拟 LCU + 真实鼠标点击，隔离 `APPDATA` / `LOCALAPPDATA`）：4 场模拟战绩的每张卡片右侧显示单个 `↓` 图标按钮（位于「胜利 / 失败」与「详情 ▾」之前，不再有「下载回放」「回放」文字按钮）。点击第 1 张卡片的 `↓` → 模拟服务记录 `REPLAY_DOWNLOAD 1001`；约 0.5 秒轮询 metadata 进入 `watch` 后按钮变为强调色 `▶`，卡片下方显示绿色「回放已下载，点击播放图标即可回放」；再次点击同一图标 → 记录 `REPLAY_WATCH 1001`，卡片下方变为「正在打开回放…」。全程只产生一次下载与一次回放请求，卡片保持收起（`stop_propagation` 生效），其他卡片仍显示 `↓`。演示模式点击图标提示「未连接客户端，演示模式无法下载或回放录像」（卡片下方红字）。真实客户端只读探测 `GET /lol-replays/v1/metadata/{gameId}` 返回 200；未在真实账号上调用下载 / 回放 POST。
  - **详情标签页与数据对比**（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、PrintWindow 1336×868）：点击首场经典对局卡片展开后，卡片头部下方出现「对局详情 / 数据对比 / 时间线」标签栏（默认选中「对局详情」，显示十人记分板与「十人记分板 · 点击其他玩家可查看其战绩」提示）。点击「数据对比」→ 显示「队伍数据对比」（蓝方 24 击杀 / 57.5k 经济 / 426 补刀 / 151.9k 伤害 / 68.6k 承伤 / 9 推塔 / 3 小龙 / 1 大龙 / 105 视野 对 红方 25 / 55.5k / 490 / 140.9k / 85.9k / 3 / 1 / 0 / 110，附蓝 / 红双向对比条与占优方高亮）、「伤害类型构成」（物理 69.5k 对 57.5k、魔法 72.0k 对 73.7k、真实 10.4k 对 9.7k）与「十人伤害对比」（按伤害降序的物理橙 / 魔法蓝 / 真实绿堆叠条形图，右侧总伤害与队内占比，例如游星 38.9k 队内 28%、星籁歌姬 29.4k 队内 19%）。点击「时间线」→ 显示「关键事件 67 条 · 击杀 49 · 资源 7 · 推塔 11」、双方打野节奏卡片与双列事件时间线；切换过程卡片保持展开且不重新请求详情。筛选 / 翻页 / 重新展开另一场会回到默认「对局详情」标签。文档截图已更新：`home-light.png`、`home-starlight.png`、`home-hextech.png`（单图标回放按钮）、`home-light-detail.png`（对局详情标签页）、`detail-comparison.png`（新增，数据对比标签页）、`detail-timeline.png`（时间线标签页）、`match-pagination.png`（第 2 页新图标按钮）、`home-aram-augments.png`（大乱斗海克斯详情含标签栏）。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 82 个通过（air-app 15，新增 `detail_tab_defaults_and_resets_with_paging` 覆盖默认标签、翻页 / 重置筛选回到「对局详情」及三个标签文案；air-lcu 64；air-ui 3）。
- **上轮（战绩历史分页 · 右侧固定页码栏）**：
  - **分页与固定侧栏**（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、1320×860）：14 场演示战绩分为 2 页（每页 10 场）。第 1 页标题副文显示「共 14 场 · 10 胜 4 负 · 胜率 71% · 第 1/2 页」，右侧出现垂直居中的「页码」卡片（`1` 高亮、`2` 未选中），列表底部提示「第 1 / 2 页 · 每页 10 场 · 可在右侧切换页码」；向下滚动 10 格后，左侧对局卡片滚动、右侧页码卡片仍固定在相同屏幕位置（截图见 `home-light.png`）。点击页码 `2` 后标题变为「第 2/2 页」，列表仅显示第 2 页的 4 场（卢锡安 / 劫 / 易 / 寒冰射手），页码 `2` 高亮且滚动位置自动回到页面顶部（截图收录为 `match-pagination.png`）；再次点击页码 `1` 可切回第 1 页。筛选条件变化（胜负 / 模式 / 英雄 / 重置筛选）会回到第 1 页并收起展开卡片；筛选结果不足 10 场时页码栏隐藏。
  - **实现要点**：`ListState.visible` 替换为 `page`，`page_bounds` 夹取页码并计算当前页切片，每页只渲染最多 10 张卡片；`render_content` 对首页 / 查询页把左侧主内容放入独立的 `content-scroll` 滚动容器（`ScrollHandle` 跟踪），页码栏作为右侧固定列放在滚动容器之外，因此滚动时保持可见；查询页每个标签独立保存页码（`query_pager_rail` 只在该标签已加载且显示玩家页时出现）。配色 / 主题：页码栏使用主题卡片、边框与强调色 token，三套主题首页截图已重截（`home-starlight.png`、`home-hextech.png`）。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 81 个通过（air-app 14，新增 `page_bounds_clamp_to_available_pages` 覆盖 0 场、不足一页、整页、越界夹取等情况；air-lcu 64；air-ui 3）。
- **上轮（时间线与打野节奏 · 回放按钮 · 当前对局单屏摘要）**：
  - **时间线与打野节奏**（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、1320×860）：点击首场经典对局展开详情并滚轮下移，详情底部显示「对局时间线 关键事件 67 条 · 击杀 49 · 资源 7 · 推塔 11」，双列列出带时间的击杀 / 助攻、巨龙（火龙）/ 峡谷先锋 / 纳什男爵、推塔与召唤水晶事件；上方「打野节奏 · 野区习惯」显示双方打野卡片（如「阿狸 · 蓝方 · 10′ 野怪 45 · 参团率 63% · 前 10 分钟：我方野区 70% · 反野 10% · 河道 20% · 线上 0%」以及 `1野 2野 3野 4野 5河 6野 7反 8野 9野 10河` 区域条）。截图已收录为 `detail-timeline.png`。真实客户端只读探测确认 `GET /lol-match-history/v1/game-timelines/{gameId}` 返回 200（`frames[]` 含 `timestamp / events / participantFrames`，`participantFrames` 含位置、经济、经验、补刀、`jungleMinionsKilled`；事件含 `CHAMPION_KILL / BUILDING_KILL / ELITE_MONSTER_KILL` 等字段）；未对真实对局发送任何写请求。单测覆盖时间线 JSON 解析、事件文案（击杀 / 资源 / 推塔 / 龙魂）、地图区域分类、打野档案（10 分钟野怪、参团率、区域占比）与 ARAM 不显示打野。
  - **回放按钮**（本地模拟 LCU + 真实鼠标点击）：点击第 1 张对局卡片「下载回放」→ 模拟服务记录 `REPLAY_DOWNLOAD 1001`；点击第 2 张卡片「回放」（metadata 初始 `state=download`）→ 记录 `REPLAY_DOWNLOAD 1002`，约 0.5 秒后轮询 metadata 变为 `watch` 并记录 `REPLAY_WATCH 1002`，卡片按钮下方显示绿色「正在打开回放…」，且卡片保持收起状态（按钮 `stop_propagation` 生效）。真实客户端只读探测 `GET /lol-replays/v1/metadata/{gameId}` 返回 200（示例 `state=download`）；未在真实账号上调用下载 / 回放 POST。离线 / 演示模式按钮仍显示，点击提示「未连接客户端，演示模式无法下载或回放录像」。
  - **当前对局单屏摘要**（本地模拟 LCU `live` 模式 + PrintWindow 截图，1336×868 含窗口边框）：对局中页面两列并排（我方队伍 / 敌方队伍各 5 人），10 张玩家卡片在 1320×860 客户区内无需滚动全部显示；每张卡片包含头像、名称、当前英雄小图标与名称、`X胜Y负`、常用 3 个英雄与近 10 场逐场 `K/D/A` 胶囊（蓝 / 红底色区分胜负，例如 `5/2/19`、`4/6/8`）。文档截图 `live-game.png` 已按新布局重截；单测覆盖 `LivePlayer::top_champions` 排序与截断、`ReplayMetadata` 状态判定。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 80 个通过（air-lcu 64，新增 6 个：`timeline` 4 个 + `mock` 演示时间线 1 个 + `models` 常用英雄 / 回放状态 1 个；air-ui 3；air-app 13）。
- **上轮（对局详情悬浮说明 · 选人平衡 / 梯度数据）**：
  - **悬浮说明**（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、1320×860）：点击首场经典对局展开详情后，移动鼠标到第一行装备图标（881,632）弹出「卢登的回声 · 总价 2750 金币 · 100法术强度 / 600法力 / 10技能急速 / 回响 / 伤害型技能会发射6道回音，对目标和附近的敌人造成额外魔法伤害。剩余回音会对主要目标发射，造成20%伤害。」；移到召唤师技能图标（832,632）弹出「闪现 · 冷却 300 秒 · 使你朝着你的指针位置瞬间传送一小段距离。」；点击第 5 场极地大乱斗并滚轮下移后悬浮第一行海克斯胶囊弹出「珠光护手（棱彩）· 你的技能可以造成暴击。/ 获得（随局内状态变化）%暴击几率。」。首次加载写入隔离缓存 `catalog-items-v1.json`（约 293 KB，863 件中文装备）、`catalog-spells-v1.json`（9.7 KB）与 `resg-meta-v1.json`（55 KB，含 173 位海克斯大乱斗英雄梯度 / 胜率与 240 条海克斯说明）；三张验证截图已收录为 `detail-tooltip-item.png` / `detail-tooltip-spell.png` / `detail-tooltip-augment.png`。
  - **小窗平衡数据**（本地模拟 LCU + PrintWindow 截屏，340×820）：海克斯大乱斗 `champ` 模式（queueId 3270）显示当前英雄「星籁歌姬 T2 · 51.5%」及红色减益胶囊（造成伤害 -10%、治疗效果 -20%、护盾效果 -20%），备战席两列卡片显示九尾妖狐 T2（无额外平衡调整）、虚空之女 T3（攻击速度增长 +2.5% 绿色增益）、光辉女郎 T3（伤害 -10% / 承伤 +10% 红色减益）、盲僧 T3（伤害 +5% / 承伤 -5% / 治疗 +10% / 护盾 +20% / 回蓝 +20% 绿色增益），脚注「平衡与梯度数据：RESG · 16.24（第三方，仅供参考）」；`pick` 模式（选用阶段）两张候选卡显示「九尾妖狐 T2 · 51.9% / 无额外平衡调整」「虚空之女 T3 · 48.4% / 攻击速度增长 +2.5%」；极地大乱斗 `champ` 模式（queueId 2400）通过 LCU 别名拉取 Meraki：当前英雄与备战席显示红色减益（造成伤害 -10% / 承受伤害 +20% / 治疗效果 -20% / 护盾效果 -20% / 技能急速 -20 等），无梯度栏，脚注「平衡数据：Meraki Analytics（第三方，仅供参考）」。隔离缓存生成 `aram-meraki-{seraphine,ahri,kaisa,lux,leesin}.json` 与 `resg-bb-16.24-{147,103,145,99,64}.json`。截图收录为 `mini-balance-hex.png` / `mini-balance-pick.png` / `mini-balance-aram.png`。
  - **数据源与回退**：装备 / 技能中文目录 LIVE 来自 LCU 本地素材，演示模式读取 CommunityDragon zh_cn 镜像（items.json 863 件、summoner-spells.json 39 条）并缓存到磁盘；海克斯说明与海克斯大乱斗数据来自 RESG CDN（`cdn.resg.top/api/v1`：`versions.js` → `versions/16.24/champions.js`、`augments.js`、逐英雄 `champions/{id}.js` 的 `bb` 字段）；极地大乱斗来自 Meraki Analytics（`champions/{alias}.json` 的 `stats.aram*`）。资源不可达且无缓存时，小窗显示「平衡数据暂不可用」，详情浮层显示占位说明，不 panic 且不影响玩家行点击；单测覆盖标记清洗、RESG / Meraki 增减益分类（承受伤害反向判定、未知字段保留原文）与别名缓存文件名。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 74 个通过（air-lcu 58，新增 8 个：`catalogs` 3 个 + `balance` 5 个；air-ui 3；air-app 13）。
- **上轮（玩家主页布局整理 · 卡片内向下展开 · 刷新图标）**：
  - **顶部合并卡片与筛选**：`overview_card` 将“近期表现”和“筛选对局”合并为一张通栏卡片，左侧为胜率 / 胜负场 / 胜率条 / 最近 10 场胜负点，中间为平均 KDA / 场均 K/D/A / 场均补刀，右侧为常用英雄（近 N 场）；主筛选区保留胜负与模式 chips，右侧“扩展筛选 ▾”折叠框内放英雄筛选（全部英雄 + 最多 12 位英雄 chips，带图标与 ×N）。演示数据（`AIR_DEMO=1`、隔离 `APPDATA` / `LOCALAPPDATA`、1320×860）鼠标点击验证：我的战绩页正常显示合并卡片与通栏对局列表（`home-light.png`）；点击“扩展筛选”展开 12 位英雄 chips（`收起扩展筛选 ▴` 高亮），再点击“萨勒芬妮 ×1”与“胜利”后列表只剩 1 场、标题副文显示“符合 1 场 · 已显示 1 场”、右上出现“重置筛选”，所选英雄与胜利 chip 高亮（保存为临时验证截图，未加入文档）。
  - **列表铺宽与卡片内向下展开**：移除左侧摘要栏与整页对局详情（删除 `match_focus_page`），最近对局列表左边缘与资料卡 / 合并卡片对齐，宽度由约 750px 增至约 1050px；点击任意对局卡片直接在卡片下方展开十人记分板，再次点击“收起 ▴”折叠，不再跳转整页。演示数据点击第 1 场（经典）与第 5 场（大乱斗，滚轮向下查看）验证：展开后顶部资料卡、合并卡片与列表仍在原位，十人记分板铺满宽度；大乱斗 5 名蓝方玩家的海克斯胶囊（图标 + 中文名 + 稀有度配色）正常显示且不带“海克斯”文字标签。文档截图 `home-light-detail.png`、`home-aram-augments.png` 已按新布局重截。
  - **刷新图标**：玩家资料卡右侧“刷新”文字按钮改为 34×34 的 `↻` 图标按钮（首页点击后约 1.2 秒内图标变为强调色；查询页点击重新加载当前标签玩家）；三套主题首页与查询页截图均已重截（`home-light.png`、`home-starlight.png`、`home-hextech.png`、`query-player.png`、`query-tabs.png`），并用原有自动化流程复核查询多标签切换 / 关闭仍正常。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 66 个通过（本轮为界面布局改动，无新增单测）。
- **上轮（对局详情去掉冗余文字 · 战绩查询多标签页）**：
  - **去掉英雄名文字与“海克斯”标签**：`scoreboard_row` 删除了玩家名称下方的英雄名小字，并去掉了海克斯胶囊条前的“海克斯”标签；用演示数据在隔离的 `APPDATA` / `LOCALAPPDATA` 下分别截取经典模式整页详情与海克斯大乱斗整页详情（1320×860）：10 名玩家行均只显示名称 #标签与多杀徽章，大乱斗每位玩家下方的海克斯胶囊（图标 + 中文名 + 稀有度配色）前不再出现“海克斯”三个字，一屏仍完整显示十人；截图已更新到 `home-light-detail.png` 与 `home-aram-augments.png`。
  - **战绩查询多标签页**：查询页新增标签栏与 `QueryTab`（每个标签独立保存 PUUID、名称、头像与 Loading / Loaded / Failed 状态、独立 `ListState` 筛选 / 分页 / 展开状态）。自动化点击验证（演示数据、隔离 `APPDATA` / `LOCALAPPDATA`、1320×860）：搜索“星”打开第 2 位候选 `星屑 #1204` → 返回候选列表（可见“← 返回查询结果（3 位）”）→ 打开第 3 位候选 `游星 #9005` 后标签栏同时显示 `星屑 #1204` 与 `游星 #9005` 两个标签（当前标签高亮，见 `query-tabs.png`）→ 点击第一个标签立即切回星屑的主页且不重新加载 → 点击第二个标签的 ✕ 关闭后自动切到剩余的星屑标签 → 再关闭最后一个标签后自动回到候选列表与“最近查询”（`settings.json` 同时记录两位玩家）。
  - **单元测试**：`dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 66 个通过（数量与上轮相同，本轮为界面与状态逻辑改动，未新增单测）。
- **查询结果点击“查看战绩”无反应（本轮修复）**：多结果搜索（如 16 位候选）时，点击候选行原本会设置 `QueryTarget` 并开始加载，但查询页仍把 16 条结果列表渲染在前面，加载卡片 / 玩家主页被推到首屏下方，看起来像点击无效。现改为：存在查询目标（加载中 / 失败 / 已加载）时隐藏候选列表与最近查询，在搜索框下方直接显示返回按钮与玩家主页（或加载 / 失败卡片）；“← 返回查询结果（N 位）”可回到候选列表，重新搜索也会重置目标。用演示数据多结果搜索（星）点击第二位候选验证：`settings.json` 的 `recent_players` 立即写入 `星屑 #1204`，证明点击事件触发并进入加载流程；因自动化会话前台窗口不稳定，未做点击后的窗口截图。
- **对局小窗跟随客户端置顶状态（本轮）**：`winutil.rs` 的停靠线程每 250ms 读取 `RCLIENT` 窗口的 `WS_EX_TOPMOST` 状态：客户端置顶时小窗使用 `HWND_TOPMOST`；客户端为普通窗口时先以 `HWND_NOTOPMOST` 清除小窗置顶位，再用 `SetWindowPos(hwnd, client_hwnd, SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)` 把小窗保持在客户端正上方并随客户端 z-order 移动（不会悬浮在其他前台应用之上），置顶/取消置顶切换在下一轮停靠循环生效；无客户端窗口的测试锚点场景保持置顶。单测补充 `mini_topmost_follows_the_client`；用模拟 `RCLIENT` 窗口验证小窗正常停靠在客户端右侧（340×820，顶部对齐）且默认为普通窗口层级；自动化会话里 `SetWindowPos(HWND_TOPMOST)` 被系统忽略，未能实机观察到置顶位翻转，切换逻辑由单元测试与代码路径核对。
- **领取图标 / 对局战绩延迟 / 详情一屏与海克斯图标**：
  - **战绩延迟**：真实客户端只读探测确认历史战绩只有 `/lol-match-history/v1/products/lol/{puuid}/matches`（`current-summoner` 同结果，v2/v3 均 404，带缓存破坏参数返回 400），只能通过重试等待客户端自身缓存更新。模拟 LCU `finish` 场景（阶段先切到 `WaitingForStats`，新对局 6 秒后才写入历史）验证：阶段事件后 `16.176` 立即拉取，随后每约 2 秒重试（`18.188`、`20.197`），`GAME_AVAILABLE` 出现后下一次重试（约 50ms 后）即拉到新对局并停止重试；另新增非对局阶段每 20 秒定时刷新与手动刷新 16 秒重试窗口。
  - **领取图标**：客户端奖励图标路径确认可从 LCU 读取（如 `/lol-game-data/assets/ASSETS/Loot/Title_160x160.png` 返回 200 PNG 44 KB）；解析真实字段（赠礼 `reward.media.iconUrl`、任务 `reward.iconUrl`、通行证 `rewardOptions.thumbIconPath` / `eventIcon` / `navBarIcon`），模拟 LCU 无界面启动领取页后后台预下载 8 个奖励图标到隔离缓存，且不会自动发送任何领取请求。
  - **海克斯图标错误**：定位为此前模拟 LCU 测试把统一的占位图标（champion-103）写入了真实缓存中的 16 个 `augment-{id}.png`（均为 27675 字节，真实海克斯图标约 1.5–2.4 KB）；已将这 16 个错误缓存移入回收站，并把缓存文件名升级为 `augment-v2-{id}.png`（自动忽略旧缓存、重新从 LCU 拉取正确图标）；模拟服务器与后续测试改用隔离的 `LOCALAPPDATA`，不再污染真实缓存。
  - **整页对局详情**：点击对局卡片后改为整页详情（隐藏资料头部、左栏摘要、对局列表，顶部“← 返回战绩列表”），压缩行高与海克斯胶囊（18px 高）并减小页面上下留白；用演示数据在 1320×860 窗口中实际点击并截屏复核：经典模式 10 人与海克斯大乱斗 10 人 + 4 个海克斯胶囊均完整显示在一屏内（见更新后的 `home-light-detail.png`、`home-aram-augments.png`），海克斯图标从 CommunityDragon 重新下载为真实图标（970 字节左右），不再出现统一占位图。
  - **领取工具页面**：在模拟 LCU 上实际打开页面并鼠标点击“一键领取全部（4 项）”：页面先显示 4 个分组（通行证 1、任务 1、待选 2），每项 40px 主图标与每个奖励选项的 18px 图标 + 名称正常显示（见 `claim-tools.png`）；点击后模拟服务依次收到 `CLAIM_EVENT`、`CLAIM_MISSION`、2 次 `CLAIM_GRANT`，页面提示“已领取 4 项奖励”并刷新为“当前没有可领取的奖励”。
- **海克斯大乱斗 · 战绩显示海克斯**：
  - 真实客户端只读探测（对局 11580438024，`queueId=2400 / gameMode=KIWI`）：10 名玩家详情里都存在 `stats.playerAugment1..4`（如 `[1048,1053,1344,2132]`、`[12317,1068,1053,1329]`），`playerAugment5/6` 为 0；客户端本地 `/lol-game-data/assets/v1/cherry-augments.json` 共 600 条，本局出现的 32 个 ID 全部匹配到中文名（如 1048 珠光护手、1053 科学狂人、1344 最终形态、2132 术士果汁盒、12317 潘朵拉的盒子）与稀有度（`kPrismatic` / `kGold` / `kSilver`），小图标路径（`/lol-game-data/assets/ASSETS/UX/…`）返回 200 PNG；经典模式对局没有这些字段。
  - 模拟 LCU 端到端验证：详情接口返回 `playerAugment*`，`/lol-game-data/assets/v1/cherry-augments.json` 与图标路径均可被 Air 解析、缓存；展开十人详情后每位玩家行下方出现“海克斯”标签条（4 个带图标与中文名的胶囊，按稀有度着色）。
  - 演示数据（`AIR_DEMO=1`）的极地大乱斗对局同样附带 16 个真实海克斯条目，展开十人详情后 5 名蓝方玩家的海克斯均正常显示（见 `home-aram-augments.png`）。
- **领取工具与一键领取**：
  - 真实客户端只读探测（未发送任何领取请求）：当前账号存在 6 个 `PENDING_SELECTION` 待选赠礼（`太空律动 奖励5` maxSelectionsAllowed=2 含“没法力，没问题 / 80名气”，`残月之肃`、`海克斯宝箱和钥匙`、`神秘图标`、`英雄魔法引擎` 等）、1 个 `SELECT_REWARDS` 任务（`S3A2_Cyanide_1`：头衔 vs 德玛西亚皇子 嘉文四世 英雄，`selectMaxGroupCount=1`）、活动通行证 `第3赛季：全球总决赛(2026)` `unclaimedRewardCount=5`（`reward-track/items` 返回 5 个 `Unselected` 奖励：神秘图标、残月之肃、海克斯宝箱和钥匙、神秘图标、英雄魔法引擎）以及 `巨星之路` `unclaimed=1`；真实响应结构已用于解析实现与单测样例。
  - 模拟 LCU 无界面端到端冒烟（`claim_overview` → `claim_all`）：总览返回 4 项（event 1 + mission 1 + grant 2），一键领取按顺序发送 `CLAIM_EVENT mock-event-1`、`CLAIM_MISSION mock-mission-1 {"rewardGroups":["Reward_Group_0"]}`、`CLAIM_GRANT mock-grant-1 {"grantId":"mock-grant-1","rewardGroupId":"mock-rg-1","selections":["mock-reward-1","mock-reward-2"]}` 与第二条赠礼请求，结果 `claimed=4 failures=0`，随后重新读取总览为 0 项。
  - 未在真实账号上点击领取（避免消耗你的真实奖励）；领取按钮由你确认后手动点击即可。
- **第 4 轮新需求验证（自动接受持久化 · 对局结束刷新 · 当前对局详情）**：
  - **自动接受持久化**：在隔离的 `APPDATA` 中预先写入 `auto_accept: true`，启动 Air 不做任何点击；模拟 LCU 进入确认对局（`ReadyCheck`）后 3ms 内收到 `POST /lol-matchmaking/v1/ready-check/accept`（日志 `ACCEPT ReadyCheck`），退出后 `settings.json` 仍为 `auto_accept: true`——证明重启后设置自动加载并发送给后台服务；设置页与小窗开关共用该字段（前一轮已点击验证写入）。
  - **对局结束自动刷新**：模拟 LCU `finish` 模式启动于 `InProgress`，9 秒后把本场对局加入战绩并把阶段切到 `WaitingForStats`（WS 推送）：日志显示阶段推送 `16.820` 后 `16.823`（3ms）即重新请求 `MATCHES mock-puuid-0001`，没有等待 8 tick 轮询；`phase_needs_history_refresh` 单测覆盖 `InProgress/Reconnect/GameStart` 与 `WaitingForStats → PreEndOfGame → EndOfGame → None/Lobby` 每次切换。首页 / 查询页 / 当前对局页的“刷新”按钮：首页与当前对局页发送 `RefreshNow`（立即重拉并清空玩家缓存、按钮显示“刷新中…”约 1.2 秒），查询页重载当前玩家；截图确认首页资料卡右侧与当前对局页头部出现“刷新”按钮。
  - **当前对局页面**（本地模拟 LCU + 截图验证）：`live` 模式（`InProgress`）显示“双方十人”：我方 5 人 + 敌方 5 人，每位含英雄图标、名称 #标签、段位与胜点、等级、近 10 场胜负 / 胜率 / 平均 KDA，10 人在 1320×860 窗口内完整显示（`live-game.png`）；`lobby` 模式显示“房间队友 3 人”（头像、段位、近期战绩，`live-lobby.png`），日志确认只为房间内 3 名成员请求资料 / 战绩；`champ` 模式显示“双方阵容”：我方 5 人含位置 / 英雄 / 段位 / 战绩，敌方为 5 个“对手 1–5 · 选人阶段隐藏”占位且不发起对手资料请求（`live-champselect.png`）。真实对局（`InProgress`）只读探测确认 `/lol-gameflow/v1/session` 的 `teamOne/teamTwo/playerChampionSelections` 与敌方 PUUID 的资料 / 段位 / 战绩接口均可读（10 名真实玩家），本轮未在真实对局中重复截图（测试期间用户正在全屏对局）。
  - **玩家点击跳转**：玩家行与小窗选人队友行复用前几轮已真实验证过的 `open_query_puuid`（对局详情 / 搜索结果跳转查询页）；本轮因真实客户端处于全屏对局无法安全注入合成点击，未对“当前对局”行做鼠标点击复核（代码路径与对局详情点击玩家完全相同）。
  - **单元测试**：共 59 个通过（air-lcu 45：新增大厅 / 选人隐藏敌方 / 对局中双方队伍的名单解析测试与阶段刷新规则测试；air-ui 3；air-app 11：新增当前对局页面别名 / 玩家摘要测试与自动接受设置序列化往返测试）。
- **真实客户端端到端实测（海克斯大乱斗自定义选人）**：真实客户端在线空闲时，在 Air「对局小窗」页面依次点击“创建自定义乱斗房间”“进入选人阶段”，自动脚本在选人窗口内完成小窗点击并核对 LCU 状态：
  - 创建房间（Air 页面按钮）：客户端创建自定义房间“<游戏名>的对局”，`gameMode=KIWI`、`mapId=12`、`queueId=3270`、`customMutatorName=AllRandomPickStrategy`、`isCustom=true`，阶段变为 `Lobby`。
  - 进入选人（Air 页面按钮）：约 15.5 秒后随机到英雄并进入最终确认阶段（`timer=FINALIZATION/30000`、champ=105 潮汐海灵、`selectedSkinId=105003`、备战席 `[518, 26]`、`rerollsRemaining=0`）。
  - 贴附定位：真实客户端窗口为 `480,245,1600×900`，小窗窗口为 `2080,245,340×900` —— 右侧间距 `gapRight=0`、顶部对齐 `topDelta=0`、高度一致 `heightDelta=0`，小窗可见且不占任务栏。
  - 真实内容：小窗显示潮汐海灵英雄图标、备战席 2 个真实英雄图标（万花通灵等）、2 款已解锁皮肤（潮汐海灵 / 海牛猎手 菲兹）及真实皮肤原画缩略图；真实数据下不再出现“英”占位。
  - 皮肤单击切换：点击未选中的皮肤格（小窗客户区 70,331）一次，`/lol-champ-select/v1/skin-selector-info.selectedSkinId` 由 `105003` 变为 `105000`，小窗高亮切到“潮汐海灵”并在底部提示“已切换皮肤”。
  - 备战席单击换英雄：点击备战席第 1 格（50,217）一次，本地英雄由 `105` 变为 `518`（万花通灵），备战席刷新为 `[105, 26]`，皮肤区刷新为万花通灵的可用皮肤，底部提示“已切换英雄”。
  - 收尾与经验：调用 `POST /lol-lobby/v1/lobby/custom/cancel-champ-select` 后阶段短暂显示 `None`，但该接口**并没有阻止自定义对局在选人计时结束后启动**（本次约 25 秒后进入对局）；由于无法向提权的游戏窗口注入输入，只能让该单人自定义对局挂机，约 3 分钟后客户端因玩家闲置自动结束回到 `None`，随后手动结束了残留的游戏进程。因此“进入选人阶段”后请按客户端正常流程完成选人并进入对局；只想取消请使用客户端的离开 / 退出按钮。
  - 实测中发现并修复：小窗此前不会为选人阶段的当前英雄 / 备战席下载方形图标（真实客户端显示“英”占位），现已在 `mini.rs` 按需从 LCU 拉取并缓存后重绘；`Lobby` 阶段的阶段徽标由“空闲”改为“房间”。
- **对局小窗 + 自定义房间接口验证（真实客户端）**：
  - 自定义乱斗房间：通过反查客户端 `rcp-fe-lol-parties` 的 WAD 资源确认界面实际发送的请求体包含顶层 `queueId`、`customGameLobby.hidePublicly`、`configuration.spectatorDelayEnabled`、`aramMapMutator` 等字段——缺少这些字段时 `POST /lol-lobby/v2/lobby` 返回 `INVALID_LOBBY`；补齐后由 Air 页面按钮成功创建（已封装为 `custom_lobby_body` 并有单测）。
  - 限制探明：`GET /lol-lobby/v2/lobby/custom/available-bots` 在自定义海克斯大乱斗返回空数组，向 `POST /lol-lobby/v1/lobby/custom/bots` 发送多组参数均返回 400 —— 该模式不支持通过接口添加人机；`{"queueId":450}` 等普通队列大厅可创建（仅用于诊断后立即删除，未用于排队）。
  - 模拟 LCU 侧继续覆盖：状态提示、重随次数与重随动作、确认对局的接受 / 拒绝（真实客户端本次 `rerollsRemaining=0`，未点验重随；真实 ReadyCheck 未点验）。
- **选用阶段无法选择 · 修复验证**：真实 5v5 海克斯大乱斗的“选择你的英雄”阶段（选用阶段，客户端显示两张候选英雄卡）此前在小窗里只显示“尚未选择英雄 / 备战席 0 位”，无法选择——原因是在该阶段候选英雄不在 `benchChampions`，而来自 `/lol-lobby-team-builder/champ-select/v1/subset-champion-list`，选中需要完成本地玩家未完成的 pick 动作（`PATCH /lol-champ-select/v1/session/actions/{id}`）。修复后：
  - 在扩展模拟 LCU 的 `pick` 模式下验证：小窗显示“尚未选择英雄 · 选用阶段 · 请选择一位英雄”，并出现“选择英雄 · 2 位可选 · 点击一次即可选用”卡片（九尾妖狐 / 虚空之女，真实图标），皮肤区显示“选择英雄后可选 / 选择英雄后即可在此切换皮肤”（见 `mini-pick-stage.png`）。
  - 单击“九尾妖狐”卡片一次：模拟服务记录 `PICK 103 completed=true type=pick`，随后切到最终确认阶段并刷新为九尾妖狐及其皮肤 / 备战席。
  - 期间修正了 pick 动作的 JSON 字段名（LCU 动作用 `id` 而不是 `actionId`），否则 `pick_action_id` 恒为 0、不会出现候选卡片。
- **小窗自动接受对局开关（验证）**：确认对局面板与房间 / 匹配面板新增“自动接受对局”开关（见更新后的 `mini-ready-check.png`，图中开关已开启并显示“已接受对局”）。在扩展模拟 LCU 的确认对局阶段用真实鼠标点击小窗开关一次：开关变为开启状态（强调色），`settings.json` 的 `auto_accept` 由 false 写为 true，后台服务随即发出 `ACCEPT ReadyCheck`（模拟服务记录到接受请求），面板变为“已接受对局 / 等待其他玩家确认，仍可拒绝本局。”；主窗口设置页与小窗共用同一 `auto_accept` 设置与 `SetAutoAccept` 命令，状态保持同步。
- **单元测试**：`.\scripts\dev.ps1 test -p air-lcu -p air-ui -p air-app` 共 66 个通过（air-lcu 50：客户端发现 / lockfile 与命令行解析 / 原生进程探测 / 提权隐藏命令行识别 / 模型与对局详情映射 / `teams[].win` 兼容字符串 / 队列名称映射 / 段位解析与文案 / 统计 / 模拟数据 / CDN 素材路径 / 皮肤轮播解析（只保留已解锁未禁用皮肤与炫彩）/ 自定义房间请求体字段（queueId、mutators.id、mapId、hidePublicly、spectatorDelayEnabled、aramMapMutator）/ 确认对局状态解析 / 选人实时状态规则（备战席、选用阶段候选与选择规则）/ 大厅名单、选人隐藏敌方与对局中双方十人的名单解析 / 对局结束与结算阶段链的刷新规则 / 奖励领取总览解析（待选赠礼、任务选择奖励、活动未选奖励、默认选项上限与合成摘要）/ 海克斯大乱斗强化符文解析与目录映射（playerAugment 过滤、中文名 / 稀有度 / 图标路径）/ 对局结束延迟重试规则（新对局出现即停止、否则消耗重试次数）/ Riot Client lockfile 与别名响应解析 / 搜索输入解析 / WebSocket 帧解析 / 英雄名映射 / 素材缓存与皮肤缓存路径；air-ui 3：三套主题 token 完整性与往返；air-app 13：格式化辅助、统计与连胜、筛选组合、页面别名（含 live / game / ongoing / current 与 mini / assistant / helper）与主题辅助、当前对局玩家段位与近期战绩摘要、小窗跟随客户端置顶状态、十人详情伤害占比（占本队、最大余数法取整、队内合计 100%）、设置迁移与最近查询上限、自动接受设置序列化往返（迁移不重置）、小窗默认开启与关闭持久化、小窗停靠矩形计算（右侧贴附 / 左侧回退 / 工作区裁剪 / 高 DPI / 过小窗口拒绝））。
- **构建**：Windows 11 + Rust 1.97.1 + MSVC 14.44 下 debug 与 release（fat LTO）均编译通过；release exe 18,636,288 字节（17.8 MB），已覆盖桌面 `Air.exe`（SHA-256 `6EA32FC2A7535955601D56A4347ED8AA253B2A27EECCAA9B4F54EF515FAB9CB8`，与构建产物一致；已启动新进程 PID 45588；本次更新为房间阶段也统一使用竖卡网格（`live_room_section`，每行 5 张、房间平均胜率 / 平均 KDA、缺位补占位卡），并删除旧的横向卡片代码；同时包含全局字体 / 图标尺度上调、当前对局页自适应缩放与小窗修复）。
- **真实客户端端到端验证（真实客户端）**：本机英雄联盟客户端由 WeGame 以管理员权限启动（`LeagueClientUx.exe` 提权、`lockfile` 为 0 字节），Air 以普通用户权限运行：
  - 发现与连接：原生接口读到客户端端口与令牌，HTTPS REST 正常返回，WebSocket 连接成功；连接正常时首页、查询页、设置页均不显示任何连接状态信息。
  - 我的战绩：读取到真实召唤师资料与当前赛季段位（单双排位翡翠 I · 85 胜点，最高钻石 II，27 胜 20 负；灵活组排未定级 · 定级赛进行中）；最近对局一次读到 30 场（15 胜 15 负、平均 KDA 3.94），由 3 场单双排位、26 场极地大乱斗（腾讯 `queueId=2400 / gameMode=KIWI`）与 1 场训练模式（3140 / PRACTICETOOL）组成，模式筛选显示 3 / 26 / 1，英雄筛选按出场次数排列；真实对局详情展示 10 名真实玩家的英雄、技能、装备图标（来自 LCU 本地素材）、KDA、补刀 / 经济、伤害条与队伍合计。测试中另一次请求时 LCU 只返回了 21 场（10 胜 11 负）的缓存，随后恢复为 30 场，说明返回条数由客户端缓存决定，Air 按实际返回展示。
  - 战绩查询（真实数据）：模糊查询 3 个汉字返回 15 条跨区候选，其中 1 条属于当前大区并成功加载其真实主页（等级、段位“未定级 · 定级赛进行中 · 还差 5 场”、0 场对局状态与最近查询记录写入均正常）；以 `名称#标签` 精确查询本地账号后自动跳回“我的战绩”；查询属于其他大区的同名 `名称#标签` 时显示“未在当前大区找到该玩家：该 Riot ID 属于其他大区，或尚未在本区登录”；在对局详情中点击另一名玩家，成功跳转到“战绩查询”并加载该玩家的真实资料、段位（钻石 II · 35 胜点）、近期表现与最近对局。
  - 接口诊断：Riot Client `aliases/v1/lookup` 对 3 字符中文名称返回 15 条候选（当前大区命中 1 条）、对 2 字符中文名称返回空数组、对 `gameName` + `tagLine` 返回唯一结果；LCU `/lol-summoner/v1/alias/lookup` 对本地账号返回 PUUID、对其他大区账号同样返回 PUUID、对不存在账号返回空 `puuid`（作为精确查询的回退路径已实测）。
  - release 版冒烟：release 构建在真实客户端下模糊查询成功打开玩家主页，首页展示 30 场真实对局与段位卡。
  - 说明：测试时客户端处于空闲阶段，选人助手与自动接受仍由本地模拟 LCU 验证。
- **演示模式与交互验证（`AIR_DEMO=1`）**：浅白首页（1320×860）正常；点击首场对局卡片原位展开十人详情（真实物品 / 技能图标，表头不换行，蓝方 / 红方分组与合计正常）；查询页空状态、多结果（搜索“星” → 3 位候选）、单结果自动打开玩家主页（搜索“雾雨”）、从详情点击玩家跳转查询页、最近查询标签点击、设置页三张主题卡片与点击切换均正常；三套主题（浅白 / 星籁夜场 / 海克斯科技）首页截图均正常。
- **输入验证**：用真实 `SendInput`（`KEYEVENTF_UNICODE`）键入中文“星籁”成功写入输入框并显示；Ctrl+V 粘贴“星”成功；Enter 在空输入时显示“请输入玩家名称、名称#标签或 PUUID”，有效输入时触发查询；输入变化会清除上一条错误提示。
- **启动搜索修复验证**：带 `--search <名称>` 启动时，在真实客户端下不再误走演示数据（此前首快照未到达时查询会落到演示名册而显示“没有找到匹配的玩家”），现等首个快照后按 LIVE 查询；`--search` 在演示模式下仍按演示名册搜索。
- **托盘回归**（新 1320 宽窗口坐标）：点击关闭按钮后进程存活（`ALIVE_AFTER_CLOSE=True`）、窗口隐藏（`VISIBLE_AFTER_CLOSE=False`）；托盘图标消息触发后窗口恢复（`VISIBLE_AFTER_SHOW=True`）；托盘菜单“退出”后进程退出（`EXITED_AFTER_QUIT=True`）。
- **模拟 LCU 端到端验证**（本地自签 HTTPS + WebSocket 服务，接口路径与 JSON 结构与真实客户端一致）：
  - 选人阶段：服务端推送阶段与选人会话后，主页左栏显示“选人助手 · 我方阵容”，5 名队友的位置、英雄图标、最近 5 场胜率与 KDA 正常展示（见 `champselect-light.png`）。
  - WebSocket 订阅与阶段切换：握手成功并收到服务端回显的订阅帧 `[5,"OnJsonApiEvent"]`，阶段从 Lobby 切到 ChampSelect / ReadyCheck 时界面随之刷新。
  - 自动接受：`auto_accept=true` 下服务端推送 `/lol-matchmaking/v1/ready-check` 事件后收到 `POST /lol-matchmaking/v1/ready-check/accept`，界面显示“已自动接受对局”。
  - 为小窗扩展了模拟服务：完整选人会话（备战席 / 重随次数 / 阶段 / 皮肤开放）、皮肤轮播（含未拥有 / 已禁用 / 炫彩）、皮肤选择器、可换英雄列表、`PATCH my-selection` 记录 `SKIN`、备战席交换记录 `SWAP`、重随记录 `REROLL`、确认对局状态与 `ACCEPT` / `DECLINE` 记录，以及皮肤瓦片资源路径；以上均通过真实 HTTP 请求与日志核对。
- **菜单分组与小窗页面验证**：侧栏按 战绩（我的战绩 / 战绩查询）/ 助手（对局小窗）/ 系统（设置）分组展示；“对局小窗”页面在模拟 LCU 选人阶段显示“当前阶段：英雄选择 / 小窗状态：已贴附在客户端右侧”（见 `mini-page.png`）；演示模式下小窗保持隐藏（枚举可见窗口找不到小窗）。
- **对局小窗验证（本地模拟 LCU + 真实客户端窗口停靠）**：
  - 停靠：应用读取到本机真实客户端 `RCLIENT` 窗口（其本机空闲阶段），小窗窗口矩形为 `2080,245,340×900`——紧贴客户端右边缘、高度与客户端一致；去掉标题栏边框后可视内容区 324×892；桌面截图确认小窗位于客户端右侧而非覆盖客户端（仅用于验证的桌面截图保存在 `%TEMP%`，未放入文档）。
  - 选人阶段交互（真实鼠标点击小窗）：点击皮肤预览格 → 模拟服务记录 `SKIN 147001`，小窗高亮新皮肤并在底部反馈“已切换皮肤”；点击备战席第 3 个英雄格 → 记录 `SWAP 99`，当前英雄与备战席随即刷新；点击“重随” → 记录 `REROLL`，重随次数 2 → 1、当前英雄切换为九尾妖狐（`mini-champ-select.png` 为操作前状态；重建后的操作后状态见验证记录）；每个动作后界面均按 `RefreshNow` 拉取的新快照刷新。`重随并取回` 与禁用/已选瓦片的置灰逻辑已实现，未逐一鼠标点验。
  - 确认对局阶段交互：点击“拒绝对局” → 记录 `DECLINE ReadyCheck`，界面变为“已拒绝对局”并启用接受；点击“接受对局” → 记录 `ACCEPT ReadyCheck`，界面变为“已接受对局 / 等待其他玩家确认，仍可拒绝本局。”、接受按钮置灰、底部反馈“已接受对局”。
  - 主题与开关：`--theme starlight` 启动时小窗同步为暗色主题；在“对局小窗”页面点击“启用对局小窗”开关两次，小窗可见性依次为 True → False → True（同一进程内真实收起与恢复）；演示模式下小窗不出现。托盘回归仍通过（关闭隐藏、托盘恢复、托盘退出）。
  - release 版冒烟：用 release 可执行文件连接模拟 LCU 选人阶段，小窗正常出现；点击皮肤“经典”格记录 `SKIN 147000`，点击备战席第 3 格记录 `SWAP 99`，界面同步切换到对应英雄与皮肤并在底部提示“已切换英雄”。
- **文档截图**（`docs/screenshots/`，共 15 张，全部与当前侧栏 / 页面一致）：`home-light.png`（含新增的“刷新”按钮）、`home-light-detail.png`、`query-player.png`、`query-results.png`、`home-starlight.png`、`home-hextech.png`、`settings-light.png`（演示数据）以及 `champselect-light.png`、`live-lobby.png`（当前对局 · 房间队友）、`live-champselect.png`（当前对局 · 选人阶段，敌方隐藏占位）、`live-game.png`（当前对局 · 对局中双方十人）、`mini-page.png`（含“自定义对局 · 海克斯大乱斗”卡片）、`mini-champ-select.png`、`mini-pick-stage.png`（选用阶段候选英雄卡）、`mini-ready-check.png`（自动接受对局开关已开启并显示已接受对局）（本地模拟 LCU；小窗截图为 340×900 / 340×720 窗口区域）；所有截图均使用演示或模拟数据。
- **历史验证（沿用）**：筛选与分页真实鼠标点击（早期“加载更多”展开 14 场、模式与英雄组合筛选与清除；现已改为每页 10 场的分页与右侧固定页码栏）、三套主题点击切换并持久化、普通权限下管理员检测与连接诊断界面。资源占用未重新采样。

## 已知限制

- **对局小窗的真实客户端验证范围**：真实客户端已完成「创建海克斯大乱斗自定义房间 → 进入选人 → 贴附定位 → 单击切换皮肤 → 备战席换英雄 → 取消选人」全链路实测（见“已验证”），真实客户端的 `skin-carousel-skins`、`skin-selector-info`、`bench/swap`、皮肤瓦片资源路径均已实测可用。**选用阶段选择英雄**（`subset-champion-list` + `PATCH actions/{id}`）依据客户端插件实际代码与 LeagueAkari 同款调用实现，并在扩展模拟 LCU 上验证，但修复后尚未在真实 5v5 海克斯大乱斗选用阶段复核（当时真实对局无法复现选人）。尚未在真实客户端上实测的场景还有：重随 / 重随并取回（本次账号 `rerollsRemaining=0`，重随按钮未出现）、多人征召选人（`benchEnabled=false` 时只展示当前英雄与皮肤）、真实 ReadyCheck 阶段的小窗接受 / 拒绝与自动接受开关（由本地模拟 LCU 端到端验证，真实客户端的确认对局界面尚未实机点验）。
- **自定义乱斗房间的限制**：目前只适配腾讯版自定义「海克斯大乱斗」（queueId 3270 / gameMode KIWI / mapId 12）；创建时若当前已在房间会先离开旧房间；自定义海克斯大乱斗不支持通过接口添加人机（`available-bots` 返回空数组、`custom/bots` 返回 400），因此“创建自定义乱斗房间”得到的是单人 / 好友房而不是人机局；召唤师峡谷自定义队列（3260–3262）与 3280 未做适配；若客户端改版调整 `customGameLobby` 字段，创建可能再次返回 `INVALID_LOBBY`（界面会显示失败原因）。另外实测 `/lol-lobby/v1/lobby/custom/cancel-champ-select` 不能可靠取消自定义选人（仍会在计时结束后进入对局），Air 只负责“创建房间 / 进入选人 / 离开房间”，未提供取消选人或秒退按钮；进入选人后请按客户端正常流程进行。
- **当前对局的限制**：选人阶段客户端会隐藏对手（`theirTeam` 无真实 PUUID），Air 不做去混淆，只显示 5 个“对手 N”占位；对手战绩需要进入对局后查看。房间 / 匹配 / 确认对局阶段共用 `GET /lol-lobby/v2/lobby` 的成员列表，若该阶段客户端不返回房间（例如匹配队列或接口 404），页面显示“正在读取房间信息”占位，可点击刷新重试。对局中名单来自 `/lol-gameflow/v1/session` 的 `gameData`，若客户端未提供队伍数据则回退占位。首次遇到一批玩家时后台会为每人读取资料、段位与最近 10 场并缓存（10 人约 30 个本地请求，通常在一秒内完成，期间界面保持上一帧/占位）；后续每轮只重读名单。该页面为主窗口专用，小窗未加入双方阵容面板。
- **领取工具的限制**：只领取“任务选择奖励 / 活动通行证 / 待选赠礼”，不处理战利品开箱、分解、合成或升级（需要时请在客户端战利品页手动操作）；多选一或超出上限的奖励默认按接口顺序取前 N 项，不会智能判断皮肤 / 英雄价值，想自己挑选时请在客户端手动选择；领取动作不可撤销（奖励由客户端直接发放），点击前请确认列表中的“将领取：…”；`/lol-missions/v1/missions` 响应约 1.7 MB，读取时会短暂占用本地请求；本轮未在真实账号上执行领取（只读总览已验证，领取请求链路在模拟 LCU 上验证），领取工具页面也未在真实客户端实机点验（开发期间账号处于全屏对局中）。
- **海克斯大乱斗海克斯展示的限制**：只在**对局历史详情**中展示每位玩家本局携带的海克斯，不提供局内实时海克斯面板；客户端 `cherry-augments.json` 的 `summaryDescription` 为空（无本地中文说明），因此只显示图标、中文名与稀有度配色，不显示效果描述；个别旧对局或客户端版本未写入 `playerAugment*` 时不显示海克斯行；图标从 LCU 本地素材（或演示模式下的 CommunityDragon）下载缓存为 `augment-v2-{id}.png`（v2 前缀用于隔离旧版本/测试遗留的错误图标缓存），缺失时回退为首字占位；演示模式的经典对局不带海克斯，只有极地大乱斗对局附带演示海克斯。
- **领取工具图标与刷新限制**：奖励图标只从客户端本地 `assets` 路径读取（`/lol-game-data/assets/...` 且为 PNG/JPG/WebP），SVG 图标（部分活动 `navBarIcon`）与外链图标会回退首字占位；打开页面时一次性下载全部可见奖励图标，图标很多时首次显示会稍慢。
- **内嵌对局详情的高度**：详情改为「对局详情 / 数据对比 / 时间线」标签页后，单次只显示一个视图；默认 1320×860 窗口下「对局详情」标签的十人 + 海克斯接近一屏（数据对比的十人伤害图与时间线事件列表需要滚动查看）；窗口高度低于约 820（最小窗口 700）或玩家海克斯特别多导致换行时仍需在内容区滚动。
- **战绩刷新时机**：依赖客户端的历史战绩接口（`/lol-match-history/v1/products/lol/{puuid}/matches`）本身更新；若客户端在结算后较长时间仍未写入新对局，Air 的重试与 20 秒定时轮询会在客户端更新后的下一次拉取中显示（最长约 60 秒的重试窗口，手动刷新约 16 秒重试窗口）；实测客户端不存在可用的 v2/v3 或强制刷新接口。
- **对局小窗的限制**：选用阶段仅在 `timer.phase == BAN_PICK`、尚无当前英雄、存在本地玩家未完成 pick 动作且 `subset-champion-list` 非空时显示候选卡片；候选列表与选择动作字段若随客户端改版变化，界面会显示选择失败原因并保留原状态。自动接受开关与设置页“自动接受对局”是同一设置；开启后每次确认对局只自动接受一次，离开确认阶段后重置。只展示已解锁且未禁用的皮肤与炫彩（未拥有 / 禁用皮肤不显示），不支持预览未拥有皮肤；“重随并取回”在重随后固定等待 80ms 再请求对原英雄的备战席交换，若客户端响应较慢可能被抓回失败（以客户端实际结果为准，界面会重新同步快照）；皮肤预览图首次看到某个英雄时需从 LCU 本地读取（每张一个请求，失败则显示“加载中”占位）；小窗的层级跟随英雄联盟客户端：客户端置顶时小窗置顶，客户端是普通窗口时小窗为普通窗口层级（置于客户端正上方，可能被其他前台应用覆盖），不再强制始终置顶；可用“对局小窗”页面开关或小窗右上角 ✕ 收起。
- **LCU 战绩分页上限**：实测真实客户端对 `begIndex` / `endIndex` 不敏感，一次只返回客户端缓存中的最近对局（同一天实测出现过 30 场与 21 场两种结果，之后恢复 30 场）。因此分页是客户端分页（一次拉取 30 场、每页展示 10 场，最多约 3 页），无法继续翻到更早的历史对局；更早记录需要等待客户端缓存或后续接入官方 Match-V5 接口。
- **模糊查询依赖 Riot Client**：Riot Client 未运行或 lockfile 不可读时无法模糊查找（界面会提示改用 `名称#标签` 或 PUUID）；精确 `名称#标签` 此时会自动回退到 LCU 的 `alias/lookup`，PUUID 查询不依赖 Riot Client。
- **模糊查询的范围与最小长度**：Riot 的 `aliases/v1/lookup` 对部分 2 字符中文名称返回空数组（实测 2 字 → 0 条、3 字 → 15 条），界面提示建议至少输入 3 个字符；候选覆盖全部大区：选择“当前大区”时 Air 只保留当前大区的玩家，选择其他大区或“全部大区”时改用 SGP 批量校验并展示跨区结果；最多检查前 200 条候选、返回 24 位（界面显示前 16 位），极其常见的名称若本区玩家排在 200 条之后可能查不到；跨区候选逐条校验，候选很多时耗时相应增加（6 个并发请求）。
- **跨区查询**：在“查询大区”中选择目标大区或“全部大区”即可跨区查询资料、战绩与对局详情（含峡谷之巅与隐藏战绩）；跨区玩家段位因 SGP shard 校验限制暂不可用，界面显示“跨区 / 段位数据暂不可用”。
- **中文输入法**：输入框实现了 GPUI `EntityInputHandler` 的插入、预编辑（composing）与删除，并通过 `SendInput` Unicode 直输与 Ctrl+V 粘贴验证；但尚未在真实微软拼音等 IME 下人工验证候选窗交互，`bounds_for_range` 目前返回输入框整体区域，候选窗位置可能不够精确；也不支持在已有文本中间插入或选区编辑。
- **最近查询**：只在成功打开过玩家主页后记录（最多 8 条），点击历史按 PUUID 直接查询；切换游戏账号或大区后，旧历史可能提示未在当前大区找到该玩家。
- **段位卡范围**：只读取并展示 `RANKED_SOLO_5x5`（单双排位）与 `RANKED_FLEX_SR`（灵活组排），忽略 `queueMap` 中的 `JADE_RANKED_SOLO_5x5`、`RANKED_TFT`、`RANKED_PREMADE_5x5` 等其它队列；段位与对局列表在进入 / 离开对局、结算链每次阶段切换以及手动刷新时立即重拉，另有每 8 tick 刷新；若客户端在整个结算阶段不推送 WebSocket 事件且连接中断，则最多滞后一个轮询周期（2 秒 / 20 秒）。大师及以上段位（超凡大师 / 傲世宗师 / 最强王者）已用模拟段位截图目检，真实账号当前未处于这些段位；查询他人时通过 `/lol-ranked/v1/ranked-stats/{puuid}` 读取段位，个别玩家该接口失败时回退为两条“未定级”。
- **模式名称依赖已知队列映射**：不在映射表中的新模式会显示为“其他模式”（仍可筛选）；腾讯客户端的部分队列（如 2400/KIWI、3140/PRACTICETOOL）按实测结果补充，后续若出现新 queueId / gameMode 需要继续扩充 `queue_label`。
- **真实客户端阶段覆盖**：已在真实海克斯大乱斗自定义选人阶段验证选人助手数据、对局小窗贴附与换英雄 / 皮肤、WS 事件驱动刷新；对“当前对局”页，真实 5v5 海克斯大乱斗 `InProgress` 阶段只读探测确认 `gameData.teamOne/teamTwo/playerChampionSelections` 与 10 名真实玩家（含敌方）的资料 / 段位 / 战绩接口均可读，但真实房间 / 选人 / 对局中的页面截图与点击未在真实客户端复核（页面与数据管线由扩展模拟 LCU 验证，测试时用户正在全屏对局）。仍仅由本地模拟 LCU 验证的有：确认对局（ReadyCheck）阶段的自动接受与小窗接受 / 拒绝、房间 / 匹配阶段面板、多人选人情况。
- **自动化与系统集成的验证范围**：自动接受、选人助手仅在本地模拟 LCU 上验证；托盘通过窗口消息脚本验证（未人工核对托盘图标外观）；自动接受的 ToS / 封号风险由使用者自行承担。
- **管理员重启未做真实 UAC 点击测试**：避免在自动化测试中弹出 UAC 对话框；代码路径为 `ShellExecuteW("runas")`，仅在普通权限下验证了权限检测、界面展示与原生免提权连接。
- **WebSocket 订阅了全部 `OnJsonApiEvent`**（`[5,"OnJsonApiEvent"]`），再在本地过滤关心的 4 类 URI；真实客户端事件密集时会对每个文本帧做 JSON 解析后再丢弃，目前未按 URI 分频道订阅，也未测量真实客户端上的事件流量开销。
- **素材首次使用需要联网下载**（LIVE 优先走本地 LCU，演示模式走 CommunityDragon）；离线且缓存缺失时回退渐变首字母。演示模式依赖 CommunityDragon 返回的物品 / 技能索引（`items.json` / `summoner-spells.json`），首次下载失败时对应图标显示为空槽。
- **普通权限读取提权客户端依赖 `NtQueryInformationProcess(ProcessCommandLineInformation)`** 这一未公开的 Windows 接口：若未来 Windows 更新导致其失效，会自动回退到 WMI 查询，或在连接诊断中提示以管理员身份重启。
- **仅支持 Windows 10/11**；Linux / macOS 未适配自绘标题栏、原生托盘与管理员权限逻辑。
- **主窗口 + 对局小窗两个窗口**（小窗为工具窗口，不在任务栏显示）；暂未提供开机自启与全局快捷键；未重新采样 release 资源占用（空闲 CPU 约 2–3% 单核、工作集约 88 MB）。

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
