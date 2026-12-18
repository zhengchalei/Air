//! Window shell: sidebar, custom title bar and the LeagueAkari-style pages.
//!
//! Pages:
//! * Home  - the local summoner's profile (ranked cards, summary, filters and a
//!           match list whose cards expand into a full ten-player scoreboard).
//! * Query - search any player by 名称#标签, name or PUUID and open the same page.
//! * Settings - themes, behaviour, diagnostics and about.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use air_lcu::assets;
use air_lcu::mock::{self, relative_time};
use air_lcu::{
    AugmentInfo, ClaimOutcome, ClaimOverview, ClaimableReward, ItemInfo, LcuClient, LiveGameInfo, LivePlayer,
    MatchDetail, MatchPlayer, MatchSummary, MatchTeam, PlayerRank, RankedEntry, ServiceCmd, Snapshot, SpellInfo,
    Summoner, phase_label, unranked_queue_entries,
};
use air_ui::components as ui;
use air_ui::icons::{self, Icon};
use air_ui::theme::{FONT_UI, Theme, ThemeId, with_alpha};
use gpui::prelude::*;
use gpui::{
    AnyElement, Bounds, Context, Div, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, FontWeight,
    KeyDownEvent, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Render, ScrollHandle, Stateful, StrokeOptions,
    Task, UTF16Selection, Window, WindowControlArea, WindowHandle, canvas, div, linear_color_stop, linear_gradient,
    point, px, relative, white,
};

use crate::mini::MiniView;
use crate::settings::{RecentPlayer, Settings};
use crate::tray::TrayEvent;

/// Tencent's custom 海克斯大乱斗 queue (嚎哭深渊 · 全随机).
const CUSTOM_ARAM_QUEUE_ID: i64 = 3270;
const CUSTOM_ARAM_GAME_MODE: &str = "KIWI";
const CUSTOM_ARAM_MAP_ID: i64 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Query,
    Live,
    Mini,
    Claim,
    Settings,
}

/// Which match list owns a detail request / remembered filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    Home,
    Query,
}

/// Filter applied to the recent-match lists on the current-game page.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum LiveQueueFilter {
    /// Follow the queue of the current lobby / champion select / game.
    #[default]
    Current,
    /// Show every recent match of each player.
    All,
    /// A specific queue selected from the dropdown.
    Mode(String),
}

/// State of one expanded match detail.
enum DetailState {
    Loading,
    Loaded(MatchDetail),
    Failed(String),
}

/// Floating hover card used by the match-detail item / spell / augment icons.
struct InfoTooltip {
    theme: Theme,
    title: String,
    subtitle: Option<String>,
    tag: Option<(String, u32)>,
    body: String,
    footer: Option<String>,
}

impl InfoTooltip {
    fn item(theme: Theme, id: u32, info: Option<&ItemInfo>) -> Self {
        match info {
            Some(info) => Self {
                theme,
                title: if info.name.trim().is_empty() { format!("装备 #{id}") } else { info.name.clone() },
                subtitle: (info.price_total > 0).then(|| format!("总价 {} 金币", info.price_total)),
                tag: None,
                body: if info.description.trim().is_empty() { "暂无装备说明".to_owned() } else { info.description.clone() },
                footer: None,
            },
            None => Self {
                theme,
                title: format!("装备 #{id}"),
                subtitle: None,
                tag: None,
                body: "该装备的说明尚未加载（连接客户端或稍后重试）。".to_owned(),
                footer: None,
            },
        }
    }

    fn spell(theme: Theme, id: u32, info: Option<&SpellInfo>) -> Self {
        match info {
            Some(info) => Self {
                theme,
                title: if info.name.trim().is_empty() { format!("召唤师技能 #{id}") } else { info.name.clone() },
                subtitle: (info.cooldown > 0).then(|| format!("冷却 {} 秒", info.cooldown)),
                tag: None,
                body: if info.description.trim().is_empty() { "暂无技能说明".to_owned() } else { info.description.clone() },
                footer: None,
            },
            None => Self {
                theme,
                title: format!("召唤师技能 #{id}"),
                subtitle: None,
                tag: None,
                body: "该技能的说明尚未加载（连接客户端或稍后重试）。".to_owned(),
                footer: None,
            },
        }
    }

    fn augment(theme: Theme, id: u32, info: Option<&AugmentInfo>) -> Self {
        match info {
            Some(info) => {
                let rarity = info.rarity_label();
                let tag = (!rarity.is_empty()).then(|| (rarity.to_owned(), augment_color_hex(&info.rarity)));
                Self {
                    theme,
                    title: if info.name.trim().is_empty() { format!("海克斯 {id}") } else { info.name.clone() },
                    subtitle: None,
                    tag,
                    body: if info.description.trim().is_empty() { "暂无海克斯说明".to_owned() } else { info.description.clone() },
                    footer: None,
                }
            }
            None => Self {
                theme,
                title: format!("海克斯 {id}"),
                subtitle: None,
                tag: None,
                body: "该海克斯的说明尚未加载（稍后重试）。".to_owned(),
                footer: None,
            },
        }
    }
}

impl Render for InfoTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let mut col = div().flex().flex_col().gap(px(3.));
        for line in self.body.lines() {
            if line.trim().is_empty() {
                col = col.child(div().h(px(3.)));
            } else {
                col = col.child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(17.))
                        .text_color(theme.text_muted())
                        .child(line.to_owned()),
                );
            }
        }
        div()
            .w(px(330.))
            .p(px(11.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme.border_strong())
            .bg(theme.card())
            .shadow(theme.card_shadow())
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(self.title.clone()),
                    )
                    .children(self.tag.as_ref().map(|(label, color)| {
                        div()
                            .flex_none()
                            .h(px(18.))
                            .px(px(6.))
                            .rounded(px(999.))
                            .border_1()
                            .border_color(with_alpha(*color, 0.45))
                            .bg(with_alpha(*color, 0.16))
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(with_alpha(*color, 1.0))
                            .child(label.clone())
                    })),
            )
            .children(self.subtitle.as_ref().map(|subtitle| {
                div()
                    .text_size(px(14.))
                    .text_color(theme.text_subtle())
                    .child(subtitle.clone())
            }))
            .child(ui::divider(&theme))
            .child(col)
            .children(self.footer.as_ref().map(|footer| {
                div().text_size(px(12.)).text_color(theme.text_subtle()).child(footer.clone())
            }))
    }
}

/// Compact one-line hover hint for icon-only controls.
struct HintTooltip {
    theme: Theme,
    text: String,
}

impl Render for HintTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(7.))
            .border_1()
            .border_color(self.theme.border_strong())
            .bg(self.theme.card())
            .shadow(self.theme.card_shadow())
            .text_size(px(14.))
            .text_color(self.theme.text())
            .child(self.text.clone())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MatchFilter {
    #[default]
    All,
    Wins,
    Losses,
}

/// Match cards per page in the match history.
const MATCH_PAGE_SIZE: usize = 10;

/// Returns (clamped page, total pages, start index, end index exclusive).
fn page_bounds(total_items: usize, requested_page: usize) -> (usize, usize, usize, usize) {
    let total_pages = total_items.div_ceil(MATCH_PAGE_SIZE).max(1);
    let page = requested_page.clamp(1, total_pages);
    let start = (page - 1) * MATCH_PAGE_SIZE;
    let end = (start + MATCH_PAGE_SIZE).min(total_items);
    (page, total_pages, start, end)
}

/// Parses the editable page-jump field. Empty or non-numeric input makes no
/// change; values above the last page clamp to the last page (0 clamps to 1).
fn parse_page_input(text: &str, total_pages: usize) -> Option<usize> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let total = total_pages.max(1) as u64;
    let parsed = digits.parse::<u64>().unwrap_or(u64::MAX);
    Some(parsed.clamp(1, total) as usize)
}

/// Sub-view shown inside one expanded match detail. Splitting the scoreboard,
/// charts and timeline into tabs keeps the expanded card short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DetailTab {
    #[default]
    Scoreboard,
    Comparison,
    Timeline,
}

impl DetailTab {
    const ALL: [Self; 3] = [Self::Scoreboard, Self::Comparison, Self::Timeline];

    fn label(self) -> &'static str {
        match self {
            Self::Scoreboard => "对局详情",
            Self::Comparison => "数据对比",
            Self::Timeline => "时间线",
        }
    }
}

/// Event category filter inside the expanded Timeline tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TimelineFilter {
    #[default]
    All,
    Kills,
    Objectives,
    Buildings,
}

impl TimelineFilter {
    fn label(self) -> &'static str {
        match self {
            Self::All => "全部事件",
            Self::Kills => "击杀",
            Self::Objectives => "野区资源",
            Self::Buildings => "推塔建筑",
        }
    }

    fn matches(self, kind: &str) -> bool {
        match self {
            Self::All => true,
            Self::Kills => kind == "kill",
            Self::Objectives => kind == "objective",
            Self::Buildings => kind == "building",
        }
    }
}

/// Filters, paging and the expanded card of one player page.
struct ListState {
    filter: MatchFilter,
    mode: Option<String>,
    champion: Option<u32>,
    filters_open: bool,
    /// 1-based page number inside the filtered match list.
    page: usize,
    expanded: Option<i64>,
    detail_tab: DetailTab,
    timeline_filter: TimelineFilter,
    details: HashMap<i64, DetailState>,
}

impl ListState {
    fn new() -> Self {
        Self {
            filter: MatchFilter::All,
            mode: None,
            champion: None,
            filters_open: false,
            page: 1,
            expanded: None,
            detail_tab: DetailTab::Scoreboard,
            timeline_filter: TimelineFilter::All,
            details: HashMap::new(),
        }
    }

    /// Filter changes always jump back to the first page and collapse any
    /// expanded card that might no longer be visible.
    fn reset_paging(&mut self) {
        self.page = 1;
        self.expanded = None;
        self.detail_tab = DetailTab::Scoreboard;
        self.timeline_filter = TimelineFilter::All;
    }

    fn reset_filters(&mut self) {
        self.filter = MatchFilter::All;
        self.mode = None;
        self.champion = None;
        self.reset_paging();
    }

    fn reset_all(&mut self) {
        *self = Self::new();
    }

    fn filtering(&self) -> bool {
        self.filter != MatchFilter::All || self.mode.is_some() || self.champion.is_some()
    }
}

/// One player's page data: the local account or a queried player.
#[derive(Clone)]
struct PlayerProfile {
    summoner: Summoner,
    ranked: Vec<RankedEntry>,
    matches: Vec<MatchSummary>,
    profile_icon: Option<PathBuf>,
    champion_icons: HashMap<u32, PathBuf>,
    /// True when the match list came from SGP with full ten-player team stats
    /// already embedded (no background detail analysis needed).
    sgp_matches: bool,
}

#[derive(Default)]
enum SearchState {
    #[default]
    Idle,
    Searching,
    Done(Vec<Summoner>),
    Empty,
    Failed(String),
}

enum QueryTabState {
    Loading,
    Loaded(PlayerProfile),
    Failed(String),
}

/// One open player tab on the query page: independent profile data, filters and
/// expanded-match state so switching tabs is instant and does not refetch.
struct QueryTab {
    puuid: String,
    display: String,
    icon_id: i64,
    /// SGP shard id of this tab (`TENCENT_…`); empty = unknown/current.
    server: String,
    state: QueryTabState,
    list: ListState,
    more_exhausted: bool,
}

impl QueryTab {
    fn new(puuid: String, display: String, icon_id: i64, server: String) -> Self {
        Self {
            puuid,
            display,
            icon_id,
            server,
            state: QueryTabState::Loading,
            list: ListState::new(),
            more_exhausted: false,
        }
    }
}

struct DetailMsg {
    lane: Lane,
    /// PUUID of the player whose list owns this detail (distinguishes query tabs).
    owner: String,
    game_id: i64,
    result: Result<MatchDetail, String>,
}

struct SearchMsg {
    seq: u64,
    result: Result<Vec<Summoner>, String>,
}

/// One chunk of participant rank lookups fetched off the UI thread.
struct RankBatch {
    results: Vec<(String, PlayerRank)>,
    failed: Vec<String>,
}

/// Persistent rank entry: LCU answers each ranked-stats lookup slowly enough
/// that re-fetching every participant on every launch takes ~20 seconds, so
/// successful lookups are cached on disk for a while.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct CachedRank {
    rank: PlayerRank,
    at: i64,
}

const RANK_CACHE_TTL_MS: i64 = 12 * 60 * 60 * 1000;

fn rank_cache_path() -> PathBuf {
    assets::cache_dir().join("rank-cache-v1.json")
}

fn load_rank_cache() -> (HashMap<String, PlayerRank>, HashMap<String, i64>) {
    let mut ranks = HashMap::new();
    let mut cached_at = HashMap::new();
    let Ok(bytes) = std::fs::read(rank_cache_path()) else {
        return (ranks, cached_at);
    };
    let Ok(entries) = serde_json::from_slice::<HashMap<String, CachedRank>>(&bytes) else {
        return (ranks, cached_at);
    };
    let now = now_ms();
    for (puuid, entry) in entries {
        if entry.at <= now + 60_000 && now.saturating_sub(entry.at) <= RANK_CACHE_TTL_MS {
            ranks.insert(puuid.clone(), entry.rank);
            cached_at.insert(puuid, entry.at);
        }
    }
    (ranks, cached_at)
}

fn save_rank_cache(ranks: &HashMap<String, PlayerRank>, cached_at: &HashMap<String, i64>) {
    let payload: HashMap<String, CachedRank> = cached_at
        .iter()
        .filter_map(|(puuid, at)| {
            ranks.get(puuid).map(|rank| {
                (
                    puuid.clone(),
                    CachedRank { rank: rank.clone(), at: *at },
                )
            })
        })
        .collect();
    if payload.is_empty() {
        return;
    }
    let path = rank_cache_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = std::fs::write(path, bytes);
    }
}

struct PlayerMsg {
    puuid: String,
    result: Result<PlayerProfile, String>,
}

/// State of the claim tools page (rewards / missions / event hub).
enum ClaimState {
    Idle,
    Loading,
    Loaded(ClaimOverview),
    Failed(String),
}

enum ClaimMsg {
    Overview {
        seq: u64,
        result: Result<ClaimOverview, String>,
    },
    Claimed {
        seq: u64,
        result: Result<(ClaimOutcome, ClaimOverview), String>,
    },
}

struct ReplayMsg {
    game_id: i64,
    /// Metadata state after the action completes (watch / incompatible / …).
    state: Option<String>,
    result: Result<String, String>,
}

fn replay_error_text(error: &air_lcu::LcuError) -> String {
    match error {
        air_lcu::LcuError::Status { status: 404, .. } => {
            "该对局暂无可用回放（可能已跨版本或超出最近 20 场）".to_owned()
        }
        other => format!("回放操作失败：{other}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LobbyAction {
    Create,
    StartChampSelect,
    Leave,
}

struct LobbyMsg {
    action: LobbyAction,
    result: Result<(), String>,
}

/// Command-line overrides, mostly useful for screenshots and manual checks.
#[derive(Debug, Clone, Default)]
pub struct LaunchOptions {
    pub theme: Option<ThemeId>,
    pub page: Option<Page>,
    pub search: Option<String>,
    /// Offline demo mode: show bundled sample data instead of the live client.
    pub demo: bool,
}

impl LaunchOptions {
    pub fn from_args() -> Self {
        let mut options = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            if let Some(value) = arg.strip_prefix("--theme=") {
                options.theme = ThemeId::from_key(value);
            } else if arg == "--theme" {
                options.theme = args.next().as_deref().and_then(ThemeId::from_key);
            } else if let Some(value) = arg.strip_prefix("--page=") {
                options.page = Page::from_key(value);
            } else if arg == "--page" {
                options.page = args.next().as_deref().and_then(Page::from_key);
            } else if let Some(value) = arg.strip_prefix("--search=") {
                options.search = Some(value.to_owned());
            } else if arg == "--search" {
                options.search = args.next();
            } else if arg == "--demo" {
                options.demo = true;
            }
        }
        options
    }
}

impl Page {
    fn from_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "home" | "overview" | "matches" | "detail" | "player" => Some(Self::Home),
            "query" | "search" => Some(Self::Query),
            "live" | "game" | "ongoing" | "current" => Some(Self::Live),
            "mini" | "assistant" | "helper" => Some(Self::Mini),
            "claim" | "claims" | "claim-tools" | "reward" | "rewards" => Some(Self::Claim),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Home => "我的战绩",
            Self::Query => "战绩查询",
            Self::Live => "当前对局",
            Self::Mini => "对局小窗",
            Self::Claim => "领取工具",
            Self::Settings => "设置",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Home => "资料、段位与最近对局",
            Self::Query => "搜索任意玩家并查看战绩",
            Self::Live => "房间队友与对局中双方战绩",
            Self::Mini => "贴附客户端右侧的快捷操作栏",
            Self::Claim => "一键领取任务、通行证与待选奖励",
            Self::Settings => "主题、行为与偏好",
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn next_theme(current: ThemeId) -> ThemeId {
    let all = ThemeId::ALL;
    let index = all.iter().position(|id| *id == current).unwrap_or(0);
    all[(index + 1) % all.len()]
}

/// Full number with thousands separators, e.g. 43685 → "43,685".
fn format_thousands(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn format_k(value: u32) -> String {
    if value >= 1000 {
        format!("{:.1}k", value as f32 / 1000.0)
    } else {
        value.to_string()
    }
}

fn duration_text(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// Short queue label for the compact recent-match rows on a live player card.
/// Text copied by the ID copy buttons: \`name#tag\` (or the display name when
/// there is no tag line), without the pretty-printing space of `display()`.
fn copy_id_text(summoner: &Summoner) -> String {
    let name = if !summoner.game_name.trim().is_empty() {
        summoner.game_name.trim()
    } else {
        summoner.display_name.trim()
    };
    let tag = summoner.tag_line.trim();
    if name.is_empty() {
        summoner.display()
    } else if tag.is_empty() {
        name.to_owned()
    } else {
        format!("{name}#{tag}")
    }
}

/// Compact rank chip text including LP, e.g. "翡翠 I 85点"; unranked stays "未定级".
fn compact_rank_label(rank: &PlayerRank) -> String {
    if rank.is_ranked() {
        format!("{} {}点", rank.label(), rank.league_points)
    } else {
        rank.label()
    }
}

/// Live-card rank chip text, e.g. "单双 翡翠 I 85点".
fn live_rank_label(prefix: &str, entry: &RankedEntry) -> String {
    format!("{prefix} {} {}点", entry.rank_name(), entry.league_points)
}

/// Augment chip label: at most four characters, with an ellipsis when the
/// full name is longer. The hover tooltip still shows the complete name.
fn augment_chip_label(name: &str) -> String {
    let trimmed = name.trim();
    let mut chars = trimmed.chars();
    let head: String = chars.by_ref().take(4).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

/// Copy text for a stored display label ("name #tag" → "name#tag").
fn copy_id_from_display(display: &str) -> String {
    display.trim().replacen(" #", "#", 1)
}

fn short_queue_name(queue: &str) -> String {
    match queue.trim() {
        "海克斯大乱斗" => "海克斯".to_owned(),
        "极地大乱斗" => "极地".to_owned(),
        "单双排位" => "单双".to_owned(),
        "灵活排位" => "灵活".to_owned(),
        "匹配模式" => "匹配".to_owned(),
        "训练模式" => "训练".to_owned(),
        "其他模式" | "" => "对局".to_owned(),
        other => other.chars().take(3).collect(),
    }
}

/// Converts Unix milliseconds to a China-time (UTC+8) "MM-DD HH:MM" label
/// without pulling in a date-time crate.
fn format_datetime_short(ms: i64) -> String {
    let total_mins = ms.div_euclid(60_000) + 8 * 60;
    let days = total_mins.div_euclid(24 * 60);
    let minute_of_day = total_mins.rem_euclid(24 * 60);
    let (_, month, day) = civil_from_days(days);
    format!("{:02}-{:02} {:02}:{:02}", month, day, minute_of_day / 60, minute_of_day % 60)
}

/// Days since 1970-01-01 to (year, month, day); Howard Hinnant's civil calendar.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (if month <= 2 { year + 1 } else { year }, month as u32, day as u32)
}

/// Aggregate recent form of one team in the current game: (win rate percent,
/// average KDA, games). Hidden opponents and players without matches are skipped.
fn team_recent_summary(players: &[LivePlayer]) -> Option<(f32, f32, usize)> {
    let mut wins = 0_usize;
    let mut games = 0_usize;
    let mut kills = 0_u32;
    let mut deaths = 0_u32;
    let mut assists = 0_u32;
    for player in players.iter().filter(|p| !p.hidden) {
        for m in player.matches.iter().take(10) {
            games += 1;
            if m.win {
                wins += 1;
            }
            kills += m.kills;
            deaths += m.deaths;
            assists += m.assists;
        }
    }
    if games == 0 {
        return None;
    }
    let win_rate = wins as f32 * 100.0 / games as f32;
    let kda = (kills + assists) as f32 / deaths.max(1) as f32;
    Some((win_rate, kda, games))
}

fn hash_id(text: &str) -> usize {
    text.bytes().fold(0_usize, |acc, byte| acc.wrapping_mul(31).wrapping_add(usize::from(byte)))
}

/// Accent colour for a ranked tier, tuned separately for dark themes and the light theme.
fn tier_color_hex(theme: &Theme, tier: &str) -> u32 {
    let dark = theme.dark;
    match tier.trim().to_ascii_uppercase().as_str() {
        "IRON" => if dark { 0x9AA0AA } else { 0x5C6470 },
        "BRONZE" => if dark { 0xBE7F50 } else { 0x8A5630 },
        "SILVER" => if dark { 0xA9BDD1 } else { 0x5C718E },
        "GOLD" => if dark { 0xEAC15C } else { 0x9A6D10 },
        "PLATINUM" => if dark { 0x4FD1C5 } else { 0x0E8078 },
        "EMERALD" => if dark { 0x3FD68B } else { 0x1B8552 },
        "DIAMOND" => if dark { 0x6FB2FF } else { 0x2563EB },
        "MASTER" => if dark { 0xC084FF } else { 0x7638CC },
        "GRANDMASTER" => if dark { 0xFF6B7A } else { 0xC02C3B },
        "CHALLENGER" => if dark { 0xFFD166 } else { 0xA87B0A },
        _ => theme.text_subtle,
    }
}

/// Blue for team 100, red for team 200, slightly brighter on dark themes.
fn side_hex(theme: &Theme, team_id: u32) -> u32 {
    if team_id == 100 {
        if theme.dark { 0x60A5FA } else { 0x2563EB }
    } else if theme.dark {
        0xF87171
    } else {
        0xDC2626
    }
}

/// Rarity colour for a 海克斯大乱斗 augment chip.
fn augment_color_hex(rarity: &str) -> u32 {
    match rarity {
        "kPrismatic" => 0x8B5CF6,
        "kGold" => 0xD19A2B,
        "kSilver" => 0x94A3B8,
        _ => 0x64748B,
    }
}

fn icon_for(profile: &PlayerProfile, champion_id: u32) -> Option<PathBuf> {
    if champion_id == 0 {
        return None;
    }
    profile
        .champion_icons
        .get(&champion_id)
        .cloned()
        .or_else(|| assets::existing_champion_icon(champion_id))
}

/// Team totals of one match for the overview's "近期分析" shares. The match
/// list only carries our own participant, so these come from the match detail
/// fetched in the background.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct MatchAnalysis {
    team_damage: u32,
    team_damage_taken: u32,
    team_gold: u32,
    team_kills: u32,
    spell1: u32,
    spell2: u32,
    largest_multi_kill: u32,
}

struct MoreMatchesMsg {
    lane: Lane,
    owner: String,
    result: Result<Vec<MatchSummary>, String>,
}

struct AnalysisBatch {
    /// Owner whose team the totals describe (home account or queried player).
    owner: String,
    /// (game_id, team totals for `owner`, puuids of all ten participants).
    results: Vec<(i64, MatchAnalysis, Vec<String>)>,
    failed: Vec<i64>,
}

fn analysis_from_detail(detail: &MatchDetail) -> Option<MatchAnalysis> {
    let me = detail.my_player()?;
    let team_id = me.team_id;
    let mut analysis = MatchAnalysis {
        spell1: me.spell1,
        spell2: me.spell2,
        largest_multi_kill: me.largest_multi_kill,
        ..Default::default()
    };
    for player in detail.players.iter().filter(|p| p.team_id == team_id) {
        analysis.team_damage = analysis.team_damage.saturating_add(player.damage);
        analysis.team_damage_taken = analysis.team_damage_taken.saturating_add(player.damage_taken);
        analysis.team_gold = analysis.team_gold.saturating_add(player.gold);
        analysis.team_kills = analysis.team_kills.saturating_add(player.kills);
    }
    (analysis.team_damage > 0 && analysis.team_gold > 0).then_some(analysis)
}

/// Composite OP.GG-style performance score for picking MVP (winning team top
/// performer) and ACE (losing team top performer).
fn compute_mvp_ace(detail: &MatchDetail) -> (Option<u32>, Option<u32>) {
    if detail.players.len() < 4 {
        return (None, None);
    }
    let pick_best = |winning: bool| -> Option<u32> {
        let side: Vec<&MatchPlayer> = detail.players.iter().filter(|p| p.win == winning).collect();
        if side.is_empty() {
            return None;
        }
        let team_kills: u32 = side.iter().map(|p| p.kills).sum::<u32>().max(1);
        let team_dmg: u32 = side.iter().map(|p| p.damage).sum::<u32>().max(1);
        let team_gold: u32 = side.iter().map(|p| p.gold).sum::<u32>().max(1);
        let mut best: Option<(u32, f32)> = None;
        for p in side {
            let kp = (p.kills + p.assists) as f32 / team_kills as f32;
            let dmg_share = p.damage as f32 / team_dmg as f32;
            let gold_share = p.gold as f32 / team_gold as f32;
            let kda_term = p.kda().min(10.0) * 0.42;
            let multi_bonus = match p.largest_multi_kill {
                5.. => 0.8,
                4 => 0.45,
                3 => 0.2,
                _ => 0.0,
            };
            let score = kda_term
                + kp * 3.2
                + dmg_share * 3.4
                + gold_share * 1.4
                + (p.vision_score as f32 / 60.0).min(0.8)
                + multi_bonus
                - (p.deaths as f32 * 0.08);
            if best.is_none_or(|(_, b)| score > b) {
                best = Some((p.participant_id, score));
            }
        }
        best.map(|(pid, _)| pid)
    };
    (pick_best(true), pick_best(false))
}

/// Detect premade / 开黑 groups inside a team by checking recent `game_id`
/// overlap across each player's recent matches (>= 2 shared games = premade).
/// Returns `puuid -> (group_index, group_size)`.
fn detect_premade_groups(players: &[LivePlayer]) -> HashMap<String, (usize, usize)> {
    let valid: Vec<(usize, &str, HashSet<i64>)> = players
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.hidden && !p.puuid.trim().is_empty() && !p.matches.is_empty())
        .map(|(idx, p)| {
            let ids: HashSet<i64> = p.matches.iter().filter(|m| m.game_id > 0).map(|m| m.game_id).collect();
            (idx, p.puuid.as_str(), ids)
        })
        .collect();
    if valid.len() < 2 {
        return HashMap::new();
    }
    // Union-Find over `valid` indices
    let mut parent: Vec<usize> = (0..valid.len()).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for i in 0..valid.len() {
        for j in (i + 1)..valid.len() {
            let shared = valid[i].2.intersection(&valid[j].2).count();
            if shared >= 2 {
                let ri = find(&mut parent, i);
                let rj = find(&mut parent, j);
                if ri != rj {
                    parent[rj] = ri;
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..valid.len() {
        let root = find(&mut parent, i);
        groups.entry(root).or_default().push(i);
    }
    let mut sorted_groups: Vec<Vec<usize>> = groups.into_values().filter(|g| g.len() >= 2).collect();
    sorted_groups.sort_by_key(|g| g[0]);
    let mut out = HashMap::new();
    for (group_idx, members) in sorted_groups.into_iter().enumerate() {
        let size = members.len();
        for member in members {
            out.insert(valid[member].1.to_owned(), (group_idx, size));
        }
    }
    out
}

/// Automatic Akari-style player tags: (label, is_positive).
fn player_performance_tags(p: &LivePlayer) -> Vec<(String, bool)> {
    if p.hidden || p.matches.is_empty() {
        return Vec::new();
    }
    let mut tags = Vec::new();
    if let Some((win, len)) = current_streak(&p.matches) {
        if len >= 3 {
            tags.push((format!("{len}{}", if win { "连胜" } else { "连败" }), win));
        }
    }
    if p.matches.len() >= 4 && p.win_rate() >= 65.0 && p.avg_kda() >= 3.5 {
        tags.push(("大腿".to_owned(), true));
    } else if p.matches.len() >= 5 && p.win_rate() <= 30.0 && p.avg_kda() < 2.2 {
        tags.push(("状态低迷".to_owned(), false));
    }
    if let Some((_, _, count)) = p.top_champions(1).first() {
        if *count >= 5 {
            tags.push(("绝活".to_owned(), true));
        }
    }
    tags.truncate(2);
    tags
}

/// Format a concise team summary ready to paste into League lobby / champ-select chat.
fn format_live_summary_text(game: &LiveGameInfo) -> String {
    let mut lines = Vec::new();
    let header = if game.queue.trim().is_empty() {
        "【Air 对局战绩速览】".to_owned()
    } else {
        format!("【Air · {} 战绩速览】", game.queue)
    };
    lines.push(header);
    let append_side = |lines: &mut Vec<String>, label: &str, players: &[LivePlayer]| {
        let visible: Vec<&LivePlayer> = players.iter().filter(|p| !p.hidden).collect();
        if visible.is_empty() {
            return;
        }
        let premades = detect_premade_groups(players);
        lines.push(format!("── {label} ──"));
        for p in visible {
            let name = p.display_name();
            let rank = p.primary_rank().map(|r| r.rank_name()).unwrap_or_else(|| "未定级".to_owned());
            let form = if p.matches.is_empty() {
                "暂无近期战绩".to_owned()
            } else {
                format!("近{}场 {:.0}%胜率 KDA {:.1}", p.matches.len(), p.win_rate(), p.avg_kda())
            };
            let party = premades
                .get(&p.puuid)
                .map(|(g, sz)| format!(" [{}排{}]", sz, (b'A' + (*g as u8 % 26)) as char))
                .unwrap_or_default();
            lines.push(format!("{name}（{rank}）· {form}{party}"));
        }
    };
    if game.kind == "Lobby" {
        append_side(&mut lines, "房间成员", &game.my_team);
    } else {
        append_side(&mut lines, "我方", &game.my_team);
        append_side(&mut lines, "敌方", &game.enemy_team);
    }
    lines.join("\n")
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Aggregate numbers shown in the summary card.
#[derive(Debug, Default, PartialEq)]
struct MatchStats {
    total: usize,
    wins: usize,
    losses: usize,
    win_rate: f32,
    avg_kda: f32,
    avg_kills: f32,
    avg_deaths: f32,
    avg_assists: f32,
    avg_cs: f32,
    /// Percent of our team's champion damage dealt by the player.
    damage_share: Option<f32>,
    /// Percent of our team's damage taken by the player.
    damage_taken_share: Option<f32>,
    /// Damage dealt to champions per unit of gold earned.
    damage_conversion: Option<f32>,
    /// Percent of our team's gold earned by the player.
    gold_share: Option<f32>,
}

impl MatchStats {
    /// True when at least one recent-analysis number is available.
    fn has_analysis(&self) -> bool {
        self.damage_share.is_some()
            || self.damage_taken_share.is_some()
            || self.damage_conversion.is_some()
            || self.gold_share.is_some()
    }
}

fn match_stats(matches: &[MatchSummary]) -> MatchStats {
    match_stats_with_analysis(matches, None, "")
}

/// Aggregate numbers; when `analysis` carries team totals for `owner` and a
/// match they are used instead of the (usually empty) summary team fields.
fn match_stats_with_analysis(
    matches: &[MatchSummary],
    analysis: Option<&HashMap<String, HashMap<i64, MatchAnalysis>>>,
    owner: &str,
) -> MatchStats {
    if matches.is_empty() {
        return MatchStats::default();
    }
    let total = matches.len();
    let wins = matches.iter().filter(|m| m.win).count();
    let count = total as f32;
    // Shares sum numerators and denominators across matches that carry team
    // totals, so a 45-minute game weighs more than a remake.
    let mut damage = 0_u64;
    let mut team_damage = 0_u64;
    let mut damage_taken = 0_u64;
    let mut team_damage_taken = 0_u64;
    let mut gold = 0_u64;
    let mut team_gold = 0_u64;
    let mut own_damage = 0_u64;
    let mut own_gold = 0_u64;
    for m in matches {
        own_damage += u64::from(m.damage);
        own_gold += u64::from(m.gold);
        let cached = analysis
            .and_then(|map| map.get(owner))
            .and_then(|games| games.get(&m.game_id))
            .copied()
            .filter(|a| a.team_damage > 0 || a.team_damage_taken > 0 || a.team_gold > 0);
        let match_team_damage = cached.map_or(m.team_damage, |a| a.team_damage);
        let match_team_damage_taken = cached.map_or(m.team_damage_taken, |a| a.team_damage_taken);
        let match_team_gold = cached.map_or(m.team_gold, |a| a.team_gold);
        if match_team_damage > 0 {
            damage += u64::from(m.damage);
            team_damage += u64::from(match_team_damage);
        }
        if match_team_damage_taken > 0 {
            damage_taken += u64::from(m.damage_taken);
            team_damage_taken += u64::from(match_team_damage_taken);
        }
        if match_team_gold > 0 {
            gold += u64::from(m.gold);
            team_gold += u64::from(match_team_gold);
        }
    }
    let percent = |part: u64, whole: u64| (whole > 0).then(|| part as f32 * 100.0 / whole as f32);
    MatchStats {
        total,
        wins,
        losses: total - wins,
        win_rate: wins as f32 * 100.0 / count,
        avg_kda: matches.iter().map(MatchSummary::kda).sum::<f32>() / count,
        avg_kills: matches.iter().map(|m| m.kills as f32).sum::<f32>() / count,
        avg_deaths: matches.iter().map(|m| m.deaths as f32).sum::<f32>() / count,
        avg_assists: matches.iter().map(|m| m.assists as f32).sum::<f32>() / count,
        avg_cs: matches.iter().map(|m| m.cs as f32).sum::<f32>() / count,
        damage_share: percent(damage, team_damage),
        damage_taken_share: percent(damage_taken, team_damage_taken),
        damage_conversion: (own_gold > 0).then(|| own_damage as f32 / own_gold as f32),
        gold_share: percent(gold, team_gold),
    }
}

/// (win, length) of the streak at the top of a newest-first match list.
fn current_streak(matches: &[MatchSummary]) -> Option<(bool, usize)> {
    let first = matches.first()?;
    let mut length = 0_usize;
    for m in matches {
        if m.win == first.win {
            length += 1;
        } else {
            break;
        }
    }
    Some((first.win, length))
}

struct ChampionUsage {
    champion_id: u32,
    champion: String,
    games: usize,
    wins: usize,
}

impl ChampionUsage {
    fn win_rate(&self) -> f32 {
        if self.games == 0 {
            0.0
        } else {
            self.wins as f32 * 100.0 / self.games as f32
        }
    }
}

fn top_champions(matches: &[MatchSummary], limit: usize) -> Vec<ChampionUsage> {
    let mut out: Vec<ChampionUsage> = Vec::new();
    for m in matches {
        if let Some(entry) = out.iter_mut().find(|c| c.champion_id == m.champion_id) {
            entry.games += 1;
            entry.wins += usize::from(m.win);
        } else {
            out.push(ChampionUsage {
                champion_id: m.champion_id,
                champion: m.champion.clone(),
                games: 1,
                wins: usize::from(m.win),
            });
        }
    }
    out.sort_by(|a, b| b.games.cmp(&a.games).then(b.wins.cmp(&a.wins)));
    out.truncate(limit);
    out
}

/// Bar fill fraction normalised to the team's highest value, so the top
/// damage dealer fills the track (0 when the team has no value).
fn bar_fraction(value: u32, max: u32) -> f32 {
    if max == 0 {
        0.0
    } else {
        (value as f32 / max as f32).clamp(0.0, 1.0)
    }
}

/// Resolved filter options + the filtered list for one profile.
struct FilterView {
    mode_options: Vec<(String, usize)>,
    active_mode: Option<String>,
    champion_options: Vec<(u32, String, usize)>,
    active_champion: Option<u32>,
    filtered: Vec<MatchSummary>,
}

fn build_filter_view(matches: &[MatchSummary], state: &ListState) -> FilterView {
    let mut mode_options: Vec<(String, usize)> = Vec::new();
    for m in matches {
        if let Some(entry) = mode_options.iter_mut().find(|(queue, _)| *queue == m.queue) {
            entry.1 += 1;
        } else {
            mode_options.push((m.queue.clone(), 1));
        }
    }
    let active_mode = state.mode.clone().filter(|mode| mode_options.iter().any(|(q, _)| q == mode));

    let mut champion_options: Vec<(u32, String, usize)> = Vec::new();
    for m in matches.iter().filter(|m| active_mode.as_ref().is_none_or(|mode| &m.queue == mode)) {
        if let Some(entry) = champion_options.iter_mut().find(|(id, _, _)| *id == m.champion_id) {
            entry.2 += 1;
        } else {
            champion_options.push((m.champion_id, m.champion.clone(), 1));
        }
    }
    champion_options.sort_by(|a, b| b.2.cmp(&a.2));
    let active_champion = state
        .champion
        .filter(|id| champion_options.iter().any(|(champion_id, _, _)| champion_id == id));

    let filtered = matches
        .iter()
        .filter(|m| active_mode.as_ref().is_none_or(|mode| &m.queue == mode))
        .filter(|m| active_champion.is_none_or(|id| m.champion_id == id))
        .filter(|m| match state.filter {
            MatchFilter::All => true,
            MatchFilter::Wins => m.win,
            MatchFilter::Losses => !m.win,
        })
        .cloned()
        .collect();

    FilterView { mode_options, active_mode, champion_options, active_champion, filtered }
}

fn current_server_from_snapshot(snapshot: &Snapshot) -> Option<&'static air_lcu::sgp::SgpServer> {
    air_lcu::sgp::server_for_platform(&snapshot.platform_id)
}

fn server_label(server: &str) -> &'static str {
    air_lcu::sgp::server_name(server).unwrap_or("")
}

fn localize_sgp_matches(matches: &mut [MatchSummary], client: &LcuClient) {
    for m in matches.iter_mut() {
        if let Some(name) = client.champion_name(m.champion_id) {
            if !name.trim().is_empty() {
                m.champion = name;
            }
        }
    }
}

fn localize_detail_names(detail: &mut MatchDetail, client: &LcuClient) {
    for player in detail.players.iter_mut() {
        if let Some(name) = client.champion_name(player.champion_id) {
            if !name.trim().is_empty() {
                player.champion = name;
            }
        }
    }
}

/// Split "名称 #标签" / "名称#标签" back into parts.
fn split_display_name(display: &str) -> (String, String) {
    let display = display.trim();
    if display.is_empty() || display == "未知玩家" {
        return (String::new(), String::new());
    }
    match display.rsplit_once('#') {
        Some((name, tag)) => (name.trim().to_owned(), tag.trim().to_owned()),
        None => (display.to_owned(), String::new()),
    }
}

fn demo_icons_for(
    summoner: &Summoner,
    matches: &[MatchSummary],
) -> (Option<PathBuf>, HashMap<u32, PathBuf>) {
    let _ = assets::ensure_profile_icon(summoner.profile_icon_id, None);
    let mut champion_icons = HashMap::new();
    for m in matches {
        for &item in &m.items {
            if item > 0 {
                let _ = assets::ensure_item_icon(item, None);
            }
        }
        for spell in [m.spell1, m.spell2] {
            if spell > 0 {
                let _ = assets::ensure_spell_icon(spell, None);
            }
        }
        if m.champion_id > 0 && !champion_icons.contains_key(&m.champion_id) {
            if let Some(path) = assets::ensure_champion_icon(m.champion_id, None) {
                champion_icons.insert(m.champion_id, path);
            }
        }
    }
    (assets::existing_profile_icon(summoner.profile_icon_id), champion_icons)
}

/// Build the offline `--demo` snapshot from bundled sample data.
fn demo_snapshot() -> Snapshot {
    let mut summoner = mock::demo_summoner();
    summoner.server = "TENCENT_NJ100".to_owned();
    let matches = mock::demo_matches();
    let (profile_icon, champion_icons) = demo_icons_for(&summoner, &matches);
    let info = air_lcu::ClientInfo {
        port: 0,
        token: "demo".to_owned(),
        pid: 0,
        source: air_lcu::DiscoverySource::Env,
    };
    Snapshot {
        origin: air_lcu::Origin::Live,
        info: Some(info),
        summoner,
        platform_id: "NJ100".to_owned(),
        phase: "None".to_owned(),
        matches,
        note: String::new(),
        ws_connected: false,
        auto_accept: false,
        action_note: String::new(),
        profile_icon,
        champion_icons,
        champ_select: None,
        champ_live: None,
        live_game: None,
        ready_check: None,
        ranked: mock::demo_ranked(),
    }
}

fn demo_player_profile(puuid: &str) -> Option<PlayerProfile> {
    let mut player = mock::demo_player(puuid)?;
    player.summoner.server = "TENCENT_NJ100".to_owned();
    let (profile_icon, champion_icons) = demo_icons_for(&player.summoner, &player.matches);
    Some(PlayerProfile {
        summoner: player.summoner,
        ranked: player.ranked,
        matches: player.matches,
        profile_icon,
        champion_icons,
        sgp_matches: false,
    })
}

fn load_detail(
    game_id: i64,
    owner_puuid: &str,
    server: &str,
    use_sgp: bool,
    snapshot: Option<&Snapshot>,
) -> Result<MatchDetail, String> {
    let Some(s) = snapshot.filter(|s| s.connected()) else {
        return Err("未连接客户端，无法读取对局详情".to_owned());
    };
    let info = s.info.clone().ok_or_else(|| "缺少客户端连接信息".to_owned())?;
    let client = LcuClient::new(info).map_err(|e| e.to_string())?;
    let current = current_server_from_snapshot(s)
        .or_else(|| client.platform_id().ok().and_then(|p| air_lcu::sgp::server_for_platform(&p)));
    let target = if use_sgp {
        air_lcu::sgp::server_by_id(server).or(current)
    } else {
        None
    };
    if let Some(target) = target {
        match load_detail_sgp(&client, target, game_id, owner_puuid, current) {
            Ok(detail) => return Ok(detail),
            Err(error) => {
                let can_fallback = current.is_some_and(|cur| cur.id == target.id);
                log::warn!(
                    "[查询] SGP 对局详情读取失败（{game_id} @ {}）：{error}{}",
                    target.name,
                    if can_fallback { "，改用 LCU" } else { "" }
                );
                if !can_fallback {
                    return Err(format!("读取对局详情失败：{error}"));
                }
            }
        }
    }
    load_detail_lcu(&client, game_id, owner_puuid)
}

fn load_detail_lcu(client: &LcuClient, game_id: i64, owner_puuid: &str) -> Result<MatchDetail, String> {
    let mut detail = client
        .match_detail(game_id, owner_puuid)
        .map_err(|e| format!("读取对局详情失败：{e}"))?;
    detail.timeline = client.match_timeline(game_id).ok();
    for player in &mut detail.players {
        if !player.puuid.trim().is_empty() {
            if let Ok(entries) = client.ranked_stats_for(&player.puuid) {
                player.rank = Some(PlayerRank::from_entries(&entries));
            }
        }
    }
    prepare_detail_icons(&detail, Some(client));
    air_lcu::catalogs::enrich_detail(&mut detail, Some(client));
    Ok(detail)
}

fn load_detail_sgp(
    client: &LcuClient,
    server: &'static air_lcu::sgp::SgpServer,
    game_id: i64,
    owner_puuid: &str,
    current: Option<&'static air_lcu::sgp::SgpServer>,
) -> Result<MatchDetail, String> {
    let sgp = air_lcu::sgp::SgpClient::from_lcu(client).map_err(|e| e.to_string())?;
    let mut detail = sgp
        .game_detail(server, game_id, owner_puuid)
        .map_err(|e| e.to_string())?;
    if let Ok(timeline) = sgp.game_timeline(server, game_id) {
        if !timeline.frames.is_empty() {
            detail.timeline = Some(timeline);
        }
    }
    localize_detail_names(&mut detail, client);
    // Cross-shard ranked stats are rejected by SGP ("Invalid shard …"), so only
    // ask LCU when this match belongs to the shard the client is logged into.
    if current.is_some_and(|cur| cur.id == server.id) {
        for player in &mut detail.players {
            if !player.puuid.trim().is_empty() {
                if let Ok(entries) = client.ranked_stats_for(&player.puuid) {
                    player.rank = Some(PlayerRank::from_entries(&entries));
                }
            }
        }
    }
    prepare_detail_icons(&detail, Some(client));
    air_lcu::catalogs::enrich_detail(&mut detail, Some(client));
    Ok(detail)
}

/// Download any champion / item / spell icons the scoreboard needs. Live
/// clients serve them locally; the offline demo fans the CDN fetches out.
fn prepare_detail_icons(detail: &MatchDetail, client: Option<&LcuClient>) {
    let mut champion_ids: Vec<u32> = Vec::new();
    let mut item_ids: Vec<u32> = Vec::new();
    let mut spell_ids: Vec<u32> = Vec::new();
    let mut augment_jobs: Vec<(u32, String)> = Vec::new();
    for p in &detail.players {
        for &augment in &p.augments {
            if !augment_jobs.iter().any(|(id, _)| *id == augment) {
                if let Some(info) = detail.augment_catalog.get(&augment) {
                    if !info.icon_path.is_empty() {
                        augment_jobs.push((augment, info.icon_path.clone()));
                    }
                }
            }
        }
        if p.champion_id > 0 && !champion_ids.contains(&p.champion_id) {
            champion_ids.push(p.champion_id);
        }
        for &item in &p.items {
            if item > 0 && !item_ids.contains(&item) {
                item_ids.push(item);
            }
        }
        for spell in [p.spell1, p.spell2] {
            if spell > 0 && !spell_ids.contains(&spell) {
                spell_ids.push(spell);
            }
        }
    }
    if let Some(client) = client {
        for id in champion_ids {
            assets::ensure_champion_icon(id, Some(client));
        }
        for id in item_ids {
            assets::ensure_item_icon(id, Some(client));
        }
        for id in spell_ids {
            assets::ensure_spell_icon(id, Some(client));
        }
        for (id, path) in &augment_jobs {
            assets::ensure_augment_icon(*id, path, Some(client));
        }
        return;
    }
    std::thread::scope(|scope| {
        for chunk in item_ids.chunks(6) {
            scope.spawn(move || {
                for id in chunk {
                    assets::ensure_item_icon(*id, None);
                }
            });
        }
        scope.spawn(|| {
            for id in &spell_ids {
                assets::ensure_spell_icon(*id, None);
            }
        });
        scope.spawn(|| {
            for id in &champion_ids {
                assets::ensure_champion_icon(*id, None);
            }
        });
        scope.spawn(|| {
            for (id, path) in &augment_jobs {
                assets::ensure_augment_icon(*id, path, None);
            }
        });
    });
}

/// Download icons for claimable rewards before the page renders them.
fn prefetch_claim_icons(overview: &ClaimOverview, client: &LcuClient) {
    for item in &overview.items {
        if !item.icon_path.is_empty() {
            assets::ensure_generic_icon(&item.icon_path, Some(client));
        }
        for option in &item.options {
            if !option.icon_path.is_empty() {
                assets::ensure_generic_icon(&option.icon_path, Some(client));
            }
        }
    }
}

/// Retry one transient LCU error after a short pause and log both failures
/// when the retry does not recover.
fn retry_lcu<T>(
    mut op: impl FnMut() -> Result<T, air_lcu::LcuError>,
) -> Result<T, air_lcu::LcuError> {
    match op() {
        Ok(value) => Ok(value),
        Err(first) => {
            std::thread::sleep(Duration::from_millis(150));
            op().map_err(|second| {
                log::warn!("[查询] LCU 请求首次失败（{first}），重试仍失败：{second}");
                second
            })
        }
    }
}

fn run_search(query: &str, server_choice: &str, snapshot: Option<&Snapshot>) -> Result<Vec<Summoner>, String> {
    let Some(s) = snapshot.filter(|s| s.connected()) else {
        return Err("未连接客户端，请先启动并登录英雄联盟客户端".to_owned());
    };
    let info = s.info.clone().ok_or_else(|| "缺少客户端连接信息".to_owned())?;
    let client = LcuClient::new(info).map_err(|e| e.to_string())?;
    let current = current_server_from_snapshot(s)
        .or_else(|| client.platform_id().ok().and_then(|p| air_lcu::sgp::server_for_platform(&p)));
    let choice = server_choice.trim();
    let use_lcu = choice.is_empty() || choice == "CURRENT" || current.is_some_and(|cur| cur.id == choice);
    if use_lcu {
        let mut players = air_lcu::search_players(&client, query)?;
        if let Some(cur) = current {
            for player in &mut players {
                player.server = cur.id.to_owned();
            }
        }
        for player in &players {
            assets::ensure_profile_icon(player.profile_icon_id, Some(&client));
        }
        players.truncate(16);
        return Ok(players);
    }
    let sgp = air_lcu::sgp::SgpClient::from_lcu(&client)
        .map_err(|e| format!("SGP 数据源不可用：{e}"))?;
    let servers: Vec<&'static air_lcu::sgp::SgpServer> = if choice == "ALL" {
        air_lcu::sgp::SGP_SERVERS.iter().collect()
    } else {
        vec![air_lcu::sgp::server_by_id(choice).ok_or_else(|| format!("未知大区：{choice}"))?]
    };
    log::info!("[查询] SGP 搜索：{query:?} 大区数={}", servers.len());
    let mut players = air_lcu::sgp::search_players(&sgp, query, &servers)?;
    for player in &players {
        assets::ensure_profile_icon(player.profile_icon_id, Some(&client));
    }
    players.truncate(16);
    Ok(players)
}

fn load_profile_icons(
    client: &LcuClient,
    matches: &[MatchSummary],
    profile_icon_id: i64,
) -> (Option<PathBuf>, HashMap<u32, PathBuf>) {
    let mut champion_ids: Vec<u32> = Vec::new();
    for m in matches {
        if m.champion_id > 0 && !champion_ids.contains(&m.champion_id) {
            champion_ids.push(m.champion_id);
        }
    }
    std::thread::scope(|scope| {
        scope.spawn(move || {
            assets::ensure_profile_icon(profile_icon_id, Some(client));
        });
        let chunk_size = champion_ids.len().div_ceil(4).max(1);
        for chunk in champion_ids.chunks(chunk_size) {
            scope.spawn(move || {
                for champion_id in chunk {
                    assets::ensure_champion_icon(*champion_id, Some(client));
                }
            });
        }
    });
    let mut champion_icons = HashMap::new();
    for champion_id in &champion_ids {
        if let Some(path) = assets::existing_champion_icon(*champion_id) {
            champion_icons.insert(*champion_id, path);
        }
    }
    (assets::existing_profile_icon(profile_icon_id), champion_icons)
}

fn run_player_load_lcu(
    client: &LcuClient,
    puuid: &str,
    _display: &str,
    current_server: Option<&'static air_lcu::sgp::SgpServer>,
) -> Result<PlayerProfile, String> {
    let mut summoner = retry_lcu(|| client.summoner_by_puuid(puuid)).map_err(|error| match error {
        air_lcu::LcuError::Status { status: 404, .. } => "未在当前大区找到该玩家".to_owned(),
        other => format!("读取玩家资料失败：{other}"),
    })?;
    if let Some(server) = current_server {
        summoner.server = server.id.to_owned();
    }
    // Match history prefers SGP (hidden match histories work through it); fall
    // back to the client's own list when SGP is unavailable or returns nothing.
    let sgp_history = current_server.and_then(|server| match air_lcu::sgp::SgpClient::from_lcu(client) {
        Ok(sgp) => match sgp.match_history(server, puuid, 0, 30) {
            Ok(history) if !history.matches.is_empty() => {
                log::info!("[查询] SGP 战绩加载成功：{} 场", history.matches.len());
                Some(history)
            }
            Ok(_) => {
                log::info!("[查询] SGP 返回空战绩，改用 LCU：{puuid}");
                None
            }
            Err(error) => {
                log::warn!("[查询] SGP 战绩读取失败，改用 LCU：{error}");
                None
            }
        },
        Err(error) => {
            log::warn!("[查询] SGP 令牌获取失败，改用 LCU：{error}");
            None
        }
    });
    let ranked = match retry_lcu(|| client.ranked_stats_for(puuid)) {
        Ok(entries) => entries,
        Err(error) => {
            log::warn!("[查询] 读取玩家段位失败 puuid={puuid}: {error}");
            unranked_queue_entries()
        }
    };
    let (mut matches, sgp_matches) = match sgp_history {
        Some(history) => {
            if let Some((name, tag)) = &history.owner_name {
                if summoner.game_name.trim().is_empty() && !name.trim().is_empty() {
                    summoner.game_name = name.clone();
                    summoner.tag_line = tag.clone();
                }
            }
            (history.matches, true)
        }
        None => {
            let matches = retry_lcu(|| client.recent_matches(puuid, 30))
                .map_err(|error| format!("读取最近对局失败：{error}"))?;
            (matches, false)
        }
    };
    if sgp_matches {
        localize_sgp_matches(&mut matches, client);
    }
    let profile_icon_id = summoner.profile_icon_id;
    let (profile_icon, champion_icons) = load_profile_icons(client, &matches, profile_icon_id);
    Ok(PlayerProfile { summoner, ranked, matches, profile_icon, champion_icons, sgp_matches })
}

fn run_player_load_sgp(
    client: &LcuClient,
    server: &'static air_lcu::sgp::SgpServer,
    puuid: &str,
    display: &str,
) -> Result<PlayerProfile, String> {
    let sgp = air_lcu::sgp::SgpClient::from_lcu(client)
        .map_err(|e| format!("SGP 数据源不可用：{e}"))?;
    let puuids = vec![puuid.to_owned()];
    let (ledge_result, history_result) = std::thread::scope(|scope| {
        let ledge = scope.spawn(|| sgp.summoners_by_puuids(server, &puuids));
        let history = scope.spawn(|| sgp.match_history(server, puuid, 0, 30));
        (
            ledge.join().map_err(|_| "SGP 资料线程异常".to_owned()),
            history.join().map_err(|_| "SGP 战绩线程异常".to_owned()),
        )
    });
    let profile = ledge_result
        .and_then(|result| result.map_err(|e| format!("读取玩家资料失败：{e}")))?
        .into_iter()
        .next()
        .ok_or_else(|| format!("未在{}找到该玩家", server.name))?;
    let history = history_result
        .and_then(|result| result.map_err(|e| format!("读取最近对局失败：{e}")))?;
    // Cross-shard ranked lookups are rejected by SGP ("Invalid shard …"), so
    // the UI shows a "跨区" placeholder instead of a misleading "未定级".
    log::info!("[查询] {} 为跨区大区，段位数据暂不可用", server.name);
    let ranked = unranked_queue_entries();
    let (mut game_name, mut tag_line) = history.owner_name.unwrap_or_default();
    if game_name.trim().is_empty() {
        let (name, tag) = split_display_name(display);
        game_name = name;
        tag_line = tag;
    }
    let summoner = Summoner {
        puuid: if profile.puuid.trim().is_empty() {
            puuid.trim().to_owned()
        } else {
            profile.puuid.trim().to_owned()
        },
        game_name,
        tag_line,
        display_name: String::new(),
        summoner_level: profile.level,
        profile_icon_id: profile.profile_icon_id,
        server: server.id.to_owned(),
    };
    let mut matches = history.matches;
    localize_sgp_matches(&mut matches, client);
    let profile_icon_id = summoner.profile_icon_id;
    let (profile_icon, champion_icons) = load_profile_icons(client, &matches, profile_icon_id);
    Ok(PlayerProfile { summoner, ranked, matches, profile_icon, champion_icons, sgp_matches: true })
}

fn run_player_load(
    puuid: &str,
    display: &str,
    server: &str,
    snapshot: Option<&Snapshot>,
) -> Result<PlayerProfile, String> {
    let Some(s) = snapshot.filter(|s| s.connected()) else {
        return Err("未连接客户端，请先启动并登录英雄联盟客户端".to_owned());
    };
    let info = s.info.clone().ok_or_else(|| "缺少客户端连接信息".to_owned())?;
    let client = LcuClient::new(info).map_err(|e| e.to_string())?;
    let current = current_server_from_snapshot(s)
        .or_else(|| client.platform_id().ok().and_then(|p| air_lcu::sgp::server_for_platform(&p)));
    let selected = air_lcu::sgp::server_by_id(server);
    let is_current = match (selected, current) {
        (Some(chosen), Some(cur)) => chosen.id == cur.id,
        (None, _) => true,
        (Some(_), None) => false,
    };
    if is_current {
        return run_player_load_lcu(&client, puuid, display, current);
    }
    let target = selected.or(current).ok_or_else(|| format!("未知大区：{server}"))?;
    run_player_load_sgp(&client, target, puuid, display)
}

pub struct AppView {
    theme_id: ThemeId,
    theme: Theme,
    /// True while running the built-in offline demo (`--demo`).
    demo: bool,
    page: Page,
    snapshot: Option<Snapshot>,
    now_ms: i64,
    cmd_tx: flume::Sender<ServiceCmd>,
    settings: Settings,
    tray_on_close: Rc<Cell<bool>>,
    elevated: bool,
    quitting: Rc<Cell<bool>>,
    close_hook_installed: bool,
    /// Filters / paging / expanded card for the local player's page.
    home_list: ListState,
    /// Fallback list state used on the query page when no player tab is active.
    query_list: ListState,
    /// Open player tabs on the query page.
    query_tabs: Vec<QueryTab>,
    /// PUUID of the currently selected query tab.
    active_query: Option<String>,
    /// True while candidate results / recent searches are shown instead of a tab.
    query_show_results: bool,
    /// PUUID the home list was built for (resets filters when the account changes).
    home_owner: String,
    detail_tx: flume::Sender<DetailMsg>,
    search_tx: flume::Sender<SearchMsg>,
    player_tx: flume::Sender<PlayerMsg>,
    search_seq: u64,
    /// Query submitted before the first snapshot arrived (startup `--search`,
    /// or Enter pressed within the first moments); it runs once the snapshot
    /// tells us whether the client is live or the demo is active.
    pending_search: Option<String>,
    /// Region picker on the query page: "CURRENT", "ALL" or an SGP server id.
    query_server: String,
    query_input: String,
    /// Character index (not byte index) of the text caret inside `query_input`.
    query_cursor: usize,
    /// True when the entire `query_input` is selected (Ctrl+A).
    query_selected_all: bool,
    /// In-progress IME composition shown after the committed input.
    query_composing: String,
    query_focus: FocusHandle,
    /// Digits typed into the pager rail's editable current-page box.
    page_input: String,
    /// Which match list owns the pager input being edited.
    page_input_lane: Lane,
    page_input_focus: FocusHandle,
    search_state: SearchState,
    entity: Entity<Self>,
    _events_task: Task<()>,
    _detail_task: Task<()>,
    _search_task: Task<()>,
    _player_task: Task<()>,
    _tray_task: Option<Task<()>>,
    /// Handle of the side mini window (created deferred after startup).
    mini: Option<WindowHandle<MiniView>>,
    /// Custom ARAM lobby actions (create / enter champ select / leave).
    lobby_busy: Option<&'static str>,
    lobby_feedback: Option<(String, bool)>,
    lobby_tx: flume::Sender<LobbyMsg>,
    _lobby_task: Task<()>,
    /// Auto-accept toggles coming from the mini window.
    _auto_task: Task<()>,
    /// True for the short “刷新中…” hint after a manual refresh.
    refreshing: bool,
    refresh_tx: flume::Sender<()>,
    _refresh_task: Task<()>,
    /// Claim tools page state.
    claim_state: ClaimState,
    claim_busy: bool,
    claim_feedback: Option<(String, bool)>,
    claim_seq: u64,
    claim_tx: flume::Sender<ClaimMsg>,
    _claim_task: Task<()>,
    /// Scroll handle for the main content column (page switches jump to the top).
    content_scroll: ScrollHandle,
    /// Match-history replay download / watch feedback (one action at a time).
    replay_tx: flume::Sender<ReplayMsg>,
    _replay_task: Task<()>,
    replay_busy: Option<(i64, String)>,
    replay_note: Option<(i64, String, bool)>,
    /// Last known client replay state per game id (watch → play icon, …).
    replay_states: HashMap<i64, String>,
    /// Rank of each participant puuid fetched for match cards (solo preferred).
    rank_cache: HashMap<String, PlayerRank>,
    /// PUUIDs with a rank lookup currently in flight.
    rank_pending: HashSet<String>,
    _rank_task: Task<()>,
    /// Jobs for the persistent rank lookup pool.
    rank_job_tx: flume::Sender<(air_lcu::ClientInfo, String)>,
    /// Fetch timestamps for persisted rank entries (successful lookups only).
    rank_cached_at: HashMap<String, i64>,
    /// Team damage / gold totals per owner puuid and game id for the
    /// recent-analysis shares (the same game has different totals per side).
    analysis_cache: HashMap<String, HashMap<i64, MatchAnalysis>>,
    analysis_pending: HashSet<(String, i64)>,
    analysis_tx: flume::Sender<AnalysisBatch>,
    _analysis_task: Task<()>,
    /// All ten participant puuids per game, from the fetched match detail.
    /// The Tencent match list only carries our own row, so the card average
    /// rank needs this to include everyone in the match.
    match_participants: HashMap<i64, Vec<String>>,
    /// Installed League launchers (英雄联盟 / WeGame) detected on this PC.
    launchers: Vec<crate::winutil::GameLauncher>,
    /// Result line of the last quick-launch attempt.
    launch_feedback: Option<(String, bool)>,
    /// Full player ID most recently copied; drives the brief ✓ state.
    copied_id: Option<String>,
    copy_tx: flume::Sender<String>,
    _copy_task: Task<()>,
    /// Item ids whose match-card icons are being fetched in the background.
    item_icons_pending: HashSet<u32>,
    item_icon_tx: flume::Sender<(Vec<u32>, bool)>,
    _item_icon_task: Task<()>,
    /// Extra older matches appended via "加载更多对局" for the home player.
    home_extra_matches: Vec<MatchSummary>,
    home_more_exhausted: bool,
    more_matches_loading: bool,
    more_matches_tx: flume::Sender<MoreMatchesMsg>,
    _more_matches_task: Task<()>,
    /// Live page recent-match filter (defaults to the current mode) and dropdown state.
    live_queue_filter: LiveQueueFilter,
    live_filter_open: bool,
    live_copied: bool,
    /// User-chosen option keys per claim reward ("kind:id" -> selected option keys).
    claim_selections: HashMap<String, Vec<String>>,
    /// Whether the custom ARAM room utility is expanded on the Mini page.
    mini_custom_open: bool,
    /// Cached asset stats shown in Settings: (file_count, total_bytes).
    cache_info: (usize, u64),
    cache_note: Option<String>,
    _worker: Option<std::thread::JoinHandle<()>>,
}

impl AppView {
    pub fn new(cx: &mut Context<Self>, options: LaunchOptions) -> Self {
        let demo = options.demo;
        let mut settings = if demo { Settings::default() } else { crate::settings::load() };
        let theme_id = options
            .theme
            .or_else(|| settings.theme.as_deref().and_then(ThemeId::from_key))
            .unwrap_or(ThemeId::DEFAULT);
        if options.theme.is_some() {
            // CLI override only affects this run; don't overwrite the saved preference.
            settings.theme = None;
        }

        let entity = cx.entity();
        let query_focus = cx.focus_handle();
        let page_input_focus = cx.focus_handle();

        let (snapshot_tx, snapshot_rx) = flume::unbounded::<Snapshot>();
        let (cmd_tx, cmd_rx) = flume::unbounded::<ServiceCmd>();
        let worker = air_lcu::spawn_service(snapshot_tx, cmd_rx, cmd_tx.clone());
        let _ = cmd_tx.send(ServiceCmd::SetAutoAccept(settings.auto_accept));
        let _ = cmd_tx.send(ServiceCmd::SetAutoHonor(settings.auto_honor));

        // Opening a window needs the app to be free; defer it until this entity
        // has been returned to the app.
        let quitting = Rc::new(Cell::new(false));
        let (auto_tx, auto_rx) = flume::unbounded::<bool>();
        let deferred_entity = entity.clone();
        let deferred_quitting = quitting.clone();
        let deferred_cmd = cmd_tx.clone();
        let deferred_auto = auto_tx.clone();
        cx.defer(move |cx| {
            let Some(handle) = crate::mini::open(cx, deferred_quitting, deferred_cmd, deferred_auto, theme_id) else {
                return;
            };
            deferred_entity.update(cx, |view, cx| {
                view.mini = Some(handle);
                view.sync_mini(cx);
            });
        });

        let events_task = cx.spawn(async move |this, cx| {
            while let Ok(snapshot) = snapshot_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    if view.demo {
                        return;
                    }
                    let puuid = snapshot.summoner.puuid.clone();
                    let connected = snapshot.connected();
                    view.snapshot = Some(snapshot);
                    view.now_ms = now_ms();
                    if puuid != view.home_owner {
                        view.home_owner = puuid;
                        view.home_list.reset_all();
                        view.home_extra_matches.clear();
                        view.home_more_exhausted = false;
                    }
                    if let Some(query) = view.pending_search.take() {
                        view.spawn_search(query, cx);
                    }
                    if !connected {
                        view.claim_state = ClaimState::Idle;
                        view.claim_busy = false;
                        view.claim_feedback = None;
                    } else if view.page == Page::Claim && matches!(view.claim_state, ClaimState::Idle) {
                        view.load_claim_overview(cx);
                    }
                    let home_matches = view.snapshot.as_ref().map(|s| s.matches.clone()).unwrap_or_default();
                    view.request_ranks_for_matches(&home_matches, cx);
                    view.prefetch_item_icons(&home_matches);
                    if connected {
                        let owner = view.snapshot.as_ref().map(|s| s.summoner.puuid.clone()).unwrap_or_default();
                        view.request_analysis_for_matches(&home_matches, &owner);
                    }
                    view.sync_mini(cx);
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (detail_tx, detail_rx) = flume::unbounded::<DetailMsg>();
        let detail_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = detail_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    let state = match msg.lane {
                        Lane::Home => &mut view.home_list,
                        Lane::Query => match view.query_tabs.iter_mut().find(|tab| tab.puuid == msg.owner) {
                            Some(tab) => &mut tab.list,
                            None => return,
                        },
                    };
                    if state.expanded == Some(msg.game_id)
                        && matches!(state.details.get(&msg.game_id), Some(DetailState::Loading))
                    {
                        state.details.insert(
                            msg.game_id,
                            match msg.result {
                                Ok(detail) => DetailState::Loaded(detail),
                                Err(error) => DetailState::Failed(error),
                            },
                        );
                        cx.notify();
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (search_tx, search_rx) = flume::unbounded::<SearchMsg>();
        let search_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = search_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    if msg.seq != view.search_seq {
                        return;
                    }
                    match msg.result {
                        Err(error) => {
                            view.search_state = SearchState::Failed(error);
                            view.query_show_results = true;
                        }
                        Ok(list) if list.is_empty() => {
                            view.search_state = SearchState::Empty;
                            view.query_show_results = true;
                        }
                        Ok(list) if list.len() == 1 => {
                            let candidate = list[0].clone();
                            view.search_state = SearchState::Done(list);
                            view.query_show_results = false;
                            view.open_query_player(candidate, cx);
                        }
                        Ok(list) => {
                            view.search_state = SearchState::Done(list);
                            view.query_show_results = true;
                        }
                    }
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (player_tx, player_rx) = flume::unbounded::<PlayerMsg>();
        let player_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = player_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    let is_cross = match &msg.result {
                        Ok(profile) => view.is_cross_region(&profile.summoner),
                        Err(_) => false,
                    };
                    let mut loaded_meta: Option<(String, String, i64, String)> = None;
                    let mut ranks_to_load: Option<Vec<MatchSummary>> = None;
                    let mut analysis_to_load: Option<(Vec<MatchSummary>, String)> = None;
                    let mut icons_to_load: Option<Vec<MatchSummary>> = None;
                    if let Some(tab) = view.query_tabs.iter_mut().find(|tab| tab.puuid == msg.puuid) {
                        if matches!(tab.state, QueryTabState::Loading) {
                            match msg.result {
                                Ok(profile) => {
                                    tab.display = profile.summoner.display();
                                    tab.icon_id = profile.summoner.profile_icon_id;
                                    tab.server = profile.summoner.server.clone();
                                    loaded_meta = Some((
                                        profile.summoner.puuid.clone(),
                                        profile.summoner.display(),
                                        profile.summoner.profile_icon_id,
                                        profile.summoner.server.clone(),
                                    ));
                                    icons_to_load = Some(profile.matches.clone());
                                    if !is_cross {
                                        ranks_to_load = Some(profile.matches.clone());
                                    }
                                    if !is_cross && !profile.sgp_matches {
                                        analysis_to_load = Some((profile.matches.clone(), profile.summoner.puuid.clone()));
                                    }
                                    tab.state = QueryTabState::Loaded(profile);
                                }
                                Err(error) => tab.state = QueryTabState::Failed(error),
                            }
                            cx.notify();
                        }
                    }
                    if let Some(matches) = icons_to_load {
                        view.prefetch_item_icons(&matches);
                    }
                    if let Some(matches) = ranks_to_load {
                        view.request_ranks_for_matches(&matches, cx);
                    }
                    if let Some((matches, owner)) = analysis_to_load {
                        view.request_analysis_for_matches(&matches, &owner);
                    }
                    if let Some((puuid, label, icon_id, server)) = loaded_meta {
                        if let Some(entry) = view.settings.recent_players.iter_mut().find(|entry| entry.puuid == puuid) {
                            entry.label = label;
                            entry.icon_id = icon_id;
                            entry.server = server;
                        }
                        if !view.demo {
                            crate::settings::save(&view.settings);
                        }
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let auto_task = cx.spawn(async move |this, cx| {
            while let Ok(enabled) = auto_rx.recv_async().await {
                let result = this.update(cx, |view, cx| view.set_auto_accept(enabled, cx));
                if result.is_err() {
                    break;
                }
            }
        });

        let (lobby_tx, lobby_rx) = flume::unbounded::<LobbyMsg>();
        let lobby_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = lobby_rx.recv_async().await {
                let result = this.update(cx, |view, cx| view.finish_lobby_action(msg, cx));
                if result.is_err() {
                    break;
                }
            }
        });

        let (claim_tx, claim_rx) = flume::unbounded::<ClaimMsg>();
        let claim_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = claim_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    match msg {
                        ClaimMsg::Overview { seq, result } => {
                            if seq != view.claim_seq {
                                return;
                            }
                            view.claim_state = match result {
                                Ok(overview) => ClaimState::Loaded(overview),
                                Err(error) => ClaimState::Failed(error),
                            };
                        }
                        ClaimMsg::Claimed { seq, result } => {
                            if seq != view.claim_seq {
                                return;
                            }
                            view.claim_busy = false;
                            match result {
                                Ok((outcome, overview)) => {
                                    view.claim_state = ClaimState::Loaded(overview);
                                    let claimed = outcome.claimed.len();
                                    let (message, ok) = if outcome.failures.is_empty() {
                                        (
                                            if claimed == 0 {
                                                "没有可领取的奖励".to_owned()
                                            } else {
                                                format!("已领取 {claimed} 项奖励")
                                            },
                                            true,
                                        )
                                    } else {
                                        let detail = outcome.failures.iter().take(2).cloned().collect::<Vec<_>>().join("；");
                                        (
                                            format!("已领取 {claimed} 项，{} 项失败：{detail}", outcome.failures.len()),
                                            false,
                                        )
                                    };
                                    view.claim_feedback = Some((message, ok));
                                }
                                Err(error) => view.claim_feedback = Some((error, false)),
                            }
                        }
                    }
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (replay_tx, replay_rx) = flume::unbounded::<ReplayMsg>();
        let replay_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = replay_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    view.replay_busy = None;
                    if let Some(state) = msg.state {
                        view.replay_states.insert(msg.game_id, state);
                    }
                    let ok = msg.result.is_ok();
                    let text = match msg.result {
                        Ok(text) => text,
                        Err(error) => error,
                    };
                    view.replay_note = Some((msg.game_id, text, ok));
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (rank_tx, rank_rx) = flume::unbounded::<RankBatch>();
        let unsaved_ranks = std::cell::Cell::new(0_usize);
        let rank_task = cx.spawn(async move |this, cx| {
            while let Ok(batch) = rank_rx.recv_async().await {
                unsaved_ranks.set(unsaved_ranks.get() + batch.results.len());
                let result = this.update(cx, |view, cx| {
                    let fetched_at = now_ms();
                    for (puuid, rank) in batch.results {
                        view.rank_pending.remove(&puuid);
                        view.rank_cache.insert(puuid.clone(), rank);
                        view.rank_cached_at.insert(puuid, fetched_at);
                    }
                    for puuid in batch.failed {
                        view.rank_pending.remove(&puuid);
                        view.rank_cache.insert(puuid, PlayerRank::default());
                    }
                    if (unsaved_ranks.get() >= 20 || view.rank_pending.is_empty())
                        && !view.rank_cached_at.is_empty()
                    {
                        save_rank_cache(&view.rank_cache, &view.rank_cached_at);
                        unsaved_ranks.set(0);
                    }
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        // Persistent four-worker rank pool. A single fixed pool keeps the LCU
        // from being flooded (bursts of per-batch pools caused connection
        // errors, which silently degraded players to "未定级").
        let (rank_job_tx, rank_job_rx) = flume::unbounded::<(air_lcu::ClientInfo, String)>();
        for worker_index in 0..4_u32 {
            let job_rx = rank_job_rx.clone();
            let batch_tx = rank_tx.clone();
            std::thread::Builder::new()
                .name(format!("air-rank-{worker_index}"))
                .spawn(move || {
                    let mut client: Option<(air_lcu::ClientInfo, LcuClient)> = None;
                    while let Ok((info, puuid)) = job_rx.recv() {
                        let stale = match &client {
                            Some((cached, _)) => cached.port != info.port || cached.token != info.token,
                            None => true,
                        };
                        if stale {
                            match LcuClient::new(info.clone()) {
                                Ok(new_client) => client = Some((info, new_client)),
                                Err(_) => {
                                    let _ = batch_tx.send(RankBatch { results: Vec::new(), failed: vec![puuid] });
                                    continue;
                                }
                            }
                        }
                        let Some((_, lcu)) = client.as_ref() else {
                            continue;
                        };
                        let mut outcome = lcu.ranked_stats_for(&puuid);
                        if outcome.is_err() {
                            // One quick retry smooths over transient LCU hiccups.
                            std::thread::sleep(Duration::from_millis(80));
                            outcome = lcu.ranked_stats_for(&puuid);
                        }
                        match outcome {
                            Ok(entries) => {
                                let _ = batch_tx.send(RankBatch {
                                    results: vec![(puuid, PlayerRank::from_entries(&entries))],
                                    failed: Vec::new(),
                                });
                            }
                            Err(_) => {
                                let _ = batch_tx.send(RankBatch { results: Vec::new(), failed: vec![puuid] });
                            }
                        }
                    }
                })
                .ok();
        }

        let (copy_tx, copy_rx) = flume::unbounded::<String>();
        let copy_task = cx.spawn(async move |this, cx| {
            while let Ok(copied) = copy_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    if copied == "__live_summary__" {
                        view.live_copied = false;
                        cx.notify();
                    } else if view.copied_id.as_deref() == Some(copied.as_str()) {
                        view.copied_id = None;
                        cx.notify();
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (analysis_tx, analysis_rx) = flume::unbounded::<AnalysisBatch>();
        let analysis_task = cx.spawn(async move |this, cx| {
            while let Ok(batch) = analysis_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    let owner = batch.owner;
                    let mut rank_requests: Vec<String> = Vec::new();
                    for (game_id, analysis, participants) in batch.results {
                        view.analysis_pending.remove(&(owner.clone(), game_id));
                        view.analysis_cache.entry(owner.clone()).or_default().insert(game_id, analysis);
                        if !participants.is_empty() {
                            rank_requests.extend(participants.iter().cloned());
                            view.match_participants.insert(game_id, participants);
                        }
                    }
                    for game_id in batch.failed {
                        view.analysis_pending.remove(&(owner.clone(), game_id));
                        // Remember the miss with empty totals so the snapshot
                        // watcher does not keep refetching a game without data.
                        view.analysis_cache
                            .entry(owner.clone())
                            .or_default()
                            .insert(game_id, MatchAnalysis::default());
                    }
                    if !rank_requests.is_empty() {
                        view.request_ranks_for_puuids(rank_requests, cx);
                    }
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (refresh_tx, refresh_rx) = flume::unbounded::<()>();
        let refresh_task = cx.spawn(async move |this, cx| {
            while refresh_rx.recv_async().await.is_ok() {
                let result = this.update(cx, |view, cx| {
                    view.refreshing = false;
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let (item_icon_tx, item_icon_rx) = flume::unbounded::<(Vec<u32>, bool)>();
        let item_icon_task = cx.spawn(async move |this, cx| {
            while let Ok((requested, fetched_any)) = item_icon_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    for id in &requested {
                        view.item_icons_pending.remove(id);
                    }
                    if fetched_any {
                        cx.notify();
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });

        // Pre-download the official client tier emblems in the background; the
        // rank cards repaint as soon as the PNGs land in the cache.
        let rank_icon_tx = item_icon_tx.clone();
        std::thread::Builder::new()
            .name("air-rank-emblems".to_owned())
            .spawn(move || {
                if assets::ensure_rank_emblems() {
                    let _ = rank_icon_tx.send((Vec::new(), true));
                }
            })
            .ok();

        // System tray: clicking the icon restores the window; its menu can quit.
        let (tray_tx, tray_rx) = flume::unbounded::<TrayEvent>();
        let tray_started = crate::tray::spawn(tray_tx);
        let tray_task = tray_started.then(|| {
            cx.spawn(async move |this, cx| {
                while let Ok(event) = tray_rx.recv_async().await {
                    let result = this.update(cx, |view, cx| match event {
                        TrayEvent::Show => {
                            crate::winutil::show_main_window();
                            cx.activate(true);
                            view.request_refresh();
                            cx.notify();
                        }
                        TrayEvent::Quit => {
                            view.quitting.set(true);
                            cx.quit();
                        }
                    });
                    if result.is_err() {
                        break;
                    }
                }
            })
        });

        let (more_matches_tx, more_matches_rx) = flume::unbounded::<MoreMatchesMsg>();
        let more_matches_task = cx.spawn(async move |this, cx| {
            while let Ok(msg) = more_matches_rx.recv_async().await {
                let result = this.update(cx, |view, cx| {
                    view.more_matches_loading = false;
                    if let Ok(extra) = msg.result {
                        if extra.is_empty() {
                            match msg.lane {
                                Lane::Home => view.home_more_exhausted = true,
                                Lane::Query => {
                                    if let Some(tab) = view.query_tabs.iter_mut().find(|t| t.puuid == msg.owner) {
                                        tab.more_exhausted = true;
                                    }
                                }
                            }
                        } else {
                            let mut appended = Vec::new();
                            match msg.lane {
                                Lane::Home => {
                                    let base_ids: HashSet<i64> = view
                                        .snapshot
                                        .as_ref()
                                        .map(|s| s.matches.iter().map(|m| m.game_id).collect())
                                        .unwrap_or_default();
                                    let existing_extra: HashSet<i64> =
                                        view.home_extra_matches.iter().map(|m| m.game_id).collect();
                                    for m in extra {
                                        if !base_ids.contains(&m.game_id) && !existing_extra.contains(&m.game_id) {
                                            appended.push(m.clone());
                                            view.home_extra_matches.push(m);
                                        }
                                    }
                                    if appended.is_empty() {
                                        view.home_more_exhausted = true;
                                    }
                                }
                                Lane::Query => {
                                    if let Some(tab) = view.query_tabs.iter_mut().find(|t| t.puuid == msg.owner) {
                                        if let QueryTabState::Loaded(profile) = &mut tab.state {
                                            let existing: HashSet<i64> =
                                                profile.matches.iter().map(|m| m.game_id).collect();
                                            for m in extra {
                                                if !existing.contains(&m.game_id) {
                                                    appended.push(m.clone());
                                                    profile.matches.push(m);
                                                }
                                            }
                                            if appended.is_empty() {
                                                tab.more_exhausted = true;
                                            }
                                        }
                                    }
                                }
                            }
                            if !appended.is_empty() {
                                let (cross, sgp_matches) = match msg.lane {
                                    Lane::Home => (false, false),
                                    Lane::Query => view
                                        .query_tabs
                                        .iter()
                                        .find(|tab| tab.puuid == msg.owner)
                                        .map(|tab| {
                                            let cross = !view.is_current_server(&tab.server);
                                            let sgp_matches = matches!(&tab.state, QueryTabState::Loaded(profile) if profile.sgp_matches);
                                            (cross, sgp_matches)
                                        })
                                        .unwrap_or((false, false)),
                                };
                                if !cross {
                                    view.request_ranks_for_matches(&appended, cx);
                                }
                                view.prefetch_item_icons(&appended);
                                if !cross && !sgp_matches {
                                    view.request_analysis_for_matches(&appended, &msg.owner);
                                }
                            }
                        }
                    }
                    cx.notify();
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let launchers = crate::winutil::detect_launchers();
        let cache_info = assets::cache_stats();
        let (rank_cache, rank_cached_at) = load_rank_cache();
        let mut view = Self {
            theme_id,
            theme: ThemeId::palette(theme_id),
            demo,
            page: options.page.unwrap_or(Page::Home),
            snapshot: None,
            now_ms: now_ms(),
            cmd_tx,
            tray_on_close: Rc::new(Cell::new(settings.tray_on_close)),
            settings,
            elevated: crate::winutil::is_elevated(),
            quitting,
            close_hook_installed: false,
            home_list: ListState::new(),
            query_list: ListState::new(),
            home_owner: String::new(),
            detail_tx,
            search_tx,
            player_tx,
            search_seq: 0,
            pending_search: None,
            query_server: "CURRENT".to_owned(),
            query_input: String::new(),
            query_cursor: 0,
            query_selected_all: false,
            query_composing: String::new(),
            query_focus,
            page_input: String::new(),
            page_input_lane: Lane::Home,
            page_input_focus,
            search_state: SearchState::Idle,
            query_tabs: Vec::new(),
            active_query: None,
            query_show_results: true,
            entity,
            _events_task: events_task,
            _detail_task: detail_task,
            _search_task: search_task,
            _player_task: player_task,
            _tray_task: tray_task,
            mini: None,
            lobby_busy: None,
            lobby_feedback: None,
            lobby_tx,
            _lobby_task: lobby_task,
            _auto_task: auto_task,
            refreshing: false,
            refresh_tx,
            _refresh_task: refresh_task,
            claim_state: ClaimState::Idle,
            claim_busy: false,
            claim_feedback: None,
            claim_seq: 0,
            claim_tx,
            _claim_task: claim_task,
            content_scroll: ScrollHandle::new(),
            replay_tx,
            _replay_task: replay_task,
            replay_busy: None,
            replay_note: None,
            replay_states: HashMap::new(),
            rank_cache,
            rank_pending: HashSet::new(),
            _rank_task: rank_task,
            rank_job_tx,
            rank_cached_at,
            analysis_cache: HashMap::new(),
            analysis_pending: HashSet::new(),
            analysis_tx,
            _analysis_task: analysis_task,
            match_participants: HashMap::new(),
            launchers,
            launch_feedback: None,
            copied_id: None,
            copy_tx,
            _copy_task: copy_task,
            item_icons_pending: HashSet::new(),
            item_icon_tx,
            _item_icon_task: item_icon_task,
            home_extra_matches: Vec::new(),
            home_more_exhausted: false,
            more_matches_loading: false,
            more_matches_tx,
            _more_matches_task: more_matches_task,
            live_queue_filter: LiveQueueFilter::Current,
            live_filter_open: false,
            live_copied: false,
            claim_selections: HashMap::new(),
            mini_custom_open: false,
            cache_info,
            cache_note: None,
            _worker: worker,
        };
        if view.demo {
            view.snapshot = Some(demo_snapshot());
            view.home_owner = "demo-puuid".to_owned();
            view.warm_demo_assets();
        }
        if let Some(text) = options.search {
            view.query_cursor = text.chars().count();
            view.query_input = text;
            view.page = Page::Query;
            view.submit_search(cx);
        }
        view
    }

    fn set_theme(&mut self, theme_id: ThemeId, cx: &mut Context<Self>) {
        if self.theme_id == theme_id {
            return;
        }
        self.theme_id = theme_id;
        self.theme = ThemeId::palette(theme_id);
        self.settings.theme = Some(theme_id.key().to_owned());
        crate::settings::save(&self.settings);
        self.sync_mini(cx);
        cx.notify();
    }

    /// Push the newest snapshot, settings and theme to the side mini window.
    fn sync_mini(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.mini else {
            return;
        };
        let snapshot = self.snapshot.clone();
        let enabled = self.settings.mini_window;
        let auto_accept = self.settings.auto_accept;
        let theme_id = self.theme_id;
        let _ = handle.update(cx, |mini, _window, cx| {
            mini.sync(snapshot, enabled, auto_accept, theme_id, cx)
        });
    }

    fn toggle_mini_window(&mut self, cx: &mut Context<Self>) {
        self.settings.mini_window = !self.settings.mini_window;
        crate::settings::save(&self.settings);
        self.sync_mini(cx);
        cx.notify();
    }

    /// Create / enter / leave a custom 海克斯大乱斗 lobby through the LCU.
    fn run_lobby_action(&mut self, action: LobbyAction, cx: &mut Context<Self>) {
        if self.lobby_busy.is_some() {
            return;
        }
        let Some(snapshot) = self.snapshot.as_ref().filter(|snapshot| snapshot.connected()) else {
            self.lobby_feedback = Some(("未连接客户端，无法操作自定义房间".to_owned(), false));
            cx.notify();
            return;
        };
        let Some(info) = snapshot.info.clone() else {
            return;
        };
        let in_lobby = snapshot.phase == "Lobby";
        let display = snapshot.summoner.display();
        let game_name = display.split(" #").next().unwrap_or("Air").trim();
        let owner = if game_name.is_empty() { "Air" } else { game_name };
        let lobby_name = format!("{owner}的对局");
        self.lobby_busy = Some(match action {
            LobbyAction::Create => "正在创建自定义乱斗房间…",
            LobbyAction::StartChampSelect => "正在进入选人阶段…",
            LobbyAction::Leave => "正在离开房间…",
        });
        self.lobby_feedback = None;
        cx.notify();
        let tx = self.lobby_tx.clone();
        let cmd_tx = self.cmd_tx.clone();
        std::thread::Builder::new()
            .name("air-lobby".to_owned())
            .spawn(move || {
                let result = (|| -> Result<(), String> {
                    let client = LcuClient::new(info).map_err(|error| error.to_string())?;
                    match action {
                        LobbyAction::Create => {
                            // Leaving an existing lobby first keeps "create" idempotent.
                            if in_lobby {
                                let _ = client.leave_lobby();
                                std::thread::sleep(std::time::Duration::from_millis(450));
                            }
                            client
                                .create_custom_lobby(
                                    CUSTOM_ARAM_QUEUE_ID,
                                    CUSTOM_ARAM_GAME_MODE,
                                    CUSTOM_ARAM_MAP_ID,
                                    &lobby_name,
                                )
                                .map_err(|error| error.to_string())
                        }
                        LobbyAction::StartChampSelect => {
                            client.start_custom_champ_select().map_err(|error| error.to_string())
                        }
                        LobbyAction::Leave => client.leave_lobby().map_err(|error| error.to_string()),
                    }
                })();
                let _ = cmd_tx.send(ServiceCmd::RefreshNow);
                let _ = tx.send(LobbyMsg { action, result });
            })
            .ok();
    }

    fn finish_lobby_action(&mut self, msg: LobbyMsg, cx: &mut Context<Self>) {
        self.lobby_busy = None;
        match msg.result {
            Ok(()) => {
                let text = match msg.action {
                    LobbyAction::Create => "已创建自定义海克斯大乱斗房间，可点击“进入选人阶段”开始英雄选择",
                    LobbyAction::StartChampSelect => "已进入选人阶段，对局小窗会贴附在客户端右侧",
                    LobbyAction::Leave => "已离开当前房间",
                };
                self.lobby_feedback = Some((text.to_owned(), true));
            }
            Err(error) => {
                let detail: String = error.chars().take(90).collect();
                let prefix = match msg.action {
                    LobbyAction::Create => "创建房间失败",
                    LobbyAction::StartChampSelect => "进入选人失败",
                    LobbyAction::Leave => "离开房间失败",
                };
                self.lobby_feedback = Some((format!("{prefix}：{detail}"), false));
            }
        }
        cx.notify();
    }

    /// Apply the auto-accept setting (from the settings page or the mini window).
    fn set_auto_accept(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.settings.auto_accept == enabled {
            return;
        }
        self.settings.auto_accept = enabled;
        crate::settings::save(&self.settings);
        let _ = self.cmd_tx.send(ServiceCmd::SetAutoAccept(enabled));
        self.sync_mini(cx);
        cx.notify();
    }

    fn toggle_auto_accept(&mut self, cx: &mut Context<Self>) {
        let next = !self.settings.auto_accept;
        self.set_auto_accept(next, cx);
    }

    fn toggle_auto_honor(&mut self, cx: &mut Context<Self>) {
        self.settings.auto_honor = !self.settings.auto_honor;
        crate::settings::save(&self.settings);
        let _ = self.cmd_tx.send(ServiceCmd::SetAutoHonor(self.settings.auto_honor));
        cx.notify();
    }

    fn toggle_tray_on_close(&mut self, cx: &mut Context<Self>) {
        self.settings.tray_on_close = !self.settings.tray_on_close;
        self.tray_on_close.set(self.settings.tray_on_close);
        crate::settings::save(&self.settings);
        cx.notify();
    }

    fn restart_as_admin(&mut self, cx: &mut Context<Self>) {
        self.quitting.set(true);
        if crate::winutil::relaunch_as_admin() {
            cx.quit();
        } else {
            // User dismissed the UAC prompt: stay open.
            self.quitting.set(false);
            cx.notify();
        }
    }

    fn request_refresh(&self) {
        let _ = self.cmd_tx.send(ServiceCmd::RefreshNow);
    }

    /// Refresh the local overview and show a short “刷新中…” hint. The worker
    /// only pushes snapshots when data changes, so the hint clears on a timer
    /// rather than waiting for a new snapshot.
    fn start_refresh(&mut self, cx: &mut Context<Self>) {
        self.request_refresh();
        self.refreshing = true;
        let tx = self.refresh_tx.clone();
        std::thread::Builder::new()
            .name("air-refresh-hint".to_owned())
            .spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1200));
                let _ = tx.send(());
            })
            .ok();
        cx.notify();
    }

    fn active_query_index(&self) -> Option<usize> {
        let key = self.active_query.as_deref()?;
        self.query_tabs.iter().position(|tab| tab.puuid == key)
    }

    fn list(&self, lane: Lane) -> &ListState {
        if lane == Lane::Home {
            return &self.home_list;
        }
        match self.active_query_index() {
            Some(index) => &self.query_tabs[index].list,
            None => &self.query_list,
        }
    }

    fn list_mut(&mut self, lane: Lane) -> &mut ListState {
        if lane == Lane::Home {
            return &mut self.home_list;
        }
        match self.active_query_index() {
            Some(index) => &mut self.query_tabs[index].list,
            None => &mut self.query_list,
        }
    }

    /// True while a live client is connected; disconnected pages show the
    /// connect gate instead of any match history.
    fn connected(&self) -> bool {
        self.snapshot.as_ref().is_some_and(Snapshot::connected)
    }

    /// Pre-fetch demo avatar / augment icons in the background.
    fn warm_demo_assets(&self) {
        std::thread::Builder::new()
            .name("air-demo-assets".to_owned())
            .spawn(|| {
                for member in mock::demo_roster() {
                    let _ = assets::ensure_profile_icon(member.profile_icon_id, None);
                }
                for (_, info) in mock::demo_augment_catalog() {
                    let _ = assets::ensure_augment_icon(info.id, &info.icon_path, None);
                }
            })
            .ok();
    }

    /// PUUID of the local account; empty while disconnected.
    fn self_puuid(&self) -> String {
        self.snapshot
            .as_ref()
            .filter(|s| s.connected())
            .map_or_else(String::new, |s| s.summoner.puuid.clone())
    }

    /// SGP shard the client is currently logged into.
    fn current_server_id(&self) -> Option<&'static str> {
        self.snapshot
            .as_ref()
            .filter(|s| s.connected())
            .and_then(|s| air_lcu::sgp::server_for_platform(&s.platform_id))
            .map(|server| server.id)
    }

    fn is_current_server(&self, server: &str) -> bool {
        let server = server.trim();
        if server.is_empty() {
            return true;
        }
        self.current_server_id().is_some_and(|id| id == server)
    }

    fn is_cross_region(&self, summoner: &Summoner) -> bool {
        let server = summoner.server.trim();
        !server.is_empty() && !self.is_current_server(server)
    }

    fn lane_server(&self, lane: Lane) -> String {
        match lane {
            Lane::Home => String::new(),
            Lane::Query => self
                .active_query_index()
                .map(|index| self.query_tabs[index].server.clone())
                .unwrap_or_default(),
        }
    }

    /// Cross-shard rank lookups are rejected by SGP, so cards show this muted
    /// badge instead of a misleading "未定级" pill.
    fn cross_region_chip(&self, height: f32, font_size: f32) -> Div {
        let theme = self.theme;
        div()
            .flex_none()
            .h(px(height))
            .px(px(7.))
            .rounded(px(4.))
            .bg(with_alpha(theme.text, 0.055))
            .flex()
            .items_center()
            .text_size(px(font_size))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_subtle())
            .child("跨区")
    }

    fn self_profile(&self) -> PlayerProfile {
        match self.snapshot.as_ref().filter(|s| s.connected()) {
            Some(s) => {
                let mut matches = s.matches.clone();
                if !self.home_extra_matches.is_empty() {
                    let seen: HashSet<i64> = matches.iter().map(|m| m.game_id).collect();
                    for m in &self.home_extra_matches {
                        if !seen.contains(&m.game_id) {
                            matches.push(m.clone());
                        }
                    }
                }
                PlayerProfile {
                    summoner: s.summoner.clone(),
                    ranked: s.ranked.clone(),
                    matches,
                    profile_icon: s.profile_icon.clone(),
                    champion_icons: s.champion_icons.clone(),
                    sgp_matches: false,
                }
            }
            None => PlayerProfile {
                summoner: Summoner::default(),
                ranked: unranked_queue_entries(),
                matches: Vec::new(),
                profile_icon: None,
                champion_icons: HashMap::new(),
                sgp_matches: false,
            },
        }
    }

    /// Fetch the next 30 older matches for the given lane (Home or active Query tab).
    fn load_more_matches(&mut self, lane: Lane, cx: &mut Context<Self>) {
        if self.demo || self.more_matches_loading {
            return;
        }
        let Some(info) = self.snapshot.as_ref().filter(|s| s.connected()).and_then(|s| s.info.clone()) else {
            return;
        };
        let (owner, current_len, server) = match lane {
            Lane::Home => (self.self_puuid(), self.self_profile().matches.len(), String::new()),
            Lane::Query => match self.active_query_index() {
                Some(index) => match &self.query_tabs[index].state {
                    QueryTabState::Loaded(profile) => (
                        self.query_tabs[index].puuid.clone(),
                        profile.matches.len(),
                        self.query_tabs[index].server.clone(),
                    ),
                    _ => return,
                },
                None => return,
            },
        };
        if owner.is_empty() {
            return;
        }
        let beg = current_len as u32;
        let end = beg.saturating_add(29);
        let sgp_server = match lane {
            Lane::Home => None,
            Lane::Query => air_lcu::sgp::server_by_id(&server),
        };
        self.more_matches_loading = true;
        cx.notify();
        let tx = self.more_matches_tx.clone();
        let load_owner = owner.clone();
        std::thread::Builder::new()
            .name("air-more-matches".to_owned())
            .spawn(move || {
                let result = LcuClient::new(info)
                    .map_err(|e| e.to_string())
                    .and_then(|client| {
                        if let Some(target) = sgp_server {
                            let sgp = air_lcu::sgp::SgpClient::from_lcu(&client)
                                .map_err(|e| e.to_string())?;
                            let mut list = sgp
                                .match_history(target, &load_owner, beg, 30)
                                .map_err(|e| e.to_string())?
                                .matches;
                            localize_sgp_matches(&mut list, &client);
                            for m in &list {
                                assets::ensure_champion_icon(m.champion_id, Some(&client));
                            }
                            return Ok(list);
                        }
                        let list = client
                            .recent_matches_range(&load_owner, beg, end)
                            .map_err(|e| e.to_string())?;
                        for m in &list {
                            assets::ensure_champion_icon(m.champion_id, Some(&client));
                        }
                        Ok(list)
                    });
                let _ = tx.send(MoreMatchesMsg { lane, owner, result });
            })
            .ok();
    }

    fn toggle_bookmark_player(&mut self, summoner: &Summoner, cx: &mut Context<Self>) {
        self.settings.toggle_bookmark(RecentPlayer {
            puuid: summoner.puuid.clone(),
            label: summoner.display(),
            icon_id: summoner.profile_icon_id,
            server: summoner.server.clone(),
        });
        crate::settings::save(&self.settings);
        cx.notify();
    }

    fn clear_icon_cache(&mut self, cx: &mut Context<Self>) {
        match assets::clear_cache() {
            Ok(removed) => {
                self.cache_info = assets::cache_stats();
                self.cache_note = Some(if removed == 0 {
                    "缓存目录已经是空的".to_owned()
                } else {
                    format!("已清理 {removed} 个缓存文件")
                });
            }
            Err(error) => {
                self.cache_note = Some(format!("清理缓存失败：{error}"));
            }
        }
        cx.notify();
    }

    fn copy_live_summary(&mut self, game: &LiveGameInfo, cx: &mut Context<Self>) {
        let text = format_live_summary_text(game);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        self.live_copied = true;
        let tx = self.copy_tx.clone();
        std::thread::Builder::new()
            .name("air-live-copy-hint".to_owned())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1800));
                let _ = tx.send("__live_summary__".to_owned());
            })
            .ok();
        cx.notify();
    }

    /// Re-scan installed launchers (after the user installed one or to refresh
    /// the running state).
    fn refresh_launchers(&mut self) {
        self.launchers = crate::winutil::detect_launchers();
    }

    /// Start one detected launcher and poll for the client connection shortly
    /// after, so the page switches to live data as soon as it comes up.
    fn launch_game(&mut self, path: PathBuf, label: &'static str, cx: &mut Context<Self>) {
        match crate::winutil::launch_game(&path) {
            Ok(()) => {
                self.launch_feedback = Some((format!("已启动 {label}，检测到客户端后会自动连接"), true));
                self.refreshing = true;
                let tx = self.refresh_tx.clone();
                let cmd = self.cmd_tx.clone();
                std::thread::Builder::new()
                    .name("air-launch-wait".to_owned())
                    .spawn(move || {
                        std::thread::sleep(Duration::from_millis(2500));
                        let _ = cmd.send(ServiceCmd::RefreshNow);
                        let _ = tx.send(());
                    })
                    .ok();
            }
            Err(error) => {
                self.launch_feedback = Some((format!("无法启动 {label}：{error}"), false));
            }
        }
        cx.notify();
    }

    /// Copy a player's full Riot ID to the system clipboard and flash a ✓
    /// state on the button for a moment.
    fn copy_player_id(&mut self, id_text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(id_text.clone()));
        self.copied_id = Some(id_text.clone());
        let tx = self.copy_tx.clone();
        std::thread::Builder::new()
            .name("air-copy-hint".to_owned())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(1600));
                let _ = tx.send(id_text);
            })
            .ok();
        cx.notify();
    }

    /// Small copy-to-clipboard icon button placed next to player IDs.
    fn copy_id_button(
        &self,
        id_text: String,
        element_key: (&'static str, usize),
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = self.theme;
        let copied = self.copied_id.as_deref() == Some(id_text.as_str());
        let tip = if copied { "已复制".to_owned() } else { format!("复制 ID：{id_text}") };
        let icon_color = if copied { theme.accent() } else { theme.text_subtle() };
        let icon = icons::icon(if copied { Icon::Check } else { Icon::Copy }, 13., icon_color);
        let click_id = id_text.clone();
        div()
            .id(element_key)
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.))
            .rounded(px(6.))
            .border_1()
            .border_color(if copied { theme.accent_line() } else { with_alpha(theme.border, 0.85) })
            .bg(if copied { theme.accent_soft() } else { with_alpha(0x000000, 0.0) })
            .cursor_pointer()
            .hover(move |s| s.bg(theme.wash()))
            .tooltip_show_delay(Duration::from_millis(150))
            .tooltip(move |_window, cx| cx.new(|_| HintTooltip { theme, text: tip.clone() }).into())
            .on_click(cx.listener(
                move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    cx.stop_propagation();
                    this.copy_player_id(click_id.clone(), cx);
                },
            ))
            .child(icon)
    }

    /// Quick-launch buttons for every launcher found on this PC.
    fn launcher_buttons(&self, full_width: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.launchers
            .iter()
            .enumerate()
            .map(|(index, launcher)| {
                let path = launcher.path.clone();
                let label = launcher.label;
                let button = ui::button(&self.theme, ("launch-game", index), format!("启动 {label}"), index == 0)
                    .on_click(cx.listener(
                        move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.launch_game(path.clone(), label, cx);
                        },
                    ));
                let button = if full_width { button.w_full() } else { button };
                button.into_any_element()
            })
            .collect()
    }

    /// Stats for the overview card over a specific match slice (either full or filtered),
    /// merging cached team totals when present.
    fn stats_for_matches(&self, matches: &[MatchSummary], owner: &str) -> MatchStats {
        let has_owner = self.analysis_cache.get(owner).is_some_and(|games| !games.is_empty());
        if !has_owner {
            match_stats(matches)
        } else {
            match_stats_with_analysis(matches, Some(&self.analysis_cache), owner)
        }
    }

    /// Fetch match details in the background to fill team damage / gold totals
    /// for the "近期分析" shares; the match list only carries our own row.
    fn request_analysis_for_matches(&mut self, matches: &[MatchSummary], owner_puuid: &str) {
        if self.demo || !self.connected() {
            return;
        }
        let Some(info) = self.snapshot.as_ref().filter(|s| s.connected()).and_then(|s| s.info.clone()) else {
            return;
        };
        let cached_games = self.analysis_cache.get(owner_puuid);
        let mut todo: Vec<i64> = Vec::new();
        for m in matches {
            if m.game_id > 0
                && !cached_games.is_some_and(|games| games.contains_key(&m.game_id))
                && !self.analysis_pending.contains(&(owner_puuid.to_owned(), m.game_id))
                && !todo.contains(&m.game_id)
            {
                todo.push(m.game_id);
            }
        }
        if todo.is_empty() {
            return;
        }
        for id in &todo {
            self.analysis_pending.insert((owner_puuid.to_owned(), *id));
        }
        let cleanup = todo.clone();
        let owner = owner_puuid.to_owned();
        let tx = self.analysis_tx.clone();
        let spawned = std::thread::Builder::new()
            .name("air-analysis".to_owned())
            .spawn(move || {
                // Details are cheap and keeping the match order means the most
                // recent match's participants get their ranks queued first, so
                // the visible cards settle top-down.
                let Ok(client) = LcuClient::new(info) else {
                    let _ = tx.send(AnalysisBatch { owner, results: Vec::new(), failed: todo });
                    return;
                };
                let mut results = Vec::new();
                let mut failed = Vec::new();
                for game_id in todo {
                    match client.match_detail(game_id, &owner) {
                        Ok(detail) => {
                            let analysis = analysis_from_detail(&detail).unwrap_or_default();
                            let mut participants: Vec<String> = Vec::new();
                            for player in &detail.players {
                                let puuid = player.puuid.trim();
                                if !puuid.is_empty() && !participants.iter().any(|p| p == puuid) {
                                    participants.push(puuid.to_owned());
                                }
                            }
                            results.push((game_id, analysis, participants));
                        }
                        Err(_) => failed.push(game_id),
                    }
                }
                let _ = tx.send(AnalysisBatch { owner, results, failed });
            })
            .is_ok();
        if !spawned {
            for id in &cleanup {
                self.analysis_pending.remove(&(owner_puuid.to_owned(), *id));
            }
        }
    }

    /// Fetch missing item & spell icons used by match-card rows in the background.
    fn prefetch_item_icons(&mut self, matches: &[MatchSummary]) {
        if self.demo || !self.connected() {
            return;
        }
        let mut missing_items: Vec<u32> = Vec::new();
        let mut missing_spells: Vec<u32> = Vec::new();
        for m in matches {
            for &id in &m.items {
                if id > 0
                    && assets::existing_item_icon(id).is_none()
                    && !self.item_icons_pending.contains(&id)
                    && !missing_items.contains(&id)
                {
                    missing_items.push(id);
                }
            }
            for id in [m.spell1, m.spell2] {
                if id > 0 && assets::existing_spell_icon(id).is_none() && !missing_spells.contains(&id) {
                    missing_spells.push(id);
                }
            }
        }
        if missing_items.is_empty() && missing_spells.is_empty() {
            return;
        }
        for id in &missing_items {
            self.item_icons_pending.insert(*id);
        }
        let info = self.snapshot.as_ref().and_then(|s| s.info.clone());
        let tx = self.item_icon_tx.clone();
        let requested = missing_items.clone();
        std::thread::Builder::new()
            .name("air-item-icons".to_owned())
            .spawn(move || {
                let client = info.and_then(|info| LcuClient::new(info).ok());
                let _ = air_lcu::catalogs::items(client.as_ref());
                let _ = air_lcu::catalogs::spells(client.as_ref());
                let mut fetched_any = false;
                for id in &missing_items {
                    if assets::ensure_item_icon(*id, client.as_ref()).is_some() {
                        fetched_any = true;
                    }
                }
                for id in &missing_spells {
                    if assets::ensure_spell_icon(*id, client.as_ref()).is_some() {
                        fetched_any = true;
                    }
                }
                let _ = tx.send((requested, fetched_any));
            })
            .ok();
    }

    /// Shown on the stats pages while no client is connected: no match history
    /// or demo stats, just connection status and quick-launch buttons for the
    /// launchers (英雄联盟 / WeGame) actually installed on this PC.
    fn connect_gate(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let probing = self.snapshot.is_none();
        let (title, detail) = if probing {
            ("正在连接客户端", "正在查找运行中的英雄联盟客户端…".to_owned())
        } else {
            let note = self.snapshot.as_ref().map(|s| s.note.trim().to_owned()).unwrap_or_default();
            (
                "未连接客户端",
                if note.is_empty() {
                    "未检测到运行中的客户端，请启动 WeGame 或英雄联盟客户端并登录。".to_owned()
                } else {
                    format!("{note}。")
                },
            )
        };
        let detected = if self.launchers.is_empty() {
            "未检测到 WeGame 或英雄联盟安装，请手动启动客户端后点击“重新检测并连接”。".to_owned()
        } else {
            let names: Vec<String> = self
                .launchers
                .iter()
                .map(|launcher| {
                    if launcher.running {
                        format!("{}（运行中）", launcher.label)
                    } else {
                        launcher.label.to_owned()
                    }
                })
                .collect();
            format!("已检测到：{}", names.join("、"))
        };
        let mut card = ui::card(&theme)
            .w(px(580.))
            .p(px(28.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(48.))
                    .rounded(px(13.))
                    .bg(theme.accent_soft())
                    .child(icons::icon(Icon::Shield, 22., theme.accent())),
            )
            .child(
                div()
                    .text_size(px(19.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme.text())
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_muted())
                    .line_height(px(20.))
                    .child(detail),
            );
        if !probing {
            card = card
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme.text_subtle())
                        .child(detected),
                )
                .child(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.))
                        .flex_wrap()
                        .children(self.launcher_buttons(false, cx))
                        .child(
                            ui::button(&theme, "gate-reconnect", "重新检测并连接", false).on_click(cx.listener(
                                |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                    this.refresh_launchers();
                                    this.launch_feedback = None;
                                    this.start_refresh(cx);
                                },
                            )),
                        ),
                );
            if let Some((message, ok)) = &self.launch_feedback {
                card = card.child(
                    div()
                        .text_size(px(12.))
                        .text_color(if *ok { theme.success() } else { theme.danger() })
                        .child(message.clone()),
                );
            }
            card = card.child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_subtle())
                    .child("启动客户端并登录后，本页会自动刷新为你的战绩。"),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(48.))
            .child(card)
            .into_any_element()
    }

    /// Owner of the match history currently shown in a lane.
    fn list_owner(&self, lane: Lane) -> String {
        match lane {
            Lane::Home => self.self_puuid(),
            Lane::Query => self
                .active_query_index()
                .map_or_else(String::new, |index| self.query_tabs[index].puuid.clone()),
        }
    }

    fn input_text(&self) -> String {
        format!("{}{}", self.query_input, self.query_composing)
    }

    /// Editing the query clears an old "empty / failed" hint so it cannot linger.
    fn note_input_changed(&mut self) {
        if matches!(self.search_state, SearchState::Failed(_) | SearchState::Empty) {
            self.search_state = SearchState::Idle;
        }
    }

    /// Toggle an inline match card; loads its scoreboard on first expansion.
    fn start_detail_load(&mut self, lane: Lane, summary: &MatchSummary, retry: bool, cx: &mut Context<Self>) {
        let game_id = summary.game_id;
        let owner = self.list_owner(lane);
        let server = match lane {
            Lane::Home => String::new(),
            Lane::Query => self
                .active_query_index()
                .map(|index| self.query_tabs[index].server.clone())
                .unwrap_or_default(),
        };
        let use_sgp = matches!(lane, Lane::Query) && air_lcu::sgp::server_by_id(&server).is_some();
        {
            let state = self.list_mut(lane);
            if !retry {
                if state.expanded == Some(game_id) {
                    state.expanded = None;
                    cx.notify();
                    return;
                }
                state.expanded = Some(game_id);
                state.detail_tab = DetailTab::Scoreboard;
                if matches!(state.details.get(&game_id), Some(DetailState::Loaded(_) | DetailState::Loading)) {
                    cx.notify();
                    return;
                }
            }
            state.details.insert(game_id, DetailState::Loading);
        }
        cx.notify();
        if self.demo {
            let mut loaded = mock::demo_detail_for(game_id, &owner);
            if let Some(detail) = loaded.as_mut() {
                detail.timeline = Some(mock::demo_timeline_for(detail));
                air_lcu::catalogs::enrich_detail(detail, None);
            }
            let state = self.list_mut(lane);
            state.details.insert(
                game_id,
                match loaded {
                    Some(detail) => DetailState::Loaded(detail),
                    None => DetailState::Failed("演示数据中没有该对局".to_owned()),
                },
            );
            cx.notify();
            return;
        }
        let snapshot = self.snapshot.clone();
        let tx = self.detail_tx.clone();
        std::thread::Builder::new()
            .name("air-detail".to_owned())
            .spawn(move || {
                let result = load_detail(game_id, &owner, &server, use_sgp, snapshot.as_ref());
                let _ = tx.send(DetailMsg { lane, owner, game_id, result });
            })
            .ok();
    }

    /// Send the search box contents to the worker thread.
    fn submit_search(&mut self, cx: &mut Context<Self>) {
        let query = self.query_input.trim().to_owned();
        if query.is_empty() {
            self.search_state = SearchState::Failed("请输入玩家名称、名称#标签或 PUUID".to_owned());
            cx.notify();
            return;
        }
        self.search_seq = self.search_seq.wrapping_add(1);
        self.page = Page::Query;
        self.search_state = SearchState::Searching;
        self.query_show_results = true;
        if self.snapshot.is_none() {
            // The worker reports the first snapshot shortly after startup; wait
            // for it so the query goes to the live client instead of the demo.
            self.pending_search = Some(query);
        } else {
            self.pending_search = None;
            self.spawn_search(query, cx);
        }
        cx.notify();
    }

    /// Run a validated query on its own thread; `search_seq` is already bumped.
    fn spawn_search(&mut self, query: String, cx: &mut Context<Self>) {
        if self.demo {
            let list = mock::demo_search(&query);
            for player in &list {
                let _ = assets::ensure_profile_icon(player.profile_icon_id, None);
            }
            match list.len() {
                0 => {
                    self.search_state = SearchState::Empty;
                    self.query_show_results = true;
                }
                1 => {
                    let candidate = list[0].clone();
                    self.search_state = SearchState::Done(list);
                    self.query_show_results = false;
                    self.open_query_player(candidate, cx);
                }
                _ => {
                    self.search_state = SearchState::Done(list);
                    self.query_show_results = true;
                }
            }
            cx.notify();
            return;
        }
        let seq = self.search_seq;
        let snapshot = self.snapshot.clone();
        let server_choice = self.query_server.clone();
        let tx = self.search_tx.clone();
        std::thread::Builder::new()
            .name("air-search".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                log::info!("[查询] 开始搜索：{query:?} 大区={server_choice}");
                let result = run_search(&query, &server_choice, snapshot.as_ref());
                let elapsed = started.elapsed().as_millis();
                match &result {
                    Ok(list) => log::info!("[查询] 搜索完成：{query:?} 命中 {} 位，用时 {elapsed}ms", list.len()),
                    Err(error) => log::warn!("[查询] 搜索失败：{query:?} 用时 {elapsed}ms 错误：{error}"),
                }
                let _ = tx.send(SearchMsg { seq, result });
            })
            .ok();
        cx.notify();
    }

    fn open_query_player(&mut self, candidate: Summoner, cx: &mut Context<Self>) {
        if candidate.puuid == self.self_puuid() {
            self.page = Page::Home;
            self.query_show_results = true;
            cx.notify();
            return;
        }
        let server = candidate.server.clone();
        self.open_query_puuid_on(&candidate.puuid, &candidate.display(), Some(candidate.profile_icon_id), &server, cx);
    }

    /// Spawn the background load for one player tab.
    fn spawn_player_load(&mut self, puuid: &str, display: &str, server: &str) {
        if self.demo {
            let tx = self.player_tx.clone();
            let load_puuid = puuid.to_owned();
            let result = demo_player_profile(&load_puuid)
                .ok_or_else(|| "演示模式中没有该玩家".to_owned());
            let _ = tx.send(PlayerMsg { puuid: load_puuid, result });
            return;
        }
        let snapshot = self.snapshot.clone();
        let tx = self.player_tx.clone();
        let load_puuid = puuid.to_owned();
        let load_display = display.to_owned();
        let load_server = server.to_owned();
        std::thread::Builder::new()
            .name("air-player".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                log::info!("[查询] 开始加载玩家战绩：{load_puuid} 大区={load_server}");
                let result = run_player_load(&load_puuid, &load_display, &load_server, snapshot.as_ref());
                let elapsed = started.elapsed().as_millis();
                match &result {
                    Ok(profile) => log::info!(
                        "[查询] 玩家战绩加载完成：{} 共 {} 场，用时 {elapsed}ms",
                        profile.summoner.display(),
                        profile.matches.len()
                    ),
                    Err(error) => log::warn!("[查询] 玩家战绩加载失败：{load_puuid} 用时 {elapsed}ms 错误：{error}"),
                }
                let _ = tx.send(PlayerMsg { puuid: load_puuid, result });
            })
            .ok();
    }

    /// Open the player page for any PUUID (search result, scoreboard row, history).
    /// Reuses an existing tab when the player is already open; otherwise adds a
    /// new tab so several players can stay loaded and be switched between.
    fn open_query_puuid(&mut self, puuid: &str, display: &str, icon_id: Option<i64>, cx: &mut Context<Self>) {
        self.open_query_puuid_on(puuid, display, icon_id, "", cx);
    }

    /// Open the player page for a PUUID on a specific shard (empty = current shard).
    fn open_query_puuid_on(
        &mut self,
        puuid: &str,
        display: &str,
        icon_id: Option<i64>,
        server: &str,
        cx: &mut Context<Self>,
    ) {
        let puuid = puuid.trim().to_owned();
        if puuid.is_empty() {
            return;
        }
        if puuid == self.self_puuid() {
            self.page = Page::Home;
            self.query_show_results = true;
            cx.notify();
            return;
        }
        self.page = Page::Query;
        self.query_show_results = false;
        let display = display.trim();
        let display = if display.is_empty() { "未知玩家" } else { display };
        let server = if server.trim().is_empty() {
            self.current_server_id().unwrap_or("").to_owned()
        } else {
            server.trim().to_owned()
        };
        let need_spawn = match self.query_tabs.iter().position(|tab| tab.puuid == puuid) {
            Some(index) => {
                let tab = &mut self.query_tabs[index];
                if tab.icon_id <= 0 {
                    tab.icon_id = icon_id.unwrap_or(0);
                }
                if tab.server.is_empty() && !server.is_empty() {
                    tab.server = server.clone();
                }
                match tab.state {
                    QueryTabState::Loading | QueryTabState::Loaded(_) => false,
                    QueryTabState::Failed(_) => {
                        tab.display = display.to_owned();
                        tab.server = server.clone();
                        tab.state = QueryTabState::Loading;
                        true
                    }
                }
            }
            None => {
                self.query_tabs.push(QueryTab::new(
                    puuid.clone(),
                    display.to_owned(),
                    icon_id.unwrap_or(0),
                    server.clone(),
                ));
                true
            }
        };
        self.active_query = Some(puuid.clone());
        self.settings.remember_player(RecentPlayer {
            puuid: puuid.clone(),
            label: display.to_owned(),
            icon_id: icon_id.unwrap_or(0),
            server: server.clone(),
        });
        if !self.demo {
            crate::settings::save(&self.settings);
        }
        cx.notify();
        if need_spawn {
            self.spawn_player_load(&puuid, display, &server);
        }
    }

    /// Reload one query tab (refresh button / retry) while keeping its tab.
    fn reload_query_player(
        &mut self,
        puuid: &str,
        display: &str,
        icon_id: Option<i64>,
        server: &str,
        cx: &mut Context<Self>,
    ) {
        let Some(index) = self.query_tabs.iter().position(|tab| tab.puuid == puuid) else {
            self.open_query_puuid_on(puuid, display, icon_id, server, cx);
            return;
        };
        self.page = Page::Query;
        self.query_show_results = false;
        self.active_query = Some(puuid.to_owned());
        let tab = &mut self.query_tabs[index];
        tab.display = if display.trim().is_empty() { tab.display.clone() } else { display.to_owned() };
        if !server.trim().is_empty() {
            tab.server = server.trim().to_owned();
        }
        tab.state = QueryTabState::Loading;
        tab.list = ListState::new();
        let load_server = tab.server.clone();
        let load_display = tab.display.clone();
        cx.notify();
        self.spawn_player_load(puuid, &load_display, &load_server);
    }

    fn select_query_tab(&mut self, puuid: &str, cx: &mut Context<Self>) {
        if self.query_tabs.iter().any(|tab| tab.puuid == puuid) {
            self.active_query = Some(puuid.to_owned());
            self.query_show_results = false;
            self.page = Page::Query;
            cx.notify();
        }
    }

    fn close_query_tab(&mut self, puuid: &str, cx: &mut Context<Self>) {
        let Some(index) = self.query_tabs.iter().position(|tab| tab.puuid == puuid) else {
            return;
        };
        self.query_tabs.remove(index);
        if self.active_query.as_deref() == Some(puuid) {
            if self.query_tabs.is_empty() {
                self.active_query = None;
                self.query_show_results = true;
            } else {
                let next = self.query_tabs[index.min(self.query_tabs.len() - 1)].puuid.clone();
                self.active_query = Some(next);
            }
        }
        cx.notify();
    }

    fn char_byte_index(text: &str, char_idx: usize) -> usize {
        text.char_indices().nth(char_idx).map_or(text.len(), |(byte_idx, _)| byte_idx)
    }

    fn insert_query_text(&mut self, text: &str) {
        let cleaned: String = text.chars().filter(|c| !c.is_control()).collect();
        if cleaned.is_empty() {
            return;
        }
        self.query_composing.clear();
        if self.query_selected_all {
            self.query_input.clear();
            self.query_cursor = 0;
            self.query_selected_all = false;
        }
        let existing_len = self.query_input.chars().count();
        let room = 80_usize.saturating_sub(existing_len);
        if room == 0 {
            return;
        }
        let to_insert: String = cleaned.chars().take(room).collect();
        let inserted_chars = to_insert.chars().count();
        let pos = self.query_cursor.min(existing_len);
        let byte_pos = Self::char_byte_index(&self.query_input, pos);
        self.query_input.insert_str(byte_pos, &to_insert);
        self.query_cursor = pos + inserted_chars;
        self.note_input_changed();
    }

    /// Key handling for the search box (typing / IME text arrives via EntityInputHandler).
    fn handle_query_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        let mods = ev.keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        let char_len = self.query_input.chars().count();
        self.query_cursor = self.query_cursor.min(char_len);

        if key == "enter" {
            self.query_selected_all = false;
            self.submit_search(cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" {
            self.query_composing.clear();
            self.query_input.clear();
            self.query_cursor = 0;
            self.query_selected_all = false;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("a") {
            if !self.query_input.is_empty() {
                self.query_selected_all = true;
                self.query_cursor = char_len;
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("c") {
            if !self.query_input.is_empty() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.query_input.clone()));
            }
            cx.stop_propagation();
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("x") {
            if !self.query_input.is_empty() {
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(self.query_input.clone()));
                self.query_input.clear();
                self.query_composing.clear();
                self.query_cursor = 0;
                self.query_selected_all = false;
                self.note_input_changed();
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if ctrl && key.eq_ignore_ascii_case("v") {
            if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                self.insert_query_text(text.trim());
                cx.notify();
            }
            cx.stop_propagation();
            return;
        }
        if key == "left" {
            if self.query_selected_all {
                self.query_selected_all = false;
                self.query_cursor = 0;
            } else {
                self.query_cursor = self.query_cursor.saturating_sub(1);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "right" {
            if self.query_selected_all {
                self.query_selected_all = false;
                self.query_cursor = char_len;
            } else {
                self.query_cursor = (self.query_cursor + 1).min(char_len);
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "home" {
            self.query_selected_all = false;
            self.query_cursor = 0;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "end" {
            self.query_selected_all = false;
            self.query_cursor = char_len;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "backspace" {
            if !self.query_composing.is_empty() {
                self.query_composing.pop();
            } else if self.query_selected_all {
                self.query_input.clear();
                self.query_cursor = 0;
                self.query_selected_all = false;
            } else if self.query_cursor > 0 {
                let start = Self::char_byte_index(&self.query_input, self.query_cursor - 1);
                let end = Self::char_byte_index(&self.query_input, self.query_cursor);
                self.query_input.replace_range(start..end, "");
                self.query_cursor -= 1;
            }
            self.note_input_changed();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "delete" {
            if self.query_selected_all {
                self.query_input.clear();
                self.query_cursor = 0;
                self.query_selected_all = false;
            } else if self.query_cursor < char_len {
                let start = Self::char_byte_index(&self.query_input, self.query_cursor);
                let end = Self::char_byte_index(&self.query_input, self.query_cursor + 1);
                self.query_input.replace_range(start..end, "");
            }
            self.note_input_changed();
            cx.stop_propagation();
            cx.notify();
        }
    }

    // ───────────────────────── shell chrome ─────────────────────────

    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let sidebar_launchers = self.launcher_buttons(true, cx);
        let live_badge: Option<(&str, u32)> = self.snapshot.as_ref().filter(|s| s.connected()).and_then(|s| {
            match s.phase.as_str() {
                "ChampSelect" => Some(("选人", theme.accent)),
                "InProgress" | "Reconnect" | "GameStart" => Some(("对局", theme.success)),
                "Lobby" => Some(("房间", theme.secondary)),
                "Matchmaking" | "ReadyCheck" => Some(("匹配", theme.warning)),
                _ => None,
            }
        });

        let nav = |page: Page, id: &'static str, icon_kind: Icon, status: Option<(&str, u32)>| {
            ui::nav_item_with_badge(&theme, id, icon_kind, page.title(), self.page == page, status).on_click(
                cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                        this.page = page;
                        if page == Page::Query {
                            window.focus(&this.query_focus, cx);
                        }
                        if page == Page::Claim && matches!(this.claim_state, ClaimState::Idle) {
                            this.load_claim_overview(cx);
                        }
                        if page == Page::Settings {
                            this.cache_info = assets::cache_stats();
                        }
                        this.content_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    },
                ),
            )
        };

        let section_label = |label: &'static str| {
            div()
                .mt(px(14.))
                .mb(px(4.))
                .px(px(10.))
                .text_size(px(11.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_subtle())
                .child(label)
        };

        // Connection notice while disconnected, or compact summoner card while connected.
        let account_footer: AnyElement = if let Some(snapshot) = self.snapshot.as_ref().filter(|s| s.connected()) {
            let summoner = &snapshot.summoner;
            let name = if !summoner.game_name.trim().is_empty() {
                summoner.game_name.clone()
            } else {
                summoner.display()
            };
            let phase = snapshot.phase_label();
            let initial = summoner.initial();
            let icon = snapshot.profile_icon.clone();
            div()
                .id("sidebar-me")
                .flex()
                .flex_row()
                .items_center()
                .gap(px(9.))
                .p(px(8.))
                .rounded(px(11.))
                .border_1()
                .border_color(theme.border())
                .bg(theme.card())
                .cursor_pointer()
                .hover(move |s| s.bg(theme.wash()))
                .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.page = Page::Home;
                    cx.notify();
                }))
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .child(ui::square_icon(&theme, icon, &initial, 32., with_alpha(theme.border_strong, 1.0)))
                        .child(
                            div()
                                .absolute()
                                .bottom(px(-2.))
                                .right(px(-2.))
                                .size(px(9.))
                                .rounded(px(999.))
                                .bg(theme.success())
                                .border_2()
                                .border_color(theme.card()),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text())
                                .child(name),
                        )
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.))
                                .text_color(theme.text_subtle())
                                .child(format!("在线 · {phase}")),
                        ),
                )
                .into_any_element()
        } else {
            let (title, detail) = match &self.snapshot {
                None => ("正在探测…", "正在查找客户端…".to_owned()),
                Some(snapshot) => (
                    "未连接客户端",
                    if snapshot.note.is_empty() {
                        "未检测到运行中的客户端".to_owned()
                    } else {
                        snapshot.note.clone()
                    },
                ),
            };
            ui::card(&theme)
                .p(px(11.))
                .flex()
                .flex_col()
                .gap(px(7.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(7.))
                        .child(
                            div()
                                .size(px(7.))
                                .rounded(px(999.))
                                .bg(theme.warning())
                                .shadow(theme.glow_shadow(theme.warning)),
                        )
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text())
                                .child(title),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_subtle())
                        .line_height(px(16.))
                        .child(detail),
                )
                .children(sidebar_launchers)
                .child(
                    ui::button(&theme, "sidebar-refresh", "重新检测", false)
                        .h(px(30.))
                        .text_size(px(12.5))
                        .w_full()
                        .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.refresh_launchers();
                            this.launch_feedback = None;
                            this.start_refresh(cx);
                        })),
                )
                .into_any_element()
        };

        div()
            .w(px(214.))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .bg(theme.sidebar())
            .border_r_1()
            .border_color(theme.border())
            .px(px(11.))
            .pt(px(14.))
            .pb(px(12.))
            // Brand
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .h(px(42.))
                    .px(px(6.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.))
                            .rounded(px(9.))
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(theme.accent(), 0.),
                                linear_color_stop(theme.accent_hover(), 1.),
                            ))
                            .shadow(theme.glow_shadow(theme.accent))
                            .text_color(white())
                            .text_size(px(18.))
                            .font_weight(FontWeight::BOLD)
                            .child("A"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text())
                                    .child("Air"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_subtle())
                                    .child("英雄联盟战绩助手"),
                            ),
                    ),
            )
            // Navigation, grouped by task
            .child(section_label("战绩"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(nav(Page::Home, "nav-home", Icon::Home, None))
                    .child(nav(Page::Query, "nav-query", Icon::Search, None)),
            )
            .child(section_label("对局助手"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(nav(Page::Live, "nav-live", Icon::Live, live_badge))
                    .child(nav(Page::Mini, "nav-mini", Icon::Mini, None))
                    .child(nav(Page::Claim, "nav-claim", Icon::Claim, None)),
            )
            .child(div().flex_1())
            .child(account_footer)
            .child(section_label("系统"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(nav(Page::Settings, "nav-settings", Icon::Settings, None)),
            )
            // Theme quick switch
            .child(
                div()
                    .id("theme-cycle")
                    .mt(px(8.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(36.))
                    .px(px(10.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(theme.border())
                    .bg(with_alpha(theme.text, if theme.dark { 0.03 } else { 0.02 }))
                    .cursor_pointer()
                    .hover(move |s| s.bg(theme.wash()))
                    .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        let next = next_theme(this.theme_id);
                        this.set_theme(next, cx);
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(icons::icon(Icon::Theme, 14., theme.accent()))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme.text_muted())
                                    .child(theme.id.label()),
                            ),
                    )
                    .child(div().text_size(px(11.5)).text_color(theme.accent()).child("切换")),
            )
    }

    fn render_titlebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let connected = self.snapshot.as_ref().is_some_and(Snapshot::connected);
        let phase = self
            .snapshot
            .as_ref()
            .filter(|s| s.connected())
            .map(|s| s.phase_label())
            .unwrap_or("未连接");

        let caption = |id: &'static str, icon_kind: Icon, area: WindowControlArea, is_close: bool| {
            let fg = theme.text_muted();
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .w(px(44.))
                .h(px(34.))
                .rounded(px(6.))
                .cursor_pointer()
                .window_control_area(area)
                .hover(move |s| {
                    if is_close {
                        s.bg(with_alpha(0xE81123, 0.92))
                    } else {
                        s.bg(theme.wash())
                    }
                })
                .child(icons::icon(icon_kind, 12., fg))
        };

        // Global quick search trigger in the titlebar (Ctrl+K from anywhere).
        let quick_search = div()
            .id("titlebar-quick-search")
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .w(px(236.))
            .h(px(32.))
            .px(px(10.))
            .rounded(px(9.))
            .border_1()
            .border_color(theme.border())
            .bg(theme.card_raised())
            .cursor_pointer()
            .hover(move |s| s.border_color(theme.border_strong()).bg(theme.wash()))
            .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                this.page = Page::Query;
                window.focus(&this.query_focus, cx);
                cx.notify();
            }))
            .child(icons::icon(Icon::Search, 13., theme.text_subtle()))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(12.))
                    .text_color(theme.text_subtle())
                    .child(if self.query_input.trim().is_empty() {
                        "快速搜索玩家…".to_owned()
                    } else {
                        self.query_input.clone()
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .h(px(18.))
                    .px(px(5.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme.border())
                    .bg(with_alpha(theme.text, 0.04))
                    .flex()
                    .items_center()
                    .text_size(px(10.))
                    .text_color(theme.text_subtle())
                    .child("Ctrl K"),
            );

        let status_pill = div()
            .id("titlebar-status")
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .h(px(28.))
            .px(px(10.))
            .rounded(px(999.))
            .border_1()
            .border_color(if connected { with_alpha(theme.success, 0.35) } else { theme.border() })
            .bg(if connected { with_alpha(theme.success, if theme.dark { 0.14 } else { 0.09 }) } else { with_alpha(theme.text, 0.04) })
            .cursor_pointer()
            .hover(move |s| s.opacity(0.88))
            .tooltip_show_delay(Duration::from_millis(150))
            .tooltip(move |_window, cx| {
                cx.new(|_| HintTooltip {
                    theme,
                    text: if connected {
                        "客户端已连接 · 点击立即刷新状态".to_owned()
                    } else {
                        "未连接客户端 · 点击重新检测".to_owned()
                    },
                })
                .into()
            })
            .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.start_refresh(cx);
            }))
            .child(
                div()
                    .size(px(7.))
                    .rounded(px(999.))
                    .bg(if connected { theme.success() } else { theme.warning() }),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if connected { theme.success() } else { theme.text_muted() })
                    .whitespace_nowrap()
                    .child(if self.refreshing { "刷新中…" } else { phase }),
            );

        div()
            .h(px(50.))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .border_b_1()
            .border_color(with_alpha(theme.border, 0.75))
            .child(
                div()
                    .id("titlebar-drag")
                    .window_control_area(WindowControlArea::Drag)
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .px(px(24.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(self.page.title()),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.text_subtle())
                            .child(self.page.subtitle()),
                    ),
            )
            .child(quick_search)
            .child(status_pill)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h_full()
                    .pr(px(8.))
                    .child(caption("caption-min", Icon::Min, WindowControlArea::Min, false))
                    .child(caption("caption-max", Icon::Max, WindowControlArea::Max, false))
                    .child(caption("caption-close", Icon::Close, WindowControlArea::Close, true)),
            )
    }

    // ───────────────────────── pages ─────────────────────────

    fn render_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let page = self.page;
        let connected = self.connected();
        let body: AnyElement = match page {
            Page::Home => {
                if connected {
                    let profile = self.self_profile();
                    self.player_page(&profile, Lane::Home, window, cx)
                } else {
                    self.connect_gate(cx)
                }
            }
            Page::Query => {
                if connected {
                    self.page_query(window, cx)
                } else {
                    self.connect_gate(cx)
                }
            }
            Page::Live => {
                if connected {
                    self.page_live(window, cx)
                } else {
                    self.connect_gate(cx)
                }
            }
            Page::Mini => self.page_mini(cx),
            Page::Claim => self.page_claim(cx),
            Page::Settings => self.page_settings(cx),
        };
        // The content column always spans the full window width; pagination is
        // inline in the match-list header instead of a separate right rail.
        let scroll_body = div()
            .w_full()
            .px(px(24.))
            .py(px(16.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(body);
        div()
            .id("content-scroll")
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .overflow_y_scroll()
            .track_scroll(&self.content_scroll)
            .child(scroll_body)
            .into_any_element()
    }

    /// Switch to a match-history page and bring the new page back to the top.
    fn set_match_page(&mut self, lane: Lane, page: usize, cx: &mut Context<Self>) {
        self.page_input.clear();
        let state = self.list_mut(lane);
        let target = page.max(1);
        if state.page != target {
            state.expanded = None;
        }
        state.page = target;
        self.content_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// Total pages produced by the current filter view of one match list.
    fn list_total_pages(&self, lane: Lane) -> usize {
        match lane {
            Lane::Home => {
                let profile = self.self_profile();
                let state = self.list(Lane::Home);
                let fv = build_filter_view(&profile.matches, state);
                page_bounds(fv.filtered.len(), state.page).1
            }
            Lane::Query => {
                let Some(index) = self.active_query_index() else {
                    return 1;
                };
                let tab = &self.query_tabs[index];
                let QueryTabState::Loaded(profile) = &tab.state else {
                    return 1;
                };
                let fv = build_filter_view(&profile.matches, &tab.list);
                page_bounds(fv.filtered.len(), tab.list.page).1
            }
        }
    }

    /// Key handling for the editable current-page box in the pager rail.
    fn handle_page_input_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if key == "enter" {
            self.commit_page_input(cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" {
            self.page_input.clear();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if key == "backspace" || key == "delete" {
            self.page_input.pop();
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Jumps to the page typed into the pager input; values past the last page
    /// clamp to the last page so the list always lands on a valid page.
    fn commit_page_input(&mut self, cx: &mut Context<Self>) {
        let lane = self.page_input_lane;
        let total_pages = self.list_total_pages(lane);
        let target = parse_page_input(&self.page_input, total_pages);
        self.page_input.clear();
        match target {
            Some(target) => self.set_match_page(lane, target, cx),
            None => cx.notify(),
        }
    }

    /// One compact previous / next page button in the inline match pager.
    /// Disabled buttons are greyed out, ignore clicks and explain why on hover.
    #[allow(clippy::too_many_arguments)]
    fn pager_step_button(
        &self,
        lane: Lane,
        key: &'static str,
        id_num: usize,
        glyph: &'static str,
        label: &'static str,
        disabled_hint: &'static str,
        target: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = self.theme;
        let enabled = target.is_some();
        let hint = if enabled { label } else { disabled_hint };
        let button = div()
            .id((key, id_num))
            .flex_none()
            .w(px(30.))
            .h(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .border_1()
            .border_color(if enabled { theme.border_strong() } else { theme.border() })
            .bg(if enabled { with_alpha(theme.text, 0.02) } else { with_alpha(theme.text, 0.015) })
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if enabled { theme.text_muted() } else { theme.text_subtle() })
            .tooltip_show_delay(Duration::from_millis(120))
            .tooltip(move |_window, cx| cx.new(|_| HintTooltip { theme, text: hint.to_owned() }).into())
            .child(glyph);
        if let Some(target) = target {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(theme.wash()).border_color(theme.accent_line()).text_color(theme.accent()))
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.set_match_page(lane, target, cx);
                    },
                ))
        } else {
            button.opacity(0.42)
        }
    }

    /// Compact inline pager shown on the right of the match-list header:
    /// previous page, an editable current page number, total pages, next page.
    /// Kept in the header so it stays visible without taking a side column and
    /// the match list spans the full content width.
    fn match_pager(
        &self,
        lane: Lane,
        page: usize,
        total_pages: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if total_pages <= 1 {
            return None;
        }
        let theme = self.theme;
        let lane_base = if lane == Lane::Home { 0 } else { 10_000 };
        let editing = self.page_input_focus.is_focused(window) && self.page_input_lane == lane;
        let display = if editing && !self.page_input.is_empty() {
            self.page_input.clone()
        } else {
            page.to_string()
        };
        let prev = self.pager_step_button(
            lane,
            "page-prev",
            lane_base,
            "‹",
            "上一页",
            "已是第一页",
            (page > 1).then(|| page - 1),
            cx,
        );
        let next = self.pager_step_button(
            lane,
            "page-next",
            lane_base + 1,
            "›",
            "下一页",
            "已是最后一页",
            (page < total_pages).then(|| page + 1),
            cx,
        );
        let input_focus = self.page_input_focus.clone();
        let input_entity = self.entity.clone();
        let input_box = div()
            .id(("page-input", lane_base + 2))
            .relative()
            .flex_none()
            .w(px(36.))
            .h(px(28.))
            .rounded(px(8.))
            .border_1()
            .border_color(if editing { theme.accent() } else { theme.border_strong() })
            .bg(if editing { theme.accent_soft() } else { theme.card_raised() })
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(1.))
            .cursor_text()
            .tooltip_show_delay(Duration::from_millis(150))
            .tooltip(move |_window, cx| {
                cx.new(|_| HintTooltip { theme, text: "点击输入页码，按回车跳转".to_owned() }).into()
            })
            .track_focus(&self.page_input_focus)
            .on_click(cx.listener(
                move |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                    if !this.page_input_focus.is_focused(window) {
                        this.page_input.clear();
                    }
                    this.page_input_lane = lane;
                    window.focus(&this.page_input_focus, cx);
                    cx.notify();
                },
            ))
            .on_key_down(cx.listener(
                |this: &mut Self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>| {
                    this.handle_page_input_key(ev, cx);
                },
            ))
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if editing { theme.accent() } else { theme.text() })
                    .child(display),
            )
            .children(editing.then(|| div().flex_none().w(px(1.5)).h(px(13.)).rounded(px(1.)).bg(theme.accent())))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &input_focus,
                            ElementInputHandler::new(bounds, input_entity.clone()),
                            cx,
                        );
                    },
                )
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full(),
            );
        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .child(prev)
                .child(input_box)
                .child(
                    div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_size(px(12.))
                        .text_color(theme.text_subtle())
                        .child(format!("/ {total_pages} 页")),
                )
                .child(next),
        )
    }

    /// The shared player page: header with rank cards, combined summary +
    /// filter panel on top, and a full-width match list whose cards expand
    /// downward inline.
    fn player_page(
        &self,
        profile: &PlayerProfile,
        lane: Lane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.list(lane);
        let fv = build_filter_view(&profile.matches, state);
        let header = self.player_header(profile, lane, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(header)
            .child(self.overview_card(profile, lane, &fv, cx))
            .child(self.match_list_header(profile, lane, &fv, window, cx))
            .child(self.match_list(profile, lane, &fv, window, cx))
            .into_any_element()
    }

    fn player_header(&self, profile: &PlayerProfile, lane: Lane, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let summoner = &profile.summoner;
        let display_name = if !summoner.game_name.trim().is_empty() {
            summoner.game_name.clone()
        } else if !summoner.display_name.trim().is_empty() {
            summoner.display_name.clone()
        } else {
            "未知玩家".to_owned()
        };
        let tag_line = summoner.tag_line.trim().to_owned();
        let copy_id = copy_id_text(summoner);
        let initial: String = display_name
            .chars()
            .next()
            .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());

        let avatar = div()
            .relative()
            .flex_none()
            .child(ui::square_icon(
                &theme,
                profile.profile_icon.clone(),
                &initial,
                64.,
                with_alpha(theme.border_strong, 1.0),
            ))
            .child(
                div()
                    .absolute()
                    .bottom(px(-6.))
                    .right(px(-8.))
                    .h(px(19.))
                    .px(px(6.))
                    .rounded(px(6.))
                    .bg(theme.card())
                    .border_1()
                    .border_color(theme.border())
                    .flex()
                    .items_center()
                    .text_size(px(11.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted())
                    .child(format!("Lv.{}", summoner.summoner_level)),
            );

        let bookmarked = lane == Lane::Query && self.settings.is_bookmarked(&summoner.puuid);
        let bookmark_btn = (lane == Lane::Query && !summoner.puuid.trim().is_empty()).then(|| {
            let summoner_for_star = summoner.clone();
            let tip = if bookmarked { "取消收藏该玩家" } else { "收藏该玩家到查询页" };
            div()
                .id(("player-bookmark", hash_id(&summoner.puuid)))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .h(px(24.))
                .px(px(8.))
                .rounded(px(999.))
                .border_1()
                .border_color(if bookmarked { with_alpha(theme.warning, 0.5) } else { theme.border() })
                .bg(if bookmarked { with_alpha(theme.warning, if theme.dark { 0.18 } else { 0.12 }) } else { with_alpha(0x000000, 0.0) })
                .cursor_pointer()
                .hover(move |s| s.bg(theme.wash()))
                .tooltip_show_delay(Duration::from_millis(150))
                .tooltip(move |_window, cx| cx.new(|_| HintTooltip { theme, text: tip.to_owned() }).into())
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.toggle_bookmark_player(&summoner_for_star, cx);
                    },
                ))
                .child(icons::icon(
                    if bookmarked { Icon::StarFilled } else { Icon::Star },
                    12.,
                    if bookmarked { theme.warning() } else { theme.text_subtle() },
                ))
                .child(
                    div()
                        .text_size(px(11.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if bookmarked { theme.warning() } else { theme.text_muted() })
                        .child(if bookmarked { "已收藏" } else { "收藏" }),
                )
        });

        let server_name = server_label(&summoner.server);
        let server_badge = (!server_name.is_empty()).then(|| {
            ui::badge(
                ("player-server", hash_id(&summoner.puuid)),
                server_name,
                theme.accent_soft(),
                theme.accent(),
            )
        });

        let name_col = div()
            .flex_1()
            .min_w(px(110.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_size(px(20.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text())
                                    .child(display_name),
                            ),
                    )
                    .children(bookmark_btn),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .children(
                        (!tag_line.is_empty())
                            .then(|| div().text_size(px(13.)).text_color(theme.text_muted()).child(format!("#{tag_line}"))),
                    )
                    .children(server_badge)
                    .child(self.copy_id_button(
                        copy_id,
                        ("player-copy-id", hash_id(&summoner.puuid)),
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme.text_subtle())
                            .child(format!("已加载 {} 场", profile.matches.len())),
                    ),
            );

        let cross_region = self.is_cross_region(summoner);
        let ranks = if cross_region {
            div()
                .flex_none()
                .w(px(210.))
                .h(px(76.))
                .rounded(px(11.))
                .border_1()
                .border_color(with_alpha(theme.text, 0.06))
                .bg(with_alpha(theme.text, if theme.dark { 0.055 } else { 0.032 }))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(3.))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted())
                        .child("跨区查询"),
                )
                .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).child("段位数据暂不可用"))
        } else {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .flex_none()
                .children(profile.ranked.iter().take(2).map(|entry| self.rank_tile(entry)))
        };

        let refreshing = lane == Lane::Home && self.refreshing;
        let refresh = div()
            .id("player-refresh")
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(34.))
            .rounded(px(10.))
            .border_1()
            .border_color(if refreshing { theme.accent_line() } else { theme.border_strong() })
            .bg(if refreshing { theme.accent_soft() } else { theme.card_raised() })
            .cursor_pointer()
            .hover(move |s| s.bg(theme.wash()))
            .tooltip_show_delay(Duration::from_millis(150))
            .tooltip(move |_window, cx| cx.new(|_| HintTooltip { theme, text: "刷新玩家资料与战绩".to_owned() }).into())
            .child(icons::icon(Icon::Refresh, 15., if refreshing { theme.accent() } else { theme.text() }));
        let refresh = match lane {
            Lane::Query => {
                let puuid = profile.summoner.puuid.clone();
                let display = profile.summoner.display();
                let icon_id = profile.summoner.profile_icon_id;
                let server = profile.summoner.server.clone();
                refresh.on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.reload_query_player(&puuid, &display, Some(icon_id), &server, cx);
                    },
                ))
            }
            Lane::Home => refresh.on_click(cx.listener(
                |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.start_refresh(cx);
                },
            )),
        };

        ui::card(&theme)
            .p(px(14.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .child(avatar)
            .child(name_col)
            .child(ranks)
            .child(refresh)
    }

    /// Compact ranked tile with custom vector heraldic tier emblem.
    fn rank_tile(&self, entry: &RankedEntry) -> Div {
        let theme = self.theme;
        let ranked_ok = entry.is_ranked();
        let tint_hex = if ranked_ok { tier_color_hex(&theme, &entry.tier) } else { theme.text_subtle };
        let tint = with_alpha(tint_hex, 1.0);
        // Prefer the official client tier emblem artwork; fall back to the
        // built-in vector crest until the cached PNG has been downloaded.
        let emblem_art: AnyElement = match (ranked_ok, assets::existing_rank_emblem(&entry.tier)) {
            // The client emblem PNGs are 1280×720 canvases with the crest in the
            // centre (~23% of the width), so scale the image up inside a 40px
            // clipping viewport to frame the crest like the client does.
            (true, Some(path)) => div()
                .size(px(40.))
                .overflow_hidden()
                .flex()
                .items_center()
                .justify_center()
                .child(gpui::img(path).w(px(168.)).h(px(94.5)).flex_none())
                .into_any_element(),
            _ => icons::rank_emblem(&entry.tier, if ranked_ok { 30. } else { 26. }, tint_hex, theme.dark)
                .into_any_element(),
        };
        let emblem = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .size(px(46.))
            .rounded(px(12.))
            .bg(with_alpha(tint_hex, if theme.dark { 0.12 } else { 0.08 }))
            .border_1()
            .border_color(with_alpha(tint_hex, if ranked_ok { 0.30 } else { 0.22 }))
            .child(emblem_art);

        let mut detail = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(4.))
                    .child(div().text_size(px(11.5)).font_weight(FontWeight::MEDIUM).text_color(theme.text_muted()).child(entry.queue_label()))
                    .children(entry.highest_name().map(|highest| {
                        div()
                            .text_size(px(10.5))
                            .text_color(theme.text_subtle())
                            .child(format!("最高 {highest}"))
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if ranked_ok { tint } else { theme.text_muted() })
                            .child(entry.rank_name()),
                    )
                    .children(ranked_ok.then(|| {
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted())
                            .child(format!("{} LP", entry.league_points))
                    })),
            );
        if ranked_ok {
            // Every ranked card (including Master+) carries the LP bar so the
            // two cards side by side have identical structure and length.
            detail = detail.child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded(px(999.))
                    .bg(with_alpha(theme.text, 0.09))
                    .child(
                        div()
                            .h(px(4.))
                            .rounded(px(999.))
                            .w(relative(entry.league_points.min(100) as f32 / 100.0))
                            .bg(tint),
                    ),
            );
            detail = detail.child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.text_subtle())
                    .child(format!("{}胜 {}负 · 胜率 {:.0}%", entry.wins, entry.losses, entry.win_rate())),
            );
        } else {
            detail = detail.child(div().text_size(px(11.)).text_color(theme.text_subtle()).child(if entry.is_provisional {
                format!("定级赛还差 {} 场", entry.provisional_remaining)
            } else {
                "完成定级赛后显示".to_owned()
            }));
        }
        div()
            .w(px(210.))
            .h(px(76.))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(11.))
            .bg(with_alpha(theme.text, if theme.dark { 0.055 } else { 0.032 }))
            .border_1()
            .border_color(with_alpha(theme.text, 0.06))
            .child(emblem)
            .child(detail)
    }

    /// Combined top panel: recent performance summary and match filters in one
    /// full-width card. Stats dynamically reflect active filters and clicking
    /// any top champion row filters the match list immediately.
    fn overview_card(&self, profile: &PlayerProfile, lane: Lane, fv: &FilterView, cx: &mut Context<Self>) -> Div {
        let theme = self.theme;
        let state = self.list(lane);
        let filtering = state.filtering();
        let active_slice: &[MatchSummary] = if filtering { &fv.filtered } else { &profile.matches };
        let stats = self.stats_for_matches(active_slice, &profile.summoner.puuid);
        let analysis_loading = active_slice
            .iter()
            .any(|m| self.analysis_pending.contains(&(profile.summoner.puuid.clone(), m.game_id)));
        let lane_base: usize = if lane == Lane::Home { 0 } else { 10_000 };

        let reset_btn = filtering.then(|| {
            div()
                .id(("filter-reset", lane_base))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.accent())
                .cursor_pointer()
                .hover(move |s| s.text_color(theme.accent_hover()))
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.list_mut(lane).reset_filters();
                        cx.notify();
                    },
                ))
                .child("重置筛选")
        });

        let header = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("近期表现"),
                    )
                    .children(filtering.then(|| {
                        ui::badge(
                            ("overview-filter-pill", lane_base),
                            format!("当前筛选 · {} 场", fv.filtered.len()),
                            theme.accent_soft(),
                            theme.accent(),
                        )
                    }))
                    .children(current_streak(active_slice).filter(|(_, len)| *len >= 2).map(|(win, len)| {
                        let color = if win { theme.win_color() } else { theme.loss_color() };
                        div()
                            .h(px(21.))
                            .px(px(8.))
                            .rounded(px(999.))
                            .bg(theme.result_tint(win))
                            .flex()
                            .items_center()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(format!("{len} {}", if win { "连胜" } else { "连败" }))
                    })),
            )
            .children(reset_btn);

        let mut card = ui::card(&theme)
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(header);
        if profile.matches.is_empty() {
            return card.child(
                div()
                    .py(px(4.))
                    .text_size(px(12.5))
                    .text_color(theme.text_subtle())
                    .child("最近还没有完成的对局"),
            );
        }

        let win_frac = if stats.total == 0 { 0.0 } else { stats.wins as f32 / stats.total as f32 };
        let loss_frac = if stats.total == 0 { 0.0 } else { stats.losses as f32 / stats.total as f32 };
        let bar = div()
            .w_full()
            .h(px(6.))
            .rounded(px(999.))
            .overflow_hidden()
            .bg(with_alpha(theme.text, 0.06))
            .flex()
            .flex_row()
            .children((stats.wins > 0).then(|| div().h_full().w(relative(win_frac)).bg(theme.win_color())))
            .children((stats.losses > 0).then(|| div().h_full().w(relative(loss_frac)).bg(theme.loss_color())));
        let recent: Vec<&MatchSummary> = active_slice.iter().take(10).collect();
        let left_block = div()
            .w(px(186.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(26.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if stats.total == 0 {
                                theme.text_subtle()
                            } else if stats.win_rate >= 50.0 {
                                theme.win_color()
                            } else {
                                theme.loss_color()
                            })
                            .child(if stats.total == 0 { "—".to_owned() } else { format!("{:.0}%", stats.win_rate) }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .pb(px(3.))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child(format!("{} 胜 {} 负", stats.wins, stats.losses)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_subtle())
                                    .child(if filtering { format!("筛选 {} 场", stats.total) } else { format!("最近 {} 场", stats.total) }),
                            ),
                    ),
            )
            .child(bar)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("近 10 场走势"))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(4.))
                            .children(recent.into_iter().map(|m| {
                                div()
                                    .size(px(13.))
                                    .rounded(px(3.5))
                                    .bg(with_alpha(
                                        if m.is_remake() {
                                            theme.text_subtle
                                        } else if m.win {
                                            theme.win
                                        } else {
                                            theme.loss
                                        },
                                        if theme.dark { 0.88 } else { 0.80 },
                                    ))
                            })),
                    ),
            );

        let stat_row = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .h(px(25.))
                .px(px(9.))
                .rounded(px(7.))
                .bg(with_alpha(theme.text, 0.035))
                .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).whitespace_nowrap().child(label))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text())
                        .whitespace_nowrap()
                        .child(value),
                )
        };
        let metrics_block = div()
            .flex_none()
            .w(px(198.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(stat_row("平均 KDA", if stats.total == 0 { "—".to_owned() } else { format!("{:.2}", stats.avg_kda) }))
            .child(stat_row(
                "场均 K/D/A",
                if stats.total == 0 {
                    "—".to_owned()
                } else {
                    format!("{:.1} / {:.1} / {:.1}", stats.avg_kills, stats.avg_deaths, stats.avg_assists)
                },
            ))
            .child(stat_row("场均补刀", if stats.total == 0 { "—".to_owned() } else { format!("{:.0}", stats.avg_cs) }));

        let analysis_item = |idx: usize, label: &'static str, hint: &'static str, value: String| {
            div()
                .id(("analysis-tip", lane_base + idx))
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .h(px(25.))
                .px(px(9.))
                .rounded(px(7.))
                .bg(with_alpha(theme.text, 0.035))
                .tooltip_show_delay(Duration::from_millis(150))
                .tooltip(move |_window, cx| cx.new(|_| HintTooltip { theme, text: hint.to_owned() }).into())
                .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).whitespace_nowrap().child(label))
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme.text())
                        .whitespace_nowrap()
                        .child(value),
                )
        };
        let format_pct = |value: Option<f32>| value.map_or_else(|| "—".to_owned(), |v| format!("{v:.0}%"));
        let format_ratio = |value: Option<f32>| value.map_or_else(|| "—".to_owned(), |v| format!("{v:.2}"));
        let analysis_body: AnyElement = if stats.has_analysis() {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .child(analysis_item(
                            0,
                            "伤占比",
                            "近期对局：对英雄伤害 ÷ 队友五人伤害合计",
                            format_pct(stats.damage_share),
                        ))
                        .child(analysis_item(
                            1,
                            "承伤比",
                            "近期对局：承受伤害 ÷ 队友五人承受伤害合计",
                            format_pct(stats.damage_taken_share),
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .child(analysis_item(
                            2,
                            "转化率",
                            "近期对局：对英雄伤害 ÷ 获得经济（伤害转化率）",
                            format_ratio(stats.damage_conversion),
                        ))
                        .child(analysis_item(
                            3,
                            "经济占比",
                            "近期对局：获得经济 ÷ 队友五人经济合计",
                            format_pct(stats.gold_share),
                        )),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .h(px(54.))
                .px(px(8.))
                .text_size(px(12.))
                .text_color(theme.text_subtle())
                .child(if analysis_loading { "正在计算伤害与经济占比…" } else { "暂无伤害 / 经济统计" })
                .into_any_element()
        };
        let analysis_block = div()
            .flex_1()
            .min_w(px(210.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_muted())
                            .child("近期分析"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_subtle())
                            .child(if analysis_loading {
                                "分析中…".to_owned()
                            } else {
                                format!("近 {} 场", stats.total)
                            }),
                    ),
            )
            .child(analysis_body);

        // Top champions are computed from the mode-filtered pool so clicking one
        // toggles a quick champion filter without hiding the other two choices.
        let champ_pool: Vec<MatchSummary> = profile
            .matches
            .iter()
            .filter(|m| fv.active_mode.as_ref().is_none_or(|mode| &m.queue == mode))
            .cloned()
            .collect();
        let champs = top_champions(&champ_pool, 3);
        let champs_block = (!champs.is_empty()).then(|| {
            div()
                .w(px(274.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted())
                                .child("常用英雄"),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme.text_subtle())
                                .child("点击筛选"),
                        ),
                )
                .children(champs.into_iter().map(|champ| {
                    let champ_id = champ.champion_id;
                    let selected = fv.active_champion == Some(champ_id);
                    let icon = icon_for(profile, champ_id);
                    let initial: String = champ
                        .champion
                        .chars()
                        .next()
                        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
                    let wr = champ.win_rate();
                    let wr_color = if wr >= 50.0 { theme.win_color() } else { theme.loss_color() };
                    div()
                        .id(("top-champ-filter", lane_base + champ_id as usize))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(7.))
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(if selected { theme.accent_line() } else { with_alpha(0x000000, 0.0) })
                        .bg(if selected { theme.accent_soft() } else { with_alpha(0x000000, 0.0) })
                        .cursor_pointer()
                        .hover(move |s| if selected { s } else { s.bg(theme.wash()) })
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                let state = this.list_mut(lane);
                                state.champion = if state.champion == Some(champ_id) { None } else { Some(champ_id) };
                                state.reset_paging();
                                cx.notify();
                            },
                        ))
                        .child(ui::square_icon(&theme, icon, &initial, 24., if selected { theme.accent() } else { with_alpha(theme.border, 1.0) }))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .overflow_hidden()
                                .text_size(px(12.5))
                                .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(if selected { theme.accent() } else { theme.text() })
                                .whitespace_nowrap()
                                .child(champ.champion),
                        )
                        .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).whitespace_nowrap().child(format!("{} 场", champ.games)))
                        .child(
                            div()
                                .w(px(38.))
                                .flex_none()
                                .flex()
                                .justify_end()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(wr_color)
                                .whitespace_nowrap()
                                .child(format!("{wr:.0}%")),
                        )
                }))
        });

        let summary_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.))
            .flex_wrap()
            .child(left_block)
            .child(metrics_block)
            .child(analysis_block)
            .children(champs_block);

        let result_chips = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .flex_wrap()
            .children(
                [(MatchFilter::All, "全部"), (MatchFilter::Wins, "胜利"), (MatchFilter::Losses, "失败")]
                    .into_iter()
                    .enumerate()
                    .map(|(index, (filter, label))| {
                        let selected = state.filter == filter;
                        ui::mini_chip(&theme, ("result-filter", lane_base + index), label, selected).on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                let state = this.list_mut(lane);
                                state.filter = filter;
                                state.reset_paging();
                                cx.notify();
                            },
                        ))
                    }),
            );

        let mode_block = (fv.mode_options.len() > 1).then(|| {
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .flex_wrap()
                .child(
                    ui::mini_chip(&theme, ("mode-filter", lane_base), "全部模式", fv.active_mode.is_none()).on_click(
                        cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            let state = this.list_mut(lane);
                            state.mode = None;
                            state.champion = None;
                            state.reset_paging();
                            cx.notify();
                        }),
                    ),
                )
                .children(fv.mode_options.iter().enumerate().map(|(index, (mode, count))| {
                    let selected = fv.active_mode.as_deref() == Some(mode.as_str());
                    let next = mode.clone();
                    ui::mini_chip(&theme, ("mode-filter", lane_base + 1 + index), format!("{mode} {count}"), selected)
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                let state = this.list_mut(lane);
                                state.mode = Some(next.clone());
                                state.champion = None;
                                state.reset_paging();
                                cx.notify();
                            },
                        ))
                }))
        });

        let expand_label = if state.filters_open { "收起扩展筛选 ▴" } else { "扩展筛选 ▾" };
        let expand_active = state.filters_open || state.champion.is_some();
        let expand_toggle = ui::mini_chip(&theme, ("filter-expand", lane_base), expand_label, expand_active).on_click(
            cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                let state = this.list_mut(lane);
                state.filters_open = !state.filters_open;
                cx.notify();
            }),
        );

        let filter_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(result_chips)
            .children((fv.mode_options.len() > 1).then(|| {
                div().flex_none().w(px(1.)).h(px(16.)).bg(theme.border())
            }))
            .children(mode_block)
            .child(expand_toggle);

        card = card.child(summary_row).child(ui::divider(&theme)).child(filter_row);

        if state.filters_open {
            let champion_chips = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .flex_wrap()
                .child(
                    ui::mini_chip(&theme, ("champion-filter", lane_base), "全部英雄", fv.active_champion.is_none()).on_click(
                        cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            let state = this.list_mut(lane);
                            state.champion = None;
                            state.reset_paging();
                            cx.notify();
                        }),
                    ),
                )
                .children(fv.champion_options.iter().take(12).map(|(champion_id, champion, count)| {
                    let champion_id = *champion_id;
                    let selected = fv.active_champion == Some(champion_id);
                    let icon = icon_for(profile, champion_id);
                    let initial: String = champion
                        .chars()
                        .next()
                        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
                    div()
                        .id(("champion-filter", lane_base + 1 + champion_id as usize))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(4.))
                        .h(px(26.))
                        .pl(px(4.))
                        .pr(px(8.))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(if selected { theme.accent_line() } else { theme.border() })
                        .bg(if selected { theme.accent_soft() } else { with_alpha(0x000000, 0.0) })
                        .text_size(px(12.))
                        .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                        .text_color(if selected { theme.accent() } else { theme.text_muted() })
                        .cursor_pointer()
                        .hover(move |s| if selected { s } else { s.bg(theme.wash()) })
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                let state = this.list_mut(lane);
                                state.champion = Some(champion_id);
                                state.reset_paging();
                                cx.notify();
                            },
                        ))
                        .child(ui::square_icon(&theme, icon, &initial, 22., with_alpha(theme.border, 1.0)))
                        .child(format!("{champion} ×{count}"))
                }));
            let extension = div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(10.))
                .rounded(px(12.))
                .border_1()
                .border_color(theme.border())
                .bg(with_alpha(theme.text, if theme.dark { 0.045 } else { 0.03 }))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted())
                                .child("英雄筛选"),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.text_subtle())
                                .child("不常用筛选收在这里，可与模式 / 胜负组合"),
                        ),
                )
                .child(champion_chips);
            card = card.child(extension);
        }
        card
    }

    fn match_list_header(
        &self,
        profile: &PlayerProfile,
        lane: Lane,
        fv: &FilterView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        let stats = match_stats(&profile.matches);
        let state = self.list(lane);
        let (page, total_pages, _, _) = page_bounds(fv.filtered.len(), state.page);
        let summary = if state.filtering() {
            format!("已加载 {} 场 · 符合筛选 {} 场", stats.total, fv.filtered.len())
        } else {
            format!("已加载 {} 场 · {} 胜 {} 负 · 胜率 {:.0}%", stats.total, stats.wins, stats.losses, stats.win_rate)
        };
        let trailing: AnyElement = match self.match_pager(lane, page, total_pages, window, cx) {
            Some(pager) => pager.into_any_element(),
            None => div()
                .text_size(px(12.))
                .text_color(theme.text_subtle())
                .child("点击任意对局展开十人记分板")
                .into_any_element(),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .px(px(4.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("最近对局"),
                    )
                    .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child(summary)),
            )
            .child(trailing)
    }

    fn match_list(
        &self,
        profile: &PlayerProfile,
        lane: Lane,
        fv: &FilterView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let state = self.list(lane);
        if fv.filtered.is_empty() {
            let mut empty = div()
                .w_full()
                .py(px(44.))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(44.))
                        .rounded(px(12.))
                        .bg(with_alpha(theme.text, 0.05))
                        .child(icons::icon(Icon::Filter, 20., theme.text_subtle())),
                )
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted())
                        .child(if state.filtering() {
                            "没有符合筛选条件的对局"
                        } else {
                            "暂无对局记录"
                        }),
                )
                .child(div().text_size(px(12.5)).text_color(theme.text_subtle()).child(if state.filtering() {
                    "换个筛选条件，或者加载更多历史对局试试"
                } else {
                    "完成一局游戏后会出现在这里"
                }));
            if state.filtering() {
                empty = empty.child(div().mt(px(4.)).child(
                    ui::button(&theme, "list-clear-filters", "清除筛选", false).on_click(cx.listener(
                        move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.list_mut(lane).reset_filters();
                            cx.notify();
                        },
                    )),
                ));
            }
            return ui::card(&theme).w_full().p(px(14.)).child(empty).into_any_element();
        }
        let (page, total_pages, start, end) = page_bounds(fv.filtered.len(), state.page);
        let rows: Vec<AnyElement> = fv.filtered[start..end]
            .iter()
            .map(|m| self.match_card(profile, m, lane, state, cx))
            .collect();

        let exhausted = match lane {
            Lane::Home => self.home_more_exhausted,
            Lane::Query => self.active_query_index().is_some_and(|i| self.query_tabs[i].more_exhausted),
        };
        let load_more_btn = (self.connected() && !exhausted && profile.matches.len() < 150).then(|| {
            let label = if self.more_matches_loading {
                "正在加载更早对局…"
            } else {
                "加载更多对局 (+30)"
            };
            let mut btn = ui::button(&theme, ("load-more", lane as usize), label, false)
                .h(px(30.))
                .px(px(14.))
                .text_size(px(12.5));
            if !self.more_matches_loading {
                btn = btn.on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.load_more_matches(lane, cx);
                    },
                ));
            } else {
                btn = btn.opacity(0.6);
            }
            btn
        });
        let bottom_pager = (total_pages > 1).then(|| {
            let lane_base = (if lane == Lane::Home { 500 } else { 10_500 }) as usize;
            let mut bar = div().flex().flex_row().items_center().gap(px(4.));
            bar = bar.child(self.pager_step_button(
                lane,
                "page-bot-prev",
                lane_base,
                "‹",
                "上一页",
                "已是第一页",
                (page > 1).then(|| page - 1),
                cx,
            ));
            let start_p = page.saturating_sub(2).max(1);
            let end_p = (start_p + 4).min(total_pages);
            for p_num in start_p..=end_p {
                let active = p_num == page;
                bar = bar.child(
                    div()
                        .id(("page-num", lane_base + p_num))
                        .flex_none()
                        .min_w(px(28.))
                        .h(px(28.))
                        .px(px(6.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(if active { theme.accent_line() } else { theme.border() })
                        .bg(if active { theme.accent_soft() } else { theme.card_raised() })
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .font_weight(if active { FontWeight::BOLD } else { FontWeight::MEDIUM })
                        .text_color(if active { theme.accent() } else { theme.text_muted() })
                        .cursor_pointer()
                        .hover(move |s| if active { s } else { s.bg(theme.wash()) })
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.set_match_page(lane, p_num, cx);
                            },
                        ))
                        .child(p_num.to_string()),
                );
            }
            bar = bar.child(self.pager_step_button(
                lane,
                "page-bot-next",
                lane_base + 99,
                "›",
                "下一页",
                "已是最后一页",
                (page < total_pages).then(|| page + 1),
                cx,
            ));
            bar
        });
        let _ = window;
        let show_footer = load_more_btn.is_some() || bottom_pager.is_some();

        let mut list = div().flex().flex_col().gap(px(7.)).children(rows);
        if show_footer {
            list = list.child(
                div()
                    .mt(px(4.))
                    .px(px(4.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .children(load_more_btn)
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme.text_subtle())
                                    .child(format!("第 {}–{} 场 / 共 {} 场", start + 1, end, fv.filtered.len())),
                            ),
                    )
                    .children(bottom_pager),
            );
        }
        list.into_any_element()
    }

    /// Single state-aware replay icon button on a match card with crisp vector icon & tooltip.
    fn replay_action_button(&self, game_id: i64, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = self.theme;
        let disabled = self.replay_busy.is_some();
        let busy_here = self.replay_busy.as_ref().is_some_and(|(id, _)| *id == game_id);
        let state = self.replay_states.get(&game_id).map(String::as_str);
        let downloaded = state == Some("watch");
        let incompatible = state == Some("incompatible");
        let (icon_kind, color, border, bg, tip) = if busy_here {
            (Icon::Refresh, theme.accent(), theme.accent_line(), theme.accent_soft(), "正在处理回放…")
        } else if disabled {
            (Icon::Download, theme.text_subtle(), theme.border(), with_alpha(theme.text, 0.02), "另一场回放正在下载中")
        } else if downloaded {
            (Icon::Play, theme.accent(), theme.accent_line(), theme.accent_soft(), "播放本局回放录像")
        } else if incompatible {
            (Icon::Ban, theme.text_subtle(), theme.border(), with_alpha(theme.text, 0.02), "回放不可用（跨版本或已过期）")
        } else {
            (Icon::Download, theme.text_muted(), theme.border_strong(), theme.card_raised(), "下载 / 查看本局回放")
        };
        let button = div()
            .id(("replay-button", game_id as usize))
            .flex_none()
            .size(px(28.))
            .rounded(px(8.))
            .border_1()
            .border_color(border)
            .bg(bg)
            .flex()
            .items_center()
            .justify_center()
            .tooltip_show_delay(Duration::from_millis(140))
            .tooltip(move |_window, cx| cx.new(|_| HintTooltip { theme, text: tip.to_owned() }).into())
            .child(icons::icon(icon_kind, 13., color));
        if disabled {
            button.opacity(0.55)
        } else {
            button
                .cursor_pointer()
                .hover(move |style| style.bg(theme.wash()))
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        cx.stop_propagation();
                        this.start_replay_action(game_id, cx);
                    },
                ))
        }
    }

    fn replay_status_line(&self, game_id: i64) -> Option<Div> {
        let theme = self.theme;
        if let Some((id, label)) = &self.replay_busy {
            if *id == game_id {
                return Some(div().text_size(px(12.)).text_color(theme.accent()).child(label.clone()));
            }
        }
        if let Some((id, text, ok)) = &self.replay_note {
            if *id == game_id {
                return Some(
                    div()
                        .max_w(px(320.))
                        .text_size(px(12.))
                        .text_color(if *ok { theme.success() } else { theme.danger() })
                        .child(text.clone()),
                );
            }
        }
        None
    }

    /// Requests ranks for every participant of the given matches that is not
    /// cached yet.
    fn request_ranks_for_matches(&mut self, matches: &[MatchSummary], cx: &mut Context<Self>) {
        if self.demo {
            return;
        }
        let mut puuids: Vec<String> = Vec::new();
        for m in matches {
            puuids.extend(m.participant_puuids.iter().cloned());
            puuids.extend(m.opponent_puuids.iter().cloned());
        }
        self.request_ranks_for_puuids(puuids, cx);
    }

    /// Requests ranks for the given puuids (de-duplicated against the cache
    /// and in-flight lookups). Runs off the UI thread in progressive chunks so
    /// cards fill in as results arrive.
    fn request_ranks_for_puuids(&mut self, puuids: Vec<String>, cx: &mut Context<Self>) {
        let Some(info) = self.snapshot.as_ref().filter(|s| s.connected()).and_then(|s| s.info.clone()) else {
            return;
        };
        let mut todo: Vec<String> = Vec::new();
        for raw in puuids {
            let puuid = raw.trim();
            if puuid.is_empty()
                || self.rank_cache.contains_key(puuid)
                || self.rank_pending.contains(puuid)
                || todo.iter().any(|queued| queued == puuid)
            {
                continue;
            }
            todo.push(puuid.to_owned());
        }
        if todo.is_empty() {
            return;
        }
        for puuid in &todo {
            self.rank_pending.insert(puuid.clone());
        }
        for puuid in todo {
            let _ = self.rank_job_tx.send((info.clone(), puuid));
        }
        cx.notify();
    }

    /// Known rank of a participant: deterministic demo ranks offline, the
    /// background cache while connected (None while still loading).
    fn rank_for_puuid(&self, puuid: &str) -> Option<PlayerRank> {
        if self.demo {
            return Some(mock::demo_player_rank(puuid));
        }
        self.connected().then(|| self.rank_cache.get(puuid).cloned()).flatten()
    }

    /// Small tier-coloured rank pill used on match cards and scoreboard rows.
    fn rank_chip(&self, rank: &PlayerRank, height: f32, font_size: f32) -> Div {
        let theme = self.theme;
        let hex = if rank.is_ranked() {
            tier_color_hex(&theme, &rank.tier)
        } else {
            theme.text_subtle
        };
        div()
            .flex_none()
            .h(px(height))
            .px(px(if font_size >= 10.0 { 8. } else { 6. }))
            .rounded(px(4.))
            .bg(with_alpha(hex, if theme.dark { 0.2 } else { 0.13 }))
            .flex()
            .items_center()
            .text_size(px(font_size))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(with_alpha(hex, 1.0))
            .child(compact_rank_label(rank))
    }

    fn rank_loading_chip(&self, height: f32) -> Div {
        let theme = self.theme;
        div()
            .flex_none()
            .h(px(height))
            .px(px(6.))
            .rounded(px(4.))
            .bg(with_alpha(theme.text, 0.05))
            .flex()
            .items_center()
            .text_size(px(12.))
            .text_color(theme.text_subtle())
            .child("···")
    }

    /// Average rank of all ten participants in a match, plus whether rank
    /// lookups are still in flight. The Tencent match list only carries our
    /// own row (`participant_puuids.len() == 1`), so the full ten-player list
    /// comes from the match detail fetched in the background; until it arrives
    /// the chip shows the loading state instead of a misleading self-only rank.
    fn match_average_rank(&self, m: &MatchSummary) -> (Option<PlayerRank>, bool) {
        let connected = self.connected();
        let participants: &[String] = self
            .match_participants
            .get(&m.game_id)
            .map_or(m.participant_puuids.as_slice(), Vec::as_slice);
        if participants.is_empty() {
            return (None, false);
        }
        if connected && participants.len() <= 1 {
            let detail_settled = self
                .analysis_cache
                .values()
                .any(|games| games.contains_key(&m.game_id));
            return (None, !detail_settled);
        }
        let ranks: Vec<PlayerRank> = participants
            .iter()
            .filter_map(|puuid| self.rank_for_puuid(puuid))
            .collect();
        let loading = connected && ranks.len() < participants.len();
        (PlayerRank::average(ranks.iter()), loading)
    }

    /// OP.GG / LeagueAkari style match card: crisp 4 px left win/loss stripe,
    /// fixed-width aligned columns (result & queue | champion + spells + tags |
    /// KDA + CS/min + KP | 6+1 items with tooltips | replay & expand), expanding
    /// inline to the ten-player scoreboard.
    fn match_card(
        &self,
        profile: &PlayerProfile,
        m: &MatchSummary,
        lane: Lane,
        state: &ListState,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let remake = m.is_remake();
        let win = m.win;
        let result_color = if remake {
            theme.text_subtle()
        } else if win {
            theme.win_color()
        } else {
            theme.loss_color()
        };
        let stripe_bg = if remake {
            with_alpha(theme.text, 0.03)
        } else {
            theme.result_wash(win)
        };
        let hover_bg = if remake {
            with_alpha(theme.text, 0.06)
        } else {
            theme.result_wash_hover(win)
        };
        let expanded = state.expanded == Some(m.game_id);
        let icon = icon_for(profile, m.champion_id);
        let initial = m.champion_initial();
        let when = relative_time(m.created_ms, self.now_ms);
        let click_summary = m.clone();

        // Merge background-fetched detail enrichments (spells, multi-kill, team kills)
        let extra = self
            .analysis_cache
            .get(&profile.summoner.puuid)
            .and_then(|games| games.get(&m.game_id))
            .copied();
        let spell1 = if m.spell1 > 0 { m.spell1 } else { extra.map_or(0, |a| a.spell1) };
        let spell2 = if m.spell2 > 0 { m.spell2 } else { extra.map_or(0, |a| a.spell2) };
        let team_kills = if m.team_kills > 0 { m.team_kills } else { extra.map_or(0, |a| a.team_kills) };
        let multi_kill = m.largest_multi_kill.max(extra.map_or(0, |a| a.largest_multi_kill));
        let multi_label = match multi_kill {
            5.. => Some("五杀"),
            4 => Some("四杀"),
            3 => Some("三杀"),
            2 => Some("双杀"),
            _ => None,
        };
        let kp_pct = (team_kills > 0).then(|| (((m.kills + m.assists) as f32 * 100.0) / team_kills as f32).min(100.0));

        let (avg_rank, avg_loading) = self.match_average_rank(m);
        let has_participants = !m.participant_puuids.is_empty() || self.match_participants.contains_key(&m.game_id);
        let cross_region = self.is_cross_region(&profile.summoner);
        let avg_chip = has_participants.then(|| {
            let (chip, tip) = if cross_region {
                (self.cross_region_chip(17., 10.5), "跨区玩家暂不查询段位".to_owned())
            } else if avg_loading {
                (self.rank_loading_chip(17.), "正在计算本场十人平均段位（场均）…".to_owned())
            } else if let Some(avg) = &avg_rank {
                (
                    self.rank_chip(avg, 17., 10.5),
                    format!("本场十名玩家平均段位（场均）：{}", compact_rank_label(avg)),
                )
            } else {
                (
                    self.rank_chip(&PlayerRank::default(), 17., 10.5),
                    "本场十名玩家平均段位（场均）：未定级".to_owned(),
                )
            };
            chip.id(("match-avg-rank", m.game_id.unsigned_abs() as usize))
                .tooltip_show_delay(Duration::from_millis(120))
                .tooltip(move |_window, cx| {
                    cx.new(|_| HintTooltip { theme, text: tip.clone() }).into()
                })
        });

        let kda_val = m.kda();
        let kda_color = if kda_val >= 5.0 {
            theme.warning()
        } else if kda_val >= 3.0 {
            theme.win_color()
        } else {
            theme.text_muted()
        };

        let card_tip_base = (m.game_id.unsigned_abs() as usize).wrapping_mul(17) ^ ((lane as usize) << 28);

        // Column 1: Result + Queue + Duration / Relative time (fixed width for vertical alignment)
        let col_meta = div()
            .w(px(108.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(result_color)
                            .child(if remake { "重开" } else if win { "胜利" } else { "失败" }),
                    )
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_subtle())
                            .child(m.duration_text()),
                    ),
            )
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_size(px(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.text_muted())
                    .child(m.queue.clone()),
            )
            .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child(when));

        // Column 2: Champion icon (+ level) + 2 vertical summoner spells + Name / Rank / Highlights
        let champ_avatar = div()
            .relative()
            .flex_none()
            .child(ui::square_icon(&theme, icon, &initial, 44., result_color))
            .children((m.champ_level > 0).then(|| {
                div()
                    .absolute()
                    .bottom(px(-2.))
                    .right(px(-3.))
                    .h(px(15.))
                    .px(px(4.))
                    .rounded(px(4.))
                    .bg(with_alpha(0x000000, 0.78))
                    .flex()
                    .items_center()
                    .text_size(px(10.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white())
                    .child(m.champ_level.to_string())
            }));

        let spells_col = (spell1 > 0 || spell2 > 0).then(|| {
            let s1 = air_lcu::catalogs::cached_spell(spell1);
            let s2 = air_lcu::catalogs::cached_spell(spell2);
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(spell_tile_with_tip(&theme, spell1, 20., card_tip_base.wrapping_add(1), s1.as_ref()))
                .child(spell_tile_with_tip(&theme, spell2, 20., card_tip_base.wrapping_add(2), s2.as_ref()))
        });

        let col_identity = div()
            .flex_1()
            .min_w(px(140.))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .child(champ_avatar)
            .children(spells_col)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .min_w(px(0.))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(14.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child(m.champion.clone()),
                            )
                            .children(multi_label.map(|label| {
                                div()
                                    .flex_none()
                                    .h(px(17.))
                                    .px(px(6.))
                                    .rounded(px(999.))
                                    .bg(with_alpha(theme.warning, if theme.dark { 0.2 } else { 0.14 }))
                                    .border_1()
                                    .border_color(with_alpha(theme.warning, 0.4))
                                    .flex()
                                    .items_center()
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.warning())
                                    .child(label)
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .children(avg_chip)
                            .children(kp_pct.map(|kp| {
                                div()
                                    .text_size(px(11.))
                                    .text_color(theme.text_subtle())
                                    .whitespace_nowrap()
                                    .child(format!("参团 {kp:.0}%"))
                            })),
                    ),
            );

        // Column 3: K/D/A, KDA ratio, CS & CS/min (fixed width)
        let cs_text = if m.duration_secs >= 60 {
            format!("补刀 {} ({:.1})", m.cs, m.cs_per_min())
        } else {
            format!("补刀 {}", m.cs)
        };
        // Column 2.5: Damage / gold share, filled from the background-fetched
        // match detail, so the middle of the row is not an empty gap.
        let team_damage = if m.team_damage > 0 { m.team_damage } else { extra.map_or(0, |a| a.team_damage) };
        let team_gold = if m.team_gold > 0 { m.team_gold } else { extra.map_or(0, |a| a.team_gold) };
        // A one-player training game has team total == own total; leave the
        // share blank instead of showing a meaningless 100%.
        let dmg_share = (team_damage > m.damage && m.damage > 0).then(|| m.damage as f32 * 100.0 / team_damage as f32);
        let gold_share = (team_gold > m.gold && m.gold > 0).then(|| m.gold as f32 * 100.0 / team_gold as f32);
        let perf_row = |label: &'static str, value: String, share: Option<f32>| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.))
                .child(
                    div()
                        .w(px(24.))
                        .text_size(px(11.))
                        .text_color(theme.text_subtle())
                        .whitespace_nowrap()
                        .child(label),
                )
                .child(
                    div()
                        .w(px(42.))
                        .flex()
                        .justify_end()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text())
                        .whitespace_nowrap()
                        .child(value),
                )
                .child(
                    div()
                        .flex_1()
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme.text_muted())
                        .whitespace_nowrap()
                        .child(share.map_or_else(|| "—".to_owned(), |s| format!("{s:.0}%"))),
                )
        };
        let col_perf = div()
            .w(px(150.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(perf_row("伤害", format_k(m.damage), dmg_share))
            .child(perf_row("经济", format_k(m.gold), gold_share));

        let col_stats = div()
            .w(px(132.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text())
                            .child(m.kills.to_string()),
                    )
                    .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child("/"))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.loss_color())
                            .child(m.deaths.to_string()),
                    )
                    .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child("/"))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text())
                            .child(m.assists.to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(kda_color)
                            .child(format!("{} KDA", m.kda_text())),
                    ),
            )
            .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child(cs_text));

        // Column 4: 6 main items + spaced trinket slot, all with rich hover tooltips
        let col_items = if m.items.iter().any(|&id| id > 0) {
            let mut main_items = div().flex().flex_row().items_center().gap(px(3.));
            for (slot, &item) in m.items[..6].iter().enumerate() {
                let info = air_lcu::catalogs::cached_item(item);
                main_items = main_items.child(item_tile_with_tip(
                    &theme,
                    item,
                    28.,
                    card_tip_base.wrapping_add(10 + slot),
                    info.as_ref(),
                ));
            }
            let trinket = m.items[6];
            let trinket_info = air_lcu::catalogs::cached_item(trinket);
            Some(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(main_items)
                    .child(item_tile_with_tip(
                        &theme,
                        trinket,
                        26.,
                        card_tip_base.wrapping_add(16),
                        trinket_info.as_ref(),
                    )),
            )
        } else {
            None
        };

        // Column 5: Replay + Expand chevron
        let col_actions = div()
            .flex_none()
            .flex()
            .flex_col()
            .items_end()
            .gap(px(2.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(self.replay_action_button(m.game_id, cx))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.))
                            .rounded(px(8.))
                            .bg(with_alpha(theme.text, if expanded { 0.08 } else { 0.03 }))
                            .child(icons::icon(
                                if expanded { Icon::ChevronUp } else { Icon::ChevronDown },
                                14.,
                                if expanded { theme.text() } else { theme.text_muted() },
                            )),
                    ),
            )
            .children(self.replay_status_line(m.game_id));

        let header = div()
            .id(("match-card", m.game_id as usize))
            .flex()
            .flex_row()
            .items_stretch()
            .bg(stripe_bg)
            .cursor_pointer()
            .hover(move |s| s.bg(hover_bg))
            .on_click(cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.start_detail_load(lane, &click_summary, false, cx);
            }))
            // Left 4 px signature result bar
            .child(div().w(px(4.)).flex_none().bg(result_color))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.))
                    .px(px(12.))
                    .py(px(8.))
                    .child(col_meta)
                    .child(col_identity)
                    .child(col_perf)
                    .child(col_stats)
                    .children(col_items)
                    .child(col_actions),
            );

        let mut card = div()
            .w_full()
            .flex()
            .flex_col()
            .rounded(px(11.))
            .border_1()
            .border_color(if expanded { theme.result_line(win) } else { theme.border() })
            .bg(theme.card())
            .overflow_hidden()
            .child(header);
        if expanded {
            card = card.child(self.match_detail_panel(m, lane, state, cx));
        }
        card.into_any_element()
    }

    fn match_detail_panel(&self, m: &MatchSummary, lane: Lane, state: &ListState, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let detail_server = self.lane_server(lane);
        let content: AnyElement = match state.details.get(&m.game_id) {
            None | Some(DetailState::Loading) => {
                let mut rows = div().p(px(12.)).flex().flex_col().gap(px(8.));
                rows = rows.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(icons::skeleton(&theme, Some(180.), 16., 6.))
                        .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child("正在读取十人数据…")),
                );
                for _ in 0..5 {
                    rows = rows.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(icons::skeleton(&theme, Some(34.), 34., 8.))
                            .child(icons::skeleton(&theme, Some(120.), 14., 5.))
                            .child(div().flex_1())
                            .child(icons::skeleton(&theme, Some(180.), 24., 6.))
                            .child(icons::skeleton(&theme, Some(72.), 14., 5.))
                            .child(icons::skeleton(&theme, Some(120.), 14., 5.)),
                    );
                }
                rows.into_any_element()
            }
            Some(DetailState::Failed(error)) => {
                let retry_summary = m.clone();
                div()
                    .p(px(18.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("无法加载对局详情"),
                    )
                    .child(div().text_size(px(12.5)).text_color(theme.text_muted()).child(error.clone()))
                    .child(ui::button(&theme, "detail-retry", "重试", false).on_click(cx.listener(
                        move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.start_detail_load(lane, &retry_summary, true, cx);
                        },
                    )))
                    .into_any_element()
            }
            Some(DetailState::Loaded(detail)) => {
                let tab = state.detail_tab;
                let body: AnyElement = match tab {
                    DetailTab::Scoreboard => self.scoreboard(detail, &detail_server, cx),
                    DetailTab::Comparison => self.comparison_section(detail),
                    DetailTab::Timeline => self.timeline_section(lane, detail, state.timeline_filter, cx),
                };
                div()
                    .flex()
                    .flex_col()
                    .child(self.detail_tab_bar(lane, detail, tab, cx))
                    .child(body)
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .border_t_1()
            .border_color(theme.border())
            .bg(theme.card())
            .child(content)
            .into_any_element()
    }

    /// Pill tab bar at the top of an expanded detail; switching tabs neither
    /// collapses the card nor refetches the loaded detail.
    fn detail_tab_bar(&self, lane: Lane, detail: &MatchDetail, active: DetailTab, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let mut tabs = div().flex().flex_row().items_center().gap(px(3.));
        for tab in DetailTab::ALL {
            let selected = tab == active;
            let mut button = div()
                .id(("detail-tab", detail.game_id.unsigned_abs() as usize * 16 + tab as usize))
                .cursor_pointer()
                .px(px(11.))
                .py(px(5.))
                .rounded(px(999.))
                .border_1()
                .border_color(if selected { theme.accent_line() } else { with_alpha(0x000000, 0.0) })
                .bg(if selected { theme.accent_soft() } else { with_alpha(0x000000, 0.0) })
                .hover(move |style| if selected { style } else { style.bg(theme.wash()) })
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if selected { theme.accent() } else { theme.text_muted() })
                .child(tab.label());
            if !selected {
                button = button.on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.list_mut(lane).detail_tab = tab;
                        cx.notify();
                    },
                ));
            }
            tabs = tabs.child(button);
        }
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .px(px(10.))
            .py(px(7.))
            .border_b_1()
            .border_color(theme.border())
            .child(tabs)
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_subtle())
                    .child(match active {
                        DetailTab::Scoreboard => "十人记分板 · 点击其他玩家可查看其战绩",
                        DetailTab::Comparison => "队伍数据、伤害类型构成与十人伤害对比",
                        DetailTab::Timeline => "关键事件与打野节奏",
                    }),
            )
            .into_any_element()
    }

    /// Charts tab: team-versus-team metric bars, damage type composition and a
    /// ten-player damage bar chart sorted by damage. Derived from the loaded detail.
    fn comparison_section(&self, detail: &MatchDetail) -> AnyElement {
        let theme = self.theme;
        let mut sides: Vec<&MatchTeam> = detail.teams.iter().collect();
        sides.sort_by_key(|team| team.team_id);
        let left_team = sides.first().copied();
        let right_team = sides.get(1).copied();
        let left_id = left_team.map_or(100, |team| team.team_id);
        let right_id = right_team.map_or(200, |team| team.team_id);
        let left_hex = side_hex(&theme, left_id);
        let right_hex = side_hex(&theme, right_id);
        let side_label = |team_id: u32| match team_id {
            100 => "蓝方",
            200 => "红方",
            _ => "队伍",
        };
        let left_players: Vec<&MatchPlayer> = detail.players.iter().filter(|p| p.team_id == left_id).collect();
        let right_players: Vec<&MatchPlayer> = detail.players.iter().filter(|p| p.team_id == right_id).collect();
        let sum_of = |players: &[&MatchPlayer], field: fn(&MatchPlayer) -> u32| -> u32 {
            players.iter().map(|player| field(player)).sum()
        };
        let left_damage = {
            let summed = sum_of(&left_players, |p| p.damage);
            if summed > 0 { summed } else { left_team.map_or(0, |team| team.damage) }
        };
        let right_damage = {
            let summed = sum_of(&right_players, |p| p.damage);
            if summed > 0 { summed } else { right_team.map_or(0, |team| team.damage) }
        };

        let compare_row = |label: &'static str, left_val: u32, right_val: u32, as_k: bool| -> Div {
            let total = left_val.saturating_add(right_val);
            let format_value = |value: u32| if as_k { format_k(value) } else { value.to_string() };
            let left_bigger = left_val > right_val;
            let right_bigger = right_val > left_val;
            let left_color = if left_bigger {
                with_alpha(left_hex, 1.0)
            } else if right_bigger {
                theme.text_muted()
            } else {
                theme.text()
            };
            let right_color = if right_bigger {
                with_alpha(right_hex, 1.0)
            } else if left_bigger {
                theme.text_muted()
            } else {
                theme.text()
            };
            let mut bar = div()
                .w_full()
                .h(px(6.))
                .rounded(px(999.))
                .overflow_hidden()
                .flex()
                .flex_row()
                .justify_between()
                .bg(with_alpha(theme.text, if theme.dark { 0.09 } else { 0.07 }));
            if total > 0 {
                if left_val > 0 {
                    bar = bar.child(
                        div()
                            .h_full()
                            .w(relative(left_val as f32 / total as f32))
                            .bg(with_alpha(left_hex, 0.92)),
                    );
                }
                if right_val > 0 {
                    bar = bar.child(
                        div()
                            .h_full()
                            .w(relative(right_val as f32 / total as f32))
                            .bg(with_alpha(right_hex, 0.92)),
                    );
                }
            }
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(6.))
                        .child(
                            div()
                                .w(px(58.))
                                .flex_none()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(left_color)
                                .child(format_value(left_val)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.))
                                .flex()
                                .justify_center()
                                .text_size(px(14.))
                                .text_color(theme.text_muted())
                                .child(label),
                        )
                        .child(
                            div()
                                .w(px(58.))
                                .flex_none()
                                .flex()
                                .justify_end()
                                .text_size(px(14.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(right_color)
                                .child(format_value(right_val)),
                        ),
                )
                .child(bar)
        };

        let side_tag = |label: &'static str, hex: u32, win: bool| -> Div {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.))
                .child(div().size(px(8.)).rounded(px(999.)).bg(with_alpha(hex, 1.0)))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(with_alpha(hex, 1.0))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(if win { theme.win_color() } else { theme.loss_color() })
                        .child(if win { "胜利" } else { "失败" }),
                )
        };

        let metrics: Vec<(&'static str, u32, u32, bool)> = vec![
            ("击杀", left_team.map_or(0, |t| t.kills), right_team.map_or(0, |t| t.kills), false),
            ("经济", left_team.map_or(0, |t| t.gold), right_team.map_or(0, |t| t.gold), true),
            ("补刀", sum_of(&left_players, |p| p.cs), sum_of(&right_players, |p| p.cs), false),
            ("对英雄伤害", left_damage, right_damage, true),
            ("承受伤害", sum_of(&left_players, |p| p.damage_taken), sum_of(&right_players, |p| p.damage_taken), true),
            ("推塔", left_team.map_or(0, |t| t.towers), right_team.map_or(0, |t| t.towers), false),
            ("小龙", left_team.map_or(0, |t| t.dragons), right_team.map_or(0, |t| t.dragons), false),
            ("大龙", left_team.map_or(0, |t| t.barons), right_team.map_or(0, |t| t.barons), false),
            ("视野得分", sum_of(&left_players, |p| p.vision_score), sum_of(&right_players, |p| p.vision_score), false),
        ];
        let half = metrics.len().div_ceil(2);
        let mut left_column = div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(9.));
        for &(label, left_val, right_val, as_k) in &metrics[..half] {
            left_column = left_column.child(compare_row(label, left_val, right_val, as_k));
        }
        let mut right_column = div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(9.));
        for &(label, left_val, right_val, as_k) in &metrics[half..] {
            right_column = right_column.child(compare_row(label, left_val, right_val, as_k));
        }

        let card_frame = || {
            div()
                .flex()
                .flex_col()
                .gap(px(9.))
                .p(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(theme.border())
                .bg(with_alpha(theme.text, 0.018))
        };
        let card_title = |title: &'static str| {
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text())
                .child(title)
        };

        let team_card = card_frame()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(side_tag(side_label(left_id), left_hex, left_team.is_some_and(|t| t.win)))
                    .child(card_title("队伍数据对比"))
                    .child(side_tag(side_label(right_id), right_hex, right_team.is_some_and(|t| t.win))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(20.))
                    .child(left_column)
                    .child(right_column),
            );

        let stacked_composition = |title: &'static str, side_hex_c: u32, phys: u32, magic: u32, true_d: u32| -> Div {
            let total = phys.saturating_add(magic).saturating_add(true_d).max(1);
            let p_pct = phys as f32 * 100.0 / total as f32;
            let m_pct = magic as f32 * 100.0 / total as f32;
            let t_pct = true_d as f32 * 100.0 / total as f32;
            let bar = div()
                .w_full()
                .h(px(10.))
                .rounded(px(999.))
                .overflow_hidden()
                .flex()
                .flex_row()
                .bg(with_alpha(theme.text, 0.06))
                .children((phys > 0).then(|| div().h_full().w(relative(phys as f32 / total as f32)).bg(with_alpha(theme.warning, 0.92))))
                .children((magic > 0).then(|| div().h_full().w(relative(magic as f32 / total as f32)).bg(with_alpha(theme.secondary, 0.92))))
                .children((true_d > 0).then(|| div().h_full().w(relative(true_d as f32 / total as f32)).bg(with_alpha(theme.success, 0.92))));
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(5.))
                                .child(div().size(px(7.)).rounded(px(999.)).bg(with_alpha(side_hex_c, 1.0)))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(with_alpha(side_hex_c, 1.0))
                                        .child(title),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(11.5))
                                .text_color(theme.text_muted())
                                .child(format!("物理 {p_pct:.0}% · 魔法 {m_pct:.0}% · 真实 {t_pct:.0}%")),
                        ),
                )
                .child(bar)
        };

        let type_card = card_frame()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(card_title("双方伤害类型构成"))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .text_color(theme.text_subtle())
                            .child("对英雄伤害结构占比 · 物理 / 魔法 / 真实"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(18.))
                    .child(stacked_composition(
                        side_label(left_id),
                        left_hex,
                        sum_of(&left_players, |p| p.damage_physical),
                        sum_of(&left_players, |p| p.damage_magic),
                        sum_of(&left_players, |p| p.damage_true),
                    ))
                    .child(stacked_composition(
                        side_label(right_id),
                        right_hex,
                        sum_of(&right_players, |p| p.damage_physical),
                        sum_of(&right_players, |p| p.damage_magic),
                        sum_of(&right_players, |p| p.damage_true),
                    )),
            );

        let mut ranked: Vec<&MatchPlayer> = detail.players.iter().collect();
        ranked.sort_by(|a, b| b.damage.cmp(&a.damage));
        let max_damage = ranked
            .iter()
            .map(|p| p.damage.max(p.damage_physical.saturating_add(p.damage_magic).saturating_add(p.damage_true)))
            .max()
            .unwrap_or(0)
            .max(1);
        let legend_dot = |label: &'static str, hex: u32| -> Div {
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(4.))
                .child(div().size(px(7.)).rounded(px(999.)).bg(with_alpha(hex, 0.95)))
                .child(div().text_size(px(12.)).text_color(theme.text_muted()).child(label))
        };
        let mut damage_rows = div().flex().flex_col().gap(px(5.));
        for player in &ranked {
            let side_color = with_alpha(side_hex(&theme, player.team_id), 1.0);
            let icon = assets::existing_champion_icon(player.champion_id);
            let initial = player.champion_initial();
            let team_total = if player.team_id == left_id { left_damage } else { right_damage }.max(1);
            let share = player.damage as f32 * 100.0 / team_total as f32;
            let known = player.damage_physical.saturating_add(player.damage_magic).saturating_add(player.damage_true);
            let mut bar = div()
                .flex_1()
                .min_w(px(0.))
                .h(px(10.))
                .rounded(px(4.))
                .overflow_hidden()
                .flex()
                .flex_row()
                .bg(with_alpha(theme.text, if theme.dark { 0.08 } else { 0.055 }));
            if known > 0 {
                let segments = [
                    (player.damage_physical, theme.warning),
                    (player.damage_magic, theme.secondary),
                    (player.damage_true, theme.success),
                ];
                for (value, hex) in segments {
                    if value > 0 {
                        bar = bar.child(
                            div()
                                .h_full()
                                .w(relative((value as f32 / max_damage as f32).min(1.0)))
                                .bg(with_alpha(hex, if theme.dark { 0.95 } else { 0.88 })),
                        );
                    }
                }
            } else if player.damage > 0 {
                bar = bar.child(
                    div()
                        .h_full()
                        .w(relative((player.damage as f32 / max_damage as f32).min(1.0)))
                        .bg(with_alpha(theme.text_muted, 0.8)),
                );
            }
            damage_rows = damage_rows.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::square_icon(&theme, icon, &initial, 24., side_color))
                    .child(
                        div()
                            .w(px(96.))
                            .flex_none()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(px(12.))
                            .text_color(if player.is_me { theme.accent() } else { theme.text() })
                            .child(player.name.clone()),
                    )
                    .child(bar)
                    .child(
                        div()
                            .w(px(46.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(format_k(player.damage)),
                    )
                    .child(
                        div()
                            .w(px(54.))
                            .flex_none()
                            .flex()
                            .justify_end()
                            .text_size(px(12.))
                            .text_color(theme.text_subtle())
                            .child(format!("队内 {share:.0}%")),
                    ),
            );
        }
        if ranked.is_empty() {
            damage_rows = damage_rows.child(
                div()
                    .py(px(6.))
                    .text_size(px(12.))
                    .text_color(theme.text_muted())
                    .child("暂无玩家伤害数据"),
            );
        }
        let damage_card = card_frame()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(card_title("十人伤害对比"))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_subtle())
                                    .child("对英雄伤害 · 由高到低 · 附队内占比"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(legend_dot("物理", theme.warning))
                            .child(legend_dot("魔法", theme.secondary))
                            .child(legend_dot("真实", theme.success)),
                    ),
            )
            .child(damage_rows);

        div()
            .p(px(8.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(team_card)
            .child(type_card)
            .child(damage_card)
            .into_any_element()
    }

    /// GPUI canvas gold-difference curve (blue team gold minus red team gold).
    fn gold_diff_chart(&self, points: &[(u32, i32)]) -> Option<Div> {
        if points.len() < 2 {
            return None;
        }
        let theme = self.theme;
        let blue_hex = side_hex(&theme, 100);
        let red_hex = side_hex(&theme, 200);
        let max_abs = points.iter().map(|&(_, d)| d.abs()).max().unwrap_or(1000).max(1000);
        let max_lead_blue = points.iter().map(|&(_, d)| d).max().unwrap_or(0).max(0);
        let max_lead_red = points.iter().map(|&(_, d)| -d).max().unwrap_or(0).max(0);
        let final_diff = points.last().map_or(0, |&(_, d)| d);
        let max_min = points.last().map_or(1, |&(m, _)| m).max(1);
        let series: Vec<(f32, f32)> = points
            .iter()
            .map(|&(m, d)| (m as f32 / max_min as f32, (d as f32 / max_abs as f32).clamp(-1.0, 1.0)))
            .collect();
        let grid_color = with_alpha(theme.border_strong, if theme.dark { 0.45 } else { 0.55 });
        let zero_color = with_alpha(theme.text_muted, 0.45);
        let blue_line = with_alpha(blue_hex, 0.95);
        let red_line = with_alpha(red_hex, 0.95);
        let blue_fill = with_alpha(blue_hex, if theme.dark { 0.24 } else { 0.16 });
        let red_fill = with_alpha(red_hex, if theme.dark { 0.24 } else { 0.16 });

        let chart_canvas = canvas(
            |_, _, _| {},
            move |bounds, _, window, _cx| {
                let left = bounds.origin.x.as_f32() + 6.0;
                let right = bounds.origin.x.as_f32() + bounds.size.width.as_f32() - 6.0;
                let top = bounds.origin.y.as_f32() + 10.0;
                let bottom = bounds.origin.y.as_f32() + bounds.size.height.as_f32() - 10.0;
                let w = (right - left).max(1.0);
                let h = (bottom - top).max(1.0);
                let mid_y = top + h * 0.5;
                let half_h = h * 0.46;

                // Top / bottom subtle grid lines & zero baseline
                for &y in &[top + h * 0.04, bottom - h * 0.04] {
                    let mut g = PathBuilder::stroke(px(1.0));
                    g.move_to(point(px(left), px(y)));
                    g.line_to(point(px(right), px(y)));
                    if let Ok(path) = g.build() {
                        window.paint_path(path, grid_color);
                    }
                }
                let mut zero = PathBuilder::stroke(px(1.2));
                zero.move_to(point(px(left), px(mid_y)));
                zero.line_to(point(px(right), px(mid_y)));
                if let Ok(path) = zero.build() {
                    window.paint_path(path, zero_color);
                }

                // Draw per-segment area fills (split cleanly at y = mid_y when crossing zero)
                for win_pair in series.windows(2) {
                    let (t0, v0) = win_pair[0];
                    let (t1, v1) = win_pair[1];
                    let x0 = left + t0 * w;
                    let x1 = left + t1 * w;
                    let y0 = mid_y - v0 * half_h;
                    let y1 = mid_y - v1 * half_h;

                    let paint_seg = |xa: f32, ya: f32, xb: f32, yb: f32, is_blue: bool, window: &mut Window| {
                        let fill_c = if is_blue { blue_fill } else { red_fill };
                        let line_c = if is_blue { blue_line } else { red_line };
                        let mut area = PathBuilder::fill();
                        area.move_to(point(px(xa), px(mid_y)));
                        area.line_to(point(px(xa), px(ya)));
                        area.line_to(point(px(xb), px(yb)));
                        area.line_to(point(px(xb), px(mid_y)));
                        area.close();
                        if let Ok(path) = area.build() {
                            window.paint_path(path, fill_c);
                        }
                        let mut line = PathBuilder::stroke(px(2.0)).with_style(PathStyle::Stroke(StrokeOptions {
                            line_width: 2.0,
                            line_cap: LineCap::Round,
                            line_join: LineJoin::Round,
                            miter_limit: 4.0,
                        }));
                        line.move_to(point(px(xa), px(ya)));
                        line.line_to(point(px(xb), px(yb)));
                        if let Ok(path) = line.build() {
                            window.paint_path(path, line_c);
                        }
                    };

                    if (v0 >= 0.0 && v1 >= 0.0) || (v0 <= 0.0 && v1 <= 0.0) {
                        paint_seg(x0, y0, x1, y1, (v0 + v1) >= 0.0, window);
                    } else {
                        let frac = v0.abs() / (v0.abs() + v1.abs()).max(1e-5);
                        let xm = x0 + (x1 - x0) * frac;
                        paint_seg(x0, y0, xm, mid_y, v0 >= 0.0, window);
                        paint_seg(xm, mid_y, x1, y1, v1 >= 0.0, window);
                    }
                }
            },
        )
        .w_full()
        .h(px(110.));

        let final_label = if final_diff > 0 {
            format!("终局蓝方领先 +{}", format_k(final_diff.unsigned_abs()))
        } else if final_diff < 0 {
            format!("终局红方领先 +{}", format_k(final_diff.unsigned_abs()))
        } else {
            "终局经济持平".to_owned()
        };
        let final_color = if final_diff >= 0 { with_alpha(blue_hex, 1.0) } else { with_alpha(red_hex, 1.0) };

        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(theme.border())
                .bg(with_alpha(theme.text, 0.02))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text())
                                        .child("团队经济差曲线"),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(final_color)
                                        .child(final_label),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(with_alpha(blue_hex, 1.0))
                                        .child(format!("蓝方最大 +{}", format_k(max_lead_blue as u32))),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.))
                                        .text_color(with_alpha(red_hex, 1.0))
                                        .child(format!("红方最大 +{}", format_k(max_lead_red as u32))),
                                ),
                        ),
                )
                .child(chart_canvas)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .px(px(6.))
                        .text_size(px(10.5))
                        .text_color(theme.text_subtle())
                        .child("0′")
                        .child(format!("{}′", max_min / 2))
                        .child(format!("{max_min}′")),
                ),
        )
    }

    /// Timeline + Gold Diff chart + Event Filter Chips + derived jungler habits.
    fn timeline_section(
        &self,
        lane: Lane,
        detail: &MatchDetail,
        active_filter: TimelineFilter,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let placeholder = |text: &'static str| {
            div()
                .p(px(18.))
                .flex()
                .justify_center()
                .text_size(px(13.))
                .text_color(theme.text_muted())
                .child(text)
                .into_any_element()
        };
        let Some(timeline) = detail.timeline.as_ref() else {
            return placeholder("本局暂无时间线数据（客户端未提供分钟级时间线）");
        };
        let summary = air_lcu::timeline::summarize(detail, timeline);
        if summary.entries.is_empty() && summary.junglers.is_empty() && summary.gold_diff.is_empty() {
            return placeholder("本局时间线没有可展示的关键事件");
        }
        let mut section = div().flex().flex_col().gap(px(8.)).p(px(10.));

        // Gold Difference Curve
        if let Some(chart) = self.gold_diff_chart(&summary.gold_diff) {
            section = section.child(chart);
        }

        // Jungler summary (Summoner's Rift)
        if !summary.junglers.is_empty() {
            let mut jungle_box = div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .p(px(8.))
                .rounded(px(10.))
                .bg(with_alpha(theme.text, 0.025))
                .border_1()
                .border_color(theme.border())
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_muted())
                                .child("打野节奏 · 野区习惯"),
                        )
                        .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).child("前 10 分钟位置分布与野怪数，仅供参考")),
                );
            let mut index = 0usize;
            while index < summary.junglers.len() {
                let mut row = div().flex().flex_row().items_start().gap(px(8.));
                for profile in summary.junglers.iter().skip(index).take(2) {
                    row = row.child(self.jungle_profile_card(profile));
                }
                jungle_box = jungle_box.child(row);
                index += 2;
            }
            section = section.child(jungle_box);
        }

        // Event filter bar + chronological event list
        let counts = [
            (TimelineFilter::All, summary.entries.len()),
            (TimelineFilter::Kills, summary.kills),
            (TimelineFilter::Objectives, summary.objectives),
            (TimelineFilter::Buildings, summary.buildings),
        ];
        let mut filter_bar = div().flex().flex_row().items_center().justify_between().gap(px(8.)).px(px(2.));
        let mut chips = div().flex().flex_row().items_center().gap(px(5.)).flex_wrap();
        for (idx, (filter, count)) in counts.into_iter().enumerate() {
            let selected = filter == active_filter;
            chips = chips.child(
                ui::mini_chip(
                    &theme,
                    ("tl-filter", detail.game_id.unsigned_abs() as usize * 8 + idx),
                    format!("{} {count}", filter.label()),
                    selected,
                )
                .h(px(24.))
                .text_size(px(11.5))
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.list_mut(lane).timeline_filter = filter;
                        cx.notify();
                    },
                )),
            );
        }
        filter_bar = filter_bar
            .child(chips)
            .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("来自客户端分钟级时间线"));
        section = section.child(filter_bar);

        let filtered: Vec<&air_lcu::timeline::TimelineEntry> = summary
            .entries
            .iter()
            .filter(|entry| active_filter.matches(&entry.kind))
            .collect();
        if filtered.is_empty() {
            section = section.child(
                div()
                    .py(px(12.))
                    .flex()
                    .justify_center()
                    .text_size(px(12.))
                    .text_color(theme.text_subtle())
                    .child("该分类下暂无事件"),
            );
        } else {
            let total = filtered.len();
            let shown: Vec<&air_lcu::timeline::TimelineEntry> = filtered.into_iter().take(120).collect();
            let split = shown.len().div_ceil(2);
            let mut list = div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(12.))
                .child(self.timeline_entries_column(&shown[..split]));
            if split < shown.len() {
                list = list.child(self.timeline_entries_column(&shown[split..]));
            }
            section = section.child(list);
            if total > 120 {
                section = section.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_subtle())
                        .child(format!("仅显示前 120 条关键事件，共 {total} 条")),
                );
            }
        }
        section.into_any_element()
    }

    fn jungle_profile_card(&self, profile: &air_lcu::timeline::JungleProfile) -> Div {
        let theme = self.theme;
        let hex = side_hex(&theme, profile.team_id);
        let side_color = with_alpha(hex, 1.0);
        let icon = assets::existing_champion_icon(profile.champion_id);
        let initial: String = profile
            .champion
            .chars()
            .next()
            .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
        let mut card = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(4.))
            .p(px(7.))
            .rounded(px(8.))
            .bg(with_alpha(theme.text, 0.02))
            .border_1()
            .border_color(theme.border())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.))
                    .child(ui::square_icon(&theme, icon, &initial, 26., with_alpha(hex, 1.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text())
                                            .whitespace_nowrap()
                                            .child(profile.champion.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(side_color)
                                            .child(if profile.team_id == 100 { "蓝方" } else { "红方" }),
                                    )
                                    .child(
                                        div()
                                            .min_w(px(0.))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(12.))
                                            .text_color(theme.text_subtle())
                                            .child(profile.name.clone()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_muted())
                                    .child(format!(
                                        "10′ 野怪 {} · 参团率 {}%",
                                        profile.jungle_at_10, profile.kill_participation_pct
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_subtle())
                    .child(format!(
                        "前 10 分钟：我方野区 {}% · 反野 {}% · 河道 {}% · 线上 {}%",
                        profile.own_jungle_pct, profile.enemy_jungle_pct, profile.river_pct, profile.lane_pct
                    )),
            );
        if !profile.zone_strip.is_empty() {
            let chips: Vec<AnyElement> = profile
                .zone_strip
                .iter()
                .map(|(minute, code)| {
                    let color = match code.as_str() {
                        "野" | "河" => theme.accent(),
                        "反" => theme.warning(),
                        _ => theme.text_muted(),
                    };
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(1.))
                        .h(px(16.))
                        .px(px(4.))
                        .rounded(px(4.))
                        .bg(with_alpha(theme.text, 0.05))
                        .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child(format!("{minute}′")))
                        .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(color).child(code.clone()))
                        .into_any_element()
                })
                .collect();
            card = card.child(div().flex().flex_row().items_center().gap(px(3.)).flex_wrap().children(chips));
        }
        card
    }

    fn timeline_entries_column(&self, entries: &[&air_lcu::timeline::TimelineEntry]) -> Div {
        let theme = self.theme;
        let mut col = div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(3.));
        for entry in entries {
            let color_hex = entry.team_id.map_or(theme.text_subtle, |team| side_hex(&theme, team));
            col = col.child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(6.))
                    .px(px(2.))
                    .py(px(1.))
                    .child(
                        div()
                            .w(px(34.))
                            .flex_none()
                            .whitespace_nowrap()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_subtle())
                            .child(entry.time_text.clone()),
                    )
                    .child(div().mt(px(5.)).flex_none().size(px(6.)).rounded(px(999.)).bg(with_alpha(color_hex, 1.0)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(div().text_size(px(12.)).text_color(theme.text()).child(entry.title.clone()))
                            .children((!entry.detail.trim().is_empty()).then(|| {
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_subtle())
                                    .child(entry.detail.clone())
                            })),
                    ),
            );
        }
        col
    }

    /// Reworked match detail: two team blocks with a dense ten-player table.
    fn scoreboard(&self, detail: &MatchDetail, server: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let cross_region = matches!(air_lcu::sgp::server_by_id(server), Some(_)) && !self.is_current_server(server);
        let teams = detail.ordered_teams();
        let kills_text = match (teams.first(), teams.get(1)) {
            (Some(a), Some(b)) => format!("总击杀 {} : {}", a.kills, b.kills),
            _ => "总击杀 —".to_owned(),
        };
        let average_rank = PlayerRank::average(detail.players.iter().filter_map(|p| p.rank.as_ref()));
        let avg_rank_tip = if cross_region {
            "跨区玩家暂不查询段位".to_owned()
        } else {
            let label = average_rank
                .as_ref()
                .map_or_else(|| "未定级".to_owned(), compact_rank_label);
            format!("本场十名玩家平均段位（场均）：{label}")
        };
        let avg_rank_chip = if cross_region {
            self.cross_region_chip(19., 11.)
        } else {
            match &average_rank {
                Some(rank) => self.rank_chip(rank, 19., 11.),
                None => self.rank_chip(&PlayerRank::default(), 19., 11.),
            }
        }
        .id(("scoreboard-avg-rank", detail.game_id.unsigned_abs() as usize))
        .tooltip_show_delay(Duration::from_millis(120))
        .tooltip(move |_window, cx| {
            cx.new(|_| HintTooltip { theme, text: avg_rank_tip.clone() }).into()
        });
        let (mvp_pid, ace_pid) = compute_mvp_ace(detail);
        let mut col = div().p(px(8.)).flex().flex_col().gap(px(6.)).child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .px(px(4.))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(theme.text_subtle())
                        .child(format!("{} · 时长 {}", detail.queue, duration_text(detail.duration_secs)))
                        .child("·")
                        .child(kills_text)
                        .child("·")
                        .child(relative_time(detail.created_ms, self.now_ms))
                        .child("·")
                        .child("场均段位")
                        .child(avg_rank_chip),
                )
                .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).child("点击其他玩家可查看其战绩")),
        );
        for team in detail.ordered_teams() {
            col = col.child(self.team_block(detail, team, mvp_pid, ace_pid, server, cx));
        }
        col.into_any_element()
    }

    fn team_block(
        &self,
        detail: &MatchDetail,
        team: &MatchTeam,
        mvp_pid: Option<u32>,
        ace_pid: Option<u32>,
        server: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        let hex = side_hex(&theme, team.team_id);
        let side_color = with_alpha(hex, 1.0);
        let side_label = if team.team_id == 100 {
            "蓝方"
        } else if team.team_id == 200 {
            "红方"
        } else {
            "队伍"
        };
        let result_color = if team.win { theme.win_color() } else { theme.loss_color() };
        let players = detail.players_of(team.team_id);
        let team_max_damage = players.iter().map(|p| p.damage).max().unwrap_or(0).max(1);
        let team_max_taken = players.iter().map(|p| p.damage_taken).max().unwrap_or(0).max(1);
        let team_kills = players.iter().map(|p| p.kills).sum::<u32>().max(team.kills);
        let column_header = |w: f32, label: &'static str| {
            div()
                .w(px(w))
                .flex_none()
                .whitespace_nowrap()
                .text_size(px(11.))
                .text_color(theme.text_subtle())
                .child(label)
        };

        let mut block = div()
            .rounded(px(10.))
            .border_1()
            .border_color(theme.border())
            .overflow_hidden()
            .flex()
            .flex_col();
        block = block.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.))
                .px(px(10.))
                .py(px(6.))
                .bg(with_alpha(hex, if theme.dark { 0.14 } else { 0.07 }))
                .child(div().size(px(8.)).rounded(px(999.)).bg(side_color))
                .child(
                    div()
                        .text_size(px(14.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(side_color)
                        .child(side_label),
                )
                .child(
                    div()
                        .h(px(18.))
                        .px(px(7.))
                        .rounded(px(999.))
                        .bg(theme.result_tint(team.win))
                        .flex()
                        .items_center()
                        .text_size(px(11.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(result_color)
                        .child(if team.win { "胜利" } else { "失败" }),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted())
                        .child(format!(
                            "{} 击杀 · {} 经济 · {} 伤害",
                            team.kills,
                            format_k(team.gold),
                            format_k(team.damage)
                        )),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_subtle())
                        .child(format!(
                            "大龙 {} · 小龙 {} · 推塔 {} · 水晶 {}{}",
                            team.barons,
                            team.dragons,
                            team.towers,
                            team.inhibitors,
                            if team.first_blood { " · 首杀" } else { "" }
                        )),
                ),
        );
        block = block.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .pt(px(5.))
                .pb(px(2.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(11.))
                        .text_color(theme.text_subtle())
                        .child("玩家 / 英雄"),
                )
                .child(column_header(54., "技能"))
                .child(column_header(214., "装备"))
                .child(column_header(94., "KDA / 参团"))
                .child(column_header(64., "补刀 / 经济"))
                .child(column_header(152., "伤害 / 承伤")),
        );
        for p in &players {
            let honor = if mvp_pid == Some(p.participant_id) {
                Some(("MVP", true))
            } else if ace_pid == Some(p.participant_id) {
                Some(("ACE", false))
            } else {
                None
            };
            block = block.child(self.scoreboard_row(
                detail,
                p,
                team.team_id,
                team_kills,
                team_max_damage,
                team_max_taken,
                honor,
                server,
                cx,
            ));
        }
        block
    }

    #[allow(clippy::too_many_arguments)]
    fn scoreboard_row(
        &self,
        detail: &MatchDetail,
        p: &MatchPlayer,
        team_id: u32,
        team_kills: u32,
        team_max_damage: u32,
        team_max_taken: u32,
        honor: Option<(&'static str, bool)>,
        server: &str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = self.theme;
        let tip_base = p.participant_id as usize + if team_id == 200 { 100 } else { 0 };
        let hex = side_hex(&theme, team_id);
        let clickable = !p.is_me && !p.puuid.trim().is_empty();
        let mut row = div()
            .id(("sb-player", p.participant_id as usize + if team_id == 200 { 100 } else { 0 }))
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(10.))
            .py(px(2.))
            .rounded(px(8.));
        if p.is_me {
            row = row.bg(theme.accent_soft());
        }
        if clickable {
            let puuid = p.puuid.clone();
            let display = p.name.clone();
            let server = server.to_owned();
            row = row
                .cursor_pointer()
                .hover(move |s| s.bg(theme.wash()))
                .on_click(cx.listener(
                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.open_query_puuid_on(&puuid, &display, None, &server, cx);
                    },
                ));
        }
        let icon = assets::existing_champion_icon(p.champion_id);
        let initial = p.champion_initial();
        let damage_bar = bar_fraction(p.damage, team_max_damage);
        let taken_bar = bar_fraction(p.damage_taken, team_max_taken);
        let badge = |label: &'static str, fg: gpui::Rgba, bg: gpui::Rgba| {
            div()
                .flex_none()
                .h(px(15.))
                .px(px(5.))
                .rounded(px(4.))
                .bg(bg)
                .text_color(fg)
                .flex()
                .items_center()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        };

        // Augment chips sit on their own line under the name, aligned with the
        // player name but free to use the empty space to the right before wrapping.
        let augment_strip = (!p.augments.is_empty()).then(|| {
            let mut strip = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(5.))
                .flex_wrap()
                .pl(px(42.));
            for (index, &id) in p.augments.iter().enumerate() {
                let info = detail.augment_catalog.get(&id);
                let full_label = info
                    .map(|info| info.name.clone())
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| format!("海克斯 {id}"));
                let label = augment_chip_label(&full_label);
                let rarity = info.map_or("", |info| info.rarity.as_str());
                let tint = augment_color_hex(rarity);
                let icon = assets::existing_augment_icon(id);
                let initial: String = full_label.chars().next().map_or_else(|| "海".to_owned(), |c| c.to_uppercase().collect());
                let chip = div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .h(px(22.))
                    .pl(px(3.))
                    .pr(px(8.))
                    .rounded(px(999.))
                    .border_1()
                    .border_color(with_alpha(tint, 0.45))
                    .bg(with_alpha(tint, if theme.dark { 0.16 } else { 0.10 }))
                    .child(ui::square_icon(&theme, icon, &initial, 16., with_alpha(tint, 0.6)))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .whitespace_nowrap()
                            .child(label),
                    );
                let tip_info = info.cloned();
                strip = strip.child(
                    div()
                        .id(("augment-tip", tip_base * 16 + 10 + index))
                        .flex_none()
                        .tooltip_show_delay(Duration::from_millis(120))
                        .tooltip(move |_window, cx| {
                            let tip_info = tip_info.clone();
                            cx.new(|_| InfoTooltip::augment(theme, id, tip_info.as_ref())).into()
                        })
                        .child(chip),
                );
            }
            strip
        });

        let avatar = div()
            .relative()
            .flex_none()
            .child(ui::square_icon(&theme, icon, &initial, 36., with_alpha(theme.border_strong, 1.0)))
            .child(
                div()
                    .absolute()
                    .bottom(px(-2.))
                    .right(px(-3.))
                    .h(px(14.))
                    .px(px(3.))
                    .rounded(px(4.))
                    .bg(with_alpha(0x000000, 0.72))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(white())
                    .child(p.level.to_string()),
            );
        let name_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .child(
                div().min_w(px(0.)).overflow_hidden().child(
                    div()
                        .whitespace_nowrap()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if p.is_me { theme.accent() } else { theme.text() })
                        .child(p.name.clone()),
                ),
            )
            .children(p.is_me.then(|| badge("本场", theme.accent(), theme.accent_soft())))
            .children(honor.map(|(label, is_mvp)| {
                let (fg, bg) = if is_mvp {
                    (theme.warning(), with_alpha(theme.warning, if theme.dark { 0.24 } else { 0.16 }))
                } else {
                    (theme.tertiary(), with_alpha(theme.tertiary, if theme.dark { 0.24 } else { 0.15 }))
                };
                badge(label, fg, bg)
            }))
            .children(
                p.multi_kill_label()
                    .map(|label| badge(label, theme.danger(), with_alpha(theme.danger, 0.14))),
            );
        let position_badge = p
            .position_label()
            .map(|label| badge(label, theme.text_muted(), with_alpha(theme.text, 0.07)));
        let rank_sub = p.rank.as_ref().filter(|r| r.is_ranked()).map(|rank| self.rank_chip(rank, 15., 10.));
        let main_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .child(avatar)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(name_row)
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(5.))
                            .children(position_badge)
                            .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child(p.champion.clone()))
                            .children(rank_sub),
                    ),
            )
            .child(
                div()
                    .w(px(54.))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(3.))
                    .child(spell_tile_with_tip(
                        &theme,
                        p.spell1,
                        24.,
                        tip_base * 16 + 1,
                        detail.spell_catalog.get(&p.spell1),
                    ))
                    .child(spell_tile_with_tip(
                        &theme,
                        p.spell2,
                        24.,
                        tip_base * 16 + 2,
                        detail.spell_catalog.get(&p.spell2),
                    )),
            )
            .child(
                div()
                    .w(px(214.))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.))
                            .children(p.items[..6].iter().enumerate().map(|(slot, item)| {
                                item_tile_with_tip(&theme, *item, 27., tip_base * 16 + 3 + slot, detail.item_catalog.get(item))
                            })),
                    )
                    .child(item_tile_with_tip(
                        &theme,
                        p.items[6],
                        25.,
                        tip_base * 16 + 9,
                        detail.item_catalog.get(&p.items[6]),
                    )),
            )
            .child(
                div()
                    .w(px(94.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text())
                                    .child(p.kills.to_string()),
                            )
                            .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("/"))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.loss_color())
                                    .child(p.deaths.to_string()),
                            )
                            .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("/"))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme.text())
                                    .child(p.assists.to_string()),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(theme.text_subtle())
                            .whitespace_nowrap()
                            .child(format!("{} · 参团 {:.0}%", p.kda_text(), p.kill_participation(team_kills))),
                    ),
            )
            .child(
                div()
                    .w(px(64.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text())
                            .child(p.cs.to_string()),
                    )
                    .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child(format_k(p.gold))),
            )
            .child(
                div()
                    .w(px(152.))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.))
                                    .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("伤"))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text())
                                            .whitespace_nowrap()
                                            .child(format_thousands(p.damage)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.))
                                    .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("承"))
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .text_color(theme.text_muted())
                                            .whitespace_nowrap()
                                            .child(format_thousands(p.damage_taken)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded(px(999.))
                            .bg(with_alpha(theme.text, 0.08))
                            .child(
                                div()
                                    .h(px(4.))
                                    .rounded(px(999.))
                                    .w(relative(damage_bar))
                                    .bg(with_alpha(hex, 1.0)),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(4.))
                            .rounded(px(999.))
                            .bg(with_alpha(theme.text, 0.08))
                            .child(
                                div()
                                    .h(px(4.))
                                    .rounded(px(999.))
                                    .w(relative(taken_bar))
                                    .bg(with_alpha(theme.warning, 0.85)),
                            ),
                    ),
            );
        row = row.child(main_row);
        if let Some(strip) = augment_strip {
            // The chip line spans the full row width, so it uses the empty space
            // to the right instead of wrapping inside the player column.
            row = row.child(strip);
        }
        row
    }


    // ───────────────────────── query page ─────────────────────────

    /// Search any player (Riot ID, fuzzy name or PUUID) and reuse the shared
    /// player page for the result.
    fn page_query(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let focused = self.query_focus.is_focused(window);
        let typed = self.input_text();
        let has_text = !typed.is_empty();
        let input = self.query_input.clone();
        let composing = self.query_composing.clone();
        let focus = self.query_focus.clone();
        let entity = self.entity.clone();
        let cursor = self.query_cursor.min(input.chars().count());
        let split_byte = Self::char_byte_index(&input, cursor);
        let before_cursor = input[..split_byte].to_owned();
        let after_cursor = input[split_byte..].to_owned();
        let selected_all = self.query_selected_all && !input.is_empty();

        let text_children = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden()
            .children((!has_text).then(|| {
                div()
                    .whitespace_nowrap()
                    .text_size(px(13.5))
                    .text_color(theme.text_subtle())
                    .child("输入 名称#标签、名称或 PUUID，例如 星籁 或 星籁歌姬#AIR")
            }))
            .children((has_text && selected_all).then(|| {
                div()
                    .px(px(3.))
                    .rounded(px(4.))
                    .bg(theme.accent_soft())
                    .whitespace_nowrap()
                    .text_size(px(14.5))
                    .text_color(theme.accent())
                    .child(input.clone())
            }))
            .children((has_text && !selected_all && !before_cursor.is_empty()).then(|| {
                div()
                    .whitespace_nowrap()
                    .text_size(px(14.5))
                    .text_color(theme.text())
                    .child(before_cursor)
            }))
            .children((!composing.is_empty()).then(|| {
                div()
                    .whitespace_nowrap()
                    .text_size(px(14.5))
                    .text_color(theme.accent())
                    .child(composing.clone())
            }))
            .children((focused && !selected_all).then(|| {
                div()
                    .flex_none()
                    .w(px(2.))
                    .h(px(17.))
                    .rounded(px(1.))
                    .bg(theme.accent())
            }))
            .children((has_text && !selected_all && !after_cursor.is_empty()).then(|| {
                div()
                    .whitespace_nowrap()
                    .text_size(px(14.5))
                    .text_color(theme.text())
                    .child(after_cursor)
            }));

        let input_box = div()
            .id("query-input")
            .relative()
            .flex_1()
            .min_w(px(0.))
            .h(px(42.))
            .rounded(px(11.))
            .border_1()
            .border_color(if focused { theme.accent() } else { theme.border_strong() })
            .bg(theme.card_raised())
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .px(px(12.))
            .cursor_text()
            .track_focus(&self.query_focus)
            .on_click(cx.listener(
                |this: &mut Self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                    this.query_selected_all = false;
                    this.query_cursor = this.query_input.chars().count();
                    window.focus(&this.query_focus, cx);
                    cx.notify();
                },
            ))
            .on_key_down(cx.listener(
                |this: &mut Self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.handle_query_key(ev, cx);
                },
            ))
            .child(icons::icon(Icon::Search, 15., if focused { theme.accent() } else { theme.text_subtle() }))
            .child(text_children)
            .children(has_text.then(|| {
                div()
                    .id("query-clear")
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(20.))
                    .rounded(px(999.))
                    .bg(with_alpha(theme.text, 0.08))
                    .cursor_pointer()
                    .hover(move |s| s.bg(with_alpha(theme.text, 0.16)))
                    .child(icons::icon(Icon::Close, 10., theme.text_muted()))
                    .on_click(cx.listener(
                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.query_composing.clear();
                            this.query_input.clear();
                            this.query_cursor = 0;
                            this.query_selected_all = false;
                            this.note_input_changed();
                            cx.notify();
                        },
                    ))
            }))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        window.handle_input(&focus, ElementInputHandler::new(bounds, entity.clone()), cx);
                    },
                )
                .absolute()
                .top(px(0.))
                .left(px(0.))
                .size_full(),
            );

        let searching = matches!(self.search_state, SearchState::Searching);
        let submit = ui::button(&theme, "query-submit", if searching { "查询中…" } else { "查询" }, true)
            .h(px(42.))
            .px(px(22.))
            .rounded(px(11.))
            .on_click(cx.listener(
                |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.submit_search(cx);
                },
            ));

        let current_label = match self.current_server_id().and_then(|id| air_lcu::sgp::server_by_id(id)) {
            Some(server) => format!("当前大区 · {}", server.name),
            None => "当前大区".to_owned(),
        };
        let mut region_options: Vec<(String, String)> = vec![
            ("CURRENT".to_owned(), current_label),
            ("ALL".to_owned(), "全部大区".to_owned()),
        ];
        for server in air_lcu::sgp::SGP_SERVERS {
            region_options.push((server.id.to_owned(), server.name.to_owned()));
        }
        let mut region_chips = div().flex().flex_row().items_center().gap(px(6.)).flex_wrap();
        for (value, label) in region_options {
            let active = self.query_server == value;
            let click_value = value.clone();
            region_chips = region_chips.child(
                ui::chip(&theme, ("query-region", hash_id(&value)), label, active)
                    .h(px(26.))
                    .px(px(10.))
                    .text_size(px(12.))
                    .on_click(cx.listener(
                        move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.query_server = click_value.clone();
                            cx.notify();
                        },
                    )),
            );
        }
        let region_row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.))
            .flex_wrap()
            .child(div().flex_none().text_size(px(12.)).text_color(theme.text_subtle()).child("查询大区"))
            .child(region_chips);

        let hint_row = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.text_subtle())
                    .child("支持跨区、峡谷之巅与隐藏战绩查询；选择大区或全部大区后输入 Riot ID（名称#标签）、名称或 PUUID，按 Enter 立即查询。"),
            );

        let mut page = div().flex().flex_col().gap(px(14.));
        page = page.child(
            ui::card(&theme)
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text())
                                .child("查找玩家"),
                        )
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(theme.text_subtle())
                                .child("查询任意玩家的资料、段位与最近对局（支持跨区、峡谷之巅与隐藏战绩），点击任意玩家支持多标签对比浏览"),
                        ),
                )
                .child(div().flex().flex_row().items_center().gap(px(8.)).child(input_box).child(submit))
                .child(region_row)
                .child(hint_row),
        );

        let feedback: Option<AnyElement> = match &self.search_state {
            SearchState::Idle | SearchState::Done(_) => None,
            SearchState::Searching => Some(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_muted())
                    .child("正在查找玩家…")
                    .into_any_element(),
            ),
            SearchState::Empty => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("没有找到匹配的玩家"),
                    )
                    .child(
                        div()
                            .text_size(px(14.))
                            .text_color(theme.text_muted())
                            .child("请确认名称与标签（例如 名称#标签）；模糊查找建议至少输入 3 个字符，或粘贴完整的 PUUID 再试。"),
                    )
                    .into_any_element(),
            ),
            SearchState::Failed(error) => Some(
                div()
                    .text_size(px(12.))
                    .text_color(theme.danger())
                    .child(error.clone())
                    .into_any_element(),
            ),
        };
        if let Some(feedback) = feedback {
            page = page.child(div().px(px(4.)).child(feedback));
        }

        // Tab bar: every queried player stays open with its own cached profile
        // and list state; clicking a tab switches instantly, ✕ closes it.
        if !self.query_tabs.is_empty() {
            let tabs: Vec<AnyElement> = self
                .query_tabs
                .iter()
                .map(|tab| {
                    let puuid = tab.puuid.clone();
                    let close_puuid = tab.puuid.clone();
                    let copy_key = hash_id(&tab.puuid);
                    let active = !self.query_show_results && self.active_query.as_deref() == Some(tab.puuid.as_str());
                    let raw_label = if tab.display.trim().is_empty() {
                        "未知玩家".to_owned()
                    } else {
                        tab.display.trim().to_owned()
                    };
                    let copy_label = copy_id_from_display(&raw_label);
                    let label: String = if raw_label.chars().count() > 18 {
                        let mut short: String = raw_label.chars().take(17).collect();
                        short.push('…');
                        short
                    } else {
                        raw_label
                    };
                    let theme_copy = theme;
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(2.))
                        .h(px(30.))
                        .pl(px(10.))
                        .pr(px(4.))
                        .rounded(px(9.))
                        .border_1()
                        .border_color(if active { theme.accent_line() } else { theme.border() })
                        .bg(if active { theme.accent_soft() } else { theme.card() })
                        .child(
                            div()
                                .id(("query-tab", hash_id(&puuid)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .h_full()
                                .cursor_pointer()
                                .on_click(cx.listener(
                                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.select_query_tab(&puuid, cx);
                                    },
                                ))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .font_weight(if active { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                        .text_color(if active { theme.accent() } else { theme.text_muted() })
                                        .whitespace_nowrap()
                                        .child(label),
                                ),
                        )
                        .child(self.copy_id_button(copy_label, ("query-tab-copy", copy_key), cx))
                        .child(
                            div()
                                .id(("query-tab-close", hash_id(&close_puuid)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(18.))
                                .rounded(px(6.))
                                .text_size(px(12.))
                                .text_color(theme.text_subtle())
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme_copy.wash()).text_color(theme_copy.text()))
                                .on_click(cx.listener(
                                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.close_query_tab(&close_puuid, cx);
                                    },
                                ))
                                .child("✕"),
                        )
                        .into_any_element()
                })
                .collect();
            page = page.child(
                div()
                    .px(px(2.))
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(tabs),
            );
        }

        let viewing_tab = !self.query_show_results && self.active_query_index().is_some();

        if viewing_tab {
            if let SearchState::Done(list) = &self.search_state {
                if list.len() > 1 {
                    page = page.child(
                        div().px(px(2.)).child(
                            ui::button(&theme, "query-back-results", format!("← 返回查询结果（{} 位）", list.len()), false)
                                .on_click(cx.listener(
                                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.query_show_results = true;
                                        cx.notify();
                                    },
                                )),
                        ),
                    );
                }
            }
        }

        if let SearchState::Done(list) = &self.search_state {
            if list.len() > 1 && self.query_show_results {
                let rows: Vec<AnyElement> = list
                    .iter()
                    .map(|candidate| self.search_result_row(candidate, cx))
                    .collect();
                page = page.child(
                    ui::card(&theme)
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .px(px(4.))
                                .pb(px(6.))
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text())
                                        .child("查询结果"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .text_color(theme.text_subtle())
                                        .child(format!("共 {} 位玩家 · 点击查看资料与战绩", list.len())),
                                ),
                        )
                        .children(rows),
                );
            }
        }

        if self.query_show_results && !self.settings.bookmarked_players.is_empty() {
            let chips: Vec<AnyElement> = self
                .settings
                .bookmarked_players
                .iter()
                .map(|entry| {
                    let puuid = entry.puuid.clone();
                    let remove_puuid = entry.puuid.clone();
                    let label = if entry.label.trim().is_empty() { "未知玩家".to_owned() } else { entry.label.clone() };
                    let click_label = label.clone();
                    let icon_id = entry.icon_id;
                    let server = entry.server.clone();
                    let avatar = assets::existing_profile_icon(icon_id);
                    let initial: String = label.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.))
                        .h(px(30.))
                        .pl(px(4.))
                        .pr(px(5.))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(with_alpha(theme.warning, 0.4))
                        .bg(with_alpha(theme.warning, if theme.dark { 0.14 } else { 0.08 }))
                        .child(
                            div()
                                .id(("bookmark-open", hash_id(&puuid)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .cursor_pointer()
                                .on_click(cx.listener(
                                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.open_query_puuid_on(&puuid, &click_label, Some(icon_id), &server, cx);
                                    },
                                ))
                                .child(ui::square_icon(&theme, avatar, &initial, 22., with_alpha(theme.warning, 0.55)))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme.text())
                                        .whitespace_nowrap()
                                        .child(label),
                                ),
                        )
                        .child(
                            div()
                                .id(("bookmark-remove", hash_id(&remove_puuid)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(18.))
                                .rounded(px(999.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.wash()))
                                .on_click(cx.listener(
                                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.settings.bookmarked_players.retain(|p| p.puuid != remove_puuid);
                                        crate::settings::save(&this.settings);
                                        cx.notify();
                                    },
                                ))
                                .child(icons::icon(Icon::Close, 9., theme.text_subtle())),
                        )
                        .into_any_element()
                })
                .collect();
            page = page.child(
                ui::card(&theme)
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .px(px(4.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(icons::icon(Icon::StarFilled, 13., theme.warning()))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text())
                                            .child("收藏玩家"),
                                    ),
                            )
                            .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).child("在玩家主页点星标可收藏")),
                    )
                    .child(div().px(px(4.)).flex().flex_row().flex_wrap().gap(px(6.)).children(chips)),
            );
        }

        if self.query_show_results && !self.settings.recent_players.is_empty() {
            let chips: Vec<AnyElement> = self
                .settings
                .recent_players
                .iter()
                .map(|entry| {
                    let puuid = entry.puuid.clone();
                    let remove_puuid = entry.puuid.clone();
                    let label = if entry.label.trim().is_empty() { "未知玩家".to_owned() } else { entry.label.clone() };
                    let click_label = label.clone();
                    let icon_id = entry.icon_id;
                    let server = entry.server.clone();
                    let avatar = assets::existing_profile_icon(icon_id);
                    let initial: String = label.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(5.))
                        .h(px(30.))
                        .pl(px(4.))
                        .pr(px(5.))
                        .rounded(px(999.))
                        .border_1()
                        .border_color(theme.border())
                        .bg(theme.card_raised())
                        .child(
                            div()
                                .id(("recent-player", hash_id(&puuid)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.))
                                .cursor_pointer()
                                .on_click(cx.listener(
                                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.open_query_puuid_on(&puuid, &click_label, Some(icon_id), &server, cx);
                                    },
                                ))
                                .child(ui::square_icon(&theme, avatar, &initial, 22., with_alpha(theme.border, 1.0)))
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(theme.text_muted())
                                        .whitespace_nowrap()
                                        .child(label),
                                ),
                        )
                        .child(
                            div()
                                .id(("recent-remove", hash_id(&remove_puuid)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .size(px(18.))
                                .rounded(px(999.))
                                .cursor_pointer()
                                .hover(move |s| s.bg(theme.wash()))
                                .on_click(cx.listener(
                                    move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.settings.remove_recent_player(&remove_puuid);
                                        crate::settings::save(&this.settings);
                                        cx.notify();
                                    },
                                ))
                                .child(icons::icon(Icon::Close, 9., theme.text_subtle())),
                        )
                        .into_any_element()
                })
                .collect();
            page = page.child(
                ui::card(&theme)
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .px(px(4.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("最近查询"),
                            )
                            .child(
                                div()
                                    .id("recent-clear-all")
                                    .text_size(px(11.5))
                                    .text_color(theme.text_subtle())
                                    .cursor_pointer()
                                    .hover(move |s| s.text_color(theme.danger()))
                                    .on_click(cx.listener(
                                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                            this.settings.clear_recent_players();
                                            crate::settings::save(&this.settings);
                                            cx.notify();
                                        },
                                    ))
                                    .child("清空记录"),
                            ),
                    )
                    .child(div().px(px(4.)).flex().flex_row().flex_wrap().gap(px(6.)).children(chips)),
            );
        }

        if !viewing_tab {
            if self.settings.recent_players.is_empty()
                && self.settings.bookmarked_players.is_empty()
                && matches!(self.search_state, SearchState::Idle)
            {
                page = page.child(self.query_help_card());
            }
        } else if let Some(index) = self.active_query_index() {
            let puuid = self.query_tabs[index].puuid.clone();
            let display = self.query_tabs[index].display.clone();
            let icon_id = self.query_tabs[index].icon_id;
            let tab_server = self.query_tabs[index].server.clone();
            match &self.query_tabs[index].state {
                QueryTabState::Loading => {
                    let mut skel = ui::card(&theme).p(px(16.)).flex().flex_col().gap(px(12.));
                    skel = skel.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.))
                            .child(icons::skeleton(&theme, Some(60.), 60., 12.))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .text_size(px(15.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text())
                                            .child(format!("正在读取 {display} 的战绩…")),
                                    )
                                    .child(icons::skeleton(&theme, Some(180.), 12., 5.)),
                            )
                            .child(icons::skeleton(&theme, Some(190.), 60., 10.))
                            .child(icons::skeleton(&theme, Some(190.), 60., 10.)),
                    );
                    for _ in 0..4 {
                        skel = skel.child(icons::skeleton(&theme, None, 54., 10.));
                    }
                    page = page.child(skel);
                }
                QueryTabState::Failed(error) => {
                    let error = error.clone();
                    page = page.child(
                        ui::card(&theme)
                            .p(px(18.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child(format!("无法加载 {display} 的资料")),
                            )
                            .child(div().text_size(px(14.)).text_color(theme.text_muted()).child(error))
                            .child(ui::button(&theme, "query-retry", "重试", false).on_click(cx.listener(
                                move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                    this.reload_query_player(&puuid, &display, Some(icon_id), &tab_server, cx);
                                },
                            ))),
                    );
                }
                QueryTabState::Loaded(profile) => {
                    page = page.child(self.player_page(profile, Lane::Query, window, cx));
                }
            }
        }
        page.into_any_element()
    }

    fn query_help_card(&self) -> Div {
        let theme = self.theme;
        let tips: [(&'static str, &'static str); 4] = [
            ("精确查找", "输入 名称#标签（例如 星籁歌姬#AIR），直接打开这位玩家"),
            ("跨区 / 峡谷之巅", "在查询大区里选择峡谷之巅、任意大区或全部大区；跨区战绩通过 SGP 数据源直查"),
            ("隐藏战绩", "与 LeagueAkari 相同的 SGP 数据源，隐藏战绩同样可以查询"),
            ("模糊 / PUUID", "只输入名称的一部分（建议至少 3 个字符）会列出所选大区所有匹配玩家；粘贴完整 PUUID 也可直接查询"),
        ];
        ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text())
                    .child("怎么查"),
            )
            .children(tips.iter().map(|(title, body)| {
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(10.))
                    .child(
                        div()
                            .mt(px(4.))
                            .size(px(6.))
                            .flex_none()
                            .rounded(px(999.))
                            .bg(theme.accent()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child(*title),
                            )
                            .child(div().text_size(px(14.)).text_color(theme.text_muted()).child(*body)),
                    )
            }))
    }

    fn search_result_row(&self, candidate: &Summoner, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let game_name = if candidate.game_name.trim().is_empty() {
            candidate.display_name.clone()
        } else {
            candidate.game_name.clone()
        };
        let initial = candidate.initial();
        let icon = assets::existing_profile_icon(candidate.profile_icon_id);
        let tag = candidate.tag_line.trim().to_owned();
        let server_name = server_label(&candidate.server);
        let sub = if server_name.is_empty() {
            format!("#{tag} · Lv.{}", candidate.summoner_level)
        } else {
            format!("#{tag} · Lv.{} · {server_name}", candidate.summoner_level)
        };
        let candidate_for_click = candidate.clone();
        div()
            .id(("search-result", hash_id(&candidate.puuid)))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .py(px(7.))
            .rounded(px(10.))
            .cursor_pointer()
            .hover(move |s| s.bg(theme.wash()))
            .on_click(cx.listener(
                move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.open_query_player(candidate_for_click.clone(), cx);
                },
            ))
            .child(ui::square_icon(&theme, icon, &initial, 42., with_alpha(theme.border_strong, 1.0)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(game_name),
                    )
                    .child(div().text_size(px(12.)).text_color(theme.text_subtle()).child(sub)),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.accent())
                    .child("查看战绩 →"),
            )
            .into_any_element()
    }

    // ───────────────────────── settings page ─────────────────────────

    /// "对局小窗" page: explains the docked side window, hosts its toggle and
    /// shows whether it is attached right now.
    /// Current match details: lobby party, champion-select line-ups or the ten
    /// players of a running game. Clicking any player opens their full page.
    fn page_live(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let viewport = window.viewport_size();
        let win_w = viewport.width.as_f32();
        let win_h = viewport.height.as_f32();
        // Responsive scale for the 2×5 live grid: grows with the window so a
        // larger window gets larger cards, rows and type instead of a small
        // fixed-size block in the corner.
        let usable_w = (win_w - 232.0 - 48.0).max(400.0);
        let live_scale = ((usable_w / 1040.0) * 0.75 + (win_h / 860.0).max(0.8) * 0.25).clamp(1.0, 1.55);
        // Also fit both team rows into the current window height: the recent-list
        // scroll area shrinks/grows with the remaining vertical budget so the ten
        // players stay visible without awkward clipping.
        let content_h = (win_h - 84.0).max(520.0);
        let team_header_h = 26.0 * live_scale + 12.0;
        let row_budget = ((content_h - 86.0 - 14.0 - 2.0 * team_header_h - 14.0) / 2.0).max(220.0);
        let list_max_h = (row_budget - 128.0 * live_scale - 8.0).clamp(140.0 * live_scale, 170.0 * live_scale);
        let snapshot = self.snapshot.as_ref();
        let connected = snapshot.is_some_and(Snapshot::connected);
        let refresh_label = if self.refreshing { "刷新中…" } else { "刷新" };
        if !connected {
            let detail = match snapshot {
                None => "正在探测客户端…".to_owned(),
                Some(s) if s.note.is_empty() => {
                    "未检测到运行中的客户端。连接客户端后，这里会显示房间队友、选人阵容与对局中的双方玩家。".to_owned()
                }
                Some(s) => s.note.clone(),
            };
            return div()
                .flex()
                .flex_col()
                .gap(px(14.))
                .child(self.live_placeholder("未连接客户端", &detail))
                .into_any_element();
        }
        let phase = snapshot.map(|s| s.phase.clone()).unwrap_or_default();
        let Some(game) = snapshot.and_then(|s| s.live_game.as_ref()) else {
            let (title, detail) = match phase.as_str() {
                "Matchmaking" => ("正在匹配中", "匹配到对局并进入房间或选人后，这里会显示队友与对手的近期战绩。"),
                "ReadyCheck" => ("等待确认对局", "进入英雄选择后，这里会显示我方阵容与每位队友的战绩。"),
                "WaitingForStats" | "PreEndOfGame" | "EndOfGame" => ("对局结算中", "对局已经结束，正在结算并刷新战绩。"),
                "Lobby" => ("正在读取房间信息", "稍候片刻，或点击刷新重新读取房间成员。"),
                "ChampSelect" => ("正在读取选人信息", "稍候片刻，或点击刷新重新读取双方阵容。"),
                "InProgress" | "Reconnect" | "GameStart" => ("正在读取对局信息", "稍候片刻，或点击刷新重新读取双方玩家。"),
                _ => ("当前不在对局中", "进入房间后可查看队友战绩，进入英雄选择可查看我方阵容，对局开始后可查看双方十人的段位与近期战绩。"),
            };
            return ui::page_wrap(760.)
                .pt(px(28.))
                .child(
                    ui::card(&theme)
                        .p(px(24.))
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(12.))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .size(px(40.))
                                                .rounded(px(11.))
                                                .bg(theme.accent_soft())
                                                .child(icons::icon(Icon::Live, 18., theme.accent())),
                                        )
                                        .child(
                                            div()
                                                .flex()
                                                .flex_col()
                                                .gap(px(3.))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(8.))
                                                        .child(
                                                            div()
                                                                .text_size(px(16.))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .text_color(theme.text())
                                                                .child(title),
                                                        )
                                                        .child(ui::badge(
                                                            "live-phase-badge",
                                                            phase_label(&phase),
                                                            theme.accent_soft(),
                                                            theme.accent(),
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .text_color(theme.text_muted())
                                                        .child(detail),
                                                ),
                                        ),
                                )
                                .child(ui::button(&theme, "live-refresh", refresh_label, false).on_click(cx.listener(
                                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                        this.start_refresh(cx);
                                    },
                                ))),
                        ),
                )
                .into_any_element();
        };

        let kind = game.kind.as_str();
        let heading = match kind {
            "Lobby" => "房间队友",
            "ChampSelect" => "双方阵容",
            "InProgress" => "双方十人",
            _ => "当前对局",
        };
        let mut parts: Vec<String> = Vec::new();
        if !game.queue.trim().is_empty() {
            parts.push(game.queue.clone());
        }
        if !game.note.trim().is_empty() {
            parts.push(game.note.clone());
        }
        parts.push("点击任意玩家可查看完整战绩".to_owned());
        let detail_line = parts.join(" · ");
        let game_for_copy = game.clone();
        let copy_btn = div()
            .id("live-copy-summary")
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.))
            .h(px(32.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(if self.live_copied { theme.accent_line() } else { theme.border_strong() })
            .bg(if self.live_copied { theme.accent_soft() } else { theme.card_raised() })
            .cursor_pointer()
            .hover(move |s| s.bg(theme.wash()))
            .on_click(cx.listener(
                move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.copy_live_summary(&game_for_copy, cx);
                },
            ))
            .child(icons::icon(
                if self.live_copied { Icon::Check } else { Icon::Clipboard },
                13.,
                if self.live_copied { theme.accent() } else { theme.text_muted() },
            ))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if self.live_copied { theme.accent() } else { theme.text() })
                    .child(if self.live_copied { "已复制战绩摘要" } else { "复制战绩摘要" }),
            );

        let current_mode_label = if game.queue.trim().is_empty() {
            "当前模式".to_owned()
        } else {
            format!("当前模式 · {}", game.queue.trim())
        };
        let mut mode_options: Vec<String> = Vec::new();
        for player in game.my_team.iter().chain(game.enemy_team.iter()) {
            for m in &player.matches {
                let queue = m.queue.trim();
                if !queue.is_empty()
                    && queue != game.queue.trim()
                    && !mode_options.iter().any(|seen| seen == queue)
                {
                    mode_options.push(queue.to_owned());
                }
            }
        }
        mode_options.sort();
        let mut filter_options: Vec<(LiveQueueFilter, String)> = vec![
            (LiveQueueFilter::Current, current_mode_label.clone()),
            (LiveQueueFilter::All, "全部近期战绩".to_owned()),
        ];
        for mode in &mode_options {
            filter_options.push((LiveQueueFilter::Mode(mode.clone()), mode.clone()));
        }
        let selected_filter_label = match &self.live_queue_filter {
            LiveQueueFilter::Current => current_mode_label.clone(),
            LiveQueueFilter::All => "全部近期战绩".to_owned(),
            LiveQueueFilter::Mode(mode) => mode.clone(),
        };
        let filter_open = self.live_filter_open;
        let filter_trigger = div()
            .id("live-filter-trigger")
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(5.))
            .h(px(32.))
            .px(px(11.))
            .rounded(px(8.))
            .border_1()
            .border_color(if filter_open { theme.accent_line() } else { theme.border_strong() })
            .bg(if filter_open { theme.accent_soft() } else { theme.card_raised() })
            .cursor_pointer()
            .hover(move |s| s.bg(theme.wash()))
            .tooltip_show_delay(Duration::from_millis(150))
            .tooltip(move |_window, cx| {
                cx.new(|_| HintTooltip { theme, text: "切换近期战绩筛选模式".to_owned() }).into()
            })
            .on_click(cx.listener(
                |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.live_filter_open = !this.live_filter_open;
                    cx.notify();
                },
            ))
            .child(
                div()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if filter_open { theme.accent() } else { theme.text() })
                    .whitespace_nowrap()
                    .child(selected_filter_label),
            )
            .child(icons::icon(
                if filter_open { Icon::ChevronUp } else { Icon::ChevronDown },
                12.,
                if filter_open { theme.accent() } else { theme.text_muted() },
            ));
        let filter_menu = filter_open.then(|| {
            let mut card = ui::card(&theme).w(px(220.)).p(px(6.)).flex().flex_col().gap(px(2.));
            for (index, (filter, label)) in filter_options.iter().enumerate() {
                let selected = self.live_queue_filter == *filter;
                let filter_click = filter.clone();
                card = card.child(
                    div()
                        .id(("live-filter-option", index))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(7.))
                        .bg(if selected { theme.accent_soft() } else { with_alpha(0x000000, 0.0) })
                        .cursor_pointer()
                        .hover(move |s| if selected { s } else { s.bg(theme.wash()) })
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.live_queue_filter = filter_click.clone();
                                this.live_filter_open = false;
                                cx.notify();
                            },
                        ))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                                .text_color(if selected { theme.accent() } else { theme.text_muted() })
                                .whitespace_nowrap()
                                .child(label.clone()),
                        )
                        .children(selected.then(|| icons::icon(Icon::Check, 12., theme.accent()))),
                );
            }
            div().w_full().flex().justify_end().child(card).into_any_element()
        });

        // Team balance comparison strip when both sides have visible recent form
        let matchup_bar = match (team_recent_summary(&game.my_team), team_recent_summary(&game.enemy_team)) {
            (Some((b_wr, b_kda, _)), Some((r_wr, r_kda, _))) if kind != "Lobby" => {
                let sum_wr = (b_wr + r_wr).max(1.0);
                let b_hex = side_hex(&theme, 100);
                let r_hex = side_hex(&theme, 200);
                Some(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .pt(px(6.))
                        .border_t_1()
                        .border_color(with_alpha(theme.border, 0.7))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(with_alpha(b_hex, 1.0))
                                        .child(format!("蓝方近况 {b_wr:.0}% · KDA {b_kda:.2}")),
                                )
                                .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child("双方近 10 场均势对比"))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(with_alpha(r_hex, 1.0))
                                        .child(format!("红方近况 {r_wr:.0}% · KDA {r_kda:.2}")),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(6.))
                                .rounded(px(999.))
                                .overflow_hidden()
                                .flex()
                                .flex_row()
                                .gap(px(2.))
                                .child(div().h_full().w(relative(b_wr / sum_wr)).bg(with_alpha(b_hex, 0.9)))
                                .child(div().h_full().w(relative(r_wr / sum_wr)).bg(with_alpha(r_hex, 0.9))),
                        ),
                )
            }
            _ => None,
        };

        let header = ui::card(&theme)
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(16.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text())
                                            .child(heading),
                                    )
                                    .child(ui::badge("live-phase-badge", phase_label(&phase), theme.accent_soft(), theme.accent())),
                            )
                            .child(div().text_size(px(12.5)).text_color(theme.text_subtle()).child(detail_line)),
                    )
                    .child(filter_trigger)
                    .child(copy_btn)
                    .child(ui::button(&theme, "live-refresh", refresh_label, false).h(px(32.)).on_click(cx.listener(
                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.start_refresh(cx);
                        },
                    ))),
            )
            .children(matchup_bar);

        let queue_filter: Option<&str> = match &self.live_queue_filter {
            LiveQueueFilter::Current => Some(game.queue.as_str()).filter(|q| !q.trim().is_empty()),
            LiveQueueFilter::All => None,
            LiveQueueFilter::Mode(mode) => Some(mode.as_str()),
        };
        let mut col = div().flex().flex_col().gap(px(10.)).child(header).children(filter_menu);
        match kind {
            "Lobby" => {
                col = col.child(self.live_room_section(&game.my_team, queue_filter, live_scale, list_max_h, cx));
            }
            "ChampSelect" => {
                col = col.child(self.live_team_row("蓝方 · 我方阵容", 100, &game.my_team, 0, queue_filter, live_scale, list_max_h, cx));
                col = col.child(self.live_team_row("红方 · 敌方阵容", 200, &game.enemy_team, 10, queue_filter, live_scale, list_max_h, cx));
            }
            _ => {
                col = col.child(self.live_team_row("蓝方 · 我方队伍", 100, &game.my_team, 0, queue_filter, live_scale, list_max_h, cx));
                col = col.child(self.live_team_row("红方 · 敌方队伍", 200, &game.enemy_team, 10, queue_filter, live_scale, list_max_h, cx));
            }
        }
        col.into_any_element()
    }

    fn live_placeholder(&self, title: &str, detail: &str) -> AnyElement {
        let theme = self.theme;
        ui::page_wrap(720.)
            .pt(px(28.))
            .child(
                ui::card(&theme)
                    .p(px(26.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(44.))
                            .rounded(px(12.))
                            .bg(theme.accent_soft())
                            .child(icons::icon(Icon::Live, 20., theme.accent())),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child(title.to_owned()),
                    )
                    .child(
                        div()
                            .max_w(px(520.))
                            .text_size(px(13.))
                            .text_color(theme.text_muted())
                            .line_height(px(19.))
                            .child(detail.to_owned()),
                    ),
            )
            .into_any_element()
    }

    /// Lobby phase: room members use the same vertical-card grid as the
    /// champion-select / in-game views.
    fn live_room_section(
        &self,
        players: &[LivePlayer],
        queue_filter: Option<&str>,
        scale: f32,
        list_max_h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        let s = |v: f32| px(v * scale);
        let accent = theme.accent();
        let premades = detect_premade_groups(players);
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(s(8.))
            .px(s(4.))
            .child(div().size(s(8.)).rounded(px(999.)).bg(accent))
            .child(
                div()
                    .text_size(s(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(accent)
                    .child("房间成员"),
            )
            .child(div().text_size(s(12.)).text_color(theme.text_subtle()).child(format!("{} 人", players.len())))
            .child(div().flex_1());
        match team_recent_summary(players) {
            Some((win_rate, kda, _games)) => {
                let wr_color = if win_rate >= 50.0 { theme.success() } else { theme.danger() };
                header = header
                    .child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("房间平均胜率"))
                    .child(
                        div()
                            .text_size(s(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(wr_color)
                            .child(format!("{win_rate:.0}%")),
                    )
                    .child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("· 平均 KDA"))
                    .child(
                        div()
                            .text_size(s(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text())
                            .child(format!("{kda:.2}")),
                    );
            }
            None => {
                header = header.child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("暂无近期战绩"));
            }
        }
        let mut section = div().flex().flex_col().gap(s(7.)).w_full().child(header);
        if players.is_empty() {
            section = section.child(
                div()
                    .py(s(16.))
                    .flex()
                    .justify_center()
                    .text_size(s(13.))
                    .text_color(theme.text_subtle())
                    .child("暂无玩家信息"),
            );
        } else {
            for (chunk_idx, chunk) in players.chunks(5).enumerate() {
                let mut row = div().flex().flex_row().items_stretch().gap(s(7.)).w_full();
                for index in 0..5 {
                    row = match chunk.get(index) {
                        Some(player) => {
                            let premade = premades.get(&player.puuid).copied();
                            row.child(self.live_grid_card(
                                player,
                                chunk_idx * 5 + index,
                                premade,
                                queue_filter,
                                scale,
                                list_max_h,
                                cx,
                            ))
                        }
                        None => row.child(self.live_empty_card(scale)),
                    };
                }
                section = section.child(row);
            }
        }
        section
    }

    /// One team row of the 2×5 matchup grid: coloured side header with the
    /// team's aggregate recent form, followed by five vertical player cards.
    #[allow(clippy::too_many_arguments)]
    fn live_team_row(
        &self,
        title: &str,
        team_id: u32,
        players: &[LivePlayer],
        offset: usize,
        queue_filter: Option<&str>,
        scale: f32,
        list_max_h: f32,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = self.theme;
        let s = |v: f32| px(v * scale);
        let side_color = with_alpha(side_hex(&theme, team_id), 1.0);
        let premades = detect_premade_groups(players);
        let hidden_all = !players.is_empty() && players.iter().all(|p| p.hidden);
        let subtitle = if players.is_empty() {
            "未读取到玩家信息".to_owned()
        } else if hidden_all {
            "选人阶段隐藏".to_owned()
        } else {
            format!("{} 人", players.len())
        };
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(s(8.))
            .px(s(4.))
            .child(div().size(s(8.)).rounded(px(999.)).bg(side_color))
            .child(
                div()
                    .text_size(s(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(side_color)
                    .child(title.to_owned()),
            )
            .child(div().text_size(s(12.)).text_color(theme.text_subtle()).child(subtitle))
            .child(div().flex_1());
        match team_recent_summary(players) {
            Some((win_rate, kda, _games)) => {
                let wr_color = if win_rate >= 50.0 { theme.success() } else { theme.danger() };
                header = header
                    .child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("队伍平均胜率"))
                    .child(
                        div()
                            .text_size(s(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(wr_color)
                            .child(format!("{win_rate:.0}%")),
                    )
                    .child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("· 平均 KDA"))
                    .child(
                        div()
                            .text_size(s(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme.text())
                            .child(format!("{kda:.2}")),
                    );
            }
            None => {
                header = header.child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("暂无近期战绩"));
            }
        }
        let mut row = div().flex().flex_row().items_stretch().gap(s(7.)).w_full();
        if players.is_empty() {
            row = row.child(
                div()
                    .flex_1()
                    .py(s(16.))
                    .flex()
                    .justify_center()
                    .text_size(s(13.))
                    .text_color(theme.text_subtle())
                    .child("暂无玩家信息"),
            );
        } else {
            for index in 0..5 {
                row = match players.get(index) {
                    Some(player) => {
                        let premade = premades.get(&player.puuid).copied();
                        row.child(self.live_grid_card(
                            player,
                            offset + index,
                            premade,
                            queue_filter,
                            scale,
                            list_max_h,
                            cx,
                        ))
                    }
                    None => row.child(self.live_empty_card(scale)),
                };
            }
        }
        div().flex().flex_col().gap(s(7.)).w_full().child(header).child(row)
    }

    fn live_empty_card(&self, scale: f32) -> Div {
        let theme = self.theme;
        div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .items_center()
            .justify_center()
            .py(px(24. * scale))
            .rounded(px(10. * scale))
            .border_1()
            .border_color(with_alpha(theme.border, 0.7))
            .bg(with_alpha(theme.text, 0.015))
            .text_size(px(12. * scale))
            .text_color(theme.text_subtle())
            .child("等待玩家…")
    }

    /// Rank pill for one queue on a live player card, coloured by tier.
    fn live_rank_chip(&self, prefix: &str, entry: &RankedEntry, scale: f32) -> Div {
        let theme = self.theme;
        let hex = tier_color_hex(&theme, &entry.tier);
        div()
            .flex_none()
            .h(px(22. * scale))
            .px(px(7. * scale))
            .rounded(px(4. * scale))
            .bg(with_alpha(hex, if theme.dark { 0.2 } else { 0.13 }))
            .flex()
            .items_center()
            .text_size(px(12. * scale))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(with_alpha(hex, 1.0))
            .whitespace_nowrap()
            .child(live_rank_label(prefix, entry))
    }

    fn live_unranked_chip(&self, scale: f32) -> Div {
        let theme = self.theme;
        div()
            .flex_none()
            .h(px(22. * scale))
            .px(px(7. * scale))
            .rounded(px(4. * scale))
            .bg(with_alpha(theme.text, 0.05))
            .flex()
            .items_center()
            .text_size(px(12. * scale))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.text_subtle())
            .whitespace_nowrap()
            .child("未定级")
    }

    /// One vertical player card in the 2×5 current-game grid: identity, rank
    /// badges, premade party tag, automatic performance tags, favourite
    /// champions and the recent match list (optionally filtered to current queue).
    #[allow(clippy::too_many_arguments)]
    fn live_grid_card(
        &self,
        p: &LivePlayer,
        row_key: usize,
        premade: Option<(usize, usize)>,
        queue_filter: Option<&str>,
        scale: f32,
        list_max_h: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = self.theme;
        let s = |v: f32| px(v * scale);
        let theme_copy = theme;
        let name = p.display_name();
        let hidden = p.hidden;
        let initial = if hidden {
            "?".to_owned()
        } else {
            name.chars().next().map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect())
        };
        let profile_icon = (!hidden).then(|| assets::existing_profile_icon(p.profile_icon_id)).flatten();
        let self_badge = p.is_self.then(|| ui::badge(("live-self", row_key), "我", theme.accent_soft(), theme.accent()));
        let premade_badge = premade.map(|(group_idx, group_size)| {
            const PARTY_COLORS: [u32; 4] = [0x8B5CF6, 0x0EA5E9, 0xF59E0B, 0x10B981];
            let hex = PARTY_COLORS[group_idx % PARTY_COLORS.len()];
            let tag = format!("{group_size}排{}", (b'A' + (group_idx as u8 % 26)) as char);
            div()
                .flex_none()
                .h(px(19. * scale))
                .px(px(6. * scale))
                .rounded(px(999.))
                .border_1()
                .border_color(with_alpha(hex, 0.45))
                .bg(with_alpha(hex, if theme.dark { 0.22 } else { 0.13 }))
                .flex()
                .items_center()
                .text_size(px(10.5 * scale))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(with_alpha(hex, 1.0))
                .whitespace_nowrap()
                .child(tag)
        });
        let mut card = div()
            .id(("live-player-card", row_key))
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(s(6.))
            .p(s(8.))
            .rounded(s(11.))
            .border_1()
            .border_color(if p.is_self {
                theme.accent_line()
            } else {
                with_alpha(theme.border, if theme.dark { 0.9 } else { 0.85 })
            })
            .bg(theme.card());

        // Identity: profile avatar plus name and the champion played this game.
        let mut name_col = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(s(2.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s(4.))
                    .child(
                        div()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(s(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(if hidden {
                                theme.text_muted()
                            } else if p.is_self {
                                theme.accent()
                            } else {
                                theme.text()
                            })
                            .child(name),
                    )
                    .children(self_badge),
            );
        if hidden {
            name_col = name_col.child(div().text_size(s(12.)).text_color(theme.text_subtle()).child("选人阶段隐藏"));
        } else if p.champion_id > 0 {
            let champion_icon = assets::existing_champion_icon(p.champion_id.unsigned_abs() as u32);
            let champion_initial = p.champion_initial();
            let champion_name = if p.champion_name.trim().is_empty() {
                format!("英雄 {}", p.champion_id)
            } else {
                p.champion_name.clone()
            };
            name_col = name_col.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s(4.))
                    .child(ui::square_icon(&theme, champion_icon, &champion_initial, 19. * scale, with_alpha(theme.border, 1.0)))
                    .child(
                        div()
                            .min_w(px(0.))
                            .flex_1()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_size(s(12.))
                            .text_color(theme.text_muted())
                            .child(champion_name),
                    )
                    .children((p.level > 0).then(|| {
                        div()
                            .flex_none()
                            .text_size(s(11.))
                            .text_color(theme.text_subtle())
                            .child(format!("Lv.{}", p.level))
                    })),
            );
        }
        card = card.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(s(7.))
                .child(ui::square_icon(&theme, profile_icon, &initial, 42. * scale, with_alpha(theme.border_strong, 1.0)))
                .child(name_col),
        );

        if hidden {
            return card.into_any_element();
        }

        // Rank badges: solo and flex queues, or a single unranked chip.
        let solo = p.ranked.iter().find(|entry| entry.queue_key == "RANKED_SOLO_5x5" && entry.is_ranked());
        let flex = p.ranked.iter().find(|entry| entry.queue_key == "RANKED_FLEX_SR" && entry.is_ranked());
        let mut rank_row = div().flex().flex_row().items_center().gap(s(4.)).flex_wrap();
        if let Some(entry) = solo {
            rank_row = rank_row.child(self.live_rank_chip("单双", entry, scale));
        }
        if let Some(entry) = flex {
            rank_row = rank_row.child(self.live_rank_chip("灵活", entry, scale));
        }
        if solo.is_none() && flex.is_none() {
            rank_row = rank_row.child(self.live_unranked_chip(scale));
        }
        if let Some(pb) = premade_badge {
            rank_row = rank_row.child(pb);
        }
        for (tag_label, positive) in player_performance_tags(p) {
            let hex = if positive { theme.success } else { theme.danger };
            rank_row = rank_row.child(
                div()
                    .flex_none()
                    .h(px(19. * scale))
                    .px(px(6. * scale))
                    .rounded(px(999.))
                    .bg(with_alpha(hex, if theme.dark { 0.2 } else { 0.12 }))
                    .flex()
                    .items_center()
                    .text_size(px(10.5 * scale))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(with_alpha(hex, 1.0))
                    .whitespace_nowrap()
                    .child(tag_label),
            );
        }
        card = card.child(rank_row);

        let visible_matches: Vec<&MatchSummary> = p
            .matches
            .iter()
            .filter(|m| queue_filter.is_none_or(|q| m.queue == q))
            .take(10)
            .collect();
        if visible_matches.is_empty() {
            card = card.child(
                div()
                    .text_size(s(12.))
                    .text_color(theme.text_subtle())
                    .child(if queue_filter.is_some() && !p.matches.is_empty() {
                        "近期无该模式记录"
                    } else {
                        "暂无近期战绩"
                    }),
            );
        } else {
            // Favourite champions in the recent matches (icons only).
            let champs = p.top_champions(6);
            if !champs.is_empty() {
                let mut champs_row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(s(4.))
                    .child(div().flex_none().text_size(s(11.5)).text_color(theme.text_subtle()).child("常用"));
                for (champion_id, champion, _count) in champs {
                    let icon = assets::existing_champion_icon(champion_id);
                    let champion_initial: String = champion
                        .chars()
                        .next()
                        .map_or_else(|| "?".to_owned(), |c| c.to_uppercase().collect());
                    champs_row = champs_row.child(ui::square_icon(
                        &theme,
                        icon,
                        &champion_initial,
                        22. * scale,
                        with_alpha(theme.border, 1.0),
                    ));
                }
                card = card.child(champs_row);
            }

            // Recent-match list, newest first.
            let mut list = div()
                .id(("live-recent-scroll", row_key))
                .max_h(px(list_max_h))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(s(3.));
            for m in visible_matches {
                let remake = m.duration_secs > 0 && m.duration_secs < 300;
                let row_bg = if remake { with_alpha(theme.text, 0.045) } else { theme.result_tint(m.win) };
                let result_color = if remake {
                    theme.text_subtle()
                } else if m.win {
                    theme.win_color()
                } else {
                    theme.loss_color()
                };
                let result_text = if remake {
                    "重开"
                } else if m.win {
                    "胜"
                } else {
                    "负"
                };
                list = list.child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(s(2.))
                        .h(px(25. * scale))
                        .px(px(3. * scale))
                        .pr(px(4. * scale))
                        .rounded(s(5.))
                        .bg(row_bg)
                        .child(ui::square_icon(
                            &theme,
                            assets::existing_champion_icon(m.champion_id),
                            &m.champion_initial(),
                            18. * scale,
                            with_alpha(theme.border, 0.9),
                        ))
                        .child(
                            div()
                                .flex_none()
                                .text_size(s(11.))
                                .text_color(theme.text_muted())
                                .whitespace_nowrap()
                                .child(short_queue_name(&m.queue)),
                        )
                        .child(
                            div()
                                .min_w(px(0.))
                                .flex_1()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(s(11.))
                                .text_color(theme.text_subtle())
                                .child(format_datetime_short(m.created_ms)),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(s(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(result_color)
                                .whitespace_nowrap()
                                .child(result_text),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(s(11.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text())
                                .whitespace_nowrap()
                                .child(format!("{}/{}/{}", m.kills, m.deaths, m.assists)),
                        ),
                );
            }
            card = card.child(list);
        }

        if !p.puuid.trim().is_empty() {
            let puuid = p.puuid.clone();
            let display = p.display_name();
            let icon = (p.profile_icon_id > 0).then_some(p.profile_icon_id);
            return card
                .cursor_pointer()
                .hover(move |style| style.bg(theme_copy.wash()))
                .on_click(cx.listener(move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.open_query_puuid(&puuid, &display, icon, cx);
                }))
                .into_any_element();
        }
        card.into_any_element()
    }

    /// One state-aware replay button: unknown / downloadable → download icon (click
    /// downloads and waits until the replay is ready), watch → play icon (click opens
    /// the client replay viewer). All network work runs off the UI thread.
    fn start_replay_action(&mut self, game_id: i64, cx: &mut Context<Self>) {
        if self.replay_busy.is_some() {
            return;
        }
        let Some(info) = self.snapshot.as_ref().filter(|s| s.connected()).and_then(|s| s.info.clone()) else {
            self.replay_note = Some((game_id, "未连接客户端，无法下载或回放录像".to_owned(), false));
            cx.notify();
            return;
        };
        self.replay_busy = Some((game_id, "下载回放中…".to_owned()));
        self.replay_note = None;
        cx.notify();
        let tx = self.replay_tx.clone();
        std::thread::Builder::new()
            .name("air-replay".to_owned())
            .spawn(move || {
                let (state, result) = (|| -> (Option<String>, Result<String, String>) {
                    let client = match LcuClient::new(info) {
                        Ok(client) => client,
                        Err(error) => return (None, Err(error.to_string())),
                    };
                    let metadata = match client.replay_metadata(game_id) {
                        Ok(metadata) => metadata,
                        Err(error) => return (None, Err(replay_error_text(&error))),
                    };
                    let mut state = metadata.state;
                    if state == "incompatible" {
                        return (Some(state), Err("该对局回放不可用：可能已跨版本或超出最近 20 场".to_owned()));
                    }
                    if state == "watch" {
                        return match client.watch_replay(game_id) {
                            Ok(()) => (Some(state), Ok("正在打开回放…".to_owned())),
                            Err(error) => (Some(state), Err(replay_error_text(&error))),
                        };
                    }
                    if !matches!(state.as_str(), "downloading" | "checking" | "found" | "download") {
                        return (Some(state), Err("客户端回放状态异常，请稍后重试".to_owned()));
                    }
                    if matches!(state.as_str(), "download" | "found") {
                        if let Err(error) = client.download_replay(game_id) {
                            return (Some(state), Err(replay_error_text(&error)));
                        }
                    }
                    let mut ready = false;
                    for attempt in 0..100 {
                        std::thread::sleep(Duration::from_millis(if attempt == 0 { 500 } else { 1500 }));
                        match client.replay_metadata(game_id) {
                            Ok(meta) => state = meta.state,
                            Err(error) => return (Some(state), Err(replay_error_text(&error))),
                        }
                        if state == "watch" {
                            ready = true;
                            break;
                        }
                        if state == "incompatible" {
                            return (Some(state), Err("该对局回放不可用：可能已跨版本或超出最近 20 场".to_owned()));
                        }
                    }
                    if !ready {
                        return (Some(state), Err("回放下载等待超时，请稍后重试".to_owned()));
                    }
                    (Some("watch".to_owned()), Ok("回放已下载，点击播放图标即可回放".to_owned()))
                })();
                let _ = tx.send(ReplayMsg { game_id, state, result });
            })
            .ok();
    }

    /// Load the claim overview from the live client (GET-only).
    fn load_claim_overview(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.snapshot.as_ref().filter(|snapshot| snapshot.connected()) else {
            self.claim_state = ClaimState::Failed("未连接客户端，无法读取可领取的奖励".to_owned());
            self.claim_busy = false;
            cx.notify();
            return;
        };
        let Some(info) = snapshot.info.clone() else {
            return;
        };
        self.claim_seq = self.claim_seq.wrapping_add(1);
        let seq = self.claim_seq;
        self.claim_state = ClaimState::Loading;
        self.claim_feedback = None;
        cx.notify();
        let tx = self.claim_tx.clone();
        std::thread::Builder::new()
            .name("air-claim-load".to_owned())
            .spawn(move || {
                let result = LcuClient::new(info)
                    .map_err(|error| error.to_string())
                    .and_then(|client| {
                        let overview = client
                            .claim_overview()
                            .map_err(|error| format!("读取可领取奖励失败：{error}"))?;
                        prefetch_claim_icons(&overview, &client);
                        Ok(overview)
                    });
                let _ = tx.send(ClaimMsg::Overview { seq, result });
            })
            .ok();
    }

    /// Toggle one user-selected option key for a multi-choice mission / grant.
    fn toggle_claim_option(&mut self, item: &ClaimableReward, option_key: String, cx: &mut Context<Self>) {
        let map_key = format!("{}:{}", item.kind, item.id);
        let limit = usize::try_from(item.max_selections.max(1)).unwrap_or(1);
        let current = self.claim_selections.entry(map_key).or_insert_with(|| {
            item.chosen_options().into_iter().map(|opt| opt.key.clone()).collect()
        });
        if let Some(pos) = current.iter().position(|k| k == &option_key) {
            if current.len() > 1 {
                current.remove(pos);
            }
        } else {
            if current.len() >= limit {
                current.remove(0);
            }
            current.push(option_key);
        }
        cx.notify();
    }

    /// Resolve the active selected option keys for one reward row.
    fn selected_claim_keys(&self, item: &ClaimableReward) -> Vec<String> {
        let map_key = format!("{}:{}", item.kind, item.id);
        if let Some(keys) = self.claim_selections.get(&map_key) {
            if !keys.is_empty() {
                return keys.clone();
            }
        }
        item.chosen_options().into_iter().map(|opt| opt.key.clone()).collect()
    }

    /// Claim a single reward row using the user's selected options.
    fn start_claim_single(&mut self, item: ClaimableReward, cx: &mut Context<Self>) {
        if self.claim_busy {
            return;
        }
        let Some(snapshot) = self.snapshot.as_ref().filter(|snapshot| snapshot.connected()) else {
            self.claim_feedback = Some(("未连接客户端，无法领取奖励".to_owned(), false));
            cx.notify();
            return;
        };
        let Some(info) = snapshot.info.clone() else {
            return;
        };
        let keys = self.selected_claim_keys(&item);
        self.claim_busy = true;
        self.claim_feedback = None;
        self.claim_seq = self.claim_seq.wrapping_add(1);
        let seq = self.claim_seq;
        cx.notify();
        let tx = self.claim_tx.clone();
        std::thread::Builder::new()
            .name("air-claim-one".to_owned())
            .spawn(move || {
                let result = (|| -> Result<(ClaimOutcome, ClaimOverview), String> {
                    let client = LcuClient::new(info).map_err(|error| error.to_string())?;
                    let mut outcome = ClaimOutcome::default();
                    match client.claim_reward_with_keys(&item, Some(&keys)) {
                        Ok(()) => outcome.claimed.push(item.summary()),
                        Err(error) => outcome.failures.push(format!("{}：{}", item.title, error)),
                    }
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    let overview = client.claim_overview().unwrap_or_default();
                    prefetch_claim_icons(&overview, &client);
                    Ok((outcome, overview))
                })();
                let _ = tx.send(ClaimMsg::Claimed { seq, result });
            })
            .ok();
    }

    /// One-click claim of everything currently listed on the claim page.
    fn start_claim_all(&mut self, cx: &mut Context<Self>) {
        if self.claim_busy {
            return;
        }
        let Some(snapshot) = self.snapshot.as_ref().filter(|snapshot| snapshot.connected()) else {
            self.claim_feedback = Some(("未连接客户端，无法领取奖励".to_owned(), false));
            cx.notify();
            return;
        };
        let Some(info) = snapshot.info.clone() else {
            return;
        };
        let selections = self.claim_selections.clone();
        self.claim_busy = true;
        self.claim_feedback = None;
        self.claim_seq = self.claim_seq.wrapping_add(1);
        let seq = self.claim_seq;
        cx.notify();
        let tx = self.claim_tx.clone();
        std::thread::Builder::new()
            .name("air-claim-run".to_owned())
            .spawn(move || {
                let result = (|| -> Result<(ClaimOutcome, ClaimOverview), String> {
                    let client = LcuClient::new(info).map_err(|error| error.to_string())?;
                    let outcome = client
                        .claim_all_with_selections(&selections)
                        .map_err(|error| format!("领取失败：{error}"))?;
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    let overview = client.claim_overview().unwrap_or_default();
                    prefetch_claim_icons(&overview, &client);
                    Ok((outcome, overview))
                })();
                let _ = tx.send(ClaimMsg::Claimed { seq, result });
            })
            .ok();
    }

    /// Claim tools page: event hub rewards, missions waiting for a reward choice
    /// and reward grants pending selection, with both per-item and batch claiming.
    fn page_claim(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let connected = self.snapshot.as_ref().is_some_and(Snapshot::connected);
        if !connected {
            return ui::page_wrap(920.)
                .child(self.claim_placeholder(
                    "未连接客户端",
                    "连接英雄联盟客户端后，这里会汇总所有可领取的活动通行证奖励、任务奖励与自选奖励。",
                ))
                .into_any_element();
        }
        let (total, events, missions, grants) = match &self.claim_state {
            ClaimState::Loaded(overview) => (
                overview.items.len(),
                overview.count("event"),
                overview.count("mission"),
                overview.count("grant"),
            ),
            _ => (0, 0, 0, 0),
        };
        let can_claim = matches!(self.claim_state, ClaimState::Loaded(_)) && total > 0 && !self.claim_busy;
        let claim_label = if self.claim_busy {
            "领取中…".to_owned()
        } else if total > 0 {
            format!("一键领取全部（{total} 项）")
        } else {
            "一键领取全部".to_owned()
        };
        let mut claim_btn = ui::button(&theme, "claim-all", claim_label, true);
        if can_claim {
            claim_btn = claim_btn.on_click(cx.listener(
                |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.start_claim_all(cx);
                },
            ));
        } else {
            claim_btn = claim_btn.opacity(0.45);
        }
        let refresh_btn = ui::button(&theme, "claim-refresh", "刷新", false).on_click(cx.listener(
            |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.load_claim_overview(cx);
            },
        ));
        let header = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("奖励领取中心"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_muted())
                                    .line_height(px(18.))
                                    .child("汇总账号下所有待领通行证、任务与自选奖励；多选奖励可直接点击标签切换想领的项目，支持单项领取或一键全领。"),
                            ),
                    )
                    .child(refresh_btn)
                    .child(claim_btn),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.))
                    .child(ui::badge("claim-cnt-event", format!("活动通行证 {events}"), theme.accent_soft(), theme.accent()))
                    .child(ui::badge("claim-cnt-mission", format!("任务奖励 {missions}"), with_alpha(theme.warning, 0.14), theme.warning()))
                    .child(ui::badge("claim-cnt-grant", format!("自选奖励 {grants}"), with_alpha(theme.text, 0.06), theme.text_muted())),
            );
        let feedback = self.claim_feedback.as_ref().map(|(text, ok)| {
            div()
                .px(px(12.))
                .py(px(8.))
                .rounded(px(9.))
                .bg(with_alpha(if *ok { theme.success } else { theme.danger }, if theme.dark { 0.16 } else { 0.10 }))
                .text_size(px(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if *ok { theme.success() } else { theme.danger() })
                .child(text.clone())
        });
        let body: AnyElement = match &self.claim_state {
            ClaimState::Idle | ClaimState::Loading => {
                let mut skel = ui::card(&theme).p(px(16.)).flex().flex_col().gap(px(10.));
                for _ in 0..3 {
                    skel = skel.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.))
                            .child(icons::skeleton(&theme, Some(44.), 44., 10.))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.))
                                    .child(icons::skeleton(&theme, Some(180.), 14., 5.))
                                    .child(icons::skeleton(&theme, Some(280.), 12., 5.)),
                            )
                            .child(icons::skeleton(&theme, Some(68.), 30., 8.)),
                    );
                }
                skel.into_any_element()
            }
            ClaimState::Failed(error) => {
                let retry = ui::button(&theme, "claim-retry", "重试", false).on_click(cx.listener(
                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.load_claim_overview(cx);
                    },
                ));
                ui::card(&theme)
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("无法读取可领取的奖励"),
                    )
                    .child(div().text_size(px(12.5)).text_color(theme.text_muted()).child(error.clone()))
                    .child(retry)
                    .into_any_element()
            }
            ClaimState::Loaded(overview) => {
                if overview.is_empty() {
                    self.claim_placeholder(
                        "当前没有待领取的奖励",
                        "所有通行证进度奖励、任务奖励与自选奖励均已领完；完成新任务后可随时点击右上角刷新检查。",
                    )
                } else {
                    let mut col = div().flex().flex_col().gap(px(12.));
                    for (kind, title, hint) in [
                        ("event", "活动与通行证", "点击右侧按钮可直接领取该活动全部待领奖励"),
                        ("mission", "任务奖励", "支持点击选项调整要领取的奖励后单独领取"),
                        ("grant", "自选奖励", "头像、宝箱、皮肤等自选奖励，点击标签即可切换选择"),
                    ] {
                        let rows: Vec<&ClaimableReward> = overview.items.iter().filter(|item| item.kind == kind).collect();
                        if rows.is_empty() {
                            continue;
                        }
                        let mut card = ui::card(&theme)
                            .p(px(14.))
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .px(px(4.))
                                    .pb(px(6.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(8.))
                                            .child(
                                                div()
                                                    .text_size(px(14.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme.text())
                                                    .child(title),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(theme.text_subtle())
                                                    .child(format!("{} 项", rows.len())),
                                            ),
                                    )
                                    .child(div().text_size(px(11.5)).text_color(theme.text_subtle()).child(hint)),
                            );
                        for (index, item) in rows.iter().enumerate() {
                            card = card.child(self.claim_reward_row(item, index, cx));
                        }
                        col = col.child(card);
                    }
                    col.into_any_element()
                }
            }
        };
        ui::page_wrap(960.)
            .child(header)
            .children(feedback)
            .child(body)
            .into_any_element()
    }

    fn claim_placeholder(&self, title: &str, detail: &str) -> AnyElement {
        let theme = self.theme;
        ui::card(&theme)
            .p(px(26.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(42.))
                    .rounded(px(12.))
                    .bg(theme.accent_soft())
                    .child(icons::icon(Icon::Claim, 19., theme.accent())),
            )
            .child(
                div()
                    .text_size(px(15.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text())
                    .child(title.to_owned()),
            )
            .child(
                div()
                    .max_w(px(520.))
                    .text_size(px(12.5))
                    .text_color(theme.text_muted())
                    .line_height(px(18.))
                    .child(detail.to_owned()),
            )
            .into_any_element()
    }

    fn claim_reward_row(&self, item: &ClaimableReward, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = self.theme;
        let selected_keys = self.selected_claim_keys(item);
        let row_icon_path = if !item.icon_path.is_empty() {
            item.icon_path.clone()
        } else {
            item.options
                .iter()
                .map(|option| option.icon_path.clone())
                .find(|path| !path.is_empty())
                .unwrap_or_default()
        };
        let row_icon = if row_icon_path.is_empty() { None } else { assets::existing_generic_icon(&row_icon_path) };
        let initial: String = item
            .title
            .chars()
            .find(|c| !c.is_whitespace())
            .map_or_else(|| "奖".to_owned(), |c| c.to_uppercase().collect());
        let kind_badge = match item.kind.as_str() {
            "event" => ("通行证", theme.accent_soft(), theme.accent()),
            "mission" => ("任务", with_alpha(theme.warning, 0.16), theme.warning()),
            _ => ("自选", with_alpha(theme.text, 0.07), theme.text_muted()),
        };
        let key_offset = match item.kind.as_str() {
            "event" => 0,
            "mission" => 1000,
            _ => 2000,
        };
        let interactive_choice = item.kind != "event" && item.options.len() > 1;
        let mut col = div()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .whitespace_nowrap()
                            .child(if item.title.trim().is_empty() { "奖励".to_owned() } else { item.title.clone() }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .h(px(18.))
                            .px(px(6.))
                            .rounded(px(5.))
                            .bg(kind_badge.1)
                            .text_color(kind_badge.2)
                            .flex()
                            .items_center()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(kind_badge.0),
                    )
                    .children((item.unclaimed > 0).then(|| {
                        ui::badge(
                            ("claim-unclaimed", key_offset + index),
                            format!("{} 个待领", item.unclaimed),
                            theme.accent_soft(),
                            theme.accent(),
                        )
                    })),
            );
        if !item.detail.trim().is_empty() && !(item.kind == "event" && !item.options.is_empty() && item.unclaimed > 0) {
            col = col.child(
                div()
                    .text_size(px(12.))
                    .text_color(theme.text_subtle())
                    .line_height(px(16.))
                    .child(item.detail.clone()),
            );
        }
        if !item.options.is_empty() {
            let mut option_row = div().flex().flex_row().items_center().flex_wrap().gap(px(6.));
            if interactive_choice {
                option_row = option_row.child(
                    div()
                        .flex_none()
                        .text_size(px(11.5))
                        .text_color(theme.text_subtle())
                        .child(format!("可选 {} 项：", item.max_selections.max(1))),
                );
            }
            for (opt_idx, option) in item.options.iter().take(12).enumerate() {
                let selected = selected_keys.iter().any(|k| k == &option.key);
                let option_icon = if option.icon_path.is_empty() { None } else { assets::existing_generic_icon(&option.icon_path) };
                let option_initial: String = option
                    .label
                    .chars()
                    .find(|c| !c.is_whitespace())
                    .map_or_else(|| "奖".to_owned(), |c| c.to_uppercase().collect());
                let (border_color, bg_color, text_color) = if selected {
                    (theme.accent_line(), theme.accent_soft(), theme.text())
                } else {
                    (theme.border(), with_alpha(theme.text, 0.03), theme.text_subtle())
                };
                let mut label = option.label.clone();
                if option.quantity > 1 {
                    label.push_str(&format!(" ×{}", option.quantity));
                }
                let mut pill = div()
                    .id(("claim-opt", (key_offset + index) * 32 + opt_idx))
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(4.))
                    .h(px(26.))
                    .pl(px(3.))
                    .pr(px(9.))
                    .rounded(px(999.))
                    .border_1()
                    .border_color(border_color)
                    .bg(bg_color)
                    .child(ui::square_icon(&theme, option_icon, &option_initial, 20., with_alpha(theme.border, 1.0)))
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::NORMAL })
                            .text_color(text_color)
                            .whitespace_nowrap()
                            .child(label),
                    );
                if interactive_choice {
                    let item_clone = item.clone();
                    let opt_key = option.key.clone();
                    pill = pill
                        .cursor_pointer()
                        .hover(move |s| s.border_color(theme.accent()))
                        .on_click(cx.listener(
                            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.toggle_claim_option(&item_clone, opt_key.clone(), cx);
                            },
                        ));
                }
                option_row = option_row.child(pill);
            }
            if item.options.len() > 12 {
                option_row = option_row.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme.text_subtle())
                        .child(format!("等 {} 项", item.options.len())),
                );
            }
            col = col.child(option_row);
        }
        let item_for_claim = item.clone();
        let mut single_btn = ui::button(&theme, ("claim-one", key_offset + index), "领取", false)
            .h(px(30.))
            .px(px(12.))
            .text_size(px(12.));
        if !self.claim_busy {
            single_btn = single_btn.on_click(cx.listener(
                move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.start_claim_single(item_for_claim.clone(), cx);
                },
            ));
        } else {
            single_btn = single_btn.opacity(0.45);
        }
        div()
            .id(("claim-item", key_offset + index))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .py(px(9.))
            .rounded(px(10.))
            .border_1()
            .border_color(with_alpha(theme.border, 0.7))
            .bg(with_alpha(theme.text, if theme.dark { 0.02 } else { 0.015 }))
            .child(ui::square_icon(&theme, row_icon, &initial, 42., with_alpha(theme.border, 1.0)))
            .child(col)
            .child(single_btn)
    }
    fn page_mini(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let live = self.snapshot.as_ref().filter(|snapshot| snapshot.connected());
        let phase_text = live
            .map(|snapshot| snapshot.phase_label().to_owned())
            .unwrap_or_else(|| "未连接客户端".to_owned());
        let active = live.is_some_and(|snapshot| {
            matches!(snapshot.phase.as_str(), "Lobby" | "Matchmaking" | "ReadyCheck" | "ChampSelect")
        });
        let status = if !self.settings.mini_window {
            "已关闭"
        } else if live.is_none() {
            "等待连接客户端"
        } else if active {
            "已贴附在客户端侧边"
        } else {
            "待命中（进入房间/选人时自动出现）"
        };

        let feature = |icon_kind: Icon, title: &'static str, detail: &'static str| {
            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(px(10.))
                .p(px(10.))
                .rounded(px(10.))
                .bg(with_alpha(theme.text, if theme.dark { 0.03 } else { 0.02 }))
                .child(
                    div()
                        .flex_none()
                        .size(px(30.))
                        .rounded(px(8.))
                        .bg(theme.accent_soft())
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icons::icon(icon_kind, 15., theme.accent())),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text())
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(theme.text_muted())
                                .line_height(px(17.))
                                .child(detail),
                        ),
                )
        };

        let control_card = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .text_size(px(15.5))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme.text())
                                            .child("启用对局小窗"),
                                    )
                                    .child(ui::badge(
                                        "mini-status-badge",
                                        if active && self.settings.mini_window { "运行中" } else { status },
                                        if active && self.settings.mini_window {
                                            with_alpha(theme.success, if theme.dark { 0.18 } else { 0.12 })
                                        } else {
                                            with_alpha(theme.text, 0.06)
                                        },
                                        if active && self.settings.mini_window { theme.success() } else { theme.text_muted() },
                                    )),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(theme.text_muted())
                                    .line_height(px(18.))
                                    .child("在房间、匹配、确认对局与选人阶段自动紧贴客户端右侧（空间不足时自动切至左侧），随客户端移动与最小化。"),
                            ),
                    )
                    .child(
                        ui::toggle(&theme, "toggle-mini-window", self.settings.mini_window).on_click(cx.listener(
                            |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.toggle_mini_window(cx);
                            },
                        )),
                    ),
            )
            .child(ui::divider(&theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(14.))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_subtle())
                                    .child(format!("当前阶段：{phase_text}")),
                            ),
                    )
                    .child(ui::button(&theme, "mini-focus", "置顶显示小窗", false).h(px(30.)).text_size(px(12.)).on_click(cx.listener(
                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            if this.settings.mini_window {
                                crate::winutil::focus_mini_window();
                            }
                            cx.notify();
                        },
                    ))),
            );

        let features_card = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(14.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text())
                    .child("快捷能力"),
            )
            .child(feature(
                Icon::Sparkles,
                "大乱斗 & 海克斯平衡数据 + 备战席一键换人",
                "选人阶段实时展示当前英雄与备战席的梯度、胜率及增减伤平衡数值；支持重随与“重随并取回”。",
            ))
            .child(feature(
                Icon::Mini,
                "皮肤与炫彩瓷砖 · 点击即换",
                "将已拥有皮肤与炫彩平铺为预览格并支持分类筛选，点一下即切换，告别客户端繁琐轮盘。",
            ))
            .child(feature(
                Icon::Check,
                "确认对局快捷控制",
                "匹配成功后直接展示接受/拒绝与自动接受开关，单手即可掌控节奏。",
            ));

        // Live miniature visual preview of how the mini window docks next to the League client
        let preview_card = ui::card(&theme)
            .w(px(330.))
            .flex_none()
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("贴附效果预览"),
                    )
                    .child(div().text_size(px(11.)).text_color(theme.text_subtle()).child(theme.id.label())),
            )
            .child(
                div()
                    .w_full()
                    .h(px(210.))
                    .p(px(10.))
                    .rounded(px(11.))
                    .bg(theme.bg())
                    .border_1()
                    .border_color(theme.border())
                    .flex()
                    .flex_row()
                    .items_stretch()
                    .gap(px(6.))
                    // Mock League Client window
                    .child(
                        div()
                            .flex_1()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(theme.border_strong())
                            .bg(with_alpha(0x0B1524, 0.92))
                            .p(px(8.))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(div().size(px(6.)).rounded(px(999.)).bg(with_alpha(0xCDA65E, 0.9)))
                                    .child(div().text_size(px(10.)).text_color(with_alpha(0xE8DFC8, 0.85)).child("英雄联盟客户端")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(5.))
                                    .child(div().h(px(18.)).rounded(px(4.)).bg(with_alpha(0xFFFFFF, 0.08)))
                                    .child(div().h(px(18.)).rounded(px(4.)).bg(with_alpha(0xFFFFFF, 0.06)))
                                    .child(div().h(px(18.)).rounded(px(4.)).bg(with_alpha(0xFFFFFF, 0.06))),
                            )
                            .child(div().h(px(12.)).w(px(68.)).rounded(px(999.)).bg(with_alpha(0xCDA65E, 0.35))),
                    )
                    // Mock docked Air Mini Window
                    .child(
                        div()
                            .w(px(106.))
                            .rounded(px(8.))
                            .border_2()
                            .border_color(theme.accent())
                            .bg(theme.card())
                            .p(px(6.))
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(div().text_size(px(9.5)).font_weight(FontWeight::BOLD).text_color(theme.accent()).child("Air 小窗"))
                                    .child(div().size(px(5.)).rounded(px(999.)).bg(theme.success())),
                            )
                            .child(
                                div()
                                    .p(px(5.))
                                    .rounded(px(5.))
                                    .bg(with_alpha(theme.text, 0.05))
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(div().h(px(7.)).w(px(54.)).rounded(px(3.)).bg(theme.accent_soft()))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .gap(px(3.))
                                            .child(div().h(px(10.)).flex_1().rounded(px(3.)).bg(with_alpha(theme.success, 0.35)))
                                            .child(div().h(px(10.)).flex_1().rounded(px(3.)).bg(with_alpha(theme.danger, 0.35))),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(3.))
                                    .child(div().h(px(22.)).flex_1().rounded(px(4.)).bg(with_alpha(theme.text, 0.08)))
                                    .child(div().h(px(22.)).flex_1().rounded(px(4.)).bg(with_alpha(theme.text, 0.08)))
                                    .child(div().h(px(22.)).flex_1().rounded(px(4.)).bg(with_alpha(theme.text, 0.08))),
                            )
                            .child(div().flex_1())
                            .child(div().h(px(18.)).w_full().rounded(px(5.)).bg(theme.accent())),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.text_subtle())
                    .line_height(px(17.))
                    .child("小窗不会在任务栏产生额外图标；点小窗右上角关闭仅在当前阶段暂时收起，进入下一阶段会自动恢复。"),
            );

        // Collapsible custom ARAM room utility
        let connected = self.snapshot.as_ref().is_some_and(Snapshot::connected);
        let can_click = connected && self.lobby_busy.is_none();
        let mut custom_card = ui::card(&theme)
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .id("mini-custom-toggle")
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .cursor_pointer()
                    .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.mini_custom_open = !this.mini_custom_open;
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("海克斯大乱斗 · 快捷自定义房"),
                            )
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .text_color(theme.text_subtle())
                                    .child("一键创建单人/多人自定义海克斯大乱斗房间，可用于练习或试用对局小窗"),
                            ),
                    )
                    .child(icons::icon(
                        if self.mini_custom_open { Icon::ChevronUp } else { Icon::ChevronDown },
                        14.,
                        theme.text_muted(),
                    )),
            );
        if self.mini_custom_open {
            let mut create_btn = ui::button(&theme, "lobby-create", "创建自定义乱斗房", true).h(px(31.)).text_size(px(12.5));
            if can_click {
                create_btn = create_btn.on_click(cx.listener(
                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.run_lobby_action(LobbyAction::Create, cx);
                    },
                ));
            } else {
                create_btn = create_btn.opacity(0.45);
            }
            let mut start_btn = ui::button(&theme, "lobby-start", "进入选人阶段", false).h(px(31.)).text_size(px(12.5));
            if can_click {
                start_btn = start_btn.on_click(cx.listener(
                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.run_lobby_action(LobbyAction::StartChampSelect, cx);
                    },
                ));
            } else {
                start_btn = start_btn.opacity(0.45);
            }
            let mut leave_btn = ui::button(&theme, "lobby-leave", "离开房间", false).h(px(31.)).text_size(px(12.5));
            if can_click {
                leave_btn = leave_btn.on_click(cx.listener(
                    |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                        this.run_lobby_action(LobbyAction::Leave, cx);
                    },
                ));
            } else {
                leave_btn = leave_btn.opacity(0.45);
            }
            let lobby_note: Option<Div> = if let Some(label) = self.lobby_busy {
                Some(div().text_size(px(12.)).text_color(theme.text_muted()).child(label))
            } else {
                self.lobby_feedback.as_ref().map(|(text, ok)| {
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(if *ok { theme.success() } else { theme.danger() })
                        .child(text.clone())
                })
            };
            custom_card = custom_card
                .child(ui::divider(&theme))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(create_btn)
                        .child(start_btn)
                        .child(leave_btn),
                )
                .children(lobby_note);
        }

        ui::page_wrap(1040.)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(14.))
                            .child(control_card)
                            .child(features_card)
                            .child(custom_card),
                    )
                    .child(preview_card),
            )
            .into_any_element()
    }

    fn page_settings(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.theme;
        let connected = self.snapshot.as_ref().is_some_and(Snapshot::connected);

        let theme_cards: Vec<AnyElement> = ThemeId::ALL
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let id = *id;
                let palette = ThemeId::palette(id);
                let active = id == self.theme_id;
                div()
                    .id(("theme-option", index))
                    .flex_1()
                    .min_w(px(0.))
                    .p(px(10.))
                    .rounded(px(14.))
                    .border_2()
                    .border_color(if active { theme.accent() } else { theme.border() })
                    .bg(if active {
                        with_alpha(theme.accent, if theme.dark { 0.10 } else { 0.05 })
                    } else {
                        theme.card_raised()
                    })
                    .cursor_pointer()
                    .hover(move |s| s.border_color(theme.accent_line()))
                    .on_click(cx.listener(
                        move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.set_theme(id, cx);
                        },
                    ))
                    .child(ui::theme_preview(&palette))
                    .child(
                        div()
                            .mt(px(8.))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child(id.label()),
                            )
                            .children(active.then(|| ui::badge("theme-active", "当前", theme.accent(), theme.on_accent()))),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .text_size(px(12.))
                            .text_color(theme.text_subtle())
                            .line_height(px(16.))
                            .child(id.subtitle()),
                    )
                    .into_any_element()
            })
            .collect();

        let appearance = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(px(15.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("外观主题"),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme.text_muted())
                            .child("三套完整主题配色，点击即可实时切换并自动保存。"),
                    ),
            )
            .child(div().flex().flex_row().items_stretch().gap(px(10.)).children(theme_cards));

        let kv = |key: &'static str, value: String| {
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .h(px(26.))
                .child(div().flex_none().text_size(px(12.)).text_color(theme.text_subtle()).child(key))
                .child(
                    div()
                        .min_w(px(0.))
                        .overflow_hidden()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text())
                        .child(value),
                )
        };

        let (cache_files, cache_bytes) = self.cache_info;
        let mut system_card = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(15.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text())
                            .child("客户端连接与本地缓存"),
                    )
                    .child(ui::badge(
                        "settings-conn-badge",
                        if connected { "已连接 LCU" } else { "未连接客户端" },
                        with_alpha(if connected { theme.success } else { theme.warning }, if theme.dark { 0.18 } else { 0.12 }),
                        if connected { theme.success() } else { theme.warning() },
                    )),
            );
        let mut rows: Vec<Div> = Vec::new();
        match &self.snapshot {
            Some(snapshot) => {
                let (endpoint, pid, source) = match &snapshot.info {
                    Some(info) => (info.endpoint(), info.pid.to_string(), info.source.label().to_owned()),
                    None => ("—".to_owned(), "—".to_owned(), "—".to_owned()),
                };
                rows.push(kv("客户端地址", endpoint));
                rows.push(kv("进程 PID / 发现方式", format!("{pid} · {source}")));
                rows.push(kv(
                    "实时事件通道 (WebSocket)",
                    if snapshot.ws_connected { "已订阅".to_owned() } else { "未连接".to_owned() },
                ));
                rows.push(kv(
                    "运行权限",
                    if self.elevated { "管理员".to_owned() } else { "普通用户".to_owned() },
                ));
                rows.push(kv(
                    "本地图标与数据缓存",
                    format!("{cache_files} 个文件 · {}", format_bytes(cache_bytes)),
                ));
            }
            None => rows.push(kv("连接状态", "正在探测客户端…".to_owned())),
        }
        system_card = system_card
            .child(div().flex().flex_col().gap(px(2.)).children(rows))
            .child(ui::divider(&theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(ui::button(&theme, "settings-refresh", "重新检测连接", !connected).h(px(31.)).text_size(px(12.5)).on_click(
                        cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.start_refresh(cx);
                        }),
                    ))
                    .child(
                        div()
                            .id("settings-clear-cache")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.))
                            .h(px(31.))
                            .px(px(12.))
                            .rounded(px(9.))
                            .border_1()
                            .border_color(theme.border_strong())
                            .bg(theme.card_raised())
                            .cursor_pointer()
                            .hover(move |s| s.bg(theme.wash()))
                            .on_click(cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.clear_icon_cache(cx);
                            }))
                            .child(icons::icon(Icon::Trash, 13., theme.text_muted()))
                            .child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.text()).child("清理图标缓存")),
                    )
                    .children((!connected && !self.elevated).then(|| {
                        ui::button(&theme, "settings-elevate", "以管理员身份重启", false).h(px(31.)).text_size(px(12.5)).on_click(
                            cx.listener(|this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                                this.restart_as_admin(cx);
                            }),
                        )
                    })),
            )
            .children(self.cache_note.as_ref().map(|note| {
                div().text_size(px(12.)).text_color(theme.text_muted()).child(note.clone())
            }));

        let action_note = self.snapshot.as_ref().map(|s| s.action_note.clone()).unwrap_or_default();
        let behaviour = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(15.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text())
                    .child("自动化与系统行为"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("自动接受对局"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_subtle())
                                    .line_height(px(17.))
                                    .child("在确认对局（ReadyCheck）阶段自动点击接受，每次确认只执行一次；默认关闭。"),
                            )
                            .children((!action_note.is_empty()).then(|| {
                                div()
                                    .mt(px(2.))
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.success())
                                    .child(action_note.clone())
                            })),
                    )
                    .child(ui::toggle(&theme, "toggle-auto-accept", self.settings.auto_accept).on_click(cx.listener(
                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.toggle_auto_accept(cx);
                        },
                    ))),
            )
            .child(ui::divider(&theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("自动点赞队友"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_subtle())
                                    .line_height(px(17.))
                                    .child("对局结束后自动给队友点赞：按 KDA（击杀 + 助攻 / 死亡）从高到低用尽票数，跳过机器人玩家；默认开启。"),
                            ),
                    )
                    .child(ui::toggle(&theme, "toggle-auto-honor", self.settings.auto_honor).on_click(cx.listener(
                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.toggle_auto_honor(cx);
                        },
                    ))),
            )
            .child(ui::divider(&theme))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("关闭窗口时驻留托盘"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(theme.text_subtle())
                                    .line_height(px(17.))
                                    .child("点击关闭按钮仅隐藏窗口并保持后台运行；左键托盘图标恢复，右键菜单可退出 Air。"),
                            ),
                    )
                    .child(ui::toggle(&theme, "toggle-tray", self.settings.tray_on_close).on_click(cx.listener(
                        |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                            this.toggle_tray_on_close(cx);
                        },
                    ))),
            );

        let highlights = ["Rust + GPUI 原生渲染", "纯本地 LCU 接口", "不读写游戏内存", "支持 Ctrl+K 快速搜人"];
        let about = ui::card(&theme)
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.))
                            .child(icons::icon(Icon::Shield, 16., theme.accent()))
                            .child(
                                div()
                                    .text_size(px(15.5))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme.text())
                                    .child("关于 Air"),
                            ),
                    )
                    .child(ui::badge("about-ver", format!("v{}", env!("CARGO_PKG_VERSION")), theme.accent_soft(), theme.accent())),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme.text_muted())
                    .line_height(px(18.))
                    .child("轻量、高响应的英雄联盟桌面战绩与对局助手。所有数据均通过官方客户端本地 LCU 接口读取，不修改游戏文件。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(6.))
                    .children(highlights.into_iter().enumerate().map(|(i, text)| {
                        ui::badge(("about-pill", i), text, with_alpha(theme.text, 0.05), theme.text_muted())
                    })),
            )
            .child(ui::divider(&theme))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(theme.text_subtle())
                    .child(r"配置文件：%APPDATA%\Air\settings.json"),
            );

        ui::page_wrap(960.)
            .child(appearance)
            .child(behaviour)
            .child(system_card)
            .child(about)
            .into_any_element()
    }
}

impl EntityInputHandler for AppView {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let text = if self.page_input_focus.is_focused(window) {
            self.page_input.clone()
        } else {
            self.input_text()
        };
        let units: Vec<u16> = text.encode_utf16().collect();
        let start = range.start.min(units.len());
        let end = range.end.min(units.len()).max(start);
        Some(String::from_utf16_lossy(&units[start..end]))
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let text = if self.page_input_focus.is_focused(window) {
            self.page_input.clone()
        } else {
            self.input_text()
        };
        let end = text.encode_utf16().count();
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&self, window: &mut Window, _cx: &mut Context<Self>) -> Option<Range<usize>> {
        if self.page_input_focus.is_focused(window) || self.query_composing.is_empty() {
            return None;
        }
        let start = self.query_input.encode_utf16().count();
        let end = start + self.query_composing.encode_utf16().count();
        Some(start..end)
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.query_composing.is_empty() {
            self.query_composing.clear();
            cx.notify();
        }
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page_input_focus.is_focused(window) {
            let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                let room = 4_usize.saturating_sub(self.page_input.len());
                if room > 0 {
                    self.page_input.extend(digits.chars().take(room));
                }
                cx.notify();
            }
            return;
        }
        self.insert_query_text(text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.page_input_focus.is_focused(window) {
            let digits: String = new_text.chars().filter(|c| c.is_ascii_digit()).collect();
            let room = 4_usize.saturating_sub(self.page_input.len());
            if room > 0 {
                self.page_input.extend(digits.chars().take(room));
            }
            cx.notify();
            return;
        }
        if self.query_selected_all {
            self.query_input.clear();
            self.query_cursor = 0;
            self.query_selected_all = false;
        }
        let cleaned: String = new_text.chars().filter(|c| !c.is_control()).collect();
        let room = 80_usize.saturating_sub(self.query_input.chars().count());
        self.query_composing = cleaned.chars().take(room).collect();
        self.note_input_changed();
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        Some(element_bounds)
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&self, window: &mut Window, _cx: &mut Context<Self>) -> bool {
        self.page == Page::Query || (self.page == Page::Home && self.page_input_focus.is_focused(window))
    }

    fn text_length_utf16(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> Option<usize> {
        let text = if self.page_input_focus.is_focused(window) {
            self.page_input.clone()
        } else {
            self.input_text()
        };
        Some(text.encode_utf16().count())
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        // High frame-rate rendering is always on: keep redrawing while the
        // main window is active so scrolling and animations stay smooth.
        if window.is_window_active() {
            window.request_animation_frame();
        }
        if !self.close_hook_installed {
            self.close_hook_installed = true;
            let quitting = self.quitting.clone();
            let tray_on_close = self.tray_on_close.clone();
            window.on_window_should_close(cx, move |_window, cx| {
                if quitting.get() || !tray_on_close.get() {
                    // Quitting closes the process even while the mini window is open.
                    quitting.set(true);
                    crate::winutil::set_mini_wanted(false);
                    cx.quit();
                    return true;
                }
                crate::winutil::hide_main_window();
                false
            });
        }
        let sidebar = self.render_sidebar(cx).into_any_element();
        let titlebar = self.render_titlebar(cx).into_any_element();
        let content = self.render_content(window, cx);
        div()
            .size_full()
            .flex()
            .flex_row()
            .bg(theme.bg())
            .text_color(theme.text())
            .font_family(FONT_UI)
            .on_key_down(cx.listener(|this: &mut Self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>| {
                let mods = ev.keystroke.modifiers;
                if (mods.control || mods.platform) && ev.keystroke.key.eq_ignore_ascii_case("k") {
                    this.page = Page::Query;
                    window.focus(&this.query_focus, cx);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(titlebar)
                    .child(content),
            )
    }
}

/// Small square item / spell icon, or a quiet placeholder while it is missing.
fn asset_tile(theme: &Theme, path: Option<PathBuf>, size: f32, fallback: &'static str) -> AnyElement {
    let radius = (size * 0.22).max(3.0);
    let frame = div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(px(radius))
        .border_1()
        .border_color(with_alpha(theme.border, 0.9))
        .bg(with_alpha(theme.text, 0.05))
        .overflow_hidden();
    match path {
        Some(path) => frame
            .child(
                gpui::img(path)
                    .size(px(size))
                    .rounded(px(radius))
                    .object_fit(gpui::ObjectFit::Cover),
            )
            .into_any_element(),
        None => frame
            .text_size(px((size * 0.55).max(7.)))
            .text_color(theme.text_subtle())
            .child(fallback)
            .into_any_element(),
    }
}

fn spell_tile(theme: &Theme, spell_id: u32, size: f32) -> AnyElement {
    asset_tile(theme, assets::existing_spell_icon(spell_id), size, "·")
}

fn item_tile(theme: &Theme, item_id: u32, size: f32) -> AnyElement {
    if item_id == 0 {
        return div()
            .flex_none()
            .size(px(size))
            .rounded(px((size * 0.22).max(3.0)))
            .border_1()
            .border_color(with_alpha(theme.border, 0.7))
            .bg(with_alpha(theme.text, 0.03))
            .into_any_element();
    }
    asset_tile(theme, assets::existing_item_icon(item_id), size, "·")
}

fn item_tile_with_tip(theme: &Theme, item_id: u32, size: f32, uid: usize, info: Option<&ItemInfo>) -> AnyElement {
    if item_id == 0 {
        return item_tile(theme, item_id, size);
    }
    let theme = *theme;
    let info = info.cloned();
    div()
        .id(("item-tip", uid))
        .flex_none()
        .tooltip_show_delay(Duration::from_millis(120))
        .tooltip(move |_window, cx| {
            let info = info.clone();
            cx.new(|_| InfoTooltip::item(theme, item_id, info.as_ref())).into()
        })
        .child(item_tile(&theme, item_id, size))
        .into_any_element()
}

fn spell_tile_with_tip(theme: &Theme, spell_id: u32, size: f32, uid: usize, info: Option<&SpellInfo>) -> AnyElement {
    if spell_id == 0 {
        return spell_tile(theme, spell_id, size);
    }
    let theme = *theme;
    let info = info.cloned();
    div()
        .id(("spell-tip", uid))
        .flex_none()
        .tooltip_show_delay(Duration::from_millis(120))
        .tooltip(move |_window, cx| {
            let info = info.clone();
            cx.new(|_| InfoTooltip::spell(theme, spell_id, info.as_ref())).into()
        })
        .child(spell_tile(&theme, spell_id, size))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use air_ui::theme::{Theme, ThemeId};

    fn summary(
        game_id: i64,
        champion_id: u32,
        champion: &str,
        win: bool,
        k: u32,
        d: u32,
        a: u32,
        cs: u32,
        queue: &str,
    ) -> MatchSummary {
        MatchSummary {
            game_id,
            champion_id,
            champion: champion.to_owned(),
            win,
            kills: k,
            deaths: d,
            assists: a,
            cs,
            duration_secs: 1800,
            queue: queue.to_owned(),
            created_ms: 1_700_000_000_000 + game_id * 1000,
            ..Default::default()
        }
    }

    fn fixture() -> Vec<MatchSummary> {
        vec![
            summary(1, 103, "九尾妖狐", true, 10, 2, 8, 180, "极地大乱斗"),
            summary(2, 103, "九尾妖狐", false, 4, 5, 12, 120, "极地大乱斗"),
            summary(3, 22, "寒冰射手", false, 1, 7, 6, 90, "单双排位"),
            summary(4, 22, "寒冰射手", true, 3, 3, 9, 140, "单双排位"),
            summary(5, 99, "光辉女郎", true, 8, 1, 14, 200, "极地大乱斗"),
        ]
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(format_thousands(0), "0");
        assert_eq!(format_thousands(999), "999");
        assert_eq!(format_thousands(1000), "1,000");
        assert_eq!(format_thousands(43685), "43,685");
        assert_eq!(format_thousands(1234567), "1,234,567");
        assert_eq!(format_k(0), "0");
        assert_eq!(format_k(999), "999");
        assert_eq!(format_k(1000), "1.0k");
        assert_eq!(format_k(15_432), "15.4k");
        assert_eq!(duration_text(0), "0:00");
        assert_eq!(duration_text(65), "1:05");
        assert_eq!(duration_text(3599), "59:59");
        assert_eq!(hash_id("abc"), hash_id("abc"));
        assert_ne!(hash_id("abc"), hash_id("abd"));
    }

    #[test]
    fn stats_streak_and_champions() {
        let matches = fixture();
        let stats = match_stats(&matches);
        assert_eq!(stats.total, 5);
        assert_eq!(stats.wins, 3);
        assert_eq!(stats.losses, 2);
        assert!((stats.win_rate - 60.0).abs() < 0.01);
        let expected_kda = matches.iter().map(MatchSummary::kda).sum::<f32>() / 5.0;
        assert!((stats.avg_kda - expected_kda).abs() < 0.001);
        assert!((stats.avg_cs - 146.0).abs() < 0.01);
        assert!(stats.avg_kills > stats.avg_deaths);
        assert_eq!(match_stats(&[]), MatchStats::default());
        assert!(!stats.has_analysis());
        assert_eq!(stats.damage_share, None);
        assert_eq!(stats.damage_conversion, None);

        // Shares sum numerator and denominator across matches; conversion is
        // total champion damage divided by total gold earned.
        let with_stats: Vec<MatchSummary> = vec![
            MatchSummary {
                game_id: 10,
                win: true,
                damage: 24_000,
                damage_taken: 18_000,
                gold: 15_000,
                team_damage: 100_000,
                team_damage_taken: 90_000,
                team_gold: 75_000,
                ..Default::default()
            },
            MatchSummary {
                game_id: 11,
                win: false,
                damage: 16_000,
                damage_taken: 22_000,
                gold: 10_000,
                team_damage: 60_000,
                team_damage_taken: 110_000,
                team_gold: 50_000,
                ..Default::default()
            },
        ];
        let analysis = match_stats(&with_stats);
        assert!(analysis.has_analysis());
        assert!((analysis.damage_share.unwrap() - 25.0).abs() < 0.01);
        assert!((analysis.damage_taken_share.unwrap() - 20.0).abs() < 0.01);
        assert!((analysis.damage_conversion.unwrap() - 1.6).abs() < 0.001);
        assert!((analysis.gold_share.unwrap() - 20.0).abs() < 0.01);

        // The live list only carries our own row: conversion still works from
        // the summary while shares come from the cached match-detail totals.
        let bare: Vec<MatchSummary> = vec![MatchSummary {
            game_id: 12,
            win: true,
            damage: 20_000,
            damage_taken: 10_000,
            gold: 10_000,
            team_damage: 0,
            team_damage_taken: 0,
            team_gold: 0,
            ..Default::default()
        }];
        let before_cache = match_stats(&bare);
        assert!((before_cache.damage_conversion.unwrap() - 2.0).abs() < 0.001);
        assert_eq!(before_cache.damage_share, None);
        let mut cache: HashMap<String, HashMap<i64, MatchAnalysis>> = HashMap::new();
        cache.entry("me".to_owned()).or_default().insert(
            12,
            MatchAnalysis { team_damage: 100_000, team_damage_taken: 80_000, team_gold: 50_000, ..Default::default() },
        );
        // The opposing side of the same game has its own team totals.
        cache.entry("rival".to_owned()).or_default().insert(
            12,
            MatchAnalysis { team_damage: 200_000, team_damage_taken: 40_000, team_gold: 100_000, ..Default::default() },
        );
        let with_cache = match_stats_with_analysis(&bare, Some(&cache), "me");
        assert!((with_cache.damage_share.unwrap() - 20.0).abs() < 0.01);
        assert!((with_cache.damage_taken_share.unwrap() - 12.5).abs() < 0.01);
        assert!((with_cache.gold_share.unwrap() - 20.0).abs() < 0.01);
        let rival = match_stats_with_analysis(&bare, Some(&cache), "rival");
        assert!((rival.damage_share.unwrap() - 10.0).abs() < 0.01);
        assert!((rival.gold_share.unwrap() - 10.0).abs() < 0.01);
        // An unknown owner falls back to the summary fields (which are empty here).
        let stranger = match_stats_with_analysis(&bare, Some(&cache), "stranger");
        assert_eq!(stranger.damage_share, None);

        assert_eq!(current_streak(&matches), Some((true, 1)));
        assert_eq!(current_streak(&matches[1..]), Some((false, 2)));
        assert_eq!(current_streak(&matches[2..]), Some((false, 1)));
        assert_eq!(current_streak(&matches[3..]), Some((true, 2)));
        assert_eq!(current_streak(&[]), None);

        let champs = top_champions(&matches, 2);
        assert_eq!(champs.len(), 2);
        assert_eq!(champs[0].champion_id, 103);
        assert_eq!(champs[0].games, 2);
        assert_eq!(champs[0].wins, 1);
        assert!((champs[0].win_rate() - 50.0).abs() < 0.01);
        assert_eq!(champs[1].champion_id, 22);
        assert_eq!(champs[1].games, 2);
        assert_eq!(top_champions(&matches, 10).len(), 3);
        assert_eq!(top_champions(&[], 3).len(), 0);
    }

    #[test]
    fn filter_view_combines_filters_and_drops_stale_ones() {
        let matches = fixture();
        let mut state = ListState::new();

        let fv = build_filter_view(&matches, &state);
        assert_eq!(fv.filtered.len(), 5);
        assert_eq!(fv.mode_options.len(), 2);
        assert_eq!(fv.mode_options[0], ("极地大乱斗".to_owned(), 3));
        assert!(fv.active_mode.is_none());
        assert!(!state.filtering());

        state.mode = Some("极地大乱斗".to_owned());
        let fv = build_filter_view(&matches, &state);
        assert_eq!(fv.filtered.len(), 3);
        let mut champion_ids: Vec<u32> = fv.champion_options.iter().map(|(id, _, _)| *id).collect();
        champion_ids.sort_unstable();
        assert_eq!(champion_ids, vec![99, 103]);
        assert_eq!(fv.champion_options.iter().find(|(id, _, _)| *id == 103).unwrap().2, 2);
        assert!(state.filtering());

        state.champion = Some(103);
        state.filter = MatchFilter::Wins;
        let fv = build_filter_view(&matches, &state);
        assert_eq!(fv.filtered.len(), 1);
        assert_eq!(fv.filtered[0].game_id, 1);

        // A champion that does not appear in the selected mode is ignored.
        state.mode = Some("单双排位".to_owned());
        let fv = build_filter_view(&matches, &state);
        assert!(fv.active_champion.is_none());
        assert_eq!(fv.filtered.len(), 1);
        assert_eq!(fv.filtered[0].game_id, 4);

        state.reset_filters();
        assert!(!state.filtering());
        assert_eq!(state.page, 1);
        assert_eq!(build_filter_view(&[], &state).filtered.len(), 0);
    }

    #[test]
    fn page_bounds_clamp_to_available_pages() {
        assert_eq!(page_bounds(0, 3), (1, 1, 0, 0));
        assert_eq!(page_bounds(14, 1), (1, 2, 0, 10));
        assert_eq!(page_bounds(14, 2), (2, 2, 10, 14));
        assert_eq!(page_bounds(14, 9), (2, 2, 10, 14));
        assert_eq!(page_bounds(30, 2), (2, 3, 10, 20));
        assert_eq!(page_bounds(20, 2), (2, 2, 10, 20));
    }

    #[test]
    fn page_input_parses_and_clamps_to_total_pages() {
        assert_eq!(parse_page_input("2", 3), Some(2));
        assert_eq!(parse_page_input(" 3 ", 3), Some(3));
        assert_eq!(parse_page_input("99", 3), Some(3));
        assert_eq!(parse_page_input("0", 3), Some(1));
        assert_eq!(parse_page_input("999999999999999999999999", 4), Some(4));
        assert_eq!(parse_page_input("", 3), None);
        assert_eq!(parse_page_input("abc", 3), None);
        // Even an empty list has one page, so any number clamps to page 1.
        assert_eq!(parse_page_input("7", 0), Some(1));
    }

    #[test]
    fn detail_tab_defaults_and_resets_with_paging() {
        let mut state = ListState::new();
        assert_eq!(state.detail_tab, DetailTab::Scoreboard);
        assert_eq!(DetailTab::ALL.map(DetailTab::label), ["对局详情", "数据对比", "时间线"]);

        state.expanded = Some(42);
        state.detail_tab = DetailTab::Comparison;
        state.page = 2;
        state.reset_paging();
        assert_eq!(state.page, 1);
        assert!(state.expanded.is_none());
        assert_eq!(state.detail_tab, DetailTab::Scoreboard);

        // An active tab survives filter changes on the same list until paging resets.
        state.detail_tab = DetailTab::Timeline;
        state.reset_filters();
        assert_eq!(state.detail_tab, DetailTab::Scoreboard);
    }

    #[test]
    fn page_aliases_and_theme_helpers() {
        assert_eq!(Page::from_key("home"), Some(Page::Home));
        assert_eq!(Page::from_key("overview"), Some(Page::Home));
        assert_eq!(Page::from_key("matches"), Some(Page::Home));
        assert_eq!(Page::from_key("detail"), Some(Page::Home));
        assert_eq!(Page::from_key("query"), Some(Page::Query));
        assert_eq!(Page::from_key("search"), Some(Page::Query));
        assert_eq!(Page::from_key("live"), Some(Page::Live));
        assert_eq!(Page::from_key("game"), Some(Page::Live));
        assert_eq!(Page::from_key("ongoing"), Some(Page::Live));
        assert_eq!(Page::from_key("current"), Some(Page::Live));
        assert_eq!(Page::Live.title(), "当前对局");
        assert_eq!(Page::from_key("mini"), Some(Page::Mini));
        assert_eq!(Page::from_key("assistant"), Some(Page::Mini));
        assert_eq!(Page::from_key("helper"), Some(Page::Mini));
        assert_eq!(Page::from_key("settings"), Some(Page::Settings));
        assert_eq!(Page::from_key("claim"), Some(Page::Claim));
        assert_eq!(Page::from_key("claims"), Some(Page::Claim));
        assert_eq!(Page::from_key("claim-tools"), Some(Page::Claim));
        assert_eq!(Page::from_key("rewards"), Some(Page::Claim));
        assert_eq!(Page::Claim.title(), "领取工具");
        assert_eq!(Page::from_key("nope"), None);

        let light = Theme::new(ThemeId::Light);
        let dark = Theme::new(ThemeId::Starlight);
        assert_eq!(side_hex(&light, 100), 0x2563EB);
        assert_eq!(side_hex(&light, 200), 0xDC2626);
        assert_ne!(side_hex(&light, 100), side_hex(&dark, 100));
        assert_eq!(tier_color_hex(&light, "EMERALD"), 0x1B8552);
        assert_eq!(tier_color_hex(&light, "???"), light.text_subtle);
        assert_eq!(next_theme(ThemeId::Light), ThemeId::Starlight);
        assert_eq!(next_theme(ThemeId::Hextech), ThemeId::Light);
        assert_eq!(augment_color_hex("kPrismatic"), 0x8B5CF6);
        assert_eq!(augment_color_hex("kGold"), 0xD19A2B);
        assert_eq!(augment_color_hex("kSilver"), 0x94A3B8);
        assert_ne!(augment_color_hex("kGold"), augment_color_hex(""));
    }

    #[test]
    fn live_grid_queue_names_and_team_summary() {
        assert_eq!(short_queue_name("海克斯大乱斗"), "海克斯");
        assert_eq!(short_queue_name("极地大乱斗"), "极地");
        assert_eq!(short_queue_name("单双排位"), "单双");
        assert_eq!(short_queue_name("灵活排位"), "灵活");
        assert_eq!(short_queue_name("未知模式"), "未知模");
        let riot = Summoner {
            game_name: "星籁歌姬".into(),
            tag_line: "AIR".into(),
            display_name: "ignored".into(),
            ..Default::default()
        };
        let emerald = PlayerRank {
            tier: "EMERALD".into(),
            division: "I".into(),
            league_points: 85,
            queue: "RANKED_SOLO_5x5".into(),
        };
        assert_eq!(compact_rank_label(&emerald), "翡翠 I 85点");
        assert_eq!(compact_rank_label(&PlayerRank::default()), "未定级");
        let live_entry = RankedEntry {
            queue_key: "RANKED_SOLO_5x5".into(),
            tier: "EMERALD".into(),
            division: "I".into(),
            league_points: 85,
            ..Default::default()
        };
        assert_eq!(live_rank_label("单双", &live_entry), "单双 翡翠 I 85点");
        // Augment chips show at most four characters; longer names get "…".
        assert_eq!(augment_chip_label("珠光护手"), "珠光护手");
        assert_eq!(augment_chip_label("科学狂人"), "科学狂人");
        assert_eq!(augment_chip_label("属性叠属性！"), "属性叠属…");
        assert_eq!(augment_chip_label("海牛阿福的勇士"), "海牛阿福…");
        assert_eq!(augment_chip_label("abcde"), "abcd…");
        assert_eq!(augment_chip_label(" 短名 "), "短名");

        assert_eq!(copy_id_text(&riot), "星籁歌姬#AIR");
        assert_eq!(copy_id_from_display("星籁歌姬 #AIR"), "星籁歌姬#AIR");
        let no_tag = Summoner { game_name: "Faker".into(), ..Default::default() };
        assert_eq!(copy_id_text(&no_tag), "Faker");
        let legacy = Summoner { display_name: "某召唤师".into(), ..Default::default() };
        assert_eq!(copy_id_text(&legacy), "某召唤师");

        assert_eq!(format_datetime_short(0), "01-01 08:00");
        assert_eq!(format_datetime_short(1797537960000), "12-18 04:06");

        use air_lcu::{LivePlayer, MatchSummary};
        let row = |win: bool, k: u32, d: u32, a: u32| MatchSummary {
            win,
            kills: k,
            deaths: d,
            assists: a,
            ..Default::default()
        };
        let mut a = LivePlayer { matches: vec![row(true, 10, 2, 8), row(false, 4, 5, 6)], ..Default::default() };
        let b = LivePlayer { matches: vec![row(true, 6, 3, 9), row(true, 2, 1, 12)], ..Default::default() };
        let hidden = LivePlayer { hidden: true, matches: vec![row(true, 99, 0, 99)], ..Default::default() };
        // Team: 3 wins in 4 games (75%), (10+4+6+2 + 8+6+9+12) / (2+5+3+1) = 57/11;
        // hidden opponents and players without matches are ignored.
        let (wr, kda, games) = team_recent_summary(&[a.clone(), b, hidden]).unwrap();
        assert!((wr - 75.0).abs() < 0.01);
        assert!((kda - 57.0 / 11.0).abs() < 0.01);
        assert_eq!(games, 4);
        assert!(team_recent_summary(&[]).is_none());
        a.matches.clear();
        assert!(team_recent_summary(&[a]).is_none());
    }

    #[test]
    fn live_player_summaries() {
        use air_lcu::MatchSummary;
        let match_row = |win: bool| MatchSummary {
            game_id: 1,
            champion_id: 103,
            champion: "阿狸".into(),
            win,
            kills: 6,
            deaths: 2,
            assists: 8,
            cs: 180,
            duration_secs: 1800,
            queue: "单双排位".into(),
            created_ms: 0,
            ..Default::default()
        };
        let mut player = LivePlayer { hidden: true, ..Default::default() };
        assert_eq!(player.display_name(), "对手");
        assert_eq!(player.rank_summary(), "未定级");
        assert!(player.matches.is_empty());

        player.hidden = false;
        player.summoner_id = 42;
        assert_eq!(player.display_name(), "玩家 42");
        player.puuid = "p".into();
        player.name = "雾雨 #2871".into();
        player.ranked = vec![
            RankedEntry { queue_key: "RANKED_SOLO_5x5".into(), tier: "EMERALD".into(), division: "I".into(), league_points: 85, ..Default::default() },
            RankedEntry { queue_key: "RANKED_FLEX_SR".into(), tier: "GOLD".into(), division: "IV".into(), league_points: 12, ..Default::default() },
        ];
        assert_eq!(player.display_name(), "雾雨 #2871");
        assert_eq!(player.rank_summary(), "翡翠 I · 85 胜点");
        player.ranked.remove(0);
        assert_eq!(player.rank_summary(), "黄金 IV · 12 胜点");

        player.matches = vec![match_row(true), match_row(false)];
        assert_eq!(player.wins(), 1);
        assert!((player.win_rate() - 50.0).abs() < 0.01);
        assert!((player.avg_kda() - 7.0).abs() < 0.01);
        player.champion_id = 103;
        player.champion_name = "阿狸".into();
        assert_eq!(player.champion_initial(), "阿");
    }

    #[test]
    fn average_rank_uses_all_ten_participants() {
        // The reported match: nine Masters (100 LP) around one Emerald I (85 LP)
        // must average to Master, not stay stuck at the Emerald player's rank.
        let emerald = PlayerRank {
            tier: "EMERALD".into(),
            division: "I".into(),
            league_points: 85,
            queue: "RANKED_SOLO_5x5".into(),
        };
        let master = PlayerRank {
            tier: "MASTER".into(),
            division: String::new(),
            league_points: 100,
            queue: "RANKED_SOLO_5x5".into(),
        };
        let ranks: Vec<PlayerRank> = std::iter::once(emerald.clone()).chain(std::iter::repeat_n(master, 9)).collect();
        let avg = PlayerRank::average(ranks.iter()).unwrap();
        assert_eq!(avg.label(), "超凡大师");
        // A self-only list (the old bug) would have produced 翡翠 I 85点.
        let self_only = PlayerRank::average([emerald].iter()).unwrap();
        assert_eq!(self_only.label(), "翡翠 I");
        assert_eq!(self_only.league_points, 85);
    }

    #[test]
    fn mvp_ace_and_premade_and_tags_work() {
        let mk_player = |pid: u32, team_id: u32, win: bool, k: u32, d: u32, a: u32, dmg: u32| MatchPlayer {
            participant_id: pid,
            team_id,
            win,
            kills: k,
            deaths: d,
            assists: a,
            damage: dmg,
            gold: dmg / 2,
            ..Default::default()
        };
        let detail = MatchDetail {
            game_id: 99,
            queue: "单双排位".into(),
            mode: "CLASSIC".into(),
            duration_secs: 1800,
            created_ms: 0,
            players: vec![
                mk_player(1, 100, true, 12, 1, 9, 32_000),
                mk_player(2, 100, true, 3, 5, 4, 12_000),
                mk_player(3, 200, false, 9, 2, 6, 28_000),
                mk_player(4, 200, false, 1, 8, 2, 9_000),
            ],
            teams: vec![],
            augment_catalog: HashMap::new(),
            item_catalog: HashMap::new(),
            spell_catalog: HashMap::new(),
            timeline: None,
        };
        assert_eq!(compute_mvp_ace(&detail), (Some(1), Some(3)));

        let mk_game = |id: i64, win: bool, champ: u32| MatchSummary {
            game_id: id,
            champion_id: champ,
            champion: "阿狸".into(),
            win,
            kills: 10,
            deaths: 2,
            assists: 8,
            ..Default::default()
        };
        let p1 = LivePlayer {
            puuid: "p1".into(),
            name: "队友A".into(),
            matches: vec![mk_game(101, true, 103), mk_game(102, true, 103), mk_game(103, true, 103), mk_game(104, true, 103), mk_game(105, true, 103)],
            ..Default::default()
        };
        let p2 = LivePlayer {
            puuid: "p2".into(),
            name: "队友B".into(),
            matches: vec![mk_game(101, true, 22), mk_game(102, true, 22), mk_game(201, false, 22)],
            ..Default::default()
        };
        let p3 = LivePlayer {
            puuid: "p3".into(),
            name: "路人C".into(),
            matches: vec![mk_game(101, true, 99), mk_game(301, false, 99)],
            ..Default::default()
        };
        let premades = detect_premade_groups(&[p1.clone(), p2.clone(), p3]);
        assert_eq!(premades.get("p1"), Some(&(0, 2)));
        assert_eq!(premades.get("p2"), Some(&(0, 2)));
        assert!(!premades.contains_key("p3"));

        let tags = player_performance_tags(&p1);
        assert!(tags.iter().any(|(label, pos)| label.contains("连胜") && *pos));
        assert!(tags.iter().any(|(label, pos)| (label == "大腿" || label == "绝活") && *pos));
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2 KB");
        assert_eq!(format_bytes(3 * 1024 * 1024), "3.0 MB");

        let live = LiveGameInfo {
            kind: "ChampSelect".into(),
            queue: "单双排位".into(),
            my_team: vec![p1, p2],
            ..Default::default()
        };
        let summary_text = format_live_summary_text(&live);
        assert!(summary_text.contains("队友A"));
        assert!(summary_text.contains("2排A"));
    }

    #[test]
    fn bar_fraction_is_normalised_to_team_max() {
        // Same team as the reported match: top damage dealer fills the track.
        let max = 69_000;
        assert_eq!(bar_fraction(max, max), 1.0);
        assert!((bar_fraction(43_685, max) - 0.633).abs() < 0.01);
        assert!((bar_fraction(16_905, max) - 0.245).abs() < 0.01);
        assert_eq!(bar_fraction(0, max), 0.0);
        // No team data never divides by zero.
        assert_eq!(bar_fraction(0, 0), 0.0);
        // Values above the max clamp to a full bar.
        assert_eq!(bar_fraction(120, 100), 1.0);
    }
}

