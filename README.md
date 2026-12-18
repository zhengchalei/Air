<p align="center">
  <img src="docs/icon.png" width="120" height="120" alt="Air 图标" />
</p>

<h1 align="center">Air</h1>

<p align="center">
  轻量、好看的英雄联盟战绩助手 —— 原生 Windows 桌面应用，使用 Rust + GPUI 编写
</p>

<p align="center">
  <a href="https://github.com/zhengchalei/Air/releases/latest"><img src="https://img.shields.io/github/v/release/zhengchalei/Air?style=flat-square" alt="最新版本" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/zhengchalei/Air?style=flat-square" alt="开源协议" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4?style=flat-square" alt="平台" />
  <img src="https://img.shields.io/badge/Rust-2024-orange?style=flat-square" alt="Rust" />
  <a href="https://github.com/zhengchalei/Air/stargazers"><img src="https://img.shields.io/github/stars/zhengchalei/Air?style=flat-square" alt="Stars" /></a>
</p>

Air 是一个**非官方、开源的英雄联盟客户端助手**（前身 **Aria**），通过读取本地英雄联盟客户端（LCU）、Riot Client 与腾讯 SGP 的公开只读接口，提供战绩查看、跨区查询、对局详情、对局助手与奖励领取等功能。应用**不读取内存、不修改游戏文件、不上传账号数据**，所有令牌仅保存在内存中用于本地请求。

## 截图

| 我的战绩 · 浅白（默认） | 我的战绩 · 星籁夜场 |
| --- | --- |
| ![我的战绩 · 浅白](docs/screenshots/air-home.png) | ![我的战绩 · 星籁夜场](docs/screenshots/air-home-dark.png) |

| 战绩查询 · 跨区 / 峡谷之巅 | 玩家主页 · 多标签页 |
| --- | --- |
| ![战绩查询](docs/screenshots/air-query.png) | ![玩家主页](docs/screenshots/air-player.png) |

**十人对局详情**（点击任意对局卡片原位展开，含「对局详情 / 数据对比 / 时间线」三个标签页）：

![十人对局详情](docs/screenshots/air-detail.png)

| 数据对比 | 时间线 |
| --- | --- |
| ![数据对比](docs/screenshots/air-comparison.png) | ![时间线](docs/screenshots/air-timeline.png) |

> 以上截图均来自内置的 `--demo` 演示模式，内容全部为虚构演示数据；更多功能截图见 [开发笔记](docs/DEV_NOTES.md)。

## 功能特性

### 我的战绩

- 资料卡：头像、Riot ID、等级、区服、单双排位 / 灵活组排段位卡（官方段位徽章、胜点 LP 进度条、胜负场与胜率）。
- 近期表现与筛选：胜率、近 10 场走势、平均 KDA、伤害 / 承伤 / 转化率 / 经济占比、常用英雄；按胜负、模式、英雄筛选。
- 最近对局：每页 10 场分页；卡片展示胜负、模式、英雄与召唤师技能、KDA、伤害与经济占比、装备与多杀徽章、对局平均段位、回放下载 / 播放。
- 内嵌十人详情：按蓝 / 红方展示十人记分板，悬浮查看装备、召唤师技能、海克斯的完整中文说明；支持数据对比与分钟级时间线 / 打野节奏分析。

### 战绩查询

- 支持 **Riot ID（名称#标签）精确查询**、**名称模糊搜索** 与 **PUUID 查询**；多标签页保留不同玩家，支持收藏与最近查询。
- **跨区 / 峡谷之巅 / 隐藏战绩**：查询页可选择「当前大区 / 全部大区 / 艾欧尼亚 / 黑色玫瑰 / 联盟一区~五区 / 峡谷之巅 / 体验服」。跨区查询通过本地客户端令牌直连腾讯 SGP 数据源，加载跨区玩家资料、30 场战绩、十人对局详情与时间线；隐藏生涯账号同样可查。
- 跨区玩家段位因 SGP shard 校验限制暂不可用，界面显示「跨区 / 段位数据暂不可用」（不影响战绩、详情与时间线）。

### 对局助手

- **当前对局**：房间、英雄选择、对局中阶段展示双方阵容、近期胜率 / KDA 与常用英雄。
- **对局小窗**：贴附在英雄联盟客户端右侧的紧凑侧栏；对局中展示海克斯大乱斗 / 极地大乱斗英雄平衡数据，选人阶段支持点选英雄、切换皮肤与炫彩、备战席换英雄、重随与候选英雄选择。
- **领取工具**：一键汇总并领取任务奖励、通行证 / 活动奖励与待选赠礼。
- **一键自定义海克斯大乱斗房间**：创建自定义房间、进入选人、离开房间。
- **自动接受对局**：可选开关，确认对局阶段自动接受一次。
- **自动点赞队友**：对局结束后自动读取客户端点赞选票，按 KDA（击杀 + 助攻 / 死亡）从高到低给队友用尽票数，跳过机器人玩家；默认开启，可在设置中关闭。

### 体验

- 三套主题：**浅白**（默认）、**星籁夜场**、**海克斯科技**，即时切换并持久化。
- 自定义无边框窗口、原生 Win32 系统托盘（关闭最小化到托盘）与管理员权限兜底重启。
- **离线演示模式**：无需登录客户端即可预览界面（`Air.exe --demo`）。
- **高帧率渲染**：默认解除空闲 / 非焦点帧率限制，主窗口激活时持续重绘，滚动与动画更顺滑。
- 从旧版 Aria 升级时自动迁移设置与缓存。

## 下载与运行

前往 [Releases](https://github.com/zhengchalei/Air/releases/latest) 下载最新的 **`Air.exe`**（Windows 10/11 x64），双击即可运行，无需安装。

- 首次使用请先启动并登录英雄联盟客户端（WeGame 或官方客户端），连接成功后自动展示你的战绩。
- 未连接客户端时可运行 `Air.exe --demo` 查看内置演示数据。
- 配置文件：`%APPDATA%\Air\settings.json`
- 日志文件：`%LOCALAPPDATA%\Air\logs\air.log`
- 资源缓存：`%LOCALAPPDATA%\Air\cache`

> 系统要求：Windows 10 / 11 x64，已安装 WebView 无关的独立原生程序；仅依赖客户端本地接口。

## 从源码构建

需要 [Rust 工具链](https://rustup.rs/)、Visual Studio Build Tools（MSVC C++ 生成工具）与 Windows 10/11 SDK。

```powershell
# 构建 release（输出 target\release\air.exe）
.\scripts\dev.ps1 build --release -p air-app

# 运行（可指定主题 / 页面 / 演示模式）
.\scripts\dev.ps1 run -p air-app -- --theme light --page home
.\scripts\dev.ps1 run -p air-app -- --demo --page query --search 星

# 运行全部单元测试
.\scripts\dev.ps1 test --workspace
```

如果本机终端已正确配置 MSVC 链接器与 Windows SDK，也可以直接使用 `cargo build --release -p air-app` / `cargo test --workspace`。

### 命令行参数

| 参数 | 说明 |
| --- | --- |
| `--theme <light\|starlight\|hextech>` | 指定启动主题（仅本次运行生效） |
| `--page <home\|query\|live\|mini\|claim\|settings>` | 指定启动页面 |
| `--search <名称#标签 / 名称 / PUUID>` | 启动后立即发起一次查询 |
| `--demo` | 离线演示模式，使用内置虚构数据（不读取真实客户端） |

## 项目结构

```text
crates/
  lcu/   air-lcu   LCU HTTPS/WebSocket、Riot Client 别名查询、腾讯 SGP 直连、
                   玩家搜索、段位 / 战绩 / 时间线解析、素材缓存与离线演示数据
  ui/    air-ui    主题 token（浅白 / 星籁夜场 / 海克斯科技）、GPUI 组件与矢量图标
  app/   air-app   GPUI 应用：主窗口、页面、系统托盘、Windows 资源图标与平台集成
docs/
  icon.png         应用图标（512×512）
  screenshots/     README 截图与历史界面截图
  brand/           图标原始素材与透明底大图
  DEV_NOTES.md     完整功能细节、实现说明与验证记录
scripts/
  dev.ps1          注入 MSVC / Windows SDK 环境后执行 cargo
```

## 技术栈与实现说明

- **语言 / 界面**：Rust 2024、[GPUI](https://github.com/zed-industries/zed)（`gpui-pre`）GPU 渲染，无 WebView / Electron 依赖。
- **数据来源**：
  - 本地 LCU：`https://127.0.0.1:{port}` HTTPS + WebSocket 事件订阅（客户端阶段、选人、准备确认）。
  - Riot Client：本地 `aliases/v1/lookup` 与 `namesets-for-puuids`，用于 Riot ID / 模糊搜索。
  - 腾讯 SGP：与 LeagueAkari 同源的数据通路，使用本地 LCU 颁发的 entitlements / league-session 令牌访问 `summoner-ledge`、`leagues-ledge`、`match-history-query`，支持跨区与隐藏战绩。
  - 社区只读数据：RESG（海克斯大乱斗平衡）、Meraki Analytics（极地大乱斗平衡）、CommunityDragon（演示 / 兜底素材）。
- **Windows 集成**：`windows-sys` 调用原生窗口、托盘、DPI 与进程命令行读取；应用图标与版本信息通过 `embed-resource` 编译进可执行文件。
- **隐私**：不读取内存、不修改游戏文件、不向第三方上传账号数据；令牌只保存在内存中，不写入日志或配置文件。日志仅输出请求错误与耗时等诊断信息。

## 参与贡献

欢迎提交 Issue 或 Pull Request！

1. Fork 本仓库并创建分支：`git checkout -b feat/your-feature`。
2. 修改代码并补充测试，提交前运行 `.\scripts\dev.ps1 test --workspace`。
3. 提交 Pull Request 并描述变更内容与验证方式。

界面与交互相关改动建议附上新旧截图；大改动可以先开 Issue 讨论方案。

## 致谢与参考

- [LeagueAkari](https://github.com/LeagueAkari/LeagueAkari)：产品设计与 SGP 数据通路参考。
- [Zed / GPUI](https://github.com/zed-industries/zed)：GPU 渲染 UI 框架。
- [RESG](https://cdn.resg.top) 与 [Meraki Analytics](https://merakianalytics.com)：大乱斗平衡数据。
- [CommunityDragon](https://raw.communitydragon.org)：离线 / 兜底图标素材。
- 应用图标由 AI 图像模型生成并做透明背景处理。

## 免责声明

本项目为非官方第三方工具，与 Riot Games、腾讯及英雄联盟官方无关。程序只读取客户端本地公开接口与公开只读数据，但使用第三方工具（尤其是自动接受等自动化功能）仍可能违反游戏服务条款并带来账号风险，请自行评估并自行承担。装备 / 技能 / 海克斯中文说明与平衡数据来自客户端本地素材或第三方社区数据，非官方公告，仅供参考。

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
